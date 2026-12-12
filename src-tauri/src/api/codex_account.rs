use crate::api::usage;
use crate::api::{codex_models, runtime_provider};
use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use crate::core::{provider_store, usage_store};
use base64::Engine;
use bytes::Bytes;
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use tauri::Emitter;
use tauri_plugin_opener::OpenerExt;
use tokio::net::TcpListener;
use tokio::sync::Mutex;

const OAUTH_BASE_URL: &str = "https://auth.openai.com";
const TOKEN_URL: &str = "https://auth.openai.com/oauth/token";
const CODEX_USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
const CODEX_CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
const OAUTH_REDIRECT_URI: &str = "http://localhost:1455/auth/callback";
const OAUTH_SCOPE: &str = "openid profile email offline_access";
const MISSING_REFRESH_TOKEN_REASON: &str = "missing_refresh_token";

#[derive(Clone)]
pub struct CodexLoginCache {
    inner: Arc<Mutex<CodexLoginInner>>,
    listener_task: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
}

#[derive(Clone, Debug)]
struct CodexLoginInner {
    state: Option<Value>,
    listener_active: bool,
}

#[derive(Clone)]
struct CallbackContext {
    app: tauri::AppHandle,
    paths: AppPaths,
    cache: CodexLoginCache,
    cli_targets: Value,
}

#[derive(Clone, Debug)]
struct TokenBundle {
    access_token: String,
    refresh_token: String,
    id_token: String,
    expires_at: u64,
    last_refresh: String,
    expired: String,
    token_generation: u64,
    token_updated_at: u64,
}

impl CodexLoginCache {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(CodexLoginInner {
                state: None,
                listener_active: false,
            })),
            listener_task: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn state(&self) -> Option<Value> {
        self.inner.lock().await.state.clone()
    }

    async fn set_state(&self, state: Option<Value>) {
        self.inner.lock().await.state = state;
    }

    async fn begin_listener(&self) -> bool {
        let mut inner = self.inner.lock().await;

        if inner.listener_active {
            return false;
        }

        inner.listener_active = true;
        true
    }

    async fn finish_listener(&self) {
        self.inner.lock().await.listener_active = false;
    }

    async fn stop_listener(&self) {
        if let Some(task) = self.listener_task.lock().await.take() {
            task.abort();
            let _ = task.await;
        }
        self.finish_listener().await;
    }
}

pub fn read_public_accounts(paths: &AppPaths) -> Result<Value, ManagerError> {
    if crate::core::service_provider_store::active(paths)? {
        return Ok(crate::core::service_provider_store::public_catalog(paths)?["codexAccounts"].clone());
    }
    let accounts = provider_store::read_codex_accounts(paths)?;
    let active_account_id = read_active_account_id(paths)?;

    Ok(json!(accounts
        .into_iter()
        .map(|account| public_account(&account, &active_account_id, false))
        .collect::<Vec<_>>()))
}

pub async fn start_login(
    app: &tauri::AppHandle,
    paths: &AppPaths,
    login_cache: &CodexLoginCache,
    cli_targets: &Value,
    payload: Value,
) -> Result<Value, ManagerError> {
    if let Some(state) = login_cache.state().await {
        if state.get("status").and_then(Value::as_str) == Some("pending") {
            return Err(ManagerError::System("Codex 官方登录正在进行中".to_string()));
        }
    }

    let target_account_id = string_value(payload.get("accountId"));
    let service_mode = crate::core::service_provider_store::active(paths)?;
    if service_mode && !target_account_id.is_empty() {
        let config = crate::core::service_provider_store::config(&crate::core::database::open(paths)?, &target_account_id)?;
        if config["kind"] != "codex_account" || !config["deletedAt"].is_null() {
            return Err(ManagerError::System("请选择配置中心中的官方账号服务商".into()));
        }
    }
    if !service_mode && !target_account_id.is_empty()
        && !provider_store::read_codex_accounts(paths)?
            .iter()
            .any(|account| string_value(account.get("id")) == target_account_id)
    {
        return Err(ManagerError::System("Codex 官方账号不存在".to_string()));
    }

    if !login_cache.begin_listener().await {
        return Err(ManagerError::System("Codex 官方登录正在进行中".to_string()));
    }

    let verifier = random_url_token(32)?;
    let challenge = base64_url_no_pad(&Sha256::digest(verifier.as_bytes()));
    let state = random_hex(16)?;
    let proxy = string_value(payload.get("proxy"));
    let auth_url = build_auth_url(&challenge, &state)?;
    let login_state = json!({
      "status": "pending",
      "verifier": verifier,
      "state": state,
      "redirectUri": OAUTH_REDIRECT_URI,
      "proxy": proxy,
      "targetAccountId": target_account_id,
      "serviceMode": service_mode,
      "modeGeneration": crate::core::service_provider_store::generation(&crate::core::database::open(paths)?)?,
      "authUrl": auth_url
    });

    login_cache.set_state(Some(login_state)).await;
    app.emit("state:changed", state_patch(paths, login_cache).await?)
        .map_err(|error| ManagerError::System(error.to_string()))?;

    let context = CallbackContext {
        app: app.clone(),
        paths: paths.clone(),
        cache: login_cache.clone(),
        cli_targets: cli_targets.clone(),
    };

    let task = tokio::spawn(async move {
        let callback_context = context.clone();

        if let Err(error) = run_callback_server(context).await {
            let _ = fail_login(&callback_context, error.to_string()).await;
            eprintln!("{error}");
        }
    });
    *login_cache.listener_task.lock().await = Some(task);

    let message = if app.opener()
        .open_url(auth_url.clone(), None::<&str>)
        .is_err() {
        "浏览器未能自动打开，请复制授权链接后打开"
    } else {
        "请在浏览器完成 Codex 授权"
    };

    Ok(json!({
      "authUrl": auth_url,
      "redirectUri": OAUTH_REDIRECT_URI,
      "message": message,
      "status": "pending"
    }))
}

pub async fn cancel_login(
    paths: &AppPaths,
    login_cache: &CodexLoginCache,
) -> Result<Value, ManagerError> {
    let Some(state) = login_cache.state().await else {
        return Ok(state_patch(paths, login_cache).await?);
    };

    if state.get("status").and_then(Value::as_str) != Some("pending") {
        login_cache.set_state(None).await;
        return Ok(state_patch(paths, login_cache).await?);
    }

    let next_state = merge_object(
        state,
        json!({
          "status": "cancelled",
          "message": "Codex 官方登录已取消"
        }),
    );
    login_cache.set_state(Some(next_state)).await;
    login_cache.stop_listener().await;
    login_cache.set_state(None).await;
    Ok(state_patch(paths, login_cache).await?)
}

pub async fn import_auth_json(
    paths: &AppPaths,
    login_cache: &CodexLoginCache,
    cli_targets: &Value,
    payload: Value,
) -> Result<Value, ManagerError> {
    let auth_data: Value = serde_json::from_str(&string_value(payload.get("content")))?;
    let (tokens, mut claims) = create_tokens_from_auth_data(&auth_data)?;

    if tokens.access_token.is_empty() {
        return Err(ManagerError::System(
            "Codex 登录 JSON 数据缺少 access_token".to_string(),
        ));
    }

    let proxy = string_value(payload.get("proxy"));
    let target_account_id = string_value(payload.get("accountId"));
    let accounts = provider_store::read_codex_accounts(paths)?;
    let target_account = if target_account_id.is_empty() {
        None
    } else {
        accounts
            .iter()
            .find(|account| string_value(account.get("id")) == target_account_id)
    };
    let account_id = extract_account_id(&claims);

    validate_import_target(&accounts, target_account, &target_account_id, &account_id)?;
    let usage = fetch_usage_info(&tokens.access_token, &claims, &proxy).await?;
    let profile = json!({
      "email": extract_email(&claims),
      "sub": string_value(claims.get("sub"))
    });
    let account = save_account(paths, tokens, profile, &mut claims, usage, proxy).await?;
    let active_account_id = read_active_account_id(paths)?;

    if string_value(account.get("id")) == active_account_id {
        write_account_bundle(&account, &find_codex_cli_target(cli_targets)?).await?;
    }

    login_cache.set_state(login_cache.state().await).await;
    Ok(state_patch(paths, login_cache).await?)
}

pub async fn enable_account(
    paths: &AppPaths,
    cli_targets: &Value,
    payload: Value,
) -> Result<(), ManagerError> {
    let account_id = string_value(payload.get("accountId"));
    let cli_target = find_codex_cli_target(cli_targets)?;
    let account = prepare_account_for_switch(paths, &account_id, &cli_target).await?;

    write_account_bundle(&account, &cli_target).await?;
    provider_store::write_active_codex_account_id(paths, &string_value(account.get("id")))
}

pub async fn clear_account(paths: &AppPaths) -> Result<(), ManagerError> {
    provider_store::write_active_codex_account_id(paths, "")
}

pub async fn refresh_account(
    paths: &AppPaths,
    cli_targets: &Value,
    payload: Value,
) -> Result<(), ManagerError> {
    let account_id = string_value(payload.get("accountId"));
    let sync_auth = payload.get("syncAuth").and_then(Value::as_bool) != Some(false);
    let cli_target = find_codex_cli_target(cli_targets)?;
    let account = match refresh_account_usage(paths, &account_id, &cli_target).await {
        Ok(account) => account,
        Err(error) => {
            mark_account_refresh_error(paths, &account_id, &error).await?;
            return Err(error);
        }
    };

    if sync_auth && string_value(account.get("id")) == read_active_account_id(paths)? {
        write_account_bundle(&account, &cli_target).await?;
    }

    Ok(())
}

pub async fn disable_account(paths: &AppPaths, payload: Value) -> Result<(), ManagerError> {
    let account_id = string_value(payload.get("accountId"));
    let mut accounts = provider_store::read_codex_accounts(paths)?;
    let account = accounts
        .iter()
        .find(|account| string_value(account.get("id")) == account_id)
        .cloned()
        .ok_or_else(|| ManagerError::System("Codex 官方账号不存在".to_string()))?;

    accounts = accounts
        .into_iter()
        .map(|mut item| {
            if string_value(item.get("id")) == string_value(account.get("id")) {
                item["autoRefresh"] = json!(false);
                item["disabled"] = json!(true);
                item["updatedAt"] = json!(now_millis());
            }
            item
        })
        .collect();

    if read_active_account_id(paths)? == string_value(account.get("id")) {
        provider_store::write_active_codex_account_id(paths, "")?;
    }

    provider_store::write_codex_accounts(paths, &accounts)
}

