use super::auth;
use super::error;
use super::quota;
use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use crate::core::workbuddy_store::{self, checkin_db, WorkBuddyAccount, WorkBuddyDomain};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::{broadcast, Mutex};

const DOMESTIC_STATUS_URL: &str =
    "https://www.codebuddy.cn/v2/billing/meter/checkin-activity-status";
const DOMESTIC_STATUS_FALLBACK_URL: &str =
    "https://www.codebuddy.cn/v2/billing/meter/checkin-status";
const DOMESTIC_DAILY_CHECKIN_URL: &str =
    "https://www.codebuddy.cn/v2/billing/meter/daily-checkin";

const AI_STATUS_URL: &str =
    "https://www.workbuddy.ai/v2/billing/meter/checkin-activity-status";
const AI_DAILY_CHECKIN_URL: &str =
    "https://www.workbuddy.ai/v2/billing/meter/daily-checkin";

type InFlightMap = HashMap<String, broadcast::Sender<Result<Value, String>>>;

static IN_FLIGHT: OnceLock<Arc<Mutex<InFlightMap>>> = OnceLock::new();

fn in_flight() -> &'static Mutex<InFlightMap> {
    IN_FLIGHT
        .get_or_init(|| Arc::new(Mutex::new(HashMap::new())))
        .as_ref()
}

fn http_client() -> Result<reqwest::Client, ManagerError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| error::coded(error::WORKBUDDY_NETWORK_ERROR, format!("构建 HTTP 客户端失败：{e}")))
}

#[derive(Clone, Debug)]
struct CheckinStatusResp {
    active: bool,
    today_checked_in: bool,
    streak: i64,
    raw: Value,
}

async fn post_checkin_api(
    client: &reqwest::Client,
    url: &str,
    account: &WorkBuddyAccount,
) -> Result<Value, (Option<u16>, String)> {
    let resp = quota::apply_billing_headers(client.post(url).json(&json!({})), account)
        .send()
        .await
        .map_err(|e| (None, format!("网络错误：{e}")))?;
    let status = resp.status().as_u16();
    let text = resp
        .text()
        .await
        .map_err(|e| (Some(status), format!("读取响应失败：{e}")))?;
    if status == 401 {
        return Err((Some(401), "登录态已过期 (401)".into()));
    }
    if !(200..300).contains(&status) {
        return Err((Some(status), format!("HTTP {status}: {text}")));
    }
    serde_json::from_str::<Value>(&text)
        .map_err(|e| (Some(status), format!("解析 JSON 失败：{e}")))
}

