use crate::api::{agy, google_gateway, proxy, runtime_provider};
use crate::core::{database, error::ManagerError, paths::AppPaths, provider_store, service_provider_store as store};
use rusqlite::params;
use serde_json::{json, Value};

const ENDPOINTS: [&str; 3] = [
    "https://daily-cloudcode-pa.sandbox.googleapis.com/v1internal",
    "https://daily-cloudcode-pa.googleapis.com/v1internal",
    "https://cloudcode-pa.googleapis.com/v1internal",
];

// Google 登录统一且仅由官方 agy CLI 驱动（临时 HOME + 文件 Token 存储）。
pub use crate::api::agy::login::AgyLoginManager as GoogleLogin;

pub(crate) fn find_account(paths: &AppPaths, id: &str) -> Result<Value, ManagerError> {
    if store::active(paths)? {
        return store::google_provider(&database::open(paths)?, id);
    }
    let provider = runtime_provider::find_provider(paths, id)?;
    if provider["type"] != "google-account" {
        return Err(error("不是 Google 账号服务商"));
    }
    Ok(provider)
}

fn save_login(paths: &AppPaths, provider: &Value, tokens: &Value, generation: i64, service: bool) -> Result<String, ManagerError> {
    if !service { provider_store::initialize(paths)?; }
    let id = provider["id"].as_str().unwrap();
    let mut connection = database::open(paths)?;
    let transaction = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if store::generation(&transaction)? != generation || store::active(paths)? != service {
        return Err(error("登录期间运行模式已变化，请重新登录"));
    }
    if service {
        let name = provider["google"]["email"].as_str().filter(|name|!name.trim().is_empty())
            .or(provider["google"]["name"].as_str()).unwrap_or("Google 官方账号");
        let id = store::prepare_official_login(&transaction, id, "google_account",
            store::text(&provider["google"],"subject"), name, store::text(&provider["google"],"proxy"))?;
        store::save_google_credentials(&transaction, &id, &provider["google"], tokens)?;
        transaction.commit()?;
        return Ok(id);
    }
    provider_store::upsert_provider(&transaction, provider)?;
    let oauth = json!(runtime_provider::encrypt_provider_key(&tokens.to_string())?);
    provider_store::set_key(&transaction, &format!("google-oauth:{id}"), Some(&oauth))?;
    let has_key = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM provider_keys WHERE provider_id=?1)",
        [id],
        |row| row.get::<_, bool>(0),
    )?;
    if !has_key {
        let token = json!(runtime_provider::encrypt_provider_key(
            &uuid::Uuid::new_v4().to_string()
        )?);
        provider_store::set_key(&transaction, id, Some(&token))?;
    }
    transaction.commit()?;
    Ok(id.to_string())
}

fn read_tokens(paths: &AppPaths, id: &str) -> Result<Value, ManagerError> {
    if store::active(paths)? {
        return store::google_tokens(&database::open(paths)?, id);
    }
    let value = runtime_provider::get_provider_api_key(paths, &format!("google-oauth:{id}"))?;
    if value.is_empty() {
        return Err(error("Google 授权信息不存在，请重新登录"));
    }
    Ok(serde_json::from_str(&value)?)
}