pub async fn restore_account(paths: &AppPaths, payload: Value) -> Result<(), ManagerError> {
    let account_id = string_value(payload.get("accountId"));
    let mut exists = false;
    let accounts = provider_store::read_codex_accounts(paths)?
        .into_iter()
        .map(|mut account| {
            if string_value(account.get("id")) == account_id {
                exists = true;
                account["disabled"] = json!(false);
                account["updatedAt"] = json!(now_millis());
            }
            account
        })
        .collect::<Vec<_>>();

    if !exists {
        return Err(ManagerError::System("Codex 官方账号不存在".to_string()));
    }

    provider_store::write_codex_accounts(paths, &accounts)
}

pub async fn update_account_proxy(paths: &AppPaths, payload: Value) -> Result<(), ManagerError> {
    let account_id = string_value(payload.get("accountId"));
    let proxy = string_value(payload.get("proxy"));
    let mut exists = false;
    let accounts = provider_store::read_codex_accounts(paths)?
        .into_iter()
        .map(|mut account| {
            if string_value(account.get("id")) == account_id {
                exists = true;
                account["proxy"] = json!(proxy);
                account["updatedAt"] = json!(now_millis());
            }
            account
        })
        .collect::<Vec<_>>();

    if !exists {
        return Err(ManagerError::System("Codex 官方账号不存在".to_string()));
    }

    provider_store::write_codex_accounts(paths, &accounts)
}

pub async fn delete_account(
    paths: &AppPaths,
    cli_targets: &Value,
    payload: Value,
) -> Result<(), ManagerError> {
    let account_id = string_value(payload.get("accountId"));
    let accounts = provider_store::read_codex_accounts(paths)?;
    accounts
        .iter()
        .find(|account| string_value(account.get("id")) == account_id)
        .ok_or_else(|| ManagerError::System("Codex 官方账号不存在".to_string()))?;

    let active_account_id = read_active_account_id(paths)?;
    let next_accounts = accounts
        .into_iter()
        .filter(|account| string_value(account.get("id")) != account_id)
        .collect::<Vec<_>>();

    if active_account_id == account_id {
        provider_store::write_active_codex_account_id(paths, "")?;
        let cli_target = find_codex_cli_target(cli_targets)?;
        let config_path = string_value(cli_target.get("configPath"));

        if !config_path.is_empty() {
            match tokio::fs::remove_file(Path::new(&config_path).join("auth.json")).await {
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(ManagerError::Io(error)),
            }
        }
    }

    provider_store::write_codex_accounts(paths, &next_accounts)
}

pub async fn account_detail(paths: &AppPaths, payload: Value) -> Result<Value, ManagerError> {
    let account_id = string_value(payload.get("accountId"));
    let active_account_id = read_active_account_id(paths)?;
    let account = provider_store::read_codex_accounts(paths)?
        .into_iter()
        .find(|account| string_value(account.get("id")) == account_id)
        .ok_or_else(|| ManagerError::System("Codex 官方账号不存在".to_string()))?;

    let quota_stages = usage::get_codex_quota_stage_stats(paths, &account_id)?;

    Ok(json!({
      "status": "ok",
      "data": merge_object(
        public_account(&account, &active_account_id, true),
        json!({ "quotaStages": quota_stages })
      ),
      "message": ""
    }))
}

pub async fn get_proxy_auth(
    paths: &AppPaths,
    account_id: &str,
    cli_target: &Value,
) -> Result<Value, ManagerError> {
    if crate::core::service_provider_store::active(paths)? {
        let provider=crate::core::service_provider_store::source_provider_id(&crate::core::database::open(paths)?,account_id)?;
        return service_proxy_auth(paths,&provider).await;
    }
    let account = prepare_account_for_switch(paths, account_id, cli_target).await?;
    let access_token = account_access_token(&account);

    if access_token.is_empty() {
        return Err(ManagerError::System(
            "Codex 官方账号缺少 access_token".to_string(),
        ));
    }

    Ok(json!({
      "accessToken": access_token,
      "accountId": first_string(
        account.get("account_id"),
        account.get("accountId"),
        &string_value(account.get("id"))
      ),
      "name": first_string(
        account.get("email"),
        account.get("accountId"),
        &string_value(account.get("id"))
      )
    }))
}

// 共享网关只管理新账号凭据，不读取客户端 auth.json，也不激活旧账号。
pub(crate) async fn service_proxy_auth(
    paths: &AppPaths,
    provider_id: &str,
) -> Result<Value, ManagerError> {
    service_proxy_auth_after_observed_token(paths, provider_id, None).await
}

// 官方上游返回 401 时，只有在数据库中的 access_token 仍是本次请求使用的旧令牌
// 时才刷新。这样并发请求不会重复轮换 refresh_token，也不会覆盖已经写入的新令牌。
pub(crate) async fn service_proxy_auth_after_unauthorized(
    paths: &AppPaths,
    provider_id: &str,
    observed_access_token: &str,
) -> Result<Value, ManagerError> {
    service_proxy_auth_after_observed_token(
        paths,
        provider_id,
        Some(observed_access_token),
    )
    .await
}

async fn service_proxy_auth_after_observed_token(
    paths: &AppPaths,
    provider_id: &str,
    observed_access_token: Option<&str>,
) -> Result<Value, ManagerError> {
    use crate::core::{database, service_provider_store as store};
    let _guard = crate::api::service_provider::lock_account_token(paths, provider_id).await;
    let (mut account, proxy) = {
        let connection = database::open(paths)?;
        let config=store::config(&connection,provider_id)?;
        if config["kind"]!="codex_account" || config["enabled"]!=1 || !config["deletedAt"].is_null() {
            return Err(store::fail("官方账号已禁用或删除"));
        }
        (store::account(&connection, provider_id)?, store::text(&config,"proxy").to_string())
    };
    if let Some(observed_access_token) = observed_access_token {
        let current_access_token = store::text(&account, "accessToken");
        if !current_access_token.is_empty() && current_access_token != observed_access_token {
            return Ok(json!({"id":account["id"],"accessToken":account["accessToken"],
                "accountId":account["external_account_id"],
                "tokenGeneration":account["token_generation"]}));
        }
    }
    let expires = account["expires_at"].as_i64().or_else(|| {
        decode_jwt_payload(store::text(&account, "accessToken")).ok()
            .and_then(|claims| claims["exp"].as_i64()).map(|seconds| seconds * 1000)
    });
    if observed_access_token.is_some()
        || expires.is_some_and(|expires| expires <= store::now() + 60000)
    {
        let refresh = store::text(&account, "refreshToken");
        if refresh.is_empty() {
            return Err(ManagerError::System("官方账号凭据已过期且缺少 refresh_token，请重新导入或登录".into()));
        }
        let tokens = refresh_token(refresh, &proxy).await?;
        if tokens.access_token.is_empty() {
            return Err(ManagerError::System("官方账号刷新响应缺少 access_token".into()));
        }
        let value = json!({"account_id":account["external_account_id"],"email":account["email"],
            "access_token":tokens.access_token,
            "refresh_token":if tokens.refresh_token.is_empty(){store::text(&account,"refreshToken")}else{&tokens.refresh_token},
            "id_token":if tokens.id_token.is_empty(){store::text(&account,"idToken")}else{&tokens.id_token},
            "expires_at":tokens.expires_at});
        let mut connection = database::open(paths)?;
        let transaction=connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let latest=store::account(&transaction,provider_id)?;
        if latest["revision"]!=account["revision"] {return Err(store::fail("官方账号凭据已更新，请重试"));}
        store::save_account(&transaction, provider_id, &value)?;
        transaction.commit()?;
        account = store::account(&connection, provider_id)?;
    }
    Ok(json!({"id":account["id"],"accessToken":account["accessToken"],"accountId":account["external_account_id"],
        "tokenGeneration":account["token_generation"]}))
}

pub(crate) fn import_service_account(paths:&AppPaths,provider:&str,content:&str,proxy:Option<&str>)->Result<Value,ManagerError>{
    use crate::core::{database,service_provider_store as store};
    let generation=store::generation(&database::open(paths)?)?;
    let data:Value=serde_json::from_str(content)?;
    let (tokens,claims)=create_tokens_from_auth_data(&data)?;
    let identity=extract_account_id(&claims);
    let identity=if identity.is_empty(){data["tokens"]["account_id"].as_str().or(data["account_id"].as_str()).unwrap_or("").to_string()}else{identity};
    let proxy=match proxy {
        Some(proxy)=>proxy.to_string(),
        None if !provider.is_empty()=>store::text(&store::config(&database::open(paths)?,provider)?,"proxy").to_string(),
        None=>String::new(),
    };
    let id=save_service_login(paths,provider,&json!({
        "account_id":identity,"email":extract_email(&claims),"access_token":tokens.access_token,
        "name":claims["name"],"refresh_token":tokens.refresh_token,"id_token":tokens.id_token,"expires_at":tokens.expires_at}),
        &proxy,generation)?;
    Ok(json!({"id":id}))
}

fn save_service_login(paths:&AppPaths,target:&str,value:&Value,proxy:&str,generation:i64)->Result<String,ManagerError>{
    use crate::core::{database,service_provider_store as store};
    let mut connection=database::open(paths)?;
    let tx=connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mode:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM app_metadata WHERE key=?1 AND value='service')",
        [store::MODE_KEY],|row|row.get(0))?;
    if !mode || store::generation(&tx)?!=generation {
        return Err(ManagerError::System("运行模式已变化，请重新登录".into()));
    }
    let name=first_string(value.get("email"),value.get("name"),"Codex 官方账号");
    let provider=store::prepare_official_login(&tx,target,"codex_account",store::text(value,"account_id"),&name,proxy)?;
    store::save_account(&tx,&provider,value)?;
    tx.commit()?;
    Ok(provider)
}

pub(crate) async fn refresh_service_quota(paths:&AppPaths,provider:&str)->Result<Value,ManagerError>{
    use crate::core::{database,service_provider_store as store};
    let mut generation=store::account(&database::open(paths)?,provider)?["token_generation"].as_i64().unwrap_or(0);
    let result=async {
        let auth=service_proxy_auth(paths,provider).await?;
        generation=auth["tokenGeneration"].as_i64().unwrap_or(0);
        let config=store::config(&database::open(paths)?,provider)?;
        let usage=fetch_usage_info(store::text(&auth,"accessToken"),&json!({"account_id":auth["accountId"]}),store::text(&config,"proxy")).await?;
        // 查询期间可能重新导入账号，只更新发起查询时使用的同一凭据代际。
        let changed=database::open(paths)?.execute("UPDATE service_provider_configs SET quota_json=?2,refresh_status='',account_updated_at=?3
            WHERE id=?1 AND kind='codex_account' AND deleted_at IS NULL AND credential_generation=?4",
            rusqlite::params![provider,usage.to_string(),store::now(),auth["tokenGeneration"].as_i64()])?;
        if changed!=1{return Err(store::fail("查询额度期间账号已更新，请重新刷新"));}
        Ok(usage)
    }.await;
    if let Err(error)=&result {
        store::record_account_refresh_error(&database::open(paths)?,provider,generation,error)?;
    }
    result
}