fn parse_status_value(val: &Value) -> CheckinStatusResp {
    let data = val.get("data").unwrap_or(val);
    let active = data
        .get("active")
        .or_else(|| data.get("activityActive"))
        .or_else(|| data.get("isActive"))
        .or_else(|| data.get("enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let today_checked_in = data
        .get("todayCheckedIn")
        .or_else(|| data.get("checkedInToday"))
        .or_else(|| data.get("checkedIn"))
        .or_else(|| data.get("isCheckedIn"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let streak = data
        .get("streak")
        .or_else(|| data.get("checkinStreak"))
        .or_else(|| data.get("continuousDays"))
        .or_else(|| data.get("consecutiveDays"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    CheckinStatusResp {
        active,
        today_checked_in,
        streak,
        raw: val.clone(),
    }
}

/// 手动或自动执行签到，同账号并发请求自动合并去重，避免重复领取奖励。
pub async fn perform_checkin(
    app: Option<&AppHandle>,
    paths: &AppPaths,
    account_id: &str,
    trigger_type: &str,
) -> Result<Value, ManagerError> {
    // 并发去重：若该账号已有正在执行的签到请求，则等待同一结果。
    let (tx_opt, mut rx_opt) = {
        let mut map = in_flight().lock().await;
        if let Some(existing) = map.get(account_id) {
            (None, Some(existing.subscribe()))
        } else {
            let (tx, _) = broadcast::channel(4);
            map.insert(account_id.to_string(), tx.clone());
            (Some(tx), None)
        }
    };

    if let Some(ref mut rx) = rx_opt {
        return match rx.recv().await {
            Ok(Ok(val)) => Ok(val),
            Ok(Err(msg)) => Err(ManagerError::System(msg)),
            Err(_) => Err(ManagerError::System("签到结果通道已关闭".into())),
        };
    }

    let result = execute_checkin_inner(app, paths, account_id, trigger_type).await;
    let payload = result.as_ref().map_err(|e| e.to_string()).cloned();

    {
        let mut map = in_flight().lock().await;
        map.remove(account_id);
    }
    if let Some(tx) = tx_opt {
        let _ = tx.send(payload);
    }
    result
}

async fn execute_checkin_inner(
    app: Option<&AppHandle>,
    paths: &AppPaths,
    account_id: &str,
    trigger_type: &str,
) -> Result<Value, ManagerError> {
    let mut account = workbuddy_store::load_account(paths, account_id)?;
    let domain = account.parsed_domain();
    let client = http_client()?;

    let mut refreshed_once = false;
    let status_val = loop {
        let primary_url = match domain {
            WorkBuddyDomain::Domestic => DOMESTIC_STATUS_URL,
            WorkBuddyDomain::International => AI_STATUS_URL,
        };
        let first = post_checkin_api(&client, primary_url, &account).await;
        let resolved = match (first, domain) {
            (Ok(v), _) => Ok(v),
            (Err((Some(401), msg)), _) => Err((Some(401), msg)),
            (Err(_), WorkBuddyDomain::Domestic) => {
                post_checkin_api(&client, DOMESTIC_STATUS_FALLBACK_URL, &account).await
            }
            (Err(e), WorkBuddyDomain::International) => Err(e),
        };
        match resolved {
            Ok(v) => break v,
            Err((Some(401), _)) if !refreshed_once && !account.refresh_token.is_empty() => {
                refreshed_once = true;
                match auth::refresh_account_token(paths, account_id).await {
                    Ok(updated) => account = updated,
                    Err(err) => {
                        let _ = checkin_db::insert_log(
                            paths,
                            domain.as_str(),
                            account_id,
                            trigger_type,
                            "reauth_required",
                            &json!({}),
                            &err.to_string(),
                        );
                        return Ok(json!({
                            "accountId": account_id,
                            "platform": domain.as_str(),
                            "status": "reauth_required",
                            "message": err.to_string(),
                            "reward": {},
                        }));
                    }
                }
            }
            Err((Some(401), msg)) => {
                let _ = checkin_db::insert_log(
                    paths,
                    domain.as_str(),
                    account_id,
                    trigger_type,
                    "reauth_required",
                    &json!({}),
                    &msg,
                );
                return Ok(json!({
                    "accountId": account_id,
                    "platform": domain.as_str(),
                    "status": "reauth_required",
                    "message": msg,
                    "reward": {},
                }));
            }
            Err((None, msg)) => {
                let _ = checkin_db::insert_log(
                    paths,
                    domain.as_str(),
                    account_id,
                    trigger_type,
                    "network_error",
                    &json!({}),
                    &msg,
                );
                return Ok(json!({
                    "accountId": account_id,
                    "platform": domain.as_str(),
                    "status": "network_error",
                    "message": msg,
                    "reward": {},
                }));
            }
            Err((_, msg)) => {
                let _ = checkin_db::insert_log(
                    paths,
                    domain.as_str(),
                    account_id,
                    trigger_type,
                    "failed",
                    &json!({}),
                    &msg,
                );
                return Ok(json!({
                    "accountId": account_id,
                    "platform": domain.as_str(),
                    "status": "failed",
                    "message": msg,
                    "reward": {},
                }));
            }
        }
    };

    let status = parse_status_value(&status_val);
    if status.today_checked_in {
        let now = workbuddy_store::now_ms();
        if let Ok(mut latest) = workbuddy_store::load_account(paths, account_id) {
            latest.last_checkin_time = now;
            if status.streak > 0 {
                latest.checkin_streak = status.streak;
            }
            let _ = workbuddy_store::save_account(paths, &latest).await;
        }
        let _ = checkin_db::insert_log(
            paths,
            domain.as_str(),
            account_id,
            trigger_type,
            "already_checked",
            &status.raw,
            "今日已签到",
        );
        let result = json!({
            "accountId": account_id,
            "platform": domain.as_str(),
            "status": "already_checked",
            "message": "今日已签到",
            "streak": status.streak,
            "reward": {},
        });
        emit_checkin(app, &result);
        return Ok(result);
    }

    if !status.active {
        let _ = checkin_db::insert_log(
            paths,
            domain.as_str(),
            account_id,
            trigger_type,
            "inactive",
            &status.raw,
            "签到活动未开启",
        );
        let result = json!({
            "accountId": account_id,
            "platform": domain.as_str(),
            "status": "inactive",
            "message": "活动未开启",
            "reward": {},
        });
        emit_checkin(app, &result);
        return Ok(result);
    }

    // 执行每日签到。
    let checkin_url = match domain {
        WorkBuddyDomain::Domestic => DOMESTIC_DAILY_CHECKIN_URL,
        WorkBuddyDomain::International => AI_DAILY_CHECKIN_URL,
    };
    let checkin_resp = match post_checkin_api(&client, checkin_url, &account).await {
        Ok(v) => v,
        Err((Some(401), msg)) if !refreshed_once && !account.refresh_token.is_empty() => {
            let refreshed = auth::refresh_account_token(paths, account_id).await?;
            post_checkin_api(&client, checkin_url, &refreshed)
                .await
                .map_err(|(_, e)| ManagerError::System(format!("{msg}; 重试失败：{e}")))?
        }
        Err((Some(401), msg)) => {
            let _ = checkin_db::insert_log(
                paths,
                domain.as_str(),
                account_id,
                trigger_type,
                "reauth_required",
                &json!({}),
                &msg,
            );
            let result = json!({
                "accountId": account_id,
                "platform": domain.as_str(),
                "status": "reauth_required",
                "message": msg,
                "reward": {},
            });
            emit_checkin(app, &result);
            return Ok(result);
        }
        Err((None, msg)) => {
            let _ = checkin_db::insert_log(
                paths,
                domain.as_str(),
                account_id,
                trigger_type,
                "network_error",
                &json!({}),
                &msg,
            );
            let result = json!({
                "accountId": account_id,
                "platform": domain.as_str(),
                "status": "network_error",
                "message": msg,
                "reward": {},
            });
            emit_checkin(app, &result);
            return Ok(result);
        }
        Err((_, msg)) => {
            let _ = checkin_db::insert_log(
                paths,
                domain.as_str(),
                account_id,
                trigger_type,
                "failed",
                &json!({}),
                &msg,
            );
            let result = json!({
                "accountId": account_id,
                "platform": domain.as_str(),
                "status": "failed",
                "message": msg,
                "reward": {},
            });
            emit_checkin(app, &result);
            return Ok(result);
        }
    };

    let code = checkin_resp.get("code").and_then(Value::as_i64).unwrap_or(-1);
    let data = checkin_resp.get("data").unwrap_or(&checkin_resp);
    if code == 0 {
        let now = workbuddy_store::now_ms();
        let streak = data
            .get("streak")
            .or_else(|| data.get("checkinStreak"))
            .or_else(|| data.get("continuousDays"))
            .and_then(Value::as_i64)
            .unwrap_or(status.streak.max(0) + 1);
        let reward = data.clone();
        if let Ok(mut latest) = workbuddy_store::load_account(paths, account_id) {
            latest.last_checkin_time = now;
            latest.checkin_streak = streak;
            latest.checkin_rewards = reward.clone();
            let _ = workbuddy_store::save_account(paths, &latest).await;
        }
        let _ = checkin_db::insert_log(
            paths,
            domain.as_str(),
            account_id,
            trigger_type,
            "success",
            &reward,
            "签到成功",
        );
        let result = json!({
            "accountId": account_id,
            "platform": domain.as_str(),
            "status": "success",
            "message": "签到成功",
            "streak": streak,
            "reward": reward,
        });
        emit_checkin(app, &result);
        Ok(result)
    } else {
        let msg = checkin_resp
            .get("message")
            .or_else(|| checkin_resp.get("msg"))
            .and_then(Value::as_str)
            .unwrap_or("签到返回非零状态码")
            .to_string();
        let _ = checkin_db::insert_log(
            paths,
            domain.as_str(),
            account_id,
            trigger_type,
            "failed",
            &checkin_resp,
            &msg,
        );
        let result = json!({
            "accountId": account_id,
            "platform": domain.as_str(),
            "status": "failed",
            "message": msg,
            "reward": checkin_resp,
        });
        emit_checkin(app, &result);
        Ok(result)
    }
}

pub async fn query_checkin_status(
    paths: &AppPaths,
    account_id: &str,
) -> Result<Value, ManagerError> {
    let account = workbuddy_store::load_account(paths, account_id)?;
    let domain = account.parsed_domain();
    let client = http_client()?;
    let primary_url = match domain {
        WorkBuddyDomain::Domestic => DOMESTIC_STATUS_URL,
        WorkBuddyDomain::International => AI_STATUS_URL,
    };
    let val = match post_checkin_api(&client, primary_url, &account).await {
        Ok(v) => v,
        Err(_) if domain == WorkBuddyDomain::Domestic => {
            post_checkin_api(&client, DOMESTIC_STATUS_FALLBACK_URL, &account)
                .await
                .map_err(|(_, e)| ManagerError::System(e))?
        }
        Err((_, e)) => return Err(ManagerError::System(e)),
    };
    let parsed = parse_status_value(&val);
    Ok(json!({
        "accountId": account_id,
        "platform": domain.as_str(),
        "active": parsed.active,
        "todayCheckedIn": parsed.today_checked_in,
        "streak": parsed.streak,
        "raw": parsed.raw,
    }))
}

fn emit_checkin(app: Option<&AppHandle>, payload: &Value) {
    if let Some(handle) = app {
        let _ = handle.emit("workbuddy:checkin-updated", payload);
        let _ = handle.emit("workbuddy:accounts-changed", json!({ "accountId": payload["accountId"] }));
    }
}