fn save_tokens(paths: &AppPaths, id: &str, tokens: &Value, expected_generation: Option<i64>) -> Result<(), ManagerError> {
    if store::active(paths)? {
        return store::save_google_tokens(paths, id, tokens,
            expected_generation.ok_or_else(|| error("缺少 Google 账号凭据版本，请重试"))?);
    }
    let connection = database::open(paths)?;
    let count = connection.execute(
        "UPDATE providers SET oauth_credentials=?2 WHERE id=?1",
        params![
            id,
            runtime_provider::encrypt_provider_key(&tokens.to_string())?
        ],
    )?;
    if count == 0 {
        return Err(error("Google 账号已删除"));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn save_agy_login(
    paths: &AppPaths,
    target: &str,
    subject: &str,
    email: &str,
    name: &str,
    picture: &str,
    proxy_url: &str,
    auth_mode: &str,
    cli_version: &str,
    now_ms: i64,
    tokens: &Value,
    mode_generation: i64,
    service_mode: bool,
) -> Result<String, ManagerError> {
    if store::active(paths)? != service_mode
        || store::generation(&database::open(paths)?)? != mode_generation
    {
        return Err(error("登录期间运行模式已变化，请重新登录"));
    }
    let old = if service_mode {
        let account_id = if target.is_empty() {
            store::query(
                &database::open(paths)?,
                "SELECT id FROM service_provider_configs WHERE kind='google_account' AND account_id=?1",
                &[&subject],
            )?
            .pop()
            .map(|row| store::text(&row, "id").to_string())
            .unwrap_or_default()
        } else {
            target.to_string()
        };
        if account_id.is_empty() {
            None
        } else {
            let provider = find_account(paths, &account_id)?;
            let existing_subject = provider["google"]["subject"].as_str().unwrap_or("");
            if !existing_subject.is_empty() && existing_subject != subject {
                return Err(agy::error::coded(
                    agy::error::AGY_ACCOUNT_MISMATCH,
                    "登录账号与待更新的 Google 账号不一致，已拒绝覆盖原有账号",
                ));
            }
            Some(provider)
        }
    } else {
        provider_store::read_providers(paths)?
            .into_iter()
            .find(|item| item["type"] == "google-account" && item["google"]["subject"] == subject)
    };
    let id = old
        .as_ref()
        .and_then(|item| item["id"].as_str())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if service_mode {
                String::new()
            } else {
                uuid::Uuid::new_v4().to_string()
            }
        });
    if !target.is_empty() && target != id {
        return Err(agy::error::coded(
            agy::error::AGY_ACCOUNT_MISMATCH,
            "登录账号与待更新的 Google 账号不一致，已拒绝覆盖原有账号",
        ));
    }
    let port = if let Some(port) = old
        .as_ref()
        .and_then(|item| item["google"]["port"].as_u64())
    {
        port as u16
    } else {
        std::net::TcpListener::bind("127.0.0.1:0")?
            .local_addr()?
            .port()
    };

    // 重新授权时保留已有非敏感业务元数据（额度缓存、模型列表、套餐、备注等）。
    let mut google_meta = old
        .as_ref()
        .and_then(|item| item["google"].as_object().cloned())
        .unwrap_or_default();
    google_meta.insert("subject".into(), json!(subject));
    google_meta.insert("email".into(), json!(email));
    google_meta.insert("name".into(), json!(name));
    if !picture.is_empty() {
        google_meta.insert("picture".into(), json!(picture));
    }
    google_meta.insert("proxy".into(), json!(proxy_url));
    google_meta.insert("port".into(), json!(port));
    google_meta.insert("authProvider".into(), json!("agy_cli"));
    google_meta.insert("authMode".into(), json!(auth_mode));
    google_meta.insert("authVersion".into(), json!(1));
    if !cli_version.is_empty() {
        google_meta.insert("cliVersion".into(), json!(cli_version));
    }
    google_meta.insert("lastLoginAt".into(), json!(now_ms));
    google_meta.insert("lastVerifiedAt".into(), json!(now_ms));
    google_meta.insert("status".into(), json!("ready"));
    google_meta.insert("message".into(), json!(""));
    google_meta.remove("errorCode");
    google_meta
        .entry("models".to_string())
        .or_insert_with(|| json!([]));
    google_meta.insert(
        "capabilities".into(),
        json!({
            "antigravityLogin": true,
            "antigravityIdeLogin": true,
            "quota": true,
            "modelCatalog": true,
            "gateway": true,
        }),
    );

    let mut provider = old.unwrap_or_else(|| {
        json!({
            "id": id,
            "cli": "codex",
            "type": "google-account",
            "icon": "google",
            "enabled": true,
            "runtimeConfig": {},
            "headers": {},
            "proxy": proxy_url,
            "createdAt": now_ms,
        })
    });
    if provider["name"].as_str().unwrap_or("").trim().is_empty() {
        provider["name"] = json!(if email.is_empty() { "Google 账号" } else { email });
    }
    provider["baseUrl"] = json!(format!("http://127.0.0.1:{port}/v1"));
    provider["google"] = Value::Object(google_meta);
    save_login(paths, &provider, tokens, mode_generation, service_mode)
}

pub(crate) async fn access_token(
    paths: &AppPaths,
    id: &str,
    force: bool,
) -> Result<String, ManagerError> {
    let configured_cli = agy::cli::get_configured_path();
    Ok(usable_tokens(paths, id, force, false, &configured_cli).await?["access_token"]
        .as_str()
        .unwrap_or_default()
        .to_owned())
}

#[cfg(windows)]
pub(super) async fn antigravity_tokens(
    paths: &AppPaths,
    id: &str,
    configured_cli_path: &str,
) -> Result<Value, ManagerError> {
    usable_tokens(paths, id, false, true, configured_cli_path).await
}