pub async fn fetch_models(
    paths: &AppPaths,
    account_id: &str,
    cli_target: &Value,
) -> Result<Value, ManagerError> {
    let account = prepare_account_for_switch(paths, account_id, cli_target).await?;
    let cache_path =
        Path::new(&string_value(cli_target.get("configPath"))).join("models_cache.json");
    let cache = match tokio::fs::read_to_string(cache_path).await {
        Ok(content) => serde_json::from_str::<Value>(&content).unwrap_or(Value::Null),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Value::Null,
        Err(error) => return Err(error.into()),
    };
    let version = cache["client_version"]
        .as_str()
        .filter(|value| !value.is_empty())
        .unwrap_or("0.153.4");
    let response = http_client(&string_value(account.get("proxy")))?
        .get("https://chatgpt.com/backend-api/codex/models")
        .query(&[("client_version", version)])
        .bearer_auth(account_access_token(&account))
        .header(
            "Chatgpt-Account-Id",
            first_string(
                account.get("account_id"),
                account.get("accountId"),
                account_id,
            ),
        )
        .header("Originator", "codex_cli_rs")
        .header(
            "User-Agent",
            format!(
                "codex_cli_rs/{} ({}; {})",
                version,
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
        )
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|error| ManagerError::System(error.to_string()))?;
    if !response.status().is_success() {
        return Err(ManagerError::System(format!(
            "获取官方模型列表失败：HTTP {}",
            response.status().as_u16()
        )));
    }
    let catalog = response
        .json::<Value>()
        .await
        .map_err(|error| ManagerError::System(error.to_string()))?;
    codex_models::normalize_catalog(&catalog)
}

pub async fn state_patch(
    paths: &AppPaths,
    login_cache: &CodexLoginCache,
) -> Result<Value, ManagerError> {
    if crate::core::service_provider_store::active(paths)? {
        return Ok(json!({"serviceProviders":crate::core::service_provider_store::state(paths)?,
            "codexLoginState":public_login_state(login_cache.state().await),"refreshedAt":now_millis()}));
    }
    Ok(json!({
      "codexAccounts": read_public_accounts(paths)?,
      "codexLoginState": public_login_state(login_cache.state().await),
      "refreshedAt": now_millis()
    }))
}

async fn run_callback_server(context: CallbackContext) -> Result<(), ManagerError> {
    let addr: SocketAddr = "127.0.0.1:1455"
        .parse()
        .map_err(|error: std::net::AddrParseError| ManagerError::System(error.to_string()))?;
    let listener = TcpListener::bind(addr).await?;

    let (stream, _) = listener.accept().await?;
    drop(listener);
    let io = TokioIo::new(stream);
    let callback_context = context.clone();
    let service = service_fn(move |request| handle_callback(request, callback_context.clone()));

    http1::Builder::new()
        .serve_connection(io, service)
        .await
        .map_err(|error| ManagerError::System(error.to_string()))?;

    context.cache.finish_listener().await;
    Ok(())
}

async fn handle_callback(
    request: Request<Incoming>,
    context: CallbackContext,
) -> Result<Response<Full<Bytes>>, Infallible> {
    let result = complete_login(request, context.clone()).await;
    let response = match result {
        Ok(message) => text_response(StatusCode::OK, &message),
        Err(error) => {
            let _ = fail_login(&context, error.to_string()).await;
            text_response(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string())
        }
    };

    Ok(response)
}

async fn complete_login(
    request: Request<Incoming>,
    context: CallbackContext,
) -> Result<String, ManagerError> {
    let url = url::Url::parse(&format!("http://127.0.0.1{}", request.uri()))
        .map_err(|error| ManagerError::System(error.to_string()))?;

    if url.path() != "/auth/callback" {
        return Err(ManagerError::System("Not found".to_string()));
    }

    let code = url
        .query_pairs()
        .find(|(key, _)| key == "code")
        .map(|(_, value)| value.to_string())
        .unwrap_or_default();
    let state = url
        .query_pairs()
        .find(|(key, _)| key == "state")
        .map(|(_, value)| value.to_string())
        .unwrap_or_default();
    let error = url
        .query_pairs()
        .find(|(key, _)| key == "error")
        .map(|(_, value)| value.to_string())
        .unwrap_or_default();

    if !error.is_empty() {
        return Err(ManagerError::System(format!("Codex 登录失败：{}", error)));
    }

    if code.is_empty() {
        return Err(ManagerError::System(
            "Codex 登录回调缺少 authorization code".to_string(),
        ));
    }

    let Some(login_state) = context.cache.state().await else {
        return Err(ManagerError::System(
            "Codex 登录 state 校验失败".to_string(),
        ));
    };

    if string_value(login_state.get("state")) != state || login_state["status"]!="pending" {
        return Err(ManagerError::System(
            "Codex 登录 state 校验失败".to_string(),
        ));
    }

    let tokens = exchange_code(&code, &login_state).await?;
    let mut claims = decode_jwt_payload(&first_string(
        Some(&json!(tokens.id_token.clone())),
        Some(&json!(tokens.access_token.clone())),
        "",
    ))?;
    let account_id = extract_account_id(&claims);
    if login_state["serviceMode"]==true {
        let target=string_value(login_state.get("targetAccountId"));
        let latest=context.cache.state().await;
        if latest.as_ref().is_none_or(|v|v["status"]!="pending" || v["state"]!=login_state["state"]) {
            return Err(ManagerError::System("登录已取消".into()));
        }
        let provider=save_service_login(&context.paths,&target,&json!({"account_id":account_id,
            "email":extract_email(&claims),"name":claims["name"],"access_token":tokens.access_token,
            "refresh_token":tokens.refresh_token,"id_token":tokens.id_token,"expires_at":tokens.expires_at}),
            &string_value(login_state.get("proxy")),login_state["modeGeneration"].as_i64().unwrap_or(-1))?;
        context.cache.set_state(Some(merge_object(login_state,json!({"status":"success","providerId":provider,"message":"官方账号已保存到服务商配置中心"})))).await;
        context.cache.finish_listener().await;
        context.app.emit("state:changed",state_patch(&context.paths,&context.cache).await?)
            .map_err(|e|ManagerError::System(e.to_string()))?;
        return Ok("Codex 登录已完成，可以返回 Monkey Thief。".into());
    }
    let accounts = provider_store::read_codex_accounts(&context.paths)?;
    let target_account_id = string_value(login_state.get("targetAccountId"));
    let target_account = if target_account_id.is_empty() {
        None
    } else {
        accounts
            .iter()
            .find(|account| string_value(account.get("id")) == target_account_id)
    };

    validate_import_target(&accounts, target_account, &target_account_id, &account_id)?;

    let proxy = string_value(login_state.get("proxy"));
    let usage = fetch_usage_info(&tokens.access_token, &claims, &proxy).await?;
    let profile = json!({
      "email": extract_email(&claims),
      "sub": string_value(claims.get("sub"))
    });
    let account = save_account(&context.paths, tokens, profile, &mut claims, usage, proxy).await?;

    if string_value(account.get("id")) == read_active_account_id(&context.paths)? {
        write_account_bundle(&account, &find_codex_cli_target(&context.cli_targets)?).await?;
    }

    let success_state = merge_object(
        login_state,
        json!({
          "status": "success",
          "message": "Codex 官方登录已完成",
          "account": {
            "id": account["id"],
            "email": account["email"],
            "plan": account["plan"]
          }
        }),
    );
    context.cache.set_state(Some(success_state)).await;
    context.cache.finish_listener().await;
    context
        .app
        .emit(
            "state:changed",
            state_patch(&context.paths, &context.cache).await?,
        )
        .map_err(|error| ManagerError::System(error.to_string()))?;

    Ok("Codex 登录已完成，可以返回 Monkey Thief。".to_string())
}

async fn fail_login(context: &CallbackContext, message: String) -> Result<(), ManagerError> {
    if let Some(state) = context.cache.state().await {
        context
            .cache
            .set_state(Some(merge_object(
                state,
                json!({
                  "status": "failed",
                  "message": message
                }),
            )))
            .await;
        context.cache.finish_listener().await;
        context
            .app
            .emit(
                "state:changed",
                state_patch(&context.paths, &context.cache).await?,
            )
            .map_err(|error| ManagerError::System(error.to_string()))?;
    }

    Ok(())
}

async fn exchange_code(code: &str, login_state: &Value) -> Result<TokenBundle, ManagerError> {
    let redirect_uri = string_value(login_state.get("redirectUri"));
    let verifier = string_value(login_state.get("verifier"));
    let body = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("client_id", CODEX_CLIENT_ID),
        ("redirect_uri", redirect_uri.as_str()),
        ("code_verifier", verifier.as_str()),
    ];
    let response = http_client(&string_value(login_state.get("proxy")))?
        .post(TOKEN_URL)
        .header("accept", "application/json")
        .form(&body)
        .send()
        .await
        .map_err(|error| ManagerError::System(error.to_string()))?;
    let payload = read_response_json(response).await?;
    let now = now_millis();
    let expires_at = now
        + payload
            .get("expires_in")
            .and_then(Value::as_u64)
            .unwrap_or(86400)
            * 1000;

    Ok(TokenBundle {
        access_token: string_value(payload.get("access_token")),
        refresh_token: string_value(payload.get("refresh_token")),
        id_token: string_value(payload.get("id_token")),
        expires_at,
        last_refresh: format_rfc3339(now),
        expired: format_rfc3339(expires_at),
        token_generation: 0,
        token_updated_at: 0,
    })
}

async fn refresh_token(refresh_token: &str, proxy: &str) -> Result<TokenBundle, ManagerError> {
    let response = http_client(proxy)?
        .post(TOKEN_URL)
        .header("accept", "application/json")
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", CODEX_CLIENT_ID),
        ])
        .send()
        .await
        .map_err(|error| ManagerError::System(error.to_string()))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| ManagerError::System(error.to_string()))?;

    if !status.is_success() {
        let payload = serde_json::from_str::<Value>(&text).unwrap_or_else(|_| json!({}));
        let message = first_string(
            payload.get("error_description"),
            payload
                .get("error")
                .and_then(|error| error.get("message"))
                .or_else(|| payload.get("error").and_then(|error| error.get("code")))
                .or_else(|| payload.get("error")),
            &text,
        );
        return Err(ManagerError::OpenAiRequest {
            status_code: status.as_u16(),
            message,
        });
    }

    let payload: Value = serde_json::from_str(&text)?;
    let now = now_millis();
    let expires_at = now
        + payload
            .get("expires_in")
            .and_then(Value::as_u64)
            .unwrap_or(86400)
            * 1000;
    let next_refresh_token = first_string(payload.get("refresh_token"), None, refresh_token);

    Ok(TokenBundle {
        access_token: string_value(payload.get("access_token")),
        refresh_token: next_refresh_token,
        id_token: string_value(payload.get("id_token")),
        expires_at,
        last_refresh: format_rfc3339(now),
        expired: format_rfc3339(expires_at),
        token_generation: 0,
        token_updated_at: 0,
    })
}

