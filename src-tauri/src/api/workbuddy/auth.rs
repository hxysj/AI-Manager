use super::checkin;
use super::error;
use super::identity;
use super::quota;
use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use crate::core::workbuddy_store::{self, WorkBuddyAccount, WorkBuddyDomain};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Mutex;

const DOMESTIC_AUTH_STATE_URL: &str =
    "https://www.workbuddy.cn/v2/plugin/auth/state?platform=workbuddy";
const DOMESTIC_AUTH_TOKEN_URL: &str = "https://www.workbuddy.cn/v2/plugin/auth/token";
const DOMESTIC_ACCOUNTS_URL: &str = "https://copilot.tencent.com/v2/plugin/accounts";

const AI_AUTH_STATE_URL: &str =
    "https://www.workbuddy.ai/v2/plugin/auth/state?platform=workbuddy-ai";
const AI_AUTH_TOKEN_URL: &str = "https://www.workbuddy.ai/v2/plugin/auth/token";
const AI_LOGIN_ACCOUNT_URL: &str = "https://www.workbuddy.ai/v2/plugin/login/account";
const AI_ACCOUNTS_URL: &str = "https://www.workbuddy.ai/v2/plugin/accounts";

const DOMESTIC_REFRESH_URL: &str = "https://www.workbuddy.cn/v2/plugin/auth/refresh";
const AI_REFRESH_URL: &str = "https://www.workbuddy.ai/v2/plugin/auth/refresh";

const LOGIN_TIMEOUT_MS: i64 = 10 * 60 * 1000;
const POLL_INTERVAL: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug)]
struct LoginSession {
    login_id: String,
    domain: WorkBuddyDomain,
    state: String,
    auth_url: String,
    target_account_id: Option<String>,
    status: String,
    message: String,
    account_id: Option<String>,
    expires_at: i64,
    cancelled: bool,
}

impl LoginSession {
    fn to_public_json(&self) -> Value {
        json!({
            "loginId": self.login_id,
            "domain": self.domain.as_str(),
            "authUrl": self.auth_url,
            "targetAccountId": self.target_account_id,
            "status": self.status,
            "message": self.message,
            "accountId": self.account_id,
            "expiresAt": self.expires_at,
            "cancelled": self.cancelled,
        })
    }
}

static LOGIN_SESSIONS: OnceLock<Arc<Mutex<HashMap<String, LoginSession>>>> = OnceLock::new();

fn sessions() -> &'static Mutex<HashMap<String, LoginSession>> {
    LOGIN_SESSIONS
        .get_or_init(|| Arc::new(Mutex::new(HashMap::new())))
        .as_ref()
}

fn http_client() -> Result<reqwest::Client, ManagerError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| error::coded(error::WORKBUDDY_NETWORK_ERROR, format!("构建 HTTP 客户端失败：{e}")))
}

fn apply_no_auth_headers(req: reqwest::RequestBuilder, domain: &str) -> reqwest::RequestBuilder {
    req.header("X-Domain", domain)
        .header("X-No-Tenant-Id", "true")
        .header("X-No-Authorization", "true")
        .header("X-No-User-Id", "true")
        .header("X-No-Enterprise-Id", "true")
        .header("X-No-Department-Info", "true")
        .header("User-Agent", "WorkBuddy/1.0")
}