async fn usable_tokens(
    paths: &AppPaths,
    id: &str,
    force: bool,
    antigravity: bool,
    configured_cli_path: &str,
) -> Result<Value, ManagerError> {
    let _guard = crate::api::service_provider::lock_account_token(paths, id).await;
    let service_mode = store::active(paths)?;
    let generation = store::generation(&database::open(paths)?)?;
    if antigravity {
        let config = store::config(&database::open(paths)?, id)?;
        if !service_mode || config["kind"] != "google_account" || !config["deletedAt"].is_null() {
            return Err(error("Antigravity 仅支持 Google 官方 OAuth 账号"));
        }
    }
    let provider = find_account(paths, id)?;
    if provider["enabled"] == false {
        return Err(error("Google 账号已禁用"));
    }
    let (mut tokens, credential_generation) = if service_mode {
        let (tokens, credential_generation) = store::google_auth(&database::open(paths)?, id)?;
        (tokens, Some(credential_generation))
    } else {
        (read_tokens(paths, id)?, None)
    };
    let is_agy_cli = tokens["auth_provider"].as_str() == Some("agy_cli");
    if !is_agy_cli {
        return Err(agy::error::coded(
            agy::error::AGY_LOGIN_REQUIRED,
            "旧版 Google OAuth 授权已废弃，请使用官方 Antigravity CLI 重新登录",
        ));
    }
    if force || tokens["expires_at"].as_i64().unwrap_or(0) <= chrono::Utc::now().timestamp() + 900 {
        let proxy_url = provider["google"]["proxy"].as_str().unwrap_or("");
        let cli_info = agy::cli::inspect_cli(configured_cli_path).await;
        let cli_path = cli_info
            .path
            .clone()
            .ok_or_else(|| agy::error::coded(agy::error::AGY_NOT_FOUND, &cli_info.message))?;
        let expected_email = provider["google"]["email"].as_str();
        let renewed = match agy::renewal::renew_with_cli(
            &cli_path,
            proxy_url,
            &tokens,
            expected_email,
            agy::profile::AuthMode::Unified,
        )
        .await
        {
            Ok(value) => value,
            Err(failure) => {
                let msg = failure.to_string();
                let code = agy::error::extract_code(&msg).unwrap_or("");
                if agy::error::is_reauth_code(code)
                    && store::active(paths)? == service_mode
                    && store::generation(&database::open(paths)?)? == generation
                {
                    update_metadata(
                        paths,
                        id,
                        json!({
                            "status": "reauth_required",
                            "errorCode": code,
                            "message": "Google 授权已失效，请使用官方 Antigravity CLI 重新授权"
                        }),
                    )?;
                }
                return Err(failure);
            }
        };
        if store::active(paths)? != service_mode
            || store::generation(&database::open(paths)?)? != generation
        {
            return Err(error("刷新期间运行模式已变化，请重试"));
        }
        tokens = renewed;
        save_tokens(paths, id, &tokens, credential_generation)?;
    }
    if tokens["access_token"].as_str().unwrap_or("").is_empty() {
        return Err(agy::error::coded(
            agy::error::AGY_LOGIN_REQUIRED,
            "Google 访问凭据无效，请重新登录",
        ));
    }
    Ok(tokens)
}

pub(crate) async fn upstream(
    paths: &AppPaths,
    id: &str,
    method: &str,
    body: &Value,
) -> Result<reqwest::Response, ManagerError> {
    let provider = find_account(paths, id)?;
    let client = proxy::http_client(provider["google"]["proxy"].as_str().unwrap_or(""))?;
    let mut token = access_token(paths, id, false).await?;
    let mut last_error = "Google 服务连接失败，请检查网络代理".to_string();
    for endpoint in ENDPOINTS {
        for attempt in 0..2 {
            let result = client
                .post(format!("{endpoint}:{method}"))
                .bearer_auth(&token)
                .header("user-agent", "antigravity/4.7.11")
                .header("x-client-name", "antigravity")
                .header("x-client-version", "4.7.11")
                .header(
                    "x-machine-id",
                    provider["id"].as_str().unwrap_or("ai-manager"),
                )
                .header("x-vscode-sessionid", uuid::Uuid::new_v4().to_string())
                .json(body)
                .send()
                .await;
            let response = match result {
                Ok(response) => response,
                Err(_) => {
                    break;
                }
            };
            let status = response.status();
            if status.as_u16() == 401 && attempt == 0 {
                token = access_token(paths, id, true).await?;
                continue;
            }
            if matches!(status.as_u16(), 404 | 408) || status.is_server_error() {
                last_error = format!("Google 端点返回 HTTP {}", status.as_u16());
                break;
            }
            return Ok(response);
        }
    }
    Err(error(&last_error))
}

pub async fn refresh(paths: &AppPaths, id: &str) -> Result<Value, ManagerError> {
    refresh_with_cli(paths, id, "").await
}

