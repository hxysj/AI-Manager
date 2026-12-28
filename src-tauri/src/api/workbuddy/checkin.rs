use super::auth;
use super::error;
use super::quota;
use super::scheduler;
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
pub(crate) struct CheckinStatusResp {
    pub active: bool,
    pub today_checked_in: Option<bool>,
    pub streak: i64,
    pub daily_credit: Option<f64>,
    pub today_credit: Option<f64>,
    pub raw: Value,
}

impl CheckinStatusResp {
    /// 按规范优先级计算状态：
    /// 1. todayCheckedIn == true -> checked_in（即使 active == false 也优先显示已签到）
    /// 2. active == false 且未确认已签到 -> inactive
    /// 3. todayCheckedIn == false 且活动可用 -> unchecked
    /// 4. 缺失字段或无法判断 -> unknown
    pub fn state_str(&self) -> &'static str {
        if self.today_checked_in == Some(true) {
            "checked_in"
        } else if !self.active {
            "inactive"
        } else if self.today_checked_in == Some(false) {
            "unchecked"
        } else {
            "unknown"
        }
    }

    pub fn is_confirmed_checked_in(&self) -> bool {
        self.today_checked_in == Some(true)
    }

    pub fn to_json(&self, checked_at: i64) -> Value {
        json!({
            "state": self.state_str(),
            "active": self.active,
            "todayCheckedIn": self.today_checked_in,
            "hasTodayField": self.today_checked_in.is_some(),
            "streakDays": self.streak,
            "dailyCredit": self.daily_credit,
            "todayCredit": self.today_credit,
            "checkedAt": checked_at,
            "raw": self.raw,
        })
    }
}

pub(crate) fn unknown_status_json(checked_at: i64, error: &str) -> Value {
    json!({
        "state": "unknown",
        "active": Value::Null,
        "todayCheckedIn": Value::Null,
        "hasTodayField": false,
        "streakDays": 0,
        "dailyCredit": Value::Null,
        "todayCredit": Value::Null,
        "checkedAt": checked_at,
        "error": error,
        "raw": Value::Null,
    })
}

fn apply_checkin_headers(
    req: reqwest::RequestBuilder,
    account: &WorkBuddyAccount,
) -> reqwest::RequestBuilder {
    let is_ai = account.parsed_domain() == WorkBuddyDomain::International;
    let mut r = req
        .header("Authorization", format!("Bearer {}", account.access_token))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json");
    if !account.uid.trim().is_empty() {
        r = r.header("X-User-Id", account.uid.trim());
    }
    if !account.auth_domain.trim().is_empty() {
        r = r.header("X-Domain", account.auth_domain.trim());
    }
    if !account.enterprise_id.trim().is_empty() {
        let ent = account.enterprise_id.trim();
        r = r
            .header("X-Enterprise-Id", ent)
            .header("X-Tenant-Id", ent);
    }
    if is_ai {
        r = r
            .header("X-Product", "SaaS")
            .header("X-IDE-Type", "WorkBuddy")
            .header("User-Agent", "WorkBuddy/5.12.4");
    } else {
        r = r.header("User-Agent", "WorkBuddy/1.0");
    }
    r
}

async fn request_checkin_api(
    client: &reqwest::Client,
    method: reqwest::Method,
    url: &str,
    account: &WorkBuddyAccount,
) -> Result<Value, (Option<u16>, String)> {
    let builder = if method == reqwest::Method::GET {
        client.get(url)
    } else {
        client.request(method, url).json(&json!({}))
    };
    let resp = apply_checkin_headers(builder, account)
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

async fn post_checkin_api(
    client: &reqwest::Client,
    url: &str,
    account: &WorkBuddyAccount,
) -> Result<Value, (Option<u16>, String)> {
    request_checkin_api(client, reqwest::Method::POST, url, account).await
}

async fn fetch_status_endpoint(
    client: &reqwest::Client,
    url: &str,
    account: &WorkBuddyAccount,
) -> Result<Value, (Option<u16>, String)> {
    match request_checkin_api(client, reqwest::Method::POST, url, account).await {
        Err((Some(405), _)) => {
            request_checkin_api(client, reqwest::Method::GET, url, account).await
        }
        other => other,
    }
}

fn value_as_bool_flag(v: &Value) -> Option<bool> {
    if let Some(b) = v.as_bool() {
        return Some(b);
    }
    if let Some(n) = v.as_i64() {
        return Some(n != 0);
    }
    if let Some(s) = v.as_str() {
        match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "checked" | "done" | "signed" => return Some(true),
            "false" | "0" | "no" | "unchecked" | "pending" => return Some(false),
            _ => {}
        }
    }
    None
}