pub async fn start_oauth(
    app: &AppHandle,
    paths: &AppPaths,
    domain: WorkBuddyDomain,
    target_account_id: Option<String>,
) -> Result<Value, ManagerError> {
    let client = http_client()?;
    let (state_url, x_domain) = match domain {
        WorkBuddyDomain::Domestic => (DOMESTIC_AUTH_STATE_URL, "www.workbuddy.cn"),
        WorkBuddyDomain::International => (AI_AUTH_STATE_URL, "www.workbuddy.ai"),
    };

    let resp = apply_no_auth_headers(client.post(state_url).json(&json!({})), x_domain)
        .send()
        .await
        .map_err(|e| {
            error::coded(
                error::WORKBUDDY_NETWORK_ERROR,
                format!("启动 WorkBuddy OAuth 失败：{e}"),
            )
        })?;

    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(ManagerError::System(format!(
            "启动 WorkBuddy OAuth 失败（HTTP {status}）：{text}"
        )));
    }
    let body: Value = serde_json::from_str(&text)
        .map_err(|e| ManagerError::System(format!("解析 OAuth state 响应失败：{e}")))?;
    let code = body.get("code").and_then(Value::as_i64).unwrap_or(0);
    if code != 0 {
        let msg = identity::extract_str(&body, &["message", "msg", "error"]);
        return Err(ManagerError::System(format!(
            "启动 WorkBuddy OAuth 返回错误码 {code}：{msg}"
        )));
    }

    let data = body.get("data").unwrap_or(&body);
    let state = identity::extract_str(data, &["state"]);
    let auth_url = identity::extract_str(data, &["authUrl", "auth_url", "url"]);
    if state.is_empty() || auth_url.is_empty() {
        return Err(ManagerError::System(
            "WorkBuddy OAuth 响应缺少 state 或 authUrl".into(),
        ));
    }

    let login_id = uuid::Uuid::new_v4().to_string();
    let expires_at = workbuddy_store::now_ms() + LOGIN_TIMEOUT_MS;
    let opened_message = if app.opener().open_url(&auth_url, None::<&str>).is_err() {
        "浏览器未能自动打开，请复制授权链接后打开"
    } else {
        "请在浏览器中完成授权登录…"
    };
    let session = LoginSession {
        login_id: login_id.clone(),
        domain,
        state: state.clone(),
        auth_url: auth_url.clone(),
        target_account_id: target_account_id.filter(|s| !s.trim().is_empty()),
        status: "pending".into(),
        message: opened_message.into(),
        account_id: None,
        expires_at,
        cancelled: false,
    };

    {
        let mut map = sessions().lock().await;
        map.insert(login_id.clone(), session.clone());
    }

    let _ = app.emit("workbuddy:oauth-update", session.to_public_json());

    let app_clone = app.clone();
    let paths_clone = paths.clone();
    let login_id_task = login_id.clone();
    tokio::spawn(async move {
        poll_oauth_loop(app_clone, paths_clone, login_id_task).await;
    });

    Ok(session.to_public_json())
}

pub async fn get_oauth_status(login_id: &str) -> Result<Value, ManagerError> {
    let map = sessions().lock().await;
    let session = map
        .get(login_id)
        .ok_or_else(|| ManagerError::System("登录任务不存在或已过期".into()))?;
    Ok(session.to_public_json())
}

pub async fn cancel_oauth(app: &AppHandle, login_id: &str) -> Result<Value, ManagerError> {
    let snapshot = {
        let mut map = sessions().lock().await;
        let session = map
            .get_mut(login_id)
            .ok_or_else(|| ManagerError::System("登录任务不存在或已结束".into()))?;
        session.cancelled = true;
        session.status = "cancelled".into();
        session.message = "已取消授权登录".into();
        let snap = session.to_public_json();
        map.remove(login_id);
        snap
    };
    let _ = app.emit("workbuddy:oauth-update", &snapshot);
    Ok(snapshot)
}