pub async fn refresh_with_cli(
    paths: &AppPaths,
    id: &str,
    configured_cli_path: &str,
) -> Result<Value, ManagerError> {
    refresh_account_quota(paths, id, configured_cli_path).await
}

/// 使用官方 agy CLI 刷新账号额度；查询失败保留上一次有效额度与现有模型列表。
pub async fn refresh_account_quota(
    paths: &AppPaths,
    id: &str,
    configured_cli_path: &str,
) -> Result<Value, ManagerError> {
    let service_mode = store::active(paths)?;
    let generation = store::generation(&database::open(paths)?)?;
    let provider = find_account(paths, id)?;
    if provider["enabled"] == false {
        return Err(error("Google 账号已禁用"));
    }
    let (tokens, credential_generation) = if service_mode {
        let (tokens, credential_generation) = store::google_auth(&database::open(paths)?, id)?;
        (tokens, Some(credential_generation))
    } else {
        (read_tokens(paths, id)?, None)
    };
    if tokens["auth_provider"].as_str() != Some("agy_cli") {
        return Err(agy::error::coded(
            agy::error::AGY_LOGIN_REQUIRED,
            "旧版 Google OAuth 授权已废弃，请使用官方 Antigravity CLI 重新登录",
        ));
    }
    let cli_info = agy::cli::inspect_cli(configured_cli_path).await;
    let cli_path = cli_info
        .path
        .clone()
        .ok_or_else(|| agy::error::coded(agy::error::AGY_NOT_FOUND, &cli_info.message))?;
    let mode = agy::profile::AuthMode::Unified;
    let proxy_url = provider["google"]["proxy"].as_str().unwrap_or("");
    let expected_email = provider["google"]["email"].as_str();

    let result = agy::quota::fetch_quota_with_cli(&cli_path, proxy_url, &tokens, mode).await;
    if store::active(paths)? != service_mode
        || store::generation(&database::open(paths)?)? != generation
    {
        return Err(error("刷新期间运行模式已变化，请重试"));
    }
    match result {
        Ok(quota) => {
            if let Some(refreshed) = quota.refreshed_tokens {
                if let Ok(merged) = agy::renewal::merge_renewal(
                    &tokens,
                    &refreshed,
                    expected_email,
                    mode,
                    mode,
                ) {
                    let _ = save_tokens(paths, id, &merged, credential_generation);
                }
            }
            let mut patch = json!({
                "quotaGroups": quota.quota_groups,
                "quotaWarning": "",
                "quotaSource": "agy_cli",
                "updatedAt": chrono::Utc::now().timestamp_millis(),
                "status": "ready",
                "message": "",
            });
            patch.as_object_mut().unwrap().insert("errorCode".into(), Value::Null);
            if let Some(plan) = quota.plan {
                patch["plan"] = json!(plan);
            }
            update_metadata(paths, id, patch)?;
            find_account(paths, id)
        }
        Err(failure) => {
            let msg = failure.to_string();
            let code = agy::error::extract_code(&msg).unwrap_or("");
            if agy::error::is_reauth_code(code) {
                update_metadata(
                    paths,
                    id,
                    json!({
                        "status": "reauth_required",
                        "errorCode": code,
                        "message": "Google 授权已失效，请重新授权",
                    }),
                )?;
            } else {
                // 额度查询失败不把剩余额度清零、不清空模型列表、不误标账号失效。
                update_metadata(
                    paths,
                    id,
                    json!({
                        "quotaWarning": msg,
                    }),
                )?;
            }
            Err(failure)
        }
    }
}

pub async fn auth_status(
    paths: &AppPaths,
    id: &str,
    configured_cli_path: &str,
) -> Result<Value, ManagerError> {
    let provider = find_account(paths, id)?;
    let meta = &provider["google"];
    let auth_provider = meta["authProvider"].as_str().unwrap_or("none");
    let status = meta["status"].as_str().unwrap_or("unknown");
    let error_code = meta["errorCode"].as_str();
    let requires_reauth = auth_provider != "agy_cli"
        || status == "reauth_required"
        || error_code.is_some_and(agy::error::is_reauth_code);
    let cli_info = agy::cli::inspect_cli(configured_cli_path).await;
    Ok(json!({
        "providerId": id,
        "authProvider": auth_provider,
        "authMode": meta["authMode"].as_str().unwrap_or("unified"),
        "cliVersion": meta["cliVersion"],
        "status": status,
        "errorCode": error_code,
        "requiresReauth": requires_reauth,
        "capabilities": meta["capabilities"],
        "cli": cli_info.to_json(),
    }))
}