fn extract_today_checked_flag(val: &Value, today: &str) -> Option<bool> {
    if is_already_checked_payload(val) {
        return Some(true);
    }
    let data = val.get("data").unwrap_or(val);
    let bool_keys = [
        "todayCheckedIn",
        "today_checked_in",
        "checkedInToday",
        "checked_in_today",
        "checkedIn",
        "checked_in",
        "isCheckedIn",
        "is_checked_in",
        "hasCheckedIn",
        "has_checked_in",
        "signedToday",
        "signed_today",
        "todaySigned",
        "today_signed",
        "isSigned",
        "is_signed",
        "checked",
    ];
    for scope in [data, val] {
        if let Some(obj) = scope.as_object() {
            for key in bool_keys {
                if let Some(v) = obj.get(key) {
                    if let Some(flag) = value_as_bool_flag(v) {
                        return Some(flag);
                    }
                }
            }
            for key in [
                "lastCheckinDate",
                "last_checkin_date",
                "checkinDate",
                "checkin_date",
                "lastSignDate",
                "last_sign_date",
            ] {
                if let Some(s) = obj.get(key).and_then(Value::as_str) {
                    let trimmed = s.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.starts_with(today));
                    }
                }
            }
            for key in ["lastCheckinTime", "last_checkin_time"] {
                if let Some(ts) = obj.get(key).and_then(Value::as_i64) {
                    if ts > 0 {
                        let ts_ms = if ts < 10_000_000_000 { ts * 1000 } else { ts };
                        return Some(scheduler::is_timestamp_today(ts_ms, today));
                    }
                } else if let Some(s) = obj.get(key).and_then(Value::as_str) {
                    let trimmed = s.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.starts_with(today));
                    }
                }
            }
        }
    }
    None
}