async fn refresh_account_usage(
    paths: &AppPaths,
    account_id: &str,
    cli_target: &Value,
) -> Result<Value, ManagerError> {
    let accounts = provider_store::read_codex_accounts(paths)?;
    let account = accounts
        .iter()
        .find(|account| string_value(account.get("id")) == account_id)
        .cloned()
        .ok_or_else(|| ManagerError::System("Codex 官方账号不存在".to_string()))?;

    if account.get("disabled").and_then(Value::as_bool) == Some(true) {
        return Err(ManagerError::System(
            "Codex 官方账号已禁用，不能刷新额度".to_string(),
        ));
    }

    let tokens = tokens_from_account(&account);

    if tokens.access_token.is_empty() || tokens.expires_at == 0 || tokens.expires_at <= now_millis()
    {
        return perform_managed_token_refresh(paths, &account, cli_target).await;
    }

    let mut claims = decode_jwt_payload(&first_string(
        Some(&json!(tokens.id_token.clone())),
        Some(&json!(tokens.access_token.clone())),
        "",
    ))?;
    let account_identity = first_string(
        account.get("account_id"),
        account.get("accountId"),
        &string_value(account.get("id")),
    );
    claims["account_id"] = json!(account_identity);
    let usage = match fetch_usage_info(
        &tokens.access_token,
        &claims,
        &string_value(account.get("proxy")),
    )
    .await
    {
        // 服务端可能在本地过期时间之前撤销 access_token，只续期重试一次。
        Err(ManagerError::OpenAiRequest {
            status_code: 401, ..
        }) => {
            return perform_managed_token_refresh(paths, &account, cli_target).await;
        }
        result => result?,
    };
    let next_account = save_account(
        paths,
        tokens,
        json!({
          "email": first_string(Some(&json!(extract_email(&claims))), account.get("email"), ""),
          "sub": first_string(claims.get("sub"), account.get("accountId"), "")
        }),
        &mut claims,
        usage,
        string_value(account.get("proxy")),
    )
    .await?;

    if string_value(next_account.get("id")) == read_active_account_id(paths)? {
        write_account_bundle(&next_account, cli_target).await?;
    }

    Ok(next_account)
}

async fn prepare_account_for_switch(
    paths: &AppPaths,
    account_id: &str,
    cli_target: &Value,
) -> Result<Value, ManagerError> {
    let mut account = provider_store::read_codex_accounts(paths)?
        .into_iter()
        .find(|account| string_value(account.get("id")) == account_id)
        .ok_or_else(|| ManagerError::System("Codex 官方账号不存在".to_string()))?;

    if account.get("disabled").and_then(Value::as_bool) == Some(true) {
        return Err(ManagerError::System(
            "Codex 官方账号已禁用，不能启用".to_string(),
        ));
    }

    if account.get("type").and_then(Value::as_str) == Some("apikey") {
        return Ok(account);
    }

    account = sync_account_from_authority_sources(paths, account, cli_target).await?;
    account = clear_missing_refresh_token_reauth(paths, account).await?;

    if account.get("requires_reauth").and_then(Value::as_bool) == Some(true) {
        return Err(ManagerError::System(first_string(
            account.get("reauth_message"),
            account.get("reauth_reason"),
            "Codex 登录授权需要重新登录",
        )));
    }

    if !account_access_token_expired(&account) {
        return Ok(account);
    }

    let result = perform_managed_token_refresh(paths, &account, cli_target).await;
    if let Err(error) = &result {
        mark_account_refresh_error(paths, account_id, error).await?;
    }
    result
}

async fn sync_account_from_authority_sources(
    paths: &AppPaths,
    account: Value,
    cli_target: &Value,
) -> Result<Value, ManagerError> {
    let config_path = string_value(cli_target.get("configPath"));

    if config_path.is_empty() {
        return Ok(account);
    }

    let auth_path = Path::new(&config_path).join("auth.json");
    let auth_data = match tokio::fs::read_to_string(auth_path).await {
        Ok(content) => serde_json::from_str::<Value>(&content)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(account),
        Err(error) => return Err(ManagerError::Io(error)),
    };
    let (mut tokens, mut claims) = create_tokens_from_auth_data(&auth_data)?;
    let source_account_id = extract_account_id(&claims);
    let account_id = first_string(
        account.get("account_id"),
        account.get("accountId"),
        &string_value(account.get("id")),
    );

    if tokens.access_token.is_empty() || source_account_id != account_id {
        return Ok(account);
    }

    let source_updated_at = tokens.token_updated_at.max(parse_timestamp(&string_value(
        auth_data.get("last_refresh"),
    )));
    let account_updated_at = number_value(account.get("token_updated_at"), 0)
        .max(parse_timestamp(&string_value(account.get("last_refresh"))));
    let should_use_source = source_updated_at >= account_updated_at
        || (account_access_token_expired(&account) && !tokens_access_token_expired(&tokens));

    if !should_use_source {
        return Ok(account);
    }

    tokens.token_generation = number_value(account.get("token_generation"), 0);
    tokens.token_updated_at = if source_updated_at == 0 {
        now_millis()
    } else {
        source_updated_at
    };
    save_account(
        paths,
        tokens,
        json!({
          "email": first_string(Some(&json!(extract_email(&claims))), account.get("email"), ""),
          "sub": first_string(claims.get("sub"), account.get("accountId"), "")
        }),
        &mut claims,
        account.get("usage").cloned().unwrap_or_else(|| json!({})),
        string_value(account.get("proxy")),
    )
    .await
}

async fn clear_missing_refresh_token_reauth(
    paths: &AppPaths,
    account: Value,
) -> Result<Value, ManagerError> {
    if account.get("requires_reauth").and_then(Value::as_bool) != Some(true)
        || string_value(account.get("reauth_reason")) != MISSING_REFRESH_TOKEN_REASON
        || account_refresh_token(&account).is_empty()
    {
        return Ok(account);
    }

    let mut next_account = account;

    next_account["requires_reauth"] = json!(false);
    next_account["reauth_reason"] = json!("");
    next_account["reauth_message"] = json!("");
    next_account["updatedAt"] = json!(now_millis());
    replace_account(paths, &next_account).await?;
    Ok(next_account)
}

async fn perform_managed_token_refresh(
    paths: &AppPaths,
    account: &Value,
    cli_target: &Value,
) -> Result<Value, ManagerError> {
    let refresh = account_refresh_token(account);

    if refresh.is_empty() {
        let message =
            "Codex 登录授权缺少 refresh_token，无法自动续期；当前 access_token 已不可用。";
        mark_account_reauth(
            paths,
            &string_value(account.get("id")),
            MISSING_REFRESH_TOKEN_REASON,
            message,
        )
        .await?;
        return Err(ManagerError::System(message.to_string()));
    }

    let mut tokens = refresh_token(&refresh, &string_value(account.get("proxy"))).await?;
    if tokens.access_token.is_empty() {
        return Err(ManagerError::System(
            "Codex 续期响应缺少 access_token，未更新登录凭据。".to_string(),
        ));
    }
    tokens.token_generation = number_value(account.get("token_generation"), 0) + 1;
    tokens.token_updated_at = now_millis();

    // 续期会轮换 refresh_token，先保存凭据，避免后续额度请求失败丢失新凭据。
    let mut next_account = account.clone();
    next_account["access_token"] = json!(tokens.access_token);
    next_account["refresh_token"] = json!(tokens.refresh_token);
    next_account["id_token"] = json!(tokens.id_token);
    next_account["last_refresh"] = json!(tokens.last_refresh);
    next_account["expired"] = json!(tokens.expired);
    next_account["token_generation"] = json!(tokens.token_generation);
    next_account["token_updated_at"] = json!(tokens.token_updated_at);
    next_account["auth"] = json!({
      "accessToken": tokens.access_token,
      "refreshToken": tokens.refresh_token,
      "idToken": tokens.id_token,
      "expiresAt": tokens.expires_at,
      "access_token": tokens.access_token,
      "refresh_token": tokens.refresh_token,
      "id_token": tokens.id_token,
      "last_refresh": tokens.last_refresh,
      "expired": tokens.expired,
      "token_updated_at": tokens.token_updated_at
    });
    replace_account(paths, &next_account).await?;
    if string_value(account.get("id")) == read_active_account_id(paths)? {
        write_account_auth(&next_account, cli_target).await?;
    }
    let mut claims = decode_jwt_payload(&first_string(
        Some(&json!(tokens.id_token.clone())),
        Some(&json!(tokens.access_token.clone())),
        "",
    ))?;
    claims["account_id"] = json!(first_string(
        account.get("account_id"),
        account.get("accountId"),
        &string_value(account.get("id")),
    ));
    let usage = fetch_usage_info(
        &tokens.access_token,
        &claims,
        &string_value(account.get("proxy")),
    )
    .await?;

    let next_account = save_account(
        paths,
        tokens,
        json!({
          "email": first_string(Some(&json!(extract_email(&claims))), account.get("email"), ""),
          "sub": first_string(claims.get("sub"), account.get("accountId"), "")
        }),
        &mut claims,
        usage,
        string_value(account.get("proxy")),
    )
    .await?;

    if string_value(next_account.get("id")) == read_active_account_id(paths)? {
        write_account_bundle(&next_account, cli_target).await?;
    }

    Ok(next_account)
}

async fn write_account_bundle(account: &Value, cli_target: &Value) -> Result<(), ManagerError> {
    write_account_auth(account, cli_target).await?;
    write_codex_builtin_config(cli_target).await
}

async fn write_account_auth(account: &Value, cli_target: &Value) -> Result<(), ManagerError> {
    let config_path = string_value(cli_target.get("configPath"));

    if config_path.is_empty() {
        return Err(ManagerError::System("Codex CLI 配置目录不存在".to_string()));
    }

    let access_token = account_access_token(account);

    if access_token.is_empty() {
        return Err(ManagerError::System(
            "OAuth 账号缺少 access_token，无法写入 auth.json".to_string(),
        ));
    }

    tokio::fs::create_dir_all(&config_path).await?;
    tokio::fs::write(
        Path::new(&config_path).join("auth.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&json!({
              "OPENAI_API_KEY": Value::Null,
              "last_refresh": format_rfc3339(now_millis()),
              "tokens": {
                "access_token": access_token,
                "account_id": first_string(account.get("account_id"), account.get("accountId"), &string_value(account.get("id"))),
                "id_token": first_string(account.get("auth").and_then(|auth| auth.get("idToken")), account.get("id_token"), ""),
                "refresh_token": account_refresh_token(account)
              }
            }))?
        ),
    )
    .await?;
    Ok(())
}