pub async fn refresh_account_models(paths: &AppPaths, id: &str) -> Result<Value, ManagerError> {
    let service_mode = store::active(paths)?;
    let generation = store::generation(&database::open(paths)?)?;
    let result = async {
        let assist = json_response(upstream(paths, id, "loadCodeAssist", &json!({"metadata": {"ideType": "ANTIGRAVITY"}})).await?).await?;
        let project = assist["cloudaicompanionProject"].as_str().or_else(|| assist["cloudaicompanionProject"]["id"].as_str()).unwrap_or("");
        let plan = assist["paidTier"]["id"].as_str().or_else(|| assist["currentTier"]["id"].as_str()).unwrap_or("FREE");
        let available = json_response(upstream(paths, id, "fetchAvailableModels", &json!({"project": project})).await?).await?;
        let (summary, warning) = match upstream(paths, id, "retrieveUserQuotaSummary", &json!({"project": project})).await {
            Ok(response) => match json_response(response).await { Ok(summary) => (summary, String::new()), Err(failure) => (Value::Null, failure.to_string()) },
            Err(failure) => (Value::Null, failure.to_string()),
        };
        let models = parse_models(&available, &summary)?;
        if store::active(paths)? != service_mode || store::generation(&database::open(paths)?)? != generation {
            return Err(error("刷新期间运行模式已变化，请重试"));
        }
        update_metadata(paths, id, json!({"project": project, "plan": plan, "models": models,
            "quotaGroups": summary["groups"], "quotaWarning": warning, "deprecatedModelIds": available["deprecatedModelIds"],
            "updatedAt": chrono::Utc::now().timestamp_millis(), "status": if project.is_empty() { "setup_required" } else { "ready" },
            "message": if project.is_empty() { "Google 未返回 Cloud Code 项目，请先在对应 Google 服务中完成开通，再刷新" } else { "" }}))?;
        if store::active(paths)? {
            store::sync_google_models(paths, id, &models)?;
            return find_account(paths, id);
        }
        let mut provider = find_account(paths, id)?;
        if provider["runtimeConfig"]["mainModel"].as_str().unwrap_or("").is_empty() {
            provider["runtimeConfig"]["mainModel"] = json!(models.iter().find(|model| model["recommended"] == true).or_else(|| models.first()).map(|model| model["id"].as_str().unwrap()).unwrap_or(""));
            write_provider(paths, &provider)?;
        }
        // 模型同步只改当前账号的行，避免覆盖其他服务商并发保存的结果。
        let previous_models = provider_store::read_models(paths)?;
        let mut connection = database::open(paths)?;
        let transaction = connection.transaction()?;
        let records=models.iter().map(|model| {
            let key=previous_models.iter().find(|item| item["providerId"] == id && item["name"] == model["id"])
                .and_then(|item| item["id"].as_str()).map(str::to_string).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            json!({"id":key,"providerId":id,"name":model["id"],"contextWindow":model["maxTokens"],"enabled":true})
        }).collect::<Vec<_>>();
        provider_store::set_provider_models(&transaction,id,&records)?;
        transaction.commit()?;
        Ok::<_, ManagerError>(provider)
    }.await;
    if let Err(failure) = &result {
        if store::active(paths)? != service_mode || store::generation(&database::open(paths)?)? != generation {
            return result;
        }
        let account = find_account(paths, id)?;
        let status = if account["google"]["status"] == "reauth_required" {
            "reauth_required"
        } else {
            "error"
        };
        update_metadata(
            paths,
            id,
            json!({"status": status, "message": failure.to_string()}),
        )?;
    }
    result
}