fn extract_number_field(data: &Value, keys: &[&str]) -> Option<f64> {
    for key in keys {
        if let Some(v) = data.get(*key) {
            if let Some(n) = v.as_f64() {
                return Some(n);
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<f64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn parse_status_value(val: &Value) -> CheckinStatusResp {
    let today = scheduler::today_local_date();
    let data = val.get("data").unwrap_or(val);
    let active = data
        .get("active")
        .or_else(|| data.get("activityActive"))
        .or_else(|| data.get("activity_active"))
        .or_else(|| data.get("isActive"))
        .or_else(|| data.get("is_active"))
        .or_else(|| data.get("enabled"))
        .and_then(value_as_bool_flag)
        .unwrap_or(true);
    let today_flag = extract_today_checked_flag(val, &today);
    let streak = data
        .get("streakDays")
        .or_else(|| data.get("streak_days"))
        .or_else(|| data.get("streak"))
        .or_else(|| data.get("checkinStreak"))
        .or_else(|| data.get("checkin_streak"))
        .or_else(|| data.get("continuousDays"))
        .or_else(|| data.get("continuous_days"))
        .or_else(|| data.get("consecutiveDays"))
        .or_else(|| data.get("consecutive_days"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let daily_credit = extract_number_field(data, &["dailyCredit", "daily_credit"]);
    let today_credit = extract_number_field(data, &["todayCredit", "today_credit"]);
    CheckinStatusResp {
        active,
        today_checked_in: today_flag,
        streak,
        daily_credit,
        today_credit,
        raw: val.clone(),
    }
}

/// 查询服务端签到状态：国内版主接口失败或缺少用户签到字段时，尝试同主机 checkin-status 补查。
pub(crate) async fn fetch_remote_checkin_status(
    client: &reqwest::Client,
    account: &WorkBuddyAccount,
) -> Result<CheckinStatusResp, (Option<u16>, String)> {
    let domain = account.parsed_domain();
    let primary_url = match domain {
        WorkBuddyDomain::Domestic => DOMESTIC_STATUS_URL,
        WorkBuddyDomain::International => AI_STATUS_URL,
    };
    let first = fetch_status_endpoint(client, primary_url, account).await;
    match (first, domain) {
        (Ok(primary_val), WorkBuddyDomain::Domestic) => {
            let mut parsed = parse_status_value(&primary_val);
            if parsed.today_checked_in.is_none() {
                if let Ok(secondary_val) =
                    fetch_status_endpoint(client, DOMESTIC_STATUS_FALLBACK_URL, account).await
                {
                    let secondary = parse_status_value(&secondary_val);
                    if secondary.today_checked_in.is_some() {
                        parsed.today_checked_in = secondary.today_checked_in;
                    }
                    if secondary.streak > parsed.streak {
                        parsed.streak = secondary.streak;
                    }
                    if parsed.daily_credit.is_none() {
                        parsed.daily_credit = secondary.daily_credit;
                    }
                    if parsed.today_credit.is_none() {
                        parsed.today_credit = secondary.today_credit;
                    }
                    parsed.raw = json!({
                        "activity": primary_val,
                        "status": secondary_val,
                    });
                }
            }
            Ok(parsed)
        }
        (Ok(v), WorkBuddyDomain::International) => Ok(parse_status_value(&v)),
        (Err((Some(401), msg)), _) => Err((Some(401), msg)),
        (Err((_, err_msg)), _) if extract_already_checked_from_error(&err_msg).is_some() => {
            let (raw, _) = extract_already_checked_from_error(&err_msg).unwrap();
            Ok(CheckinStatusResp {
                active: true,
                today_checked_in: Some(true),
                streak: 0,
                daily_credit: None,
                today_credit: None,
                raw,
            })
        }
        (Err(_), WorkBuddyDomain::Domestic) => {
            let fallback_val =
                fetch_status_endpoint(client, DOMESTIC_STATUS_FALLBACK_URL, account).await?;
            Ok(parse_status_value(&fallback_val))
        }
        (Err(e), WorkBuddyDomain::International) => Err(e),
    }
}

/// 识别接口返回的“今天已签到”业务态（国内 10001、国际 1001 及文案匹配）。
fn is_already_checked_payload(val: &Value) -> bool {
    let code = val
        .get("code")
        .or_else(|| val.get("data").and_then(|d| d.get("code")))
        .and_then(Value::as_i64);
    if matches!(code, Some(10001) | Some(1001)) {
        return true;
    }
    let msg = val
        .get("msg")
        .or_else(|| val.get("message"))
        .or_else(|| {
            val.get("data")
                .and_then(|d| d.get("msg").or_else(|| d.get("message")))
        })
        .and_then(Value::as_str)
        .unwrap_or("");
    let lower = msg.to_ascii_lowercase();
    msg.contains("已签到")
        || lower.contains("already checked")
        || lower.contains("already signed")
}

fn extract_already_checked_from_error(err_msg: &str) -> Option<(Value, String)> {
    let json_start = err_msg.find('{')?;
    let parsed = serde_json::from_str::<Value>(&err_msg[json_start..]).ok()?;
    if !is_already_checked_payload(&parsed) {
        return None;
    }
    let text = parsed
        .get("msg")
        .or_else(|| parsed.get("message"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("今日已签到")
        .to_string();
    Some((parsed, text))
}

async fn finish_already_checked(
    app: Option<&AppHandle>,
    paths: &AppPaths,
    account: &WorkBuddyAccount,
    domain: WorkBuddyDomain,
    trigger_type: &str,
    streak: i64,
    raw: &Value,
    message: &str,
    write_log: bool,
) -> Value {
    let today = scheduler::today_local_date();
    let now = workbuddy_store::now_ms();
    let mut synced_account = account.clone();
    if let Ok(mut latest) = workbuddy_store::load_account(paths, &account.id) {
        let mut changed = false;
        if !scheduler::is_timestamp_today(latest.last_checkin_time, &today) {
            latest.last_checkin_time = now;
            changed = true;
        }
        if streak > 0 && latest.checkin_streak != streak {
            latest.checkin_streak = streak;
            changed = true;
        }
        if changed {
            let _ = workbuddy_store::save_account(paths, &latest).await;
        }
        synced_account = latest;
    }
    let _ = scheduler::mark_checked_in_today(paths, &synced_account, "already_checked");
    if write_log {
        let _ = checkin_db::insert_log(
            paths,
            domain.as_str(),
            &account.id,
            trigger_type,
            "already_checked",
            raw,
            message,
        );
    }
    let result = json!({
        "accountId": account.id,
        "platform": domain.as_str(),
        "status": "already_checked",
        "message": message,
        "streak": if streak > 0 { streak } else { synced_account.checkin_streak },
        "reward": {},
    });
    emit_checkin(app, &result);
    result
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
    let today = scheduler::today_local_date();

    // 先检查本地今日签到记录（兼容手动与自动），已签过则直接跳过远程请求。
    if scheduler::is_checked_in_today(paths, &account, &today) {
        let result = finish_already_checked(
            app,
            paths,
            &account,
            domain,
            trigger_type,
            account.checkin_streak,
            &json!({ "source": "local_cache", "date": today }),
            "今日已签到",
            false,
        )
        .await;
        return Ok(result);
    }

    let client = http_client()?;

    let mut refreshed_once = false;
    let status = loop {
        match fetch_remote_checkin_status(&client, &account).await {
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
                if let Some((raw, text)) = extract_already_checked_from_error(&msg) {
                    let result = finish_already_checked(
                        app,
                        paths,
                        &account,
                        domain,
                        trigger_type,
                        account.checkin_streak,
                        &raw,
                        &text,
                        true,
                    )
                    .await;
                    return Ok(result);
                }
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

    if status.is_confirmed_checked_in() {
        let result = finish_already_checked(
            app,
            paths,
            &account,
            domain,
            trigger_type,
            status.streak,
            &status.raw,
            "今日已签到",
            true,
        )
        .await;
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
    let mut checkin_call = post_checkin_api(&client, checkin_url, &account).await;
    if matches!(checkin_call, Err((Some(401), _)))
        && !refreshed_once
        && !account.refresh_token.is_empty()
    {
        match auth::refresh_account_token(paths, account_id).await {
            Ok(refreshed) => {
                account = refreshed;
                checkin_call = post_checkin_api(&client, checkin_url, &account).await;
            }
            Err(err) => {
                let msg = err.to_string();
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
        }
    }

    let checkin_resp = match checkin_call {
        Ok(v) => v,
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
            if let Some((raw, text)) = extract_already_checked_from_error(&msg) {
                let result = finish_already_checked(
                    app,
                    paths,
                    &account,
                    domain,
                    trigger_type,
                    status.streak,
                    &raw,
                    &text,
                    true,
                )
                .await;
                return Ok(result);
            }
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
            account = latest;
        }
        let _ = scheduler::mark_checked_in_today(paths, &account, "success");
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
    } else if is_already_checked_payload(&checkin_resp) {
        let msg = checkin_resp
            .get("msg")
            .or_else(|| checkin_resp.get("message"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("今日已签到");
        let result = finish_already_checked(
            app,
            paths,
            &account,
            domain,
            trigger_type,
            status.streak,
            &checkin_resp,
            msg,
            true,
        )
        .await;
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
    let mut account = workbuddy_store::load_account(paths, account_id)?;
    let domain = account.parsed_domain();
    let client = http_client()?;
    let mut parsed_res = fetch_remote_checkin_status(&client, &account).await;
    if matches!(parsed_res, Err((Some(401), _))) && !account.refresh_token.is_empty() {
        if let Ok(refreshed) = auth::refresh_account_token(paths, account_id).await {
            account = refreshed;
            parsed_res = fetch_remote_checkin_status(&client, &account).await;
        }
    }
    let parsed = parsed_res.map_err(|(_, e)| ManagerError::System(e))?;
    let now = workbuddy_store::now_ms();
    let today = scheduler::today_local_date();
    let status_json = parsed.to_json(now);
    if let Some(obj) = account.quota_raw.as_object_mut() {
        obj.insert("checkinStatus".into(), status_json.clone());
    } else {
        account.quota_raw = json!({ "checkinStatus": status_json.clone() });
    }
    if parsed.is_confirmed_checked_in() {
        if !scheduler::is_timestamp_today(account.last_checkin_time, &today) {
            account.last_checkin_time = now;
        }
        let _ = scheduler::mark_checked_in_today(paths, &account, "already_checked");
    }
    if parsed.streak > 0 && account.checkin_streak != parsed.streak {
        account.checkin_streak = parsed.streak;
    }
    let _ = workbuddy_store::save_account(paths, &account).await;

    Ok(json!({
        "accountId": account_id,
        "platform": domain.as_str(),
        "state": parsed.state_str(),
        "active": parsed.active,
        "todayCheckedIn": parsed.today_checked_in,
        "streak": parsed.streak,
        "streakDays": parsed.streak,
        "dailyCredit": parsed.daily_credit,
        "todayCredit": parsed.today_credit,
        "raw": parsed.raw,
    }))
}

fn emit_checkin(app: Option<&AppHandle>, payload: &Value) {
    if let Some(handle) = app {
        let _ = handle.emit("workbuddy:checkin-updated", payload);
        let _ = handle.emit(
            "workbuddy:accounts-changed",
            json!({ "accountId": payload["accountId"] }),
        );
        let _ = handle.emit(
            "workbuddy:checkin-schedule-updated",
            json!({ "accountId": payload["accountId"] }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_http_400_code_10001_as_already_checked() {
        let raw_err = r#"HTTP 400: {"code":10001,"msg":"今天已签到，请明天再来","requestId":"3631ddfe-5c34-411d-bdd0-e45a7b0a19e1"}"#;
        let extracted = extract_already_checked_from_error(raw_err);
        assert!(extracted.is_some());
        let (val, msg) = extracted.unwrap();
        assert_eq!(val["code"], 10001);
        assert_eq!(msg, "今天已签到，请明天再来");
    }

    #[test]
    fn recognizes_international_code_1001_and_state_priority() {
        let intl_payload = json!({ "code": 1001, "msg": "already checked in" });
        assert!(is_already_checked_payload(&intl_payload));

        let checked_even_inactive = parse_status_value(&json!({
            "code": 0,
            "data": {
                "today_checked_in": true,
                "active": false,
                "streak_days": 5,
                "daily_credit": 10,
                "today_credit": 20
            }
        }));
        assert_eq!(checked_even_inactive.state_str(), "checked_in");
        assert_eq!(checked_even_inactive.streak, 5);
        assert_eq!(checked_even_inactive.daily_credit, Some(10.0));
        assert_eq!(checked_even_inactive.today_credit, Some(20.0));

        let inactive = parse_status_value(&json!({
            "code": 0,
            "data": { "todayCheckedIn": false, "active": false }
        }));
        assert_eq!(inactive.state_str(), "inactive");

        let unchecked = parse_status_value(&json!({
            "code": 0,
            "data": { "todayCheckedIn": false, "active": true }
        }));
        assert_eq!(unchecked.state_str(), "unchecked");

        let unknown = parse_status_value(&json!({
            "code": 0,
            "data": { "active": true }
        }));
        assert_eq!(unknown.state_str(), "unknown");
        assert_eq!(unknown.today_checked_in, None);
    }

    #[test]
    fn ignores_unrelated_http_400_errors() {
        let raw_err = r#"HTTP 400: {"code":40002,"msg":"参数错误"}"#;
        assert!(extract_already_checked_from_error(raw_err).is_none());
    }
}