async fn poll_oauth_loop(app: AppHandle, paths: AppPaths, login_id: String) {
    let Ok(client) = http_client() else {
        finish_session(&app, &login_id, "failed", "构建 HTTP 客户端失败", None).await;
        return;
    };

    loop {
        tokio::time::sleep(POLL_INTERVAL).await;
        let (domain, state, expires_at, target_account_id) = {
            let map = sessions().lock().await;
            let Some(s) = map.get(&login_id) else {
                return;
            };
            if s.cancelled {
                return;
            }
            (
                s.domain,
                s.state.clone(),
                s.expires_at,
                s.target_account_id.clone(),
            )
        };

        if workbuddy_store::now_ms() >= expires_at {
            finish_session(&app, &login_id, "timeout", "授权登录已超时（10 分钟）", None).await;
            return;
        }

        let (token_url, x_domain) = match domain {
            WorkBuddyDomain::Domestic => (DOMESTIC_AUTH_TOKEN_URL, "www.workbuddy.cn"),
            WorkBuddyDomain::International => (AI_AUTH_TOKEN_URL, "www.workbuddy.ai"),
        };

        let resp = match apply_no_auth_headers(client.get(token_url).query(&[("state", &state)]), x_domain)
            .send()
            .await
        {
            Ok(r) => r,
            Err(_) => continue,
        };

        let status = resp.status().as_u16();
        let Ok(text) = resp.text().await else {
            continue;
        };
        if status == 404 || status == 202 {
            continue;
        }
        let Ok(body) = serde_json::from_str::<Value>(&text) else {
            continue;
        };

        let code = body.get("code").and_then(Value::as_i64).unwrap_or(0);
        let data = body.get("data").unwrap_or(&body);
        let access_token = identity::extract_str(data, &["accessToken", "access_token"]);

        if code != 0 || access_token.is_empty() {
            // 等待用户完成授权的业务码继续轮询。
            let msg = identity::extract_str(&body, &["message", "msg"]).to_lowercase();
            let terminal = matches!(code, 400 | 401 | 403 | 410 | -2)
                || msg.contains("expired")
                || msg.contains("invalid state")
                || msg.contains("denied");
            if terminal {
                let err_msg = if msg.is_empty() {
                    format!("授权失败（code={code}）")
                } else {
                    format!("授权失败：{msg}")
                };
                finish_session(&app, &login_id, "failed", &err_msg, None).await;
                return;
            }
            continue;
        }

        // 拿到 token，开始拉取账号身份与初始额度。
        let refresh_token = identity::extract_str(data, &["refreshToken", "refresh_token"]);
        let token_type = identity::extract_str(data, &["tokenType", "token_type"]);
        let resp_domain = identity::extract_str(data, &["domain"]);
        let auth_domain = if !resp_domain.is_empty() {
            resp_domain
        } else {
            x_domain.to_string()
        };
        let now = workbuddy_store::now_ms();
        let expires_in = data
            .get("expiresIn")
            .or_else(|| data.get("expires_in"))
            .and_then(Value::as_i64)
            .unwrap_or(3600);
        let expires_at_ms = data
            .get("expiresAt")
            .and_then(Value::as_i64)
            .map(normalize_epoch_ms)
            .unwrap_or(now + expires_in * 1000);
        let refresh_expires_at_ms = data
            .get("refreshExpiresAt")
            .and_then(Value::as_i64)
            .map(normalize_epoch_ms)
            .unwrap_or(0);

        match finalize_login_account(
            &paths,
            domain,
            &state,
            &access_token,
            &refresh_token,
            &token_type,
            &auth_domain,
            expires_at_ms,
            refresh_expires_at_ms,
            target_account_id.as_deref(),
        )
        .await
        {
            Ok(account) => {
                let id = account.id.clone();
                let _ = app.emit("workbuddy:accounts-changed", json!({ "accountId": id }));
                finish_session(&app, &login_id, "success", "授权登录成功", Some(id)).await;
            }
            Err(err) => {
                finish_session(&app, &login_id, "failed", &err.to_string(), None).await;
            }
        }
        return;
    }
}

async fn finish_session(
    app: &AppHandle,
    login_id: &str,
    status: &str,
    message: &str,
    account_id: Option<String>,
) {
    let snapshot = {
        let mut map = sessions().lock().await;
        let Some(s) = map.get_mut(login_id) else {
            return;
        };
        s.status = status.to_string();
        s.message = message.to_string();
        s.account_id = account_id;
        let snap = s.to_public_json();
        map.remove(login_id);
        snap
    };
    let _ = app.emit("workbuddy:oauth-update", &snapshot);
}