pub(crate) fn parse_models(available: &Value, summary: &Value) -> Result<Vec<Value>, ManagerError> {
    let models = available["models"]
        .as_object()
        .ok_or_else(|| error("Google 未返回有效模型列表"))?;
    let mut result = Vec::new();
    for (id, info) in models {
        if !info.is_object() || available["deprecatedModelIds"].get(id).is_some() {
            continue;
        }
        let mut fraction = info["quotaInfo"]["remainingFraction"].as_f64();
        let mut reset = info["quotaInfo"]["resetTime"].clone();
        let mut buckets = Vec::new();
        for group in summary["groups"].as_array().into_iter().flatten() {
            for bucket in group["buckets"].as_array().into_iter().flatten() {
                let bucket_id = bucket["bucketId"].as_str().unwrap_or("").replace('_', "-");
                let explicit = bucket["modelIds"]
                    .as_array()
                    .or_else(|| group["modelIds"].as_array());
                let matched = explicit
                    .map(|ids| ids.iter().any(|item| item == id))
                    .unwrap_or_else(|| {
                        !bucket_id.is_empty()
                            && (id == &bucket_id || id.starts_with(&format!("{bucket_id}-")))
                    });
                if !matched {
                    continue;
                }
                buckets.push(bucket.clone());
                if let Some(value) = bucket["remainingFraction"].as_f64() {
                    if fraction.is_none_or(|previous| value < previous) {
                        fraction = Some(value);
                        reset = bucket["resetTime"].clone();
                    }
                }
            }
        }
        result.push(json!({"id": id, "displayName": info["displayName"].as_str().unwrap_or(id),
            "remainingPercent": fraction.map(|value| (value.clamp(0.0, 1.0) * 1000.0).round() / 10.0),
            "resetTime": reset, "quotaBuckets": buckets, "supportsThinking": info["supportsThinking"],
            "maxTokens": info["maxTokens"], "maxOutputTokens": info["maxOutputTokens"], "recommended": info["recommended"]}));
    }
    result.sort_by(|left, right| left["id"].as_str().cmp(&right["id"].as_str()));
    Ok(result)
}

pub async fn save_settings(
    paths: &AppPaths,
    cli_targets: &Value,
    payload: &Value,
) -> Result<Value, ManagerError> {
    let id = payload["providerId"].as_str().unwrap_or("");
    let mut provider = find_account(paths, id)?;
    let previous_provider = provider.clone();
    let model = payload["model"].as_str().unwrap_or("");
    if !model.is_empty()
        && model
            != provider["runtimeConfig"]["mainModel"]
                .as_str()
                .unwrap_or("")
        && !provider["google"]["models"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|item| item["id"] == model)
    {
        return Err(error("请选择 Google 返回的可用模型"));
    }
    let proxy_url = payload["proxy"].as_str().unwrap_or("").trim();
    proxy::http_client(proxy_url)?;
    provider["google"]["proxy"] = json!(proxy_url);
    provider["runtimeConfig"]["mainModel"] = json!(model);
    write_provider(paths, &provider)?;
    // 禁用账号仅保存本地设置，不更新正在使用的运行配置。
    if provider["enabled"] == false {
        return Ok(provider);
    }
    let mut profiles = provider_store::read_profiles(paths)?;
    let previous_profiles = profiles.clone();
    for profile in &mut profiles {
        if profile["providerId"] == id {
            profile["model"] = json!(model);
        }
    }
    provider_store::write_profiles(paths, &profiles)?;
    if let Err(failure) =
        runtime_provider::sync_active_provider_config(paths, id, cli_targets).await
    {
        write_provider(paths, &previous_provider)?;
        provider_store::write_profiles(paths, &previous_profiles)?;
        return Err(failure);
    }
    Ok(provider)
}

pub(crate) fn update_metadata(
    paths: &AppPaths,
    id: &str,
    patch: Value,
) -> Result<(), ManagerError> {
    if store::active(paths)? {
        return store::update_google_metadata(paths, id, &patch);
    }
    let mut provider = find_account(paths, id)?;
    for (key, value) in patch.as_object().unwrap() {
        provider["google"][key] = value.clone();
    }
    write_provider(paths, &provider)
}

fn write_provider(paths: &AppPaths, provider: &Value) -> Result<(), ManagerError> {
    provider_store::update_provider(paths, provider)
}

pub(crate) async fn json_response(response: reqwest::Response) -> Result<Value, ManagerError> {
    let status = response.status();
    let value: Value = response
        .json()
        .await
        .map_err(|_| error("Google 返回内容不是有效 JSON"))?;
    if !status.is_success() {
        return Err(error(&format!(
            "Google 返回 HTTP {}：{}",
            status.as_u16(),
            value["error"]["message"].as_str().unwrap_or("请求失败")
        )));
    }
    Ok(value)
}

pub(crate) async fn start_enabled(paths: &AppPaths) -> Result<(), ManagerError> {
    let profiles = provider_store::read_profiles(paths)?;
    let proxy_state = proxy::read_proxy_state(paths, "codex")?;
    for provider in provider_store::read_providers(paths)? {
        if provider["type"] != "google-account" || provider["enabled"] == false {
            continue;
        }
        let active = profiles
            .iter()
            .any(|profile| profile["providerId"] == provider["id"]);
        let pooled = proxy_state["enabled"] == true
            && (proxy_state["activeProviderId"] == provider["id"]
                || proxy_state["failoverProviderIds"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|id| id == &provider["id"]));
        if active || pooled {
            google_gateway::ensure_started(paths, &provider).await?;
        }
    }
    Ok(())
}