pub(crate) async fn write_codex_builtin_config(cli_target: &Value) -> Result<(), ManagerError> {
    let config_path = Path::new(&string_value(cli_target.get("configPath"))).join("config.toml");
    let content = match tokio::fs::read_to_string(&config_path).await {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(ManagerError::Io(error)),
    };
    let without_managed_providers = remove_toml_sections(
        &content,
        &[
            "model_providers.custom",
            "model_providers.codex_local_access",
        ],
    );
    let next_content = remove_toml_root_keys(
        &without_managed_providers,
        &[
            "model_provider",
            "openai_base_url",
            "model_catalog_json",
            "model",
            "model_context_window",
            "model_auto_compact_token_limit",
        ],
    );

    if next_content.is_empty() {
        match tokio::fs::remove_file(config_path).await {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(ManagerError::Io(error)),
        }
        return Ok(());
    }

    codex_models::write_atomic(&config_path, &format!("{}\n", next_content)).await?;
    Ok(())
}

async fn save_account(
    paths: &AppPaths,
    tokens: TokenBundle,
    profile: Value,
    claims: &mut Value,
    usage: Value,
    proxy: String,
) -> Result<Value, ManagerError> {
    let account_id = first_string(
        Some(&json!(extract_account_id(claims))),
        profile
            .get("account_id")
            .or_else(|| profile.get("user_id"))
            .or_else(|| profile.get("sub")),
        &uuid::Uuid::new_v4().to_string(),
    );
    let email = first_string(
        profile.get("email"),
        Some(&json!(extract_email(claims))),
        "未识别账号",
    );
    let current_account = provider_store::read_codex_accounts(paths)?
        .into_iter()
        .find(|account| {
            ["id", "accountId", "account_id"]
                .iter()
                .any(|field| string_value(account.get(*field)) == account_id)
                || provider_store::codex_accounts_match(
                    account,
                    &json!({"account_id":account_id,"email":email}),
                )
        });
    let id = current_account
        .as_ref()
        .map(|account| string_value(account.get("id")))
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let token_updated_at = tokens
        .token_updated_at
        .max(parse_timestamp(&tokens.last_refresh))
        .max(now_millis());
    let quota_stages = create_quota_stage_samples(&usage, now_millis());
    let next_account = json!({
      "id": id,
      "provider": "codex",
      "type": "codex",
      "accountId": account_id,
      "account_id": account_id,
      "email": email,
      "plan": string_value(usage.get("plan_type")),
      "usage": usage,
      "proxy": if proxy.is_empty() {
        current_account.as_ref().map(|account| string_value(account.get("proxy"))).unwrap_or_default()
      } else {
        proxy
      },
      "id_token": tokens.id_token,
      "access_token": tokens.access_token,
      "refresh_token": tokens.refresh_token,
      "last_refresh": tokens.last_refresh,
      "expired": tokens.expired,
      "auth": {
        "accessToken": tokens.access_token,
        "refreshToken": tokens.refresh_token,
        "idToken": tokens.id_token,
        "expiresAt": tokens.expires_at,
        "access_token": tokens.access_token,
        "refresh_token": tokens.refresh_token,
        "id_token": tokens.id_token,
        "last_refresh": tokens.last_refresh,
        "expired": tokens.expired,
        "token_updated_at": token_updated_at
      },
      "token_generation": tokens.token_generation.max(current_account.as_ref().map(|account| number_value(account.get("token_generation"), 0)).unwrap_or(0)),
      "token_updated_at": token_updated_at,
      "refresh_status": "",
      "refresh_status_code": 0,
      "refresh_message": "",
      "requires_reauth": false,
      "reauth_reason": "",
      "reauth_message": "",
      "autoRefresh": current_account.as_ref().and_then(|account| account.get("autoRefresh")).and_then(Value::as_bool).unwrap_or(true),
      "disabled": current_account.as_ref().and_then(|account| account.get("disabled")).and_then(Value::as_bool).unwrap_or(false),
      "createdAt": current_account.as_ref().map(|account| number_value(account.get("createdAt"), now_millis())).unwrap_or_else(now_millis),
      "updatedAt": now_millis()
    });

    replace_account(paths, &next_account).await?;
    usage_store::record_codex_quota_stages(paths, &id, &quota_stages)?;
    Ok(next_account)
}

fn create_quota_stage_samples(usage: &Value, observed_at: u64) -> Vec<Value> {
    let rate_limit = usage.get("rate_limit").unwrap_or(&Value::Null);

    [
        ("primary", rate_limit.get("primary_window")),
        ("secondary", rate_limit.get("secondary_window")),
    ]
    .into_iter()
    .filter_map(|(window_key, window)| {
        let window = window?;
        let reset_at = number_value(window.get("reset_at"), 0);
        let reset_at = if reset_at < 10_000_000_000 {
            reset_at.saturating_mul(1000)
        } else {
            reset_at
        };
        let limit_window_seconds = number_value(window.get("limit_window_seconds"), 0);

        if reset_at == 0 || limit_window_seconds == 0 {
            return None;
        }

        Some(json!({
          "windowKey": window_key,
          "limitWindowSeconds": limit_window_seconds,
          "startsAt": reset_at.saturating_sub(limit_window_seconds.saturating_mul(1000)),
          "resetAt": reset_at,
          "observedAt": observed_at,
          "usedPercent": decimal_value(window.get("used_percent"), 0.0).clamp(0.0, 100.0)
        }))
    })
    .collect()
}

async fn replace_account(paths: &AppPaths, next_account: &Value) -> Result<(), ManagerError> {
    let account_id = string_value(next_account.get("id"));
    let mut replaced = false;
    let mut accounts = provider_store::read_codex_accounts(paths)?
        .into_iter()
        .map(|account| {
            if string_value(account.get("id")) == account_id {
                replaced = true;
                next_account.clone()
            } else {
                account
            }
        })
        .collect::<Vec<_>>();

    if !replaced {
        accounts.push(next_account.clone());
    }

    provider_store::write_codex_accounts(paths, &accounts)
}

async fn mark_account_reauth(
    paths: &AppPaths,
    account_id: &str,
    reason: &str,
    message: &str,
) -> Result<(), ManagerError> {
    update_account(paths, account_id, |account| {
        account["requires_reauth"] = json!(true);
        account["reauth_reason"] = json!(reason);
        account["reauth_message"] = json!(message);
        account["updatedAt"] = json!(now_millis());
    })
    .await
}

async fn mark_account_refresh_error(
    paths: &AppPaths,
    account_id: &str,
    error: &ManagerError,
) -> Result<(), ManagerError> {
    let status_code = match error {
        ManagerError::OpenAiRequest { status_code, .. } => *status_code,
        _ => 0,
    };
    let message = error.to_string();
    update_account(paths, account_id, |account| {
        // 失败后套餐和额度均未得到验证，不能继续展示上一次成功的数据。
        account["plan"] = json!("");
        account["usage"] = json!({});
        account["refresh_status"] = json!("failed");
        account["refresh_status_code"] = json!(status_code);
        account["refresh_message"] = json!(message);
        if status_code == 401 || should_mark_reauth(&message) {
            account["requires_reauth"] = json!(true);
            account["reauth_reason"] = json!(if status_code == 401 {
                "unauthorized"
            } else {
                "invalid_grant"
            });
            account["reauth_message"] = json!("Codex 登录授权已失效，请重新登录。");
        }
        account["updatedAt"] = json!(now_millis());
    })
    .await
}

async fn update_account(
    paths: &AppPaths,
    account_id: &str,
    updater: impl Fn(&mut Value),
) -> Result<(), ManagerError> {
    let accounts = provider_store::read_codex_accounts(paths)?
        .into_iter()
        .map(|mut account| {
            if string_value(account.get("id")) == account_id {
                updater(&mut account);
            }
            account
        })
        .collect::<Vec<_>>();

    provider_store::write_codex_accounts(paths, &accounts)
}

async fn fetch_usage_info(
    access_token: &str,
    claims: &Value,
    proxy: &str,
) -> Result<Value, ManagerError> {
    let account_id = extract_account_id(claims);
    let mut headers = HeaderMap::new();

    headers.insert("content-type", HeaderValue::from_static("application/json"));
    headers.insert("cache-control", HeaderValue::from_static("no-cache"));
    headers.insert(
        "authorization",
        HeaderValue::from_str(&format!("Bearer {}", access_token))
            .map_err(|error| ManagerError::System(error.to_string()))?,
    );
    headers.insert(
        "user-agent",
        HeaderValue::from_static("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36"),
    );
    if !account_id.is_empty() {
        headers.insert(
            "chatgpt-account-id",
            HeaderValue::from_str(&account_id)
                .map_err(|error| ManagerError::System(error.to_string()))?,
        );
    }

    let response = http_client(proxy)?
        .get(CODEX_USAGE_URL)
        .headers(headers)
        .send()
        .await
        .map_err(|error| ManagerError::System(error.to_string()))?;

    let usage = read_response_json(response).await?;
    if string_value(usage.get("plan_type")).trim().is_empty() {
        return Err(ManagerError::System(
            "Codex 额度响应缺少套餐信息，无法确认当前会员状态。".to_string(),
        ));
    }
    Ok(usage)
}

fn http_client(proxy: &str) -> Result<reqwest::Client, ManagerError> {
    let mut builder = reqwest::Client::builder();
    let proxy = proxy.trim();

    if !proxy.is_empty() {
        builder = builder.proxy(
            reqwest::Proxy::all(proxy).map_err(|error| ManagerError::System(error.to_string()))?,
        );
    }

    builder
        .build()
        .map_err(|error| ManagerError::System(error.to_string()))
}

async fn read_response_json(response: reqwest::Response) -> Result<Value, ManagerError> {
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| ManagerError::System(error.to_string()))?;

    if !status.is_success() {
        return Err(ManagerError::OpenAiRequest {
            status_code: status.as_u16(),
            message: text,
        });
    }

    Ok(serde_json::from_str(&text)?)
}

fn validate_import_target(
    accounts: &[Value],
    target_account: Option<&Value>,
    target_account_id: &str,
    account_id: &str,
) -> Result<(), ManagerError> {
    if !target_account_id.is_empty() && target_account.is_none() {
        return Err(ManagerError::System("Codex 官方账号不存在".to_string()));
    }

    if target_account
        .and_then(|account| account.get("disabled"))
        .and_then(Value::as_bool)
        == Some(true)
    {
        return Err(ManagerError::System(
            "Codex 官方账号已禁用，不能编辑".to_string(),
        ));
    }

    if let Some(target_account) = target_account {
        let allowed = [
            string_value(target_account.get("id")),
            string_value(target_account.get("accountId")),
            string_value(target_account.get("account_id")),
        ];

        if !allowed.iter().any(|item| item == account_id) {
            return Err(ManagerError::System("登录数据与当前账号不一致".to_string()));
        }
    }

    if !account_id.is_empty()
        && accounts.iter().any(|account| {
            string_value(account.get("id")) != target_account_id
                && [
                    string_value(account.get("id")),
                    string_value(account.get("accountId")),
                    string_value(account.get("account_id")),
                ]
                .iter()
                .any(|item| item == account_id)
        })
    {
        return Err(ManagerError::System("此账户已导入".to_string()));
    }

    Ok(())
}