#[allow(clippy::too_many_arguments)]
pub async fn finalize_login_account(
    paths: &AppPaths,
    domain: WorkBuddyDomain,
    oauth_state: &str,
    access_token: &str,
    refresh_token: &str,
    token_type: &str,
    auth_domain: &str,
    expires_at: i64,
    refresh_expires_at: i64,
    target_account_id: Option<&str>,
) -> Result<WorkBuddyAccount, ManagerError> {
    let client = http_client()?;
    let mut fetched_identity = identity::AccountIdentity::default();

    if domain == WorkBuddyDomain::International && !oauth_state.is_empty() {
        let login_acc_resp = client
            .get(AI_LOGIN_ACCOUNT_URL)
            .query(&[("state", oauth_state)])
            .header("Authorization", format!("Bearer {access_token}"))
            .header("X-Domain", auth_domain)
            .send()
            .await;
        if let Ok(resp) = login_acc_resp {
            if let Ok(json_val) = resp.json::<Value>().await {
                let parsed = identity::parse_accounts_response(&json_val);
                if !parsed.uid.is_empty() || !parsed.email.is_empty() {
                    fetched_identity = parsed;
                }
            }
        }
    }

    let accounts_url = match domain {
        WorkBuddyDomain::Domestic => DOMESTIC_ACCOUNTS_URL,
        WorkBuddyDomain::International => AI_ACCOUNTS_URL,
    };
    let accounts_resp = client
        .get(accounts_url)
        .header("Authorization", format!("Bearer {access_token}"))
        .header("X-Domain", auth_domain)
        .send()
        .await
        .map_err(|e| {
            error::coded(
                error::WORKBUDDY_NETWORK_ERROR,
                format!("拉取 WorkBuddy 账号资料失败：{e}"),
            )
        })?;
    let accounts_json = accounts_resp
        .json::<Value>()
        .await
        .unwrap_or_else(|_| json!({}));
    let full_identity = identity::parse_accounts_response(&accounts_json);
    if !full_identity.uid.is_empty() || !full_identity.email.is_empty() {
        fetched_identity = full_identity;
    }

    // JWT fallback 提取 sub / email。
    if let Some(jwt) = identity::decode_jwt_payload(access_token) {
        if fetched_identity.uid.is_empty() {
            fetched_identity.uid = identity::extract_str(&jwt, &["sub", "uid", "userId"]);
        }
        if fetched_identity.email.is_empty() {
            fetched_identity.email = identity::extract_str(&jwt, &["email"]);
        }
    }

    let computed_id = match domain {
        WorkBuddyDomain::Domestic => {
            workbuddy_store::domestic_account_id(&fetched_identity.uid, &fetched_identity.email)?
        }
        WorkBuddyDomain::International => workbuddy_store::international_account_id(
            &fetched_identity.uid,
            &fetched_identity.enterprise_id,
        )?,
    };

    // 重新授权目标校验。
    if let Some(target_id) = target_account_id {
        if let Ok(target) = workbuddy_store::load_account(paths, target_id) {
            if !target.uid.is_empty()
                && !fetched_identity.uid.is_empty()
                && target.uid != fetched_identity.uid
            {
                return Err(error::coded(
                    error::WORKBUDDY_TARGET_MISMATCH,
                    "重新授权账号 UID 与目标账号不一致，已拒绝覆盖",
                ));
            }
            if target.enterprise_id != fetched_identity.enterprise_id {
                return Err(error::coded(
                    error::WORKBUDDY_TARGET_MISMATCH,
                    "重新授权账号企业 ID 与目标账号不一致，已拒绝覆盖",
                ));
            }
        }
    }

    let (existing_list, _) = workbuddy_store::list_accounts(paths, Some(domain))?;
    let merged_existing = workbuddy_store::find_merge_target(
        &existing_list,
        domain,
        &fetched_identity.uid,
        &fetched_identity.email,
        &fetched_identity.enterprise_id,
    )
    .cloned();

    let final_id = target_account_id
        .map(str::to_string)
        .or_else(|| merged_existing.as_ref().map(|a| a.id.clone()))
        .unwrap_or(computed_id.clone());

    let auth_session = identity::build_auth_session(
        access_token,
        refresh_token,
        token_type,
        auth_domain,
        expires_at,
        refresh_expires_at,
        &fetched_identity,
    );

    if domain == WorkBuddyDomain::International && target_account_id.is_none() && merged_existing.is_none() {
        workbuddy_store::validate_international_session(&final_id, &auth_session)?;
    }

    let now = workbuddy_store::now_ms();
    let mut account = merged_existing.unwrap_or_else(|| WorkBuddyAccount {
        id: final_id.clone(),
        domain: domain.as_str().to_string(),
        created_at: now,
        ..Default::default()
    });
    account.id = final_id;
    account.domain = domain.as_str().to_string();
    if !fetched_identity.uid.is_empty() {
        account.uid = fetched_identity.uid;
    }
    if !fetched_identity.email.is_empty() {
        account.email = fetched_identity.email;
    }
    if !fetched_identity.nickname.is_empty() {
        account.nickname = fetched_identity.nickname;
    }
    account.enterprise_id = fetched_identity.enterprise_id;
    account.enterprise_name = fetched_identity.enterprise_name;
    account.auth_domain = auth_domain.to_string();
    account.access_token = access_token.to_string();
    if !refresh_token.is_empty() {
        account.refresh_token = refresh_token.to_string();
    }
    account.token_type = if token_type.is_empty() {
        "Bearer".into()
    } else {
        token_type.to_string()
    };
    account.expires_at = expires_at;
    account.refresh_expires_at = refresh_expires_at;
    account.last_refresh_time = now;
    account.token_generation = account.token_generation.saturating_add(1);
    account.auth_raw = auth_session;
    account.profile_raw = accounts_json;
    account.status = "active".into();
    account.status_reason.clear();
    account.last_used = now;

    // 并行拉取初始额度与服务端签到状态（两项独立处理，任一失败都不影响登录保存）。
    let checkin_client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build();
    let (quota_res, checkin_res) = tokio::join!(quota::fetch_account_quota(&account), async {
        match checkin_client {
            Ok(client) => checkin::fetch_remote_checkin_status(&client, &account).await,
            Err(e) => Err((None, format!("构建 HTTP 客户端失败：{e}"))),
        }
    });
    if let Ok(snapshot) = quota_res {
        quota::apply_quota_snapshot(&mut account, &snapshot);
    }
    quota::apply_checkin_status(paths, &mut account, &checkin_res);

    workbuddy_store::save_account(paths, &account).await?;
    // 登录/导入保存后自动接入共享网关，并在后台异步探测 ACP 模型目录（不阻断登录）。
    if !account.is_enterprise() {
        let _ = crate::core::service_provider_store::ensure_workbuddy_providers_synced(paths);
        let bg_paths = paths.clone();
        let bg_account_id = account.id.clone();
        let bg_domain = account.parsed_domain();
        tokio::spawn(async move {
            if let Ok(models) = super::acp::list_models(&bg_paths, &bg_account_id).await {
                if !models.is_empty() {
                    let pid = crate::core::service_provider_store::workbuddy_provider_id(
                        &bg_account_id,
                    );
                    let _ = crate::core::service_provider_store::sync_workbuddy_models(
                        &bg_paths, &pid, bg_domain, &models,
                    );
                }
            }
        });
    }
    Ok(account)
}

