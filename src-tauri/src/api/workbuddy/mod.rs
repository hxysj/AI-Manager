pub(crate) mod acp;
pub(crate) mod acp_profile;
pub(crate) mod auth;
pub(crate) mod checkin;
pub(crate) mod detect;
pub(crate) mod error;
pub(crate) mod gateway;
pub(crate) mod identity;
pub(crate) mod import;
pub(crate) mod models;
pub(crate) mod quota;
pub(crate) mod scheduler;

use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use crate::core::{
    service_provider_store,
    workbuddy_store::{self, checkin_db, WorkBuddyConfig, WorkBuddyDomain},
};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

fn req_str<'a>(payload: &'a Value, key: &str) -> Result<&'a str, ManagerError> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ManagerError::System(format!("缺少参数：{key}")))
}

pub async fn dispatch(
    app: &AppHandle,
    paths: &AppPaths,
    action: &str,
    payload: Value,
) -> Result<Value, ManagerError> {
    match action {
        "detect" => Ok(detect::detect_installations(paths)),

        "get-config" => Ok(serde_json::to_value(workbuddy_store::read_config(paths))?),
        "save-config" => {
            let cfg: WorkBuddyConfig = serde_json::from_value(payload)
                .map_err(|e| ManagerError::System(format!("WorkBuddy 配置格式无效：{e}")))?;
            let saved = workbuddy_store::save_config(paths, &cfg).await?;
            Ok(json!({
                "config": saved,
                "detection": detect::detect_installations(paths),
            }))
        }

        "list-accounts" => {
            let domain = payload
                .get("domain")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(WorkBuddyDomain::parse)
                .transpose()?;
            let (accounts, warnings) = workbuddy_store::list_accounts(paths, domain)?;
            let public: Vec<Value> = accounts.iter().map(|a| a.to_public_json()).collect();
            Ok(json!({
                "accounts": public,
                "warnings": warnings,
            }))
        }

        "get-account" => {
            let id = req_str(&payload, "accountId")?;
            let acc = workbuddy_store::load_account(paths, id)?;
            Ok(acc.to_public_json())
        }

        "delete-account" => {
            let id = req_str(&payload, "accountId")?;
            let removed = workbuddy_store::delete_account(paths, id).await?;
            if let Ok(Some(provider_id)) =
                service_provider_store::disable_workbuddy_provider_by_account(paths, id)
            {
                gateway::stop(paths, &provider_id).await;
            }
            let _ = app.emit("workbuddy:accounts-changed", json!({ "accountId": id, "deleted": removed }));
            Ok(json!({ "deleted": removed, "accountId": id }))
        }

        "update-tags" => {
            let id = req_str(&payload, "accountId")?;
            let tags: Vec<String> = payload
                .get("tags")
                .and_then(Value::as_array)
                .map(|arr| {
                    let mut out: Vec<String> = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    out.dedup();
                    out
                })
                .unwrap_or_default();
            let mut acc = workbuddy_store::load_account(paths, id)?;
            acc.tags = tags;
            workbuddy_store::save_account(paths, &acc).await?;
            let _ = app.emit("workbuddy:accounts-changed", json!({ "accountId": id }));
            Ok(acc.to_public_json())
        }

        "start-oauth" => {
            let domain = WorkBuddyDomain::parse(
                payload
                    .get("domain")
                    .and_then(Value::as_str)
                    .unwrap_or("workbuddy"),
            )?;
            let target = payload
                .get("targetAccountId")
                .and_then(Value::as_str)
                .map(str::to_string);
            auth::start_oauth(app, paths, domain, target).await
        }

        "oauth-status" => {
            let login_id = req_str(&payload, "loginId")?;
            auth::get_oauth_status(login_id).await
        }

        "cancel-oauth" => {
            let login_id = req_str(&payload, "loginId")?;
            auth::cancel_oauth(app, login_id).await
        }

        "import-local" => {
            let domain = WorkBuddyDomain::parse(
                payload
                    .get("domain")
                    .and_then(Value::as_str)
                    .unwrap_or("workbuddy"),
            )?;
            let custom_path = payload.get("path").and_then(Value::as_str);
            let acc = import::import_local_auth(paths, domain, custom_path).await?;
            let _ = app.emit("workbuddy:accounts-changed", json!({ "accountId": acc.id }));
            Ok(acc.to_public_json())
        }

        "import-token" => {
            let domain = WorkBuddyDomain::parse(
                payload
                    .get("domain")
                    .and_then(Value::as_str)
                    .unwrap_or("workbuddy"),
            )?;
            let token = req_str(&payload, "token")?;
            let refresh_token = payload.get("refreshToken").and_then(Value::as_str);
            let acc = import::import_manual_token(paths, domain, token, refresh_token).await?;
            let _ = app.emit("workbuddy:accounts-changed", json!({ "accountId": acc.id }));
            Ok(acc.to_public_json())
        }

        "refresh-token" => {
            let id = req_str(&payload, "accountId")?;
            let acc = auth::refresh_account_token(paths, id).await?;
            let _ = app.emit("workbuddy:accounts-changed", json!({ "accountId": id }));
            Ok(acc.to_public_json())
        }

        "refresh-quota" => {
            let id = req_str(&payload, "accountId")?;
            let updated = quota::refresh_account_quota(paths, id).await?;
            let _ = app.emit("workbuddy:accounts-changed", json!({ "accountId": id }));
            Ok(updated)
        }

        "refresh-all-quotas" => {
            let domain = payload
                .get("domain")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(WorkBuddyDomain::parse)
                .transpose()?;
            let (accounts, _) = workbuddy_store::list_accounts(paths, domain)?;
            let mut results = Vec::new();
            for acc in accounts {
                match quota::refresh_account_quota(paths, &acc.id).await {
                    Ok(public) => results.push(json!({ "accountId": acc.id, "ok": true, "account": public })),
                    Err(err) => results.push(json!({ "accountId": acc.id, "ok": false, "error": err.to_string() })),
                }
            }
            let _ = app.emit("workbuddy:accounts-changed", json!({ "batch": true }));
            Ok(json!({ "results": results }))
        }

        "cloud-models" => {
            let id = req_str(&payload, "accountId")?;
            models::fetch_cloud_models(paths, id).await
        }

        "model-rate-limits" => {
            let id = req_str(&payload, "accountId")?;
            let list: Vec<String> = payload
                .get("models")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            models::fetch_model_rate_limits(paths, id, list).await
        }

        "request-usage" => {
            let id = req_str(&payload, "accountId")?;
            let start_time = payload.get("startTime").and_then(Value::as_str);
            let end_time = payload.get("endTime").and_then(Value::as_str);
            let page_num = payload.get("pageNum").and_then(Value::as_u64).unwrap_or(1);
            let page_size = payload.get("pageSize").and_then(Value::as_u64).unwrap_or(5);
            models::fetch_request_usage(paths, id, start_time, end_time, page_num, page_size).await
        }

        "checkin-status" => {
            let id = req_str(&payload, "accountId")?;
            checkin::query_checkin_status(paths, id).await
        }

        "checkin" => {
            let id = req_str(&payload, "accountId")?;
            checkin::perform_checkin(Some(app), paths, id, "manual").await
        }

        "checkin-all" => {
            let domain = payload
                .get("domain")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(WorkBuddyDomain::parse)
                .transpose()?;
            let (accounts, _) = workbuddy_store::list_accounts(paths, domain)?;
            let mut results = Vec::new();
            for acc in accounts {
                match checkin::perform_checkin(Some(app), paths, &acc.id, "manual").await {
                    Ok(val) => results.push(val),
                    Err(err) => results.push(json!({
                        "accountId": acc.id,
                        "status": "failed",
                        "message": err.to_string(),
                    })),
                }
            }
            Ok(json!({ "results": results }))
        }

        "account-checkin-overview" => {
            let id = req_str(&payload, "accountId")?;
            scheduler::get_account_overview(paths, id)
        }

        "save-account-checkin" => {
            let id = req_str(&payload, "accountId")?;
            let enabled = payload
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let start_time = payload
                .get("startTime")
                .and_then(Value::as_str)
                .unwrap_or("09:00");
            let end_time = payload
                .get("endTime")
                .and_then(Value::as_str)
                .unwrap_or("18:00");
            if scheduler::parse_hhmm(start_time).is_none() || scheduler::parse_hhmm(end_time).is_none() {
                return Err(ManagerError::System("时间格式必须为 HH:MM（例如 09:00）".into()));
            }
            let mut acc = workbuddy_store::load_account(paths, id)?;
            acc.auto_checkin_enabled = enabled;
            acc.auto_checkin_start = start_time.to_string();
            acc.auto_checkin_end = end_time.to_string();
            workbuddy_store::save_account(paths, &acc).await?;
            let overview = scheduler::get_account_overview(paths, id)?;
            let _ = app.emit("workbuddy:accounts-changed", json!({ "accountId": id }));
            let _ = app.emit("workbuddy:checkin-schedule-updated", json!({ "accountId": id }));
            Ok(json!({ "account": acc.to_public_json(), "overview": overview }))
        }

        "checkin-overview" => {
            let platform = payload
                .get("platform")
                .and_then(Value::as_str)
                .unwrap_or("workbuddy");
            scheduler::get_platform_overview(paths, platform)
        }

        "save-checkin-config" => {
            let platform = WorkBuddyDomain::parse(req_str(&payload, "platform")?)?;
            let enabled = payload
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let start_time = payload
                .get("startTime")
                .and_then(Value::as_str)
                .unwrap_or("09:00");
            let end_time = payload
                .get("endTime")
                .and_then(Value::as_str)
                .unwrap_or("18:00");
            if scheduler::parse_hhmm(start_time).is_none() || scheduler::parse_hhmm(end_time).is_none() {
                return Err(ManagerError::System("时间格式必须为 HH:MM（例如 09:00）".into()));
            }
            let saved = checkin_db::save_config(paths, platform.as_str(), enabled, start_time, end_time)?;
            let _ = app.emit("workbuddy:checkin-schedule-updated", json!({ "platform": platform.as_str() }));
            Ok(json!({ "config": saved }))
        }

        "checkin-logs" => {
            let platform = payload
                .get("platform")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty());
            let limit = payload.get("limit").and_then(Value::as_i64).unwrap_or(100);
            let logs = checkin_db::list_logs(paths, platform, limit)?;
            Ok(json!({ "logs": logs }))
        }

        "acp-models" => {
            let id = req_str(&payload, "accountId")?;
            let models = acp::list_models(paths, id).await?;
            Ok(json!({ "models": models }))
        }

        "bind-gateway" | "bind-codex" => {
            let id = req_str(&payload, "accountId")?;
            let acc = workbuddy_store::load_account(paths, id)?;
            let agents: Vec<String> = payload
                .get("agents")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let provided_models: Vec<Value> = payload
                .get("models")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let models = if provided_models.is_empty() {
                acp::list_models(paths, id).await?
            } else {
                provided_models
            };
            let default_model = payload.get("defaultModel").and_then(Value::as_str);
            let reasoning_effort = payload.get("reasoningEffort").and_then(Value::as_str);
            let bound = service_provider_store::upsert_workbuddy_provider(
                paths,
                &acc,
                &models,
                &agents,
                default_model,
                reasoning_effort,
            )?;
            let _ = app.emit("workbuddy:accounts-changed", json!({ "accountId": id }));
            Ok(json!({
                "binding": bound,
                "models": models,
            }))
        }

        other => Err(ManagerError::UnknownChannel(format!("workbuddy:{other}"))),
    }
}