fn public_account(account: &Value, active_account_id: &str, include_auth: bool) -> Value {
    let mut output = json!({
      "id": account["id"],
      "provider": account["provider"],
      "accountId": account["accountId"],
      "account_id": account["account_id"],
      "email": account["email"],
      "plan": account["plan"],
      "usage": account["usage"],
      "proxy": account["proxy"],
      "autoRefresh": account["autoRefresh"],
      "createdAt": account["createdAt"],
      "updatedAt": account["updatedAt"],
      "last_refresh": account["last_refresh"],
      "expired": account["expired"],
      "type": account["type"],
      "token_generation": number_value(account.get("token_generation"), 0),
      "token_updated_at": number_value(account.get("token_updated_at"), 0),
      "refresh_status": string_value(account.get("refresh_status")),
      "refresh_status_code": number_value(account.get("refresh_status_code"), 0),
      "refresh_message": string_value(account.get("refresh_message")),
      "requires_reauth": account.get("requires_reauth").and_then(Value::as_bool).unwrap_or(false),
      "reauth_reason": string_value(account.get("reauth_reason")),
      "reauth_message": string_value(account.get("reauth_message")),
      "disabled": account.get("disabled").and_then(Value::as_bool).unwrap_or(false),
      "active": string_value(account.get("id")) == active_account_id,
      "auth": {
        "expiresAt": account_expires_at(account)
      }
    });

    if include_auth {
        output["auth"] = account.get("auth").cloned().unwrap_or_else(|| json!({}));
    }

    output
}

fn public_login_state(state: Option<Value>) -> Value {
    let Some(state) = state else {
        return Value::Null;
    };

    json!({
      "status": state["status"],
      "authUrl": state["authUrl"],
      "redirectUri": state["redirectUri"],
      "providerId": state["providerId"],
      "message": state.get("message").cloned().unwrap_or_else(|| json!("")),
      "account": state.get("account").cloned().unwrap_or(Value::Null)
    })
}

fn create_tokens_from_auth_data(auth_data: &Value) -> Result<(TokenBundle, Value), ManagerError> {
    let token_source = auth_data.get("tokens").unwrap_or(auth_data);
    let access_token = first_string(
        token_source.get("access_token"),
        token_source.get("accessToken"),
        "",
    );
    let id_token = first_string(
        token_source.get("id_token"),
        token_source
            .get("idToken")
            .or_else(|| token_source.get("id_otkne")),
        "",
    );
    let mut claims = decode_jwt_payload(&first_string(
        Some(&json!(id_token.clone())),
        Some(&json!(access_token.clone())),
        "",
    ))?;
    let expires_at = number_value(
        token_source.get("expiresAt"),
        number_value(auth_data.get("expiresAt"), 0),
    )
    .max(parse_timestamp(&first_string(
        token_source.get("expired"),
        auth_data.get("expired"),
        "",
    )))
    .max(number_value(claims.get("exp"), 0) * 1000);
    let account_id = first_string(token_source.get("account_id"), None, "");

    if !account_id.is_empty() {
        claims["sub"] = json!(account_id);
        claims["account_id"] = json!(account_id);
    }

    Ok((
        TokenBundle {
            access_token,
            refresh_token: first_string(
                token_source.get("refresh_token"),
                token_source.get("refreshToken"),
                "",
            ),
            id_token,
            expires_at,
            last_refresh: first_string(
                token_source.get("last_refresh"),
                auth_data.get("last_refresh"),
                "",
            ),
            expired: first_string(token_source.get("expired"), auth_data.get("expired"), "")
                .if_empty_then(|| {
                    if expires_at == 0 {
                        String::new()
                    } else {
                        format_rfc3339(expires_at)
                    }
                }),
            token_generation: number_value(token_source.get("token_generation"), 0),
            token_updated_at: number_value(
                token_source.get("token_updated_at"),
                number_value(auth_data.get("token_updated_at"), 0),
            )
            .max(parse_timestamp(&first_string(
                token_source.get("last_refresh"),
                auth_data.get("last_refresh"),
                "",
            ))),
        },
        claims,
    ))
}

fn tokens_from_account(account: &Value) -> TokenBundle {
    TokenBundle {
        access_token: first_string(
            account.get("auth").and_then(|auth| auth.get("accessToken")),
            account.get("access_token"),
            "",
        ),
        refresh_token: first_string(
            account
                .get("auth")
                .and_then(|auth| auth.get("refreshToken")),
            account.get("refresh_token"),
            "",
        ),
        id_token: first_string(
            account.get("auth").and_then(|auth| auth.get("idToken")),
            account.get("id_token"),
            "",
        ),
        expires_at: account_expires_at(account),
        last_refresh: string_value(account.get("last_refresh")),
        expired: string_value(account.get("expired")),
        token_generation: number_value(account.get("token_generation"), 0),
        token_updated_at: number_value(account.get("token_updated_at"), 0)
            .max(parse_timestamp(&string_value(account.get("last_refresh")))),
    }
}

fn decode_jwt_payload(token: &str) -> Result<Value, ManagerError> {
    let Some(payload) = token.split('.').nth(1) else {
        return Ok(json!({}));
    };
    let mut normalized = payload.replace('-', "+").replace('_', "/");

    while normalized.len() % 4 != 0 {
        normalized.push('=');
    }

    let bytes = base64::engine::general_purpose::STANDARD
        .decode(normalized)
        .map_err(|error| ManagerError::System(error.to_string()))?;

    Ok(serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({})))
}

fn extract_account_id(claims: &Value) -> String {
    let auth_claims = claims
        .get("https://api.openai.com/auth")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    first_string(
        auth_claims.get("chatgpt_account_id"),
        claims.get("account_id").or_else(|| claims.get("sub")),
        "",
    )
}

fn extract_email(claims: &Value) -> String {
    let profile_claims = claims
        .get("https://api.openai.com/profile")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    first_string(profile_claims.get("email"), claims.get("email"), "")
}

fn account_expires_at(account: &Value) -> u64 {
    number_value(
        account.get("auth").and_then(|auth| auth.get("expiresAt")),
        parse_timestamp(&string_value(account.get("expired"))),
    )
}

fn account_access_token(account: &Value) -> String {
    first_string(
        account.get("auth").and_then(|auth| auth.get("accessToken")),
        account.get("access_token"),
        "",
    )
}

fn account_refresh_token(account: &Value) -> String {
    first_string(
        account
            .get("auth")
            .and_then(|auth| auth.get("refreshToken")),
        account.get("refresh_token"),
        "",
    )
}

fn account_access_token_expired(account: &Value) -> bool {
    let expires_at = account_expires_at(account);

    account_access_token(account).is_empty() || expires_at == 0 || expires_at <= now_millis()
}

fn tokens_access_token_expired(tokens: &TokenBundle) -> bool {
    tokens.access_token.is_empty() || tokens.expires_at == 0 || tokens.expires_at <= now_millis()
}

fn should_mark_reauth(message: &str) -> bool {
    [
        "refresh_token_reused",
        "refresh_token_expired",
        "refresh_token_invalidated",
        "invalid_grant",
    ]
    .iter()
    .any(|item| message.contains(item))
}

pub(crate) fn remove_toml_sections(content: &str, section_names: &[&str]) -> String {
    let mut next_lines = Vec::new();
    let mut skipping = false;

    for line in content.lines() {
        let text = line.trim();

        if text.starts_with('[') {
            let header = text.find(']').map(|end| &text[..=end]).unwrap_or(text);
            let section = header.trim_start_matches('[').trim_end_matches(']');
            skipping = section_names.iter().any(|name| {
                section == *name || section.strip_prefix(name).is_some_and(|tail| tail.starts_with('.'))
            });

            if skipping {
                continue;
            }
        }

        if !skipping {
            next_lines.push(line.to_string());
        }
    }

    next_lines.join("\n")
}

fn remove_toml_root_keys(content: &str, keys: &[&str]) -> String {
    let mut next_lines = Vec::new();
    let mut in_section = false;

    for line in content.lines() {
        if line.trim().starts_with('[') {
            in_section = true;
        }

        let key = line
            .trim()
            .split_once('=')
            .map(|(key, _)| key.trim().to_string())
            .unwrap_or_default();

        if !in_section && keys.contains(&key.as_str()) {
            continue;
        }

        next_lines.push(line.to_string());
    }

    regex::Regex::new(r"\n{3,}")
        .map(|regex| {
            regex
                .replace_all(&next_lines.join("\n"), "\n\n")
                .trim()
                .to_string()
        })
        .unwrap_or_else(|_| next_lines.join("\n").trim().to_string())
}

fn find_codex_cli_target(cli_targets: &Value) -> Result<Value, ManagerError> {
    runtime_provider::find_cli_target(cli_targets, "codex")
}

fn read_active_account_id(paths: &AppPaths) -> Result<String, ManagerError> {
    provider_store::read_active_codex_account_id(paths)
}

fn build_auth_url(challenge: &str, state: &str) -> Result<String, ManagerError> {
    let mut url = url::Url::parse(&format!("{}/oauth/authorize", OAUTH_BASE_URL))
        .map_err(|error| ManagerError::System(error.to_string()))?;

    url.query_pairs_mut()
        .append_pair("client_id", CODEX_CLIENT_ID)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("codex_cli_simplified_flow", "true")
        .append_pair("id_token_add_organizations", "true")
        .append_pair("prompt", "login")
        .append_pair("redirect_uri", OAUTH_REDIRECT_URI)
        .append_pair("response_type", "code")
        .append_pair("scope", OAUTH_SCOPE)
        .append_pair("state", state);

    Ok(url.to_string())
}

fn text_response(status: StatusCode, text: &str) -> Response<Full<Bytes>> {
    Response::builder()
        .status(status)
        .header("content-type", "text/plain; charset=utf-8")
        .body(Full::new(Bytes::from(text.to_string())))
        .unwrap_or_else(|_| Response::new(Full::new(Bytes::from(text.to_string()))))
}

fn merge_object(left: Value, right: Value) -> Value {
    let mut map = left.as_object().cloned().unwrap_or_default();

    if let Some(right_map) = right.as_object() {
        for (key, value) in right_map {
            map.insert(key.clone(), value.clone());
        }
    }

    Value::Object(map)
}

fn random_url_token(length: usize) -> Result<String, ManagerError> {
    let mut bytes = vec![0u8; length];

    getrandom::getrandom(&mut bytes).map_err(|error| ManagerError::System(error.to_string()))?;
    Ok(base64_url_no_pad(&bytes))
}