/// 刷新账号 token（同一账号并发调用串行等待 + CAS 写回防串号）。
pub async fn refresh_account_token(
    paths: &AppPaths,
    account_id: &str,
) -> Result<WorkBuddyAccount, ManagerError> {
    let guard = workbuddy_store::refresh_guard(account_id);
    let _lock = guard.lock().await;

    let account = workbuddy_store::load_account(paths, account_id)?;
    let expected_uid = account.uid.clone();
    let expected_ent = account.enterprise_id.clone();
    let expected_gen = account.token_generation;
    let expected_at = account.access_token.clone();
    let expected_rt = account.refresh_token.clone();

    if account.refresh_token.trim().is_empty() {
        let mut failed = account.clone();
        failed.status = error::WORKBUDDY_REAUTH_REQUIRED.into();
        failed.status_reason = "缺少 refresh_token，请重新授权".into();
        let _ = workbuddy_store::save_account_cas(
            paths,
            &failed,
            &expected_uid,
            &expected_ent,
            expected_gen,
            &expected_at,
            &expected_rt,
        )
        .await;
        return Err(error::coded(
            error::WORKBUDDY_REAUTH_REQUIRED,
            "缺少 refresh_token，请重新授权",
        ));
    }

    let domain = account.parsed_domain();
    let refresh_url = match domain {
        WorkBuddyDomain::Domestic => DOMESTIC_REFRESH_URL,
        WorkBuddyDomain::International => AI_REFRESH_URL,
    };
    let x_domain = if !account.auth_domain.trim().is_empty() {
        account.auth_domain.as_str()
    } else if domain == WorkBuddyDomain::International {
        "www.workbuddy.ai"
    } else {
        "www.workbuddy.cn"
    };

    let client = http_client()?;
    let resp = client
        .post(refresh_url)
        .header("X-Domain", x_domain)
        .header("Content-Type", "application/json")
        .json(&json!({ "refreshToken": account.refresh_token }))
        .send()
        .await
        .map_err(|e| {
            error::coded(
                error::WORKBUDDY_NETWORK_ERROR,
                format!("刷新 token 网络失败：{e}"),
            )
        })?;

    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    if status == 401 || status == 403 {
        let mut failed = account.clone();
        failed.status = error::WORKBUDDY_REAUTH_REQUIRED.into();
        failed.status_reason = "refresh_token 已失效或被撤销，请重新授权".into();
        let _ = workbuddy_store::save_account_cas(
            paths,
            &failed,
            &expected_uid,
            &expected_ent,
            expected_gen,
            &expected_at,
            &expected_rt,
        )
        .await;
        return Err(error::coded(
            error::WORKBUDDY_REAUTH_REQUIRED,
            "refresh_token 已失效或被撤销，请重新授权",
        ));
    }
    if !(200..300).contains(&status) {
        return Err(ManagerError::System(format!(
            "刷新 token 失败（HTTP {status}）：{text}"
        )));
    }

    let body: Value = serde_json::from_str(&text)
        .map_err(|e| ManagerError::System(format!("解析刷新响应失败：{e}")))?;
    let code = body.get("code").and_then(Value::as_i64).unwrap_or(0);
    let data = body.get("data").unwrap_or(&body);
    let new_access = identity::extract_str(data, &["accessToken", "access_token"]);
    if code != 0 || new_access.is_empty() {
        let mut failed = account.clone();
        failed.status = error::WORKBUDDY_REAUTH_REQUIRED.into();
        failed.status_reason = format!("刷新 token 被拒绝（code={code}），请重新授权");
        let _ = workbuddy_store::save_account_cas(
            paths,
            &failed,
            &expected_uid,
            &expected_ent,
            expected_gen,
            &expected_at,
            &expected_rt,
        )
        .await;
        return Err(error::coded(
            error::WORKBUDDY_REAUTH_REQUIRED,
            failed.status_reason,
        ));
    }

    let new_refresh = identity::extract_str(data, &["refreshToken", "refresh_token"]);
    let now = workbuddy_store::now_ms();
    let expires_in = data
        .get("expiresIn")
        .or_else(|| data.get("expires_in"))
        .and_then(Value::as_i64)
        .unwrap_or(3600);
    let new_expires_at = data
        .get("expiresAt")
        .and_then(Value::as_i64)
        .map(normalize_epoch_ms)
        .unwrap_or(now + expires_in * 1000);

    let mut updated = account.clone();
    updated.access_token = new_access.clone();
    if !new_refresh.is_empty() {
        updated.refresh_token = new_refresh.clone();
    }
    updated.expires_at = new_expires_at;
    updated.last_refresh_time = now;
    updated.token_generation = updated.token_generation.saturating_add(1);
    updated.status = "active".into();
    updated.status_reason.clear();
    if let Some(auth_obj) = updated.auth_raw.pointer_mut("/auth").and_then(Value::as_object_mut) {
        auth_obj.insert("accessToken".into(), json!(updated.access_token));
        auth_obj.insert("refreshToken".into(), json!(updated.refresh_token));
        auth_obj.insert("expiresAt".into(), json!(updated.expires_at));
    }

    let committed = workbuddy_store::save_account_cas(
        paths,
        &updated,
        &expected_uid,
        &expected_ent,
        expected_gen,
        &expected_at,
        &expected_rt,
    )
    .await?;
    if !committed {
        // 账号在刷新期间已被切换或重新授权，返回最新磁盘状态。
        return workbuddy_store::load_account(paths, account_id);
    }
    Ok(updated)
}

pub fn normalize_epoch_ms(ts: i64) -> i64 {
    if ts > 0 && ts < 10_000_000_000 {
        ts * 1000
    } else {
        ts
    }
}