fn error(message: &str) -> ManagerError {
    ManagerError::System(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_google_login_creates_named_account_and_rolls_back_invalid_authorization() {
        let root = std::env::temp_dir().join(format!("google-service-login-test-{}",uuid::Uuid::new_v4()));
        let paths = crate::core::paths::resolve_app_paths(&root);
        crate::api::service_provider::switch_backend(&paths,"service").unwrap();
        let c = database::open(&paths).unwrap();
        let generation = store::generation(&c).unwrap();
        let mut provider = json!({"id":"","google":{"subject":"new-google-subject","email":"google@example.test",
            "name":"Google 用户","port":34567,"proxy":"http://127.0.0.1:7890"}});
        let tokens = json!({"access_token":"private-access","refresh_token":"private-refresh","expires_at":9999999999i64});
        assert!(save_login(&paths,&provider,&json!({"access_token":"invalid"}),generation,true).is_err());
        assert!(save_login(&paths,&provider,&tokens,generation-1,true).is_err());
        assert_eq!(store::query(&c,"SELECT count(*) AS total FROM service_provider_configs",&[]).unwrap()[0]["total"],0);
        let id=save_login(&paths,&provider,&tokens,generation,true).unwrap();
        assert_eq!(store::config(&c,&id).unwrap()["name"],"google@example.test");
        assert_eq!(store::config(&c,&id).unwrap()["proxy"],"http://127.0.0.1:7890");
        assert_eq!(store::google_tokens(&c,&id).unwrap(),tokens);
        assert_eq!(save_login(&paths,&provider,&tokens,generation,true).unwrap(),id);
        assert_eq!(store::query(&c,"SELECT count(*) AS total FROM service_provider_configs",&[]).unwrap()[0]["total"],1);
        provider["id"]=json!(id);
        provider["google"]["subject"]=json!("wrong-google-account");
        assert!(save_login(&paths,&provider,&tokens,generation,true).is_err());
        assert_eq!(store::google_provider(&c,&id).unwrap()["google"]["subject"],"new-google-subject");
        assert!(!store::table_exists(&c,"providers").unwrap());
        assert!(!store::table_exists(&c,"provider_keys").unwrap());
        drop(c);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn service_google_login_persists_only_new_tables_and_rejects_stale_mode() {
        let root = std::env::temp_dir().join(format!("google-service-login-test-{}",uuid::Uuid::new_v4()));
        let paths = crate::core::paths::resolve_app_paths(&root);
        let result = store::save(&paths,&json!({"name":"Google","kind":"google_account"})).unwrap();
        let id = store::text(&result,"id");
        crate::api::service_provider::switch_backend(&paths,"service").unwrap();
        let c = database::open(&paths).unwrap();
        let generation = store::generation(&c).unwrap();
        let provider = json!({"id":id,"google":{"subject":"service-subject","email":"test@example.test","port":34567}});
        let tokens = json!({"access_token":"private-access","refresh_token":"private-refresh","expires_at":9999999999i64});
        save_login(&paths,&provider,&tokens,generation,true).unwrap();
        assert_eq!(read_tokens(&paths,id).unwrap(),tokens);
        assert!(save_login(&paths,&provider,&tokens,generation-1,true).is_err());
        assert_eq!(store::query(&c,"SELECT credential_generation FROM service_provider_configs",&[]).unwrap()[0]["credential_generation"],1);
        assert!(!store::table_exists(&c,"providers").unwrap());
        assert!(!store::table_exists(&c,"provider_keys").unwrap());
        assert!(crate::api::service_provider::switch_backend(&paths,"legacy")
            .unwrap_err().to_string().contains("旧版服务商模式已移除"));
        assert!(save_login(&paths,&provider,&tokens,generation-1,true).is_err());
        assert_eq!(store::google_tokens(&c,id).unwrap(),tokens);
        drop(c);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn disabled_google_account_settings_remain_editable_without_reactivation() {
        tauri::async_runtime::block_on(async {
            let root =
                std::env::temp_dir().join(format!("google-disabled-test-{}", uuid::Uuid::new_v4()));
            let paths = crate::core::paths::resolve_app_paths(&root);
            let provider = json!({
                "id": "disabled-google", "type": "google-account", "cli": "codex",
                "enabled": false, "runtimeConfig": { "mainModel": "old-model" },
                "google": { "email": "test@example.com", "models": [{ "id": "new-model" }] }
            });
            let tokens =
                json!({ "access_token": "private-access", "refresh_token": "private-refresh" });
            save_login(&paths, &provider, &tokens, 0, false).unwrap();
            let original_keys = provider_store::read_keys(&paths).unwrap();
            let original_profiles = provider_store::read_profiles(&paths).unwrap();
            let saved = save_settings(&paths, &json!([]), &json!({
                "providerId": "disabled-google", "model": "new-model", "proxy": "http://127.0.0.1:7890"
            })).await.unwrap();
            assert_eq!(saved["enabled"], false);
            assert_eq!(saved["runtimeConfig"]["mainModel"], "new-model");
            assert_eq!(saved["google"]["proxy"], "http://127.0.0.1:7890");
            assert_eq!(find_account(&paths, "disabled-google").unwrap(), saved);
            assert_eq!(
                provider_store::read_profiles(&paths).unwrap(),
                original_profiles
            );
            assert_eq!(provider_store::read_keys(&paths).unwrap(), original_keys);
            std::fs::remove_dir_all(root).unwrap();
        });
    }

    #[test]
    fn google_quota_uses_matching_stricter_window_and_keeps_unknown_unknown() {
        let models = parse_models(&json!({"models": {
            "claude-sonnet-4-5": {"quotaInfo": {"remainingFraction": 0.8, "resetTime": "short"}},
            "gemini-3-flash": {"quotaInfo": {}},
            "old": {}
        }, "deprecatedModelIds": {"old": {"newModelId": "gemini-3-flash"}}}), &json!({"groups": [{"buckets": [
            {"bucketId": "claude_sonnet", "remainingFraction": 0.2, "resetTime": "weekly", "window": "WINDOW_WEEKLY"},
            {"bucketId": "unrelated", "remainingFraction": 0.0}
        ]}]})).unwrap();
        assert_eq!(models.len(), 2);
        assert_eq!(models[0]["remainingPercent"], 20.0);
        assert_eq!(models[0]["resetTime"], "weekly");
        assert!(models[1]["remainingPercent"].is_null());
    }

    #[test]
    fn google_oauth_tokens_are_encrypted_and_not_in_public_provider() {
        let root =
            std::env::temp_dir().join(format!("google-account-test-{}", uuid::Uuid::new_v4()));
        let paths = crate::core::paths::resolve_app_paths(&root);
        let provider = json!({"id": "google-test", "type": "google-account", "cli": "codex", "google": {"email": "test@example.com"}});
        let tokens = json!({"access_token": "private-access", "refresh_token": "private-refresh"});
        save_login(&paths, &provider, &tokens, 0, false).unwrap();
        assert_eq!(read_tokens(&paths, "google-test").unwrap(), tokens);
        let public = runtime_provider::read_public_providers(&paths)
            .unwrap()
            .to_string();
        let stored = json!(provider_store::read_keys(&paths).unwrap()).to_string();
        for value in [public, stored] {
            assert!(!value.contains("private-access") && !value.contains("private-refresh"));
        }
        assert!(runtime_provider::read_provider_key_value(
            &paths,
            &json!({"providerId": "google-oauth:google-test", "keyId": "default"})
        )
        .is_err());
        // 加密备份恢复后密钥采用多 Key 格式，Google 凭据仍然可以读取。
        let mut keys = provider_store::read_keys(&paths).unwrap();
        runtime_provider::set_provider_keys(
            &mut keys,
            "google-oauth:google-test",
            &[json!({"id": "default", "apiKey": tokens.to_string()})],
            "default".into(),
        )
        .unwrap();
        provider_store::write_keys(&paths, &keys).unwrap();
        assert_eq!(read_tokens(&paths, "google-test").unwrap(), tokens);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn non_agy_tokens_are_rejected_and_must_use_unified_cli_login() {
        let root =
            std::env::temp_dir().join(format!("google-reject-legacy-{}", uuid::Uuid::new_v4()));
        let paths = crate::core::paths::resolve_app_paths(&root);
        let result = store::save(&paths, &json!({"name":"OldGoogle","kind":"google_account"})).unwrap();
        let id = store::text(&result, "id");
        crate::api::service_provider::switch_backend(&paths, "service").unwrap();
        let c = database::open(&paths).unwrap();
        let generation = store::generation(&c).unwrap();
        let provider = json!({"id":id,"google":{"subject":"old-sub","email":"old@example.test","port":34567}});
        let legacy_tokens = json!({"access_token":"old-acc","refresh_token":"old-ref","expires_at":9999999999i64});
        save_login(&paths, &provider, &legacy_tokens, generation, true).unwrap();
        drop(c);
        let err = tauri::async_runtime::block_on(access_token(&paths, id, false)).unwrap_err();
        assert!(err.to_string().contains("AGY_LOGIN_REQUIRED"), "{err}");
        std::fs::remove_dir_all(root).unwrap();
    }
}