fn random_hex(length: usize) -> Result<String, ManagerError> {
    let mut bytes = vec![0u8; length];

    getrandom::getrandom(&mut bytes).map_err(|error| ManagerError::System(error.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{:02x}", byte)).collect())
}

fn base64_url_no_pad(value: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(value)
}

fn parse_timestamp(value: &str) -> u64 {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|time| time.timestamp_millis().max(0) as u64)
        .unwrap_or(0)
}

fn format_rfc3339(timestamp: u64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(timestamp as i64)
        .map(|time| time.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

fn now_millis() -> u64 {
    runtime_provider::now_millis()
}

fn number_value(value: Option<&Value>, fallback: u64) -> u64 {
    value.and_then(Value::as_u64).unwrap_or(fallback)
}

fn decimal_value(value: Option<&Value>, fallback: f64) -> f64 {
    value
        .and_then(Value::as_f64)
        .or_else(|| {
            value
                .and_then(Value::as_str)
                .and_then(|value| value.parse().ok())
        })
        .unwrap_or(fallback)
}

fn string_value(value: Option<&Value>) -> String {
    runtime_provider::string_value(value)
}

fn first_string(value: Option<&Value>, fallback: Option<&Value>, default_value: &str) -> String {
    let value = string_value(value);

    if !value.is_empty() {
        return value;
    }

    let fallback = string_value(fallback);

    if !fallback.is_empty() {
        fallback
    } else {
        default_value.to_string()
    }
}

trait EmptyStringExt {
    fn if_empty_then(self, value: impl FnOnce() -> String) -> String;
}

impl EmptyStringExt for String {
    fn if_empty_then(self, value: impl FnOnce() -> String) -> String {
        if self.is_empty() {
            value()
        } else {
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::resolve_app_paths;
    use serde_json::json;

    fn with_account_paths(test: impl FnOnce(&AppPaths)) {
        let temp_root = std::env::temp_dir();
        let root = temp_root.join(format!("codex-account-test-{}", uuid::Uuid::new_v4()));
        let paths = resolve_app_paths(&root);
        test(&paths);
        assert_eq!(root.parent(), Some(temp_root.as_path()));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn service_login_creates_named_account_after_authorization_and_reuses_identity() {
        use crate::core::{database,service_provider_store as store};
        with_account_paths(|paths| {
            crate::api::service_provider::switch_backend(paths,"service").unwrap();
            let c=database::open(paths).unwrap();
            let generation=store::generation(&c).unwrap();
            let auth=json!({"account_id":"official-identity","email":"work@example.test",
                "access_token":"private-access","refresh_token":"private-refresh","expires_at":9999999999u64});
            let id=save_service_login(paths,"",&auth,"http://127.0.0.1:7890",generation).unwrap();
            let config=store::config(&c,&id).unwrap();
            assert_eq!(config["name"],"work@example.test");
            assert_eq!(config["kind"],"codex_account");
            assert_eq!(config["proxy"],"http://127.0.0.1:7890");
            assert_eq!(store::account(&c,&id).unwrap()["accessToken"],"private-access");
            assert_eq!(save_service_login(paths,"",&auth,"",generation).unwrap(),id);
            c.execute("UPDATE service_provider_configs SET name='我的工作账号' WHERE id=?1",[&id]).unwrap();
            assert_eq!(save_service_login(paths,&id,&auth,"",generation).unwrap(),id);
            assert_eq!(store::config(&c,&id).unwrap()["name"],"我的工作账号");
            assert_eq!(store::query(&c,"SELECT count(*) AS total FROM service_provider_configs",&[]).unwrap()[0]["total"],1);
            let wrong=json!({"account_id":"another-account","email":"another@example.test","access_token":"other"});
            assert!(save_service_login(paths,&id,&wrong,"",generation).is_err());
            assert_eq!(store::account(&c,&id).unwrap()["accessToken"],"private-access");
            assert!(!store::table_exists(&c,"codex_accounts").unwrap());
            assert!(!store::table_exists(&c,"providers").unwrap());
        });
    }

    #[test]
    fn service_login_rolls_back_invalid_tokens_and_rejects_stale_or_deleted_targets() {
        use crate::core::{database,service_provider_store as store};
        with_account_paths(|paths| {
            crate::api::service_provider::switch_backend(paths,"service").unwrap();
            let c=database::open(paths).unwrap();
            let generation=store::generation(&c).unwrap();
            let invalid=json!({"account_id":"invalid","email":"invalid@example.test"});
            assert!(save_service_login(paths,"",&invalid,"",generation).is_err());
            let auth=json!({"account_id":"identity","email":"test@example.test","access_token":"secret"});
            assert!(save_service_login(paths,"",&auth,"",generation-1).is_err());
            assert_eq!(store::query(&c,"SELECT count(*) AS total FROM service_provider_configs",&[]).unwrap()[0]["total"],0);
            let id=save_service_login(paths,"",&auth,"",generation).unwrap();
            c.execute("UPDATE service_provider_configs SET deleted_at=1 WHERE id=?1",[&id]).unwrap();
            assert!(save_service_login(paths,&id,&auth,"",generation).is_err());
            let added=save_service_login(paths,"",&auth,"",generation).unwrap();
            assert_ne!(added,id);
            assert!(!store::config(&c,&id).unwrap()["deletedAt"].is_null());
            assert_eq!(store::config(&c,&added).unwrap()["kind"],"codex_account");
            assert_eq!(save_service_login(paths,"",&auth,"",generation).unwrap(),added);
            assert_eq!(store::query(&c,"SELECT count(*) AS total FROM service_provider_configs",&[]).unwrap()[0]["total"],2);
        });
    }

    #[test]
    fn service_json_import_creates_named_account_without_provider_draft() {
        use crate::core::{database,service_provider_store as store};
        with_account_paths(|paths| {
            crate::api::service_provider::switch_backend(paths,"service").unwrap();
            let claims=json!({"email":"import@example.test","sub":"import-identity","exp":9999999999u64});
            let token=format!("e30.{}.test",base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(claims.to_string()));
            let content=json!({"tokens":{"access_token":token,"refresh_token":"refresh","account_id":"import-identity"}}).to_string();
            let result=import_service_account(paths,"",&content,Some("http://127.0.0.1:7890")).unwrap();
            let c=database::open(paths).unwrap();
            let id=store::text(&result,"id");
            assert_eq!(store::config(&c,id).unwrap()["name"],"import@example.test");
            assert_eq!(store::config(&c,id).unwrap()["proxy"],"http://127.0.0.1:7890");
            assert_eq!(import_service_account(paths,"",&content,None).unwrap()["id"],id);
            assert_eq!(store::query(&c,"SELECT count(*) AS total FROM service_provider_configs",&[]).unwrap()[0]["total"],1);
            store::remove(paths,id,store::config(&c,id).unwrap()["revision"].as_i64().unwrap()).unwrap();
            assert!(import_service_account(paths,id,&content,None).is_err());
            let added=import_service_account(paths,"",&content,None).unwrap();
            assert_ne!(added["id"],id);
            assert_eq!(import_service_account(paths,"",&content,None).unwrap()["id"],added["id"]);
            assert!(!store::config(&c,id).unwrap()["deletedAt"].is_null());
            assert_eq!(store::query(&c,"SELECT count(*) AS total FROM service_provider_configs",&[]).unwrap()[0]["total"],2);
        });
    }

    #[test]
    fn service_login_cancel_releases_callback_listener_without_creating_an_account() {
        use crate::core::{database,service_provider_store as store};
        tauri::async_runtime::block_on(async {
            let root=std::env::temp_dir().join(format!("codex-account-test-{}",uuid::Uuid::new_v4()));
            let paths=resolve_app_paths(&root);
            crate::api::service_provider::switch_backend(&paths,"service").unwrap();
            let cache=CodexLoginCache::new();
            let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address=listener.local_addr().unwrap();
            cache.set_state(Some(json!({"status":"pending"}))).await;
            *cache.listener_task.lock().await=Some(tokio::spawn(async move {
                let _=listener.accept().await;
            }));
            cancel_login(&paths,&cache).await.unwrap();
            let released=TcpListener::bind(address).await.unwrap();
            assert!(cache.state().await.is_none());
            assert!(!cache.inner.lock().await.listener_active);
            assert_eq!(store::query(&database::open(&paths).unwrap(),
                "SELECT count(*) AS total FROM service_provider_configs",&[]).unwrap()[0]["total"],0);
            drop(released);
            std::fs::remove_dir_all(root).unwrap();
        });
    }

    fn cached_account() -> Value {
        json!({
          "id": "account-1",
          "account_id": "account-1",
          "email": "test@example.com",
          "plan": "plus",
          "usage": { "plan_type": "plus", "rate_limit": { "primary_window": { "used_percent": 10 } } },
          "auth": { "accessToken": "old-access", "refreshToken": "old-refresh", "expiresAt": now_millis() + 3_600_000 },
          "requires_reauth": false
        })
    }

    #[test]
    fn disabled_account_supports_management_without_reactivation() {
        with_account_paths(|paths| {
            tauri::async_runtime::block_on(async {
                let mut disabled = cached_account();
                disabled["disabled"] = json!(true);
                let mut active = cached_account();
                active["id"] = json!("active-account");
                provider_store::write_codex_accounts(paths, &[disabled.clone(), active.clone()])
                    .unwrap();
                let original_accounts = provider_store::read_codex_accounts(paths).unwrap();
                provider_store::write_active_codex_account_id(paths, "active-account").unwrap();
                let config_dir = Path::new(&paths.workspace_root).join("codex-config");
                tokio::fs::create_dir_all(&config_dir).await.unwrap();
                tokio::fs::write(config_dir.join("auth.json"), "active-account-auth")
                    .await
                    .unwrap();
                update_account_proxy(
                    paths,
                    json!({
                        "accountId": "account-1", "proxy": "http://127.0.0.1:7890"
                    }),
                )
                .await
                .unwrap();
                let accounts = provider_store::read_codex_accounts(paths).unwrap();
                assert_eq!(accounts[0]["disabled"], true);
                assert_eq!(accounts[0]["proxy"], "http://127.0.0.1:7890");
                assert_eq!(accounts[0]["auth"], original_accounts[0]["auth"]);
                let detail = account_detail(paths, json!({ "accountId": "account-1" }))
                    .await
                    .unwrap();
                assert_eq!(detail["data"]["disabled"], true);
                delete_account(
                    paths,
                    &json!([{
                        "id": "codex", "configPath": config_dir.to_string_lossy()
                    }]),
                    json!({ "accountId": "account-1" }),
                )
                .await
                .unwrap();
                assert_eq!(
                    provider_store::read_codex_accounts(paths).unwrap(),
                    vec![original_accounts[1].clone()]
                );
                assert_eq!(read_active_account_id(paths).unwrap(), "active-account");
                assert_eq!(
                    tokio::fs::read_to_string(config_dir.join("auth.json"))
                        .await
                        .unwrap(),
                    "active-account-auth"
                );
            });
        });
    }

    #[test]
    fn deleting_account_preserves_other_accounts_when_prefix_pair_exists() {
        with_account_paths(|paths| {
            tauri::async_runtime::block_on(async {
                let deleted = uuid::Uuid::new_v4().to_string();
                let paired = uuid::Uuid::new_v4().to_string();
                let legacy = format!("account:{paired}");
                provider_store::write_codex_accounts(paths, &[
                    json!({"id":deleted,"account_id":"deleted","access_token":"deleted-token"}),
                    json!({"id":paired,"account_id":"paired","access_token":"current-token"}),
                ]).unwrap();
                let connection = crate::core::database::open(paths).unwrap();
                connection.execute(
                    "INSERT INTO providers(id,cli,type,account_id,access_token)
                     VALUES(?1,'codex','codex-account','paired','legacy-token')",
                    [&legacy],
                ).unwrap();
                provider_store::write_active_codex_account_id(paths, &paired).unwrap();
                delete_account(paths, &json!([]), json!({"accountId":deleted})).await.unwrap();
                let accounts = provider_store::read_codex_accounts(paths).unwrap();
                assert_eq!(accounts.len(), 2);
                for (id, token) in [(&paired, "current-token"), (&legacy, "legacy-token")] {
                    let account = accounts.iter().find(|item| item["id"] == *id).unwrap();
                    assert_eq!(account["auth"]["accessToken"], token);
                }
                assert_eq!(read_active_account_id(paths).unwrap(), paired);
            });
        });
    }

    #[test]
    fn new_account_uses_local_uuid_and_refresh_reuses_it() {
        with_account_paths(|paths| {
            tauri::async_runtime::block_on(async {
                let mut claims = json!({"account_id":"upstream-account"});
                let profile = json!({"email":"test@example.com"});
                let saved = save_account(
                    paths,
                    tokens_from_account(&cached_account()),
                    profile.clone(),
                    &mut claims,
                    json!({}),
                    String::new(),
                )
                .await
                .unwrap();
                assert_eq!(
                    uuid::Uuid::parse_str(saved["id"].as_str().unwrap())
                        .unwrap()
                        .get_version_num(),
                    4
                );
                assert_eq!(saved["accountId"], "upstream-account");
                provider_store::write_active_codex_account_id(paths, saved["id"].as_str().unwrap())
                    .unwrap();
                let refreshed = save_account(
                    paths,
                    tokens_from_account(&saved),
                    profile,
                    &mut claims,
                    json!({}),
                    String::new(),
                )
                .await
                .unwrap();
                assert_eq!(refreshed["id"], saved["id"]);
                assert_eq!(provider_store::read_codex_accounts(paths).unwrap().len(), 1);
                assert_eq!(
                    provider_store::read_active_codex_account_id(paths).unwrap(),
                    saved["id"]
                );
            });
        });
    }

    #[test]
    fn login_reuses_legacy_account_with_normalized_email() {
        with_account_paths(|paths| {
            tauri::async_runtime::block_on(async {
                let id = uuid::Uuid::new_v4().to_string();
                provider_store::write_codex_accounts(
                    paths,
                    &[json!({"id":id,"email":" User@Example.test ","disabled":true})],
                ).unwrap();
                let saved = save_account(
                    paths,
                    tokens_from_account(&cached_account()),
                    json!({"email":"user@example.test"}),
                    &mut json!({"account_id":"upstream-account"}),
                    json!({}),
                    String::new(),
                ).await.unwrap();
                assert_eq!(saved["id"], id);
                assert_eq!(saved["disabled"], true);
                assert_eq!(saved["account_id"], "upstream-account");
                assert_eq!(provider_store::read_codex_accounts(paths).unwrap().len(), 1);
            });
        });
    }

    #[test]
    fn switching_official_account_removes_model_overrides_and_preserves_user_sections() {
        with_account_paths(|paths| {
            tauri::async_runtime::block_on(async {
                let config_dir = Path::new(&paths.workspace_root).join("codex");
                tokio::fs::create_dir_all(&config_dir).await.unwrap();
                let config_file = config_dir.join("config.toml");
                tokio::fs::write(&config_file, "model_provider = \"custom\"\nmodel = \"custom-model\"\nmodel_catalog_json = \".monkey_thief_model_catalog.json\"\nmodel_context_window = 1000000\nmodel_auto_compact_token_limit = 900000\nsandbox_mode = \"workspace-write\"\n\n[model_providers.custom]\nbase_url = \"https://example.com\"\n\n[mcp_servers.demo]\ncommand = \"keep\"\n\n[profiles.user]\nmodel = \"keep-profile-model\"\n").await.unwrap();
                let target = json!({ "configPath": config_dir.to_string_lossy() });
                write_account_bundle(&cached_account(), &target)
                    .await
                    .unwrap();
                let content = tokio::fs::read_to_string(&config_file).await.unwrap();
                let config = runtime_provider::parse_simple_toml(&content);
                for key in [
                    "model_provider",
                    "model",
                    "model_catalog_json",
                    "model_context_window",
                    "model_auto_compact_token_limit",
                ] {
                    assert!(config["root"].get(key).is_none(), "{}", key);
                }
                assert!(content.contains("sandbox_mode = \"workspace-write\""));
                assert!(content.contains("[mcp_servers.demo]\ncommand = \"keep\""));
                assert!(content.contains("[profiles.user]\nmodel = \"keep-profile-model\""));
                assert!(!content.contains("[model_providers.custom]"));
                write_codex_builtin_config(&target).await.unwrap();
                assert_eq!(
                    content,
                    tokio::fs::read_to_string(&config_file).await.unwrap()
                );
            });
        });
    }

    #[test]
    fn refresh_failures_invalidate_cached_membership_without_losing_credentials() {
        with_account_paths(|paths| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                for (status_code, message, requires_reauth) in [
                    (401, "unauthorized", true),
                    (403, "forbidden", false),
                    (429, "rate limited", false),
                    (400, "invalid_grant", true),
                    (0, "网络连接失败", false),
                ] {
                    let account = cached_account();
                    provider_store::write_codex_accounts(paths, &[account.clone()]).unwrap();
                    let account = provider_store::read_codex_accounts(paths)
                        .unwrap()
                        .remove(0);
                    let error = if status_code == 0 {
                        ManagerError::System(message.to_string())
                    } else {
                        ManagerError::OpenAiRequest {
                            status_code,
                            message: message.to_string(),
                        }
                    };
                    mark_account_refresh_error(paths, "account-1", &error)
                        .await
                        .unwrap();
                    let stored = provider_store::read_codex_accounts(paths)
                        .unwrap()
                        .remove(0);
                    assert_eq!(stored["plan"], "");
                    assert_eq!(stored["usage"], json!({}));
                    assert_eq!(stored["auth"], account["auth"]);
                    assert_eq!(stored["refresh_status"], "failed");
                    assert_eq!(stored["refresh_status_code"], status_code);
                    assert_eq!(stored["requires_reauth"], requires_reauth);
                    assert!(stored["refresh_message"]
                        .as_str()
                        .unwrap()
                        .contains(message));
                    let public = read_public_accounts(paths).unwrap();
                    assert_eq!(public[0]["refresh_status"], "failed");
                    assert_eq!(public[0]["requires_reauth"], requires_reauth);
                    assert!(public[0]["auth"].get("refreshToken").is_none());
                }
            });
        });
    }

    #[test]
    fn expired_authorization_without_refresh_token_reports_reauth() {
        with_account_paths(|paths| {
            let mut account = cached_account();
            account["auth"] = json!({ "accessToken": "expired", "expiresAt": 1 });
            provider_store::write_codex_accounts(paths, &[account]).unwrap();
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let result = runtime.block_on(refresh_account(
                paths,
                &json!([{ "id": "codex", "configPath": paths.temp_dir }]),
                json!({ "accountId": "account-1" }),
            ));
            assert!(result.is_err());
            let public = read_public_accounts(paths).unwrap();
            assert_eq!(public[0]["plan"], "");
            assert_eq!(public[0]["usage"], json!({}));
            assert_eq!(public[0]["requires_reauth"], true);
            assert_eq!(public[0]["reauth_reason"], MISSING_REFRESH_TOKEN_REASON);
            assert_eq!(public[0]["refresh_status"], "failed");
        });
    }

    #[test]
    fn latest_usage_replaces_old_paid_plan_and_clears_refresh_errors() {
        with_account_paths(|paths| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let mut account = cached_account();
                account["requires_reauth"] = json!(true);
                account["refresh_status"] = json!("failed");
                provider_store::write_codex_accounts(paths, &[account.clone()]).unwrap();
                for (usage, expected_plan) in
                    [(json!({ "plan_type": "free" }), "free"), (json!({}), "")]
                {
                    let saved = save_account(
                        paths,
                        tokens_from_account(&account),
                        json!({ "email": "test@example.com", "chatgpt_plan_type": "plus" }),
                        &mut json!({ "account_id": "account-1", "chatgpt_plan_type": "plus" }),
                        usage.clone(),
                        String::new(),
                    )
                    .await
                    .unwrap();
                    assert_eq!(saved["plan"], expected_plan);
                    assert_eq!(saved["usage"], usage);
                    assert_eq!(saved["requires_reauth"], false);
                    assert_eq!(saved["refresh_status"], "");
                }
            });
        });
    }

    #[test]
    fn http_errors_preserve_status_for_authentication_handling() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            for status_code in [401, 403, 429, 500] {
                let response = http::Response::builder().status(status_code).body("failure").unwrap();
                let error = read_response_json(reqwest::Response::from(response)).await.unwrap_err();
                assert!(matches!(error, ManagerError::OpenAiRequest { status_code: actual, .. } if actual == status_code));
            }
        });
    }

    #[test]
    fn creates_quota_stages_from_second_and_millisecond_resets() {
        let stages = create_quota_stage_samples(
            &json!({
              "rate_limit": {
                "primary_window": {
                  "limit_window_seconds": 300,
                  "reset_at": 2_000_000_000,
                  "used_percent": 25
                },
                "secondary_window": {
                  "limit_window_seconds": 604_800,
                  "reset_at": 2_000_000_000_000_u64,
                  "used_percent": "40.5"
                }
              }
            }),
            1_900_000_000_000,
        );

        assert_eq!(stages.len(), 2);
        assert_eq!(stages[0]["resetAt"], 2_000_000_000_000_u64);
        assert_eq!(stages[0]["startsAt"], 1_999_999_700_000_u64);
        assert_eq!(stages[0]["usedPercent"], 25.0);
        assert_eq!(stages[1]["resetAt"], 2_000_000_000_000_u64);
        assert_eq!(stages[1]["startsAt"], 1_999_395_200_000_u64);
        assert_eq!(stages[1]["usedPercent"], 40.5);
    }
}
