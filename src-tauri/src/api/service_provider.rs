use crate::api::{
    claude_desktop, codex_account, codex_models, multi_protocol_gateway, runtime_provider,
};
use crate::core::{
    database, error::ManagerError, paths::AppPaths, service_provider_store as store,
};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, Weak};
use tokio::sync::{Mutex, OwnedMutexGuard};

// 同一账号的凭据续期需要互斥，不同账号可以同时续期。
pub(crate) async fn lock_account_token(paths: &AppPaths, provider: &str) -> OwnedMutexGuard<()> {
    type AccountLocks = HashMap<(String, String), Weak<Mutex<()>>>;
    static LOCKS: OnceLock<Mutex<AccountLocks>> = OnceLock::new();
    let lock = {
        let mut locks = LOCKS.get_or_init(|| Mutex::new(HashMap::new())).lock().await;
        locks.retain(|_, lock| lock.strong_count() > 0);
        let entry = locks
            .entry((paths.storage_files.database.clone(), provider.to_owned()))
            .or_default();
        entry.upgrade().unwrap_or_else(|| {
            let lock = Arc::new(Mutex::new(()));
            *entry = Arc::downgrade(&lock);
            lock
        })
    };
    lock.lock_owned().await
}

pub(crate) async fn refresh_quota_with_cli(
    paths: &AppPaths,
    provider: &str,
    configured_cli_path: &str,
) -> Result<Value, ManagerError> {
    if !store::active(paths)? {
        return Err(store::fail("请先启用服务商配置中心"));
    }
    let config = store::config(&database::open(paths)?, provider)?;
    match store::text(&config, "kind") {
        "google_account" => {
            crate::api::google_account::refresh_with_cli(paths, provider, configured_cli_path).await
        }
        "codex_account" => codex_account::refresh_service_quota(paths, provider).await,
        "workbuddy_acp" => {
            let wb_id = store::workbuddy_account_ref(&database::open(paths)?, provider)?;
            crate::api::workbuddy::quota::refresh_account_quota(paths, &wb_id).await
        }
        _ => Err(store::fail("仅官方账号支持额度刷新")),
    }
}

#[cfg(test)]
#[test]
fn quota_token_locks_only_serialize_the_same_account() {
    let paths = crate::core::paths::resolve_app_paths(Path::new("quota-lock-test"));
    tauri::async_runtime::block_on(async {
        let first = lock_account_token(&paths, "account-a").await;
        let mut same_account = std::pin::pin!(lock_account_token(&paths, "account-a"));
        let mut other_account = std::pin::pin!(lock_account_token(&paths, "account-b"));
        assert!(futures_util::poll!(same_account.as_mut()).is_pending());
        assert!(futures_util::poll!(other_account.as_mut()).is_ready());
        drop(first);
        assert!(futures_util::poll!(same_account.as_mut()).is_ready());
    });
}

pub async fn dispatch(
    paths: &AppPaths,
    targets: &Value,
    action: &str,
    value: Value,
) -> Result<Value, ManagerError> {
    store::initialize(paths)?;
    match action {
        "state" => return store::state(paths),
        "period-usage" => return store::period_usage(paths, &value),
        "migrate" => {
            store::migrate(paths)?;
        }
        "save" => {
            let result = store::save(paths, &value)?;
            if value["enabled"] == false {
                let c = database::open(paths)?;
                crate::api::workbuddy::gateway::stop(paths, store::text(&result, "id")).await;
                let mut failures = Vec::new();
                for instance in store::query(&c,
                    "SELECT id FROM service_agent_instances WHERE provider_id=?1 AND status<>'detached'",
                    &[&store::text(&result, "id")])? {
                    if let Err(error) = detach(paths, store::text(&instance, "id")) {
                        failures.push(error.to_string());
                    }
                }
                if !failures.is_empty() {
                    return Err(store::fail(format!("服务商已禁用，部分客户端配置需要手动恢复：{}", failures.join("；"))));
                }
            } else if result["keyChanged"] == true && store::active(paths)? {
                let provider = store::text(&result, "id");
                let running = database::open(paths)?.query_row(
                    "SELECT EXISTS(SELECT 1 FROM service_agent_instances WHERE provider_id=?1 AND status='active')",
                    [provider], |row| row.get::<_, bool>(0),
                )?;
                if running {
                    multi_protocol_gateway::service::fetch_models_before_start(paths, &json!({
                        "providerId":provider,"agentVersion":agent_version(targets, "codex")
                    })).await.map_err(|error| store::fail(format!("Key 已保存，模型刷新失败：{error}")))?;
                    sync_provider(paths, provider)?;
                }
            }
            return Ok(result);
        }
        "delete" => {
            let id = store::text(&value, "id");
            store::remove(
                paths,
                id,
                value["revision"].as_i64().unwrap_or(0),
            )?;
            crate::api::workbuddy::gateway::stop(paths, id).await;
        }
        "detail" | "key-editor-detail" => {
            let c = database::open(paths)?;
            let provider = store::text(&value, "id");
            let mut detail = store::config(&c, provider)?;
            if action == "key-editor-detail" && detail["kind"] == "api" {
                let mut keys = store::query(&c, "SELECT id,logical_id AS logicalId,name,is_active AS isActive,status,
                    CASE WHEN status='active' THEN secret_ciphertext ELSE '' END AS ciphertext
                    FROM service_provider_keys WHERE provider_id=?1 AND is_current=1
                    ORDER BY is_active DESC,created_at,id", &[&provider])?;
                for key in &mut keys {
                    let ciphertext = store::text(key, "ciphertext");
                    let api_key = if ciphertext.is_empty() {
                        String::new()
                    } else {
                        runtime_provider::decrypt_provider_key(ciphertext)?
                    };
                    key.as_object_mut().unwrap().remove("ciphertext");
                    key["apiKey"] = json!(api_key);
                }
                detail["apiKeys"] = json!(keys);
            }
            if value["agentType"] == "codex" {
                if let Some(target) = targets.as_array().into_iter().flatten()
                    .find(|item| item["id"] == "codex" && item["installed"] == true)
                {
                    let path = normalized(Path::new(store::text(target, "configPath")))?;
                    detail["codexReasoning"] = json!(codex_reasoning_profile(&c, provider, &path)?);
                }
            }
            return Ok(detail);
        }
        "account-detail" => {
            let c = database::open(paths)?;
            let provider = store::text(&value, "id");
            return store::official_account_detail(&c, provider);
        }
        "file-backup" => {
            let c = database::open(paths)?;
            let file=store::query(&c,"SELECT file_path,before_exists,before_ciphertext,after_ciphertext FROM service_managed_files WHERE id=?1",
                &[&store::text(&value,"id")])?.pop().ok_or_else(||store::fail("文件备份不存在"))?;
            return Ok(
                json!({"path":file["file_path"],"beforeExists":file["before_exists"],
                "before":runtime_provider::decrypt_provider_key(store::text(&file,"before_ciphertext"))?,
                "after":runtime_provider::decrypt_provider_key(store::text(&file,"after_ciphertext"))?}),
            );
        }
        "import-account" => {
            let provider = store::text(&value, "id");
            return codex_account::import_service_account(
                paths, provider, store::text(&value, "content"), value["proxy"].as_str());
        }
        "key-select" | "key-revoke" => {
            let provider = store::text(&value, "providerId");
            let key = store::text(&value, "id");
            let refreshed = if action == "key-select" && store::active(paths)? {
                let running = database::open(paths)?.query_row(
                    "SELECT EXISTS(SELECT 1 FROM service_agent_instances WHERE provider_id=?1 AND status='active')",
                    [provider], |row| row.get::<_, bool>(0),
                )?;
                if running {
                    Some(multi_protocol_gateway::service::fetch_models_before_start(paths, &json!({
                        "providerId":provider,"keyId":key,"agentVersion":agent_version(targets, "codex")
                    })).await?)
                } else { None }
            } else { None };
            let mut c = database::open(paths)?;
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if action == "key-select" {
                let exists:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM service_provider_keys WHERE id=?1 AND provider_id=?2
                    AND is_current=1 AND status='active' AND secret_ciphertext<>'')",params![key,provider],|r|r.get(0))?;
                if !exists {
                    return Err(store::fail("Key 不可用"));
                }
                if let Some(catalog) = refreshed {
                    if store::config(&tx, provider)?["revision"] != catalog["catalogRevision"] {
                        return Err(store::fail("服务商配置已变化，请重新选择 Key"));
                    }
                    let usable = tx.query_row("SELECT EXISTS(SELECT 1 FROM service_provider_keys k, json_each(k.models_json) m
                        WHERE k.id=?1 AND m.value=1)", [key], |row| row.get::<_, bool>(0))?;
                    if !usable {
                        return Err(store::fail("此 API Key 没有可用模型，无法切换"));
                    }
                }
                tx.execute(
                    "UPDATE service_provider_keys SET is_active=0 WHERE provider_id=?1",
                    [provider],
                )?;
                tx.execute(
                    "UPDATE service_provider_keys SET is_active=1 WHERE id=?1",
                    [key],
                )?;
            } else {
                tx.execute("UPDATE service_provider_keys SET is_active=0,status='revoked',secret_ciphertext='',updated_at=?3
                    WHERE id=?1 AND provider_id=?2",params![key,provider,store::now()])?;
            }
            tx.execute(
                "UPDATE service_provider_configs SET revision=revision+1,updated_at=?2 WHERE id=?1",
                params![provider, store::now()],
            )?;
            tx.commit()?;
            sync_provider(paths, provider)?;
        }
        "activate" | "quick-switch" | "configure-agent" => return start_provider(paths, targets, action, value).await,
        "issue-token" => return issue_token(paths, &value),
        "detach" => {
            detach(paths, store::text(&value, "id"))?;
        }
        "fetch-models" => {
            return multi_protocol_gateway::service::fetch_models(paths, &value).await
        }
        "test" => return multi_protocol_gateway::service::test(paths, &value).await,
        _ => {
            return Err(ManagerError::UnknownChannel(format!(
                "service-provider:{action}"
            )))
        }
    }
    store::state(paths)
}

fn agent_version<'a>(targets: &'a Value, agent: &str) -> &'a str {
    targets.as_array().into_iter().flatten()
        .find(|target| target["id"] == agent)
        .map(|target| store::text(target, "version")).unwrap_or("")
}

fn should_fetch_models_before_start(kind: &str, has_models: bool, skip_refresh: bool) -> bool {
    if skip_refresh {
        return matches!(kind, "api" | "codex_account" | "workbuddy_acp") && !has_models;
    }
    kind == "api" || (matches!(kind, "codex_account" | "workbuddy_acp") && !has_models)
}

#[cfg(test)]
#[test]
fn official_codex_catalog_is_fetched_before_agent_start_when_empty() {
    assert!(should_fetch_models_before_start("api", true, false));
    assert!(!should_fetch_models_before_start("api", true, true));
    assert!(should_fetch_models_before_start("api", false, true));
    assert!(should_fetch_models_before_start("codex_account", false, false));
    assert!(!should_fetch_models_before_start("codex_account", true, false));
    assert!(!should_fetch_models_before_start("google_account", false, false));
}

pub(crate) async fn start_provider(
    paths: &AppPaths, targets: &Value, action: &str, mut value: Value,
) -> Result<Value, ManagerError> {
    if !store::active(paths)? {
        return Err(store::fail("请先启用服务商配置中心"));
    }
    let provider = store::text(&value, "providerId");
    let agent = store::text(&value, "agentType");
    let skip_refresh = value["skipModelRefresh"].as_bool().unwrap_or(false);
    if !provider.is_empty() {
        let c = database::open(paths)?;
        let config = store::config(&c, provider)?;
        let has_models = multi_protocol_gateway::service::official_catalog_initialized(
            &c, provider, store::text(&config, "kind"),
        )?;
        drop(c);
        if should_fetch_models_before_start(store::text(&config, "kind"), has_models, skip_refresh) {
            let catalog = multi_protocol_gateway::service::fetch_models_before_start(paths, &json!({
                "providerId":provider,"revision":value["revision"].as_i64().or(config["revision"].as_i64()),
                "agentVersion":agent_version(targets, agent)
            })).await?;
            if !catalog["catalogRevision"].is_null() {
                value["revision"] = catalog["catalogRevision"].clone();
            }
        }
    }
    match action {
        "activate" => activate(paths, targets, &value),
        "quick-switch" => quick_switch(paths, targets, &value),
        "configure-agent" => configure_agent(paths, targets, &value),
        _ => Err(store::fail("无效的启动操作")),
    }
}

fn default_agent_binding_options(agent: &str) -> Value {
    match agent {
        "codex" => json!({
            "syncModelList": true,
            "serviceTierFast": false,
            "modelContextWindowEnabled": false,
            "modelAutoCompactTokenLimit": 900000
        }),
        "claude-desktop" => json!({ "modelMappings": {} }),
        _ => json!({}),
    }
}

// 同一客户端切换来源时保留令牌；迁移到新目录时恢复旧目录配置。
pub(crate) fn quick_switch(
    paths: &AppPaths,
    targets: &Value,
    value: &Value,
) -> Result<Value, ManagerError> {
    if !store::active(paths)? {
        return Err(store::fail("请先启用服务商配置中心"));
    }
    let agent = store::text(value, "agentType");
    if !["codex", "claude", "claude-desktop"].contains(&agent) {
        return Err(store::fail("Agent 类型无效"));
    }
    let provider = store::text(value, "providerId");
    let c = database::open(paths)?;
    if c.query_row(
        "SELECT EXISTS(SELECT 1 FROM service_gateway_requests r
        JOIN service_agent_instances i ON i.id=r.instance_id WHERE i.agent_type=?1
        AND i.config_path NOT LIKE 'internal:%' AND i.config_path NOT LIKE 'test:%'
        AND r.finished_at IS NULL)",
        [agent],
        |row| row.get::<_, bool>(0),
    )? {
        return Err(store::fail("此 Agent 仍有请求进行中，请结束请求后重试"));
    }
    if provider.is_empty() {
        for instance in store::query(
            &c,
            "SELECT id FROM service_agent_instances WHERE agent_type=?1 AND (status<>'detached' OR provider_id IS NOT NULL)
            AND config_path NOT LIKE 'internal:%' AND config_path NOT LIKE 'test:%'",
            &[&agent],
        )? {
            detach(paths, store::text(&instance, "id"))?;
        }
        return store::state(paths);
    }
    let config = store::config(&c, provider)?;
    if config["enabled"] != 1 || !config["deletedAt"].is_null() {
        return Err(store::fail("服务商已禁用或删除"));
    }
    if !value["revision"].is_null() && config["revision"] != value["revision"] {
        return Err(store::fail("服务商配置已变化，请重新启动"));
    }
    let auto_bind = value["autoBind"].as_bool().unwrap_or(false);
    let mut model = store::query(
        &c,
        "SELECT m.id,m.upstream_model_id AS upstreamModelId FROM service_provider_configs p JOIN service_provider_agent_bindings b
        ON b.provider_id=p.id AND b.agent_type=?2 AND b.enabled=1 JOIN service_provider_model_catalog m
        ON m.provider_id=p.id AND m.enabled=1 WHERE p.id=?1 AND p.enabled=1 AND p.deleted_at IS NULL
        ORDER BY CASE WHEN m.id=b.default_model_id THEN 0 ELSE 1 END,m.created_at,m.id LIMIT 1",
        &[&provider, &agent],
    )?
    .pop();
    if model.is_none() && auto_bind {
        let candidates = store::query(
            &c,
            "SELECT m.id,m.upstream_model_id AS upstreamModelId,m.catalog_json AS catalogJson
            FROM service_provider_model_catalog m
            WHERE m.provider_id=?1 AND m.enabled=1
            ORDER BY m.created_at,m.id",
            &[&provider],
        )?;
        let kind = store::text(&config, "kind");
        let picked = candidates.into_iter().find(|item| {
            kind != "codex_account" || item["catalog"]["visibility"] != "hide"
        });
        if let Some(picked_model) = picked {
            store::validate_credential(&c, provider)?;
            let options = default_agent_binding_options(agent);
            c.execute(
                "INSERT INTO service_provider_agent_bindings(provider_id,agent_type,enabled,default_model_id,options_json,updated_at)
                VALUES(?1,?2,1,?3,?4,?5)
                ON CONFLICT(provider_id,agent_type) DO UPDATE SET enabled=1,default_model_id=COALESCE(service_provider_agent_bindings.default_model_id,excluded.default_model_id),updated_at=excluded.updated_at",
                params![provider, agent, store::text(&picked_model, "id"), options.to_string(), store::now()],
            )?;
            model = Some(picked_model);
        }
    }
    let model = model.ok_or_else(|| store::fail("服务商未授权此 Agent 或没有可用模型"))?;
    store::validate_credential(&c, provider)?;
    let directory = targets
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| v["id"] == agent)
        .map(|v| store::text(v, "configPath"))
        .unwrap_or("");
    if agent != "claude-desktop" {
        normalized(Path::new(directory))?;
    }
    let mut current = None;
    for instance in store::query(
        &c,
        "SELECT id,config_path,status FROM service_agent_instances WHERE agent_type=?1 AND status<>'detached'
        AND config_path NOT LIKE 'internal:%' AND config_path NOT LIKE 'test:%'",
        &[&agent],
    )? {
        if agent == "claude-desktop" || normalized(Path::new(store::text(&instance,"config_path")))? == normalized(Path::new(directory))? {
            current = Some(instance);
        } else {
            detach(paths, store::text(&instance, "id"))?;
        }
    }
    let mut applied = apply(
        paths,
        targets,
        &json!({"agentType":agent,"providerId":provider,"modelId":model["id"],"configPath":directory,"revision":value["revision"]}),
        current.as_ref(),
    )?;
    if let Some(obj) = applied.as_object_mut() {
        obj.insert("modelName".to_string(), model["upstreamModelId"].clone());
    }
    Ok(applied)
}

pub(crate) fn configure_agent(
    paths: &AppPaths,
    targets: &Value,
    value: &Value,
) -> Result<Value, ManagerError> {
    if !store::active(paths)? {
        return Err(store::fail("请先启用服务商配置中心"));
    }
    let agent = store::text(value, "agentType");
    let target = targets.as_array().into_iter().flatten()
        .find(|item| item["id"] == agent && item["installed"] == true
            && ["codex", "claude", "claude-desktop"].contains(&agent));
    if agent != "gateway" && target.is_none() {
        return Err(store::fail("未检测到此 Agent，请刷新检测结果"));
    }
    let provider = store::text(value, "providerId");
    let c = database::open(paths)?;
    if c.query_row("SELECT EXISTS(SELECT 1 FROM service_gateway_requests r
        JOIN service_agent_instances i ON i.id=r.instance_id WHERE i.agent_type=?1
        AND i.config_path NOT LIKE 'internal:%' AND i.config_path NOT LIKE 'test:%'
        AND r.finished_at IS NULL)", [agent], |row| row.get::<_, bool>(0))? {
        return Err(store::fail("此 Agent 仍有请求进行中，请结束请求后重试"));
    }
    if provider.is_empty() {
        if agent == "gateway" {
            return Err(store::fail("请选择多协议工具使用的服务商"));
        }
        for instance in store::query(&c,
            "SELECT id FROM service_agent_instances WHERE agent_type=?1 AND (status<>'detached' OR provider_id IS NOT NULL)
            AND config_path NOT LIKE 'internal:%' AND config_path NOT LIKE 'test:%'", &[&agent])? {
            detach(paths, store::text(&instance, "id"))?;
        }
        return store::state(paths);
    }
    let config = store::config(&c, provider)?;
    if config["enabled"] != 1 || !config["deletedAt"].is_null() {
        return Err(store::fail("服务商已禁用或删除"));
    }
    if config["revision"] != value["revision"] {
        return Err(store::fail("配置已被修改，请重新打开 Agent 配置"));
    }
    let model = store::text(value, "defaultModelName");
    store::validate_credential(&c, provider)?;
    let directory = target.filter(|_| agent != "claude-desktop")
        .map(|target| normalized(Path::new(store::text(target, "configPath"))))
        .transpose()?;
    let mut options = value["options"].clone();
    let mut profile = json!({});
    if agent == "codex" {
        let fields = options.as_object_mut().ok_or_else(|| store::fail("Agent 选项必须为对象"))?;
        for field in ["reasoningOverrides", "defaultSubagentModel", "defaultSubagentReasoningEffort"] {
            if let Some(setting) = fields.remove(field) {
                profile[field] = setting;
            }
        }
    }
    // Agent 规则独立更新，不能走服务商整体保存，否则其他 Agent 也会失去同步状态。
    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if tx.execute("UPDATE service_provider_configs SET revision=revision+1,updated_at=?3
        WHERE id=?1 AND revision=?2 AND enabled=1 AND deleted_at IS NULL",
        params![provider, value["revision"].as_i64(), store::now()])? != 1 {
        return Err(store::fail("配置已被修改，请重新打开 Agent 配置"));
    }
    if agent == "codex" && value["enableCatalogModel"] == true {
        tx.execute("UPDATE service_provider_models SET enabled=1,updated_at=?3 WHERE enabled=0 AND id IN (
            SELECT m.id FROM service_provider_models m JOIN service_codex_catalog_eligibility eligible ON eligible.id=m.id
            WHERE m.provider_id=?1 AND m.upstream_model_id=?2 AND json_extract(m.catalog_json,'$.visibility') IS NOT 'hide')",
            params![provider, model, store::now()])?;
    }
    let model_id: String = tx.query_row(
        "SELECT id FROM service_provider_model_catalog WHERE provider_id=?1 AND upstream_model_id=?2 AND enabled=1",
        params![provider, model],
        |row| row.get(0),
    ).optional()?.ok_or_else(|| store::fail("请选择服务商可用的模型"))?;
    store::validate_agent_options(&tx, provider, agent, true, &value["options"])?;
    tx.execute("INSERT INTO service_provider_agent_bindings(provider_id,agent_type,enabled,default_model_id,options_json,updated_at)
        VALUES(?1,?2,1,?3,?4,?5)
        ON CONFLICT(provider_id,agent_type) DO UPDATE SET enabled=1,default_model_id=excluded.default_model_id,
        options_json=excluded.options_json,revision=revision+1,updated_at=excluded.updated_at",
        params![provider, agent, model_id, options.to_string(), store::now()])?;
    if let Some(directory) = directory.filter(|_| agent == "codex") {
        tx.execute("INSERT INTO service_codex_reasoning_profiles(provider_id,config_path,options_json)
            VALUES(?1,?2,?3) ON CONFLICT(provider_id,config_path) DO UPDATE SET options_json=excluded.options_json",
            params![provider, directory, profile.to_string()])?;
    }
    tx.commit()?;
    if agent == "gateway" {
        return store::state(paths);
    }
    quick_switch(paths, targets, &json!({"agentType":agent,"providerId":provider,"revision":config["revision"].as_i64().unwrap_or(0)+1}))
}

pub(crate) fn codex_reasoning_profile(
    c: &rusqlite::Connection,
    provider: &str,
    directory: &str,
) -> Result<Option<Value>, ManagerError> {
    Ok(store::query(c, "SELECT options_json AS optionsJson FROM service_codex_reasoning_profiles
        WHERE provider_id=?1 AND config_path=?2", &[&provider, &directory])?
        .pop().map(|row| row["options"].clone()))
}

pub(crate) fn issue_token(paths: &AppPaths, value: &Value) -> Result<Value, ManagerError> {
    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let enabled:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM app_metadata WHERE key=?1 AND value='service')
        AND NOT EXISTS(SELECT 1 FROM app_metadata WHERE key='service_provider:accepting' AND value='0')",[store::MODE_KEY],|r|r.get(0))?;
    if !enabled {
        return Err(store::fail("共享网关未启用或正在切换"));
    }
    let provider = store::text(value, "providerId");
    let model = store::text(value, "modelId");
    let limit = multi_protocol_gateway::token_reasoning_limit(&value["reasoningEffortLimit"])?;
    let allowed:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM service_provider_configs p
        JOIN service_provider_agent_bindings b ON b.provider_id=p.id AND b.agent_type='gateway' AND b.enabled=1
        JOIN service_provider_model_catalog m ON m.provider_id=p.id AND m.id=?2 AND m.enabled=1
        WHERE p.id=?1 AND p.enabled=1 AND p.deleted_at IS NULL)",params![provider,model],|r|r.get(0))?;
    if !allowed {
        return Err(store::fail("服务商或模型不可用，请先授权多协议工具"));
    }
    let instance = store::id();
    let token = format!("sk-tool-{}{}", store::id(), store::id());
    tx.execute("INSERT INTO service_agent_instances(id,agent_type,name,config_path,client_protocol,provider_id,model_id,status,sync_status,created_at,updated_at)
        VALUES(?1,'gateway',?2,?3,'all',?4,?5,'active','synced',?6,?6)",params![instance,
            value["name"].as_str().filter(|v|!v.trim().is_empty()).unwrap_or("多协议工具"),format!("external:{instance}"),provider,model,store::now()])?;
    tx.execute("INSERT INTO service_gateway_tokens(id,token_hash,token_prefix,instance_id,created_at,reasoning_effort_limit)
        VALUES(?1,?2,?3,?4,?5,?6)",
        params![store::id(),store::hash(&token),&token[..14],instance,store::now(),limit])?;
    tx.commit()?;
    Ok(
        json!({"instanceId":instance,"token":token,"baseUrl":format!("http://127.0.0.1:{}",store::PORT)}),
    )
}

fn read_file(path: &Path) -> Result<Option<String>, ManagerError> {
    match std::fs::read_to_string(path) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn normalized(path: &Path) -> Result<String, ManagerError> {
    if !path.is_absolute()
        || path
            .components()
            .any(|v| matches!(v, std::path::Component::ParentDir))
    {
        return Err(store::fail("客户端配置目录必须为不含 .. 的绝对路径"));
    }
    let resolved = if path.exists() {
        path.canonicalize()?
    } else if let Some(parent) = path.parent() {
        // 从已存在的祖先解析新目录，避免创建文件后才出现 Windows 长路径前缀。
        PathBuf::from(normalized(parent)?).join(
            path.file_name()
                .ok_or_else(|| store::fail("配置文件名无效"))?,
        )
    } else {
        path.to_path_buf()
    };
    let text = resolved.to_string_lossy().to_string();
    Ok(if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    })
}

fn active_requests(paths: &AppPaths, instance: Option<&str>) -> Result<bool, ManagerError> {
    let c = database::open(paths)?;
    Ok(c.query_row("SELECT EXISTS(SELECT 1 FROM service_gateway_requests WHERE finished_at IS NULL AND (?1 IS NULL OR instance_id=?1))",
        [instance],|r|r.get(0))?)
}

// 服务商参数只影响后台转发；同步现有实例时沿用令牌和接管前备份，客户端无需重新登录。
pub(crate) fn sync_provider(paths: &AppPaths, provider: &str) -> Result<(), ManagerError> {
    if !store::active(paths)? { return Ok(()); }
    let c = database::open(paths)?;
    let instances = store::query(&c,"SELECT i.id,i.agent_type,i.config_path,i.agent_version,b.enabled,
        coalesce((SELECT id FROM service_provider_model_catalog WHERE provider_id=i.provider_id AND id=b.default_model_id AND enabled=1),
        (SELECT id FROM service_provider_model_catalog WHERE provider_id=i.provider_id AND id=i.model_id AND enabled=1),
        (SELECT id FROM service_provider_model_catalog WHERE provider_id=i.provider_id AND enabled=1 ORDER BY created_at,id LIMIT 1),
        CASE WHEN p.kind='codex_account' AND i.agent_type='codex' THEN i.model_id END) AS model_id
        FROM service_agent_instances i JOIN service_provider_agent_bindings b ON b.provider_id=i.provider_id AND b.agent_type=i.agent_type
        JOIN service_provider_configs p ON p.id=i.provider_id
        WHERE i.provider_id=?1 AND i.status='active' AND i.config_path NOT LIKE 'internal:%'
        AND i.config_path NOT LIKE 'test:%' AND i.config_path NOT LIKE 'external:%'",&[&provider])?;
    let mut failures = Vec::new();
    for instance in instances {
        let result = if instance["enabled"] != 1 {
            detach(paths, store::text(&instance,"id"))
        } else {
            let agent = store::text(&instance,"agent_type");
            apply(paths,&json!([{"id":agent,"version":instance["agent_version"]}]),
                &json!({"agentType":agent,"providerId":provider,"modelId":instance["model_id"],"configPath":instance["config_path"],
                    "syncExisting":true}),Some(&instance)).map(|_|())
        };
        if let Err(error) = result {
            c.execute("UPDATE service_agent_instances SET last_error=?2 WHERE id=?1",params![store::text(&instance,"id"),error.to_string()])?;
            failures.push(format!("{}：{error}",store::text(&instance,"agent_type")));
        }
    }
    if failures.is_empty() { Ok(()) } else { Err(store::fail(format!("服务商已保存，部分客户端配置同步失败：{}",failures.join("；")))) }
}

pub(crate) fn activate(
    paths: &AppPaths,
    targets: &Value,
    value: &Value,
) -> Result<Value, ManagerError> {
    apply(paths, targets, value, None)
}

// 每个客户端的固定令牌独立加密保存；升级时从历史接管快照沿用已有值。
fn fixed_agent_token(c: &rusqlite::Connection, agent: &str, current: Option<&str>) -> Result<String, ManagerError> {
    let key = format!("service_provider:agent_token:{agent}");
    if let Some(saved) = store::query(c,"SELECT value FROM app_metadata WHERE key=?1",&[&key])?.pop() {
        let token = runtime_provider::decrypt_provider_key(store::text(&saved,"value"))?;
        if token.is_empty() { return Err(store::fail("固定 Agent 令牌为空，请检查本机数据")); }
        return Ok(token);
    }
    for file in store::query(c,"SELECT f.file_path,f.after_ciphertext,t.token_hash FROM service_managed_files f
        JOIN service_agent_instances i ON i.id=f.instance_id JOIN service_gateway_tokens t ON t.instance_id=i.id
        WHERE i.agent_type=?1 AND i.config_path NOT LIKE 'internal:%' AND i.config_path NOT LIKE 'test:%'
        AND i.config_path NOT LIKE 'external:%'
        ORDER BY (i.id=?2) DESC,(i.status='active') DESC,(t.status='active') DESC,t.created_at DESC,f.updated_at DESC,f.rowid DESC",
        &[&agent,&current])? {
        let content = runtime_provider::decrypt_provider_key(store::text(&file,"after_ciphertext"))?;
        let token = if agent == "codex" {
            if Path::new(store::text(&file,"file_path")).extension().is_none_or(|extension|extension!="toml") { continue; }
            toml_edit::de::from_str::<Value>(&content).ok().and_then(|config|
                config["model_providers"]["ai_manager_service"]["experimental_bearer_token"].as_str().map(str::to_owned))
        } else {
            serde_json::from_str::<Value>(&content).ok().and_then(|config|
                config["env"]["ANTHROPIC_AUTH_TOKEN"].as_str().or_else(||config["inferenceGatewayApiKey"].as_str()).map(str::to_owned))
        };
        if let Some(token) = token.filter(|token|!token.is_empty() && store::hash(token)==file["token_hash"]) {
            return Ok(token);
        }
    }
    Ok(format!("sk-am-{}{}",uuid::Uuid::new_v4().simple(),uuid::Uuid::new_v4().simple()))
}

fn apply(
    paths: &AppPaths,
    targets: &Value,
    value: &Value,
    refresh: Option<&Value>,
) -> Result<Value, ManagerError> {
    if !store::active(paths)? {
        return Err(store::fail("请先启用服务商配置中心"));
    }
    let agent = store::text(value, "agentType");
    if !["codex", "claude", "claude-desktop"].contains(&agent) {
        return Err(store::fail("Agent 类型无效"));
    }
    let provider = store::text(value, "providerId");
    let c = database::open(paths)?;
    let config = store::config(&c, provider)?;
    if config["enabled"] != 1 || !config["deletedAt"].is_null() {
        return Err(store::fail("服务商已禁用或删除"));
    }
    if !value["revision"].is_null() && config["revision"] != value["revision"] {
        return Err(store::fail("服务商配置已变化，请重新启动"));
    }
    let mut binding = store::query(
        &c,
        "SELECT default_model_id AS defaultModelId,options_json AS optionsJson
        FROM service_provider_agent_bindings WHERE provider_id=?1 AND agent_type=?2 AND enabled=1",
        &[&provider, &agent],
    )?
    .pop()
    .ok_or_else(|| store::fail("该服务商尚未授权此 Agent"))?;
    let models=store::query(&c,"SELECT id,upstream_model_id AS upstreamModelId,catalog_json AS catalogJson,context_window AS contextWindow
        FROM service_provider_model_catalog WHERE provider_id=?1 AND enabled=1",&[&provider])?;
    store::validate_credential(&c, provider)?;
    let default_path = targets
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| v["id"] == agent)
        .map(|v| store::text(v, "configPath"))
        .unwrap_or("");
    let directory = PathBuf::from(
        value["configPath"]
            .as_str()
            .filter(|v| !v.is_empty())
            .unwrap_or(default_path),
    );
    if agent == "codex" {
        if let Some(profile) = codex_reasoning_profile(&c, provider, &normalized(&directory)?)? {
            let options = binding["options"].as_object_mut().unwrap();
            for field in ["reasoningOverrides", "defaultSubagentModel", "defaultSubagentReasoningEffort"] {
                options.remove(field);
            }
            options.extend(profile.as_object().unwrap().clone());
        }
    }
    if agent == "codex" && config["kind"] == "codex_account" {
        let options = &mut binding["options"];
        options.as_object_mut().unwrap().remove("reasoningOverrides");
        let subagent = store::text(options, "defaultSubagentModel");
        let supports_subagent = models.iter().any(|model| {
            if model["upstreamModelId"] != subagent {
                return false;
            }
            let capability = codex_models::reasoning(subagent, &model["catalog"]);
            capability["levels"].as_array().is_none_or(|levels| {
                options["defaultSubagentReasoningEffort"].is_null()
                    || levels.contains(&options["defaultSubagentReasoningEffort"])
            })
        });
        if !subagent.is_empty() && !supports_subagent {
            options["defaultSubagentModel"] = Value::Null;
            options["defaultSubagentReasoningEffort"] = Value::Null;
        }
    }
    store::validate_agent_options(&c, provider, agent, true, &binding["options"])?;
    let model_id = value["modelId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or(binding["defaultModelId"].as_str())
        .unwrap_or("");
    let unavailable = Value::Null;
    let model = models.iter().find(|model| store::text(model, "id") == model_id);
    let model = match model {
        Some(model) => model,
        None if config["kind"] == "codex_account" && models.is_empty() && agent == "codex"
            && refresh.is_some() && value["syncExisting"] == true && !model_id.is_empty() => &unavailable,
        None => return Err(store::fail("请选择已启用的模型")),
    };
    let mut managed = if let Some(instance) = refresh {
        store::query(&c, "SELECT * FROM service_managed_files WHERE instance_id=?1 AND restore_status<>'restored'", &[&store::text(instance,"id")])?
    } else { Vec::new() };
    // 兼容旧版本在配置目录尚不存在时记录的非规范路径。
    for file in &mut managed {
        file["file_path"] = json!(normalized(Path::new(store::text(file,"file_path")))?);
    }
    let token = fixed_agent_token(&c,agent,refresh.map(|instance|store::text(instance,"id")))?;
    let baseline = |path: &Path, current: &Option<String>| -> Result<Option<String>,ManagerError> {
        let path_text = normalized(path)?;
        if let Some(file) = managed.iter().find(|file|file["file_path"]==path_text) {
            let before = runtime_provider::decrypt_provider_key(store::text(file,"before_ciphertext"))?;
            let after = runtime_provider::decrypt_provider_key(store::text(file,"after_ciphertext"))?;
            restored_content(path, if file["before_exists"]==1 {Some(&before)} else {None}, &after, current.as_deref())
        } else { Ok(current.clone()) }
    };
    let base_url = format!("http://127.0.0.1:{}", store::PORT);
    let name = store::text(model, "upstreamModelId");
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    let mut originals = std::collections::HashMap::new();
    if agent == "codex" {
        let file = directory.join("config.toml");
        let before = read_file(&file)?;
        let original = baseline(&file, &before)?;
        // 原文另存加密备份，应用文件只保留当前网关节点，清理旧模式生成的节点及子表。
        let mut content = codex_account::remove_toml_sections(
            original.as_deref().unwrap_or(""),
            &[
                "model_providers.custom",
                "model_providers.codex_local_access",
                "model_providers.ai_manager_service",
            ],
        );
        content = runtime_provider::remove_toml_root_line(&content, "openai_base_url");
        originals.insert(file.clone(), before);
        let catalog_path = directory.join(".ai_manager_service_models.json");
        let sync = binding["options"]["syncModelList"].as_bool()
            .or_else(|| binding["options"]["syncModelList"].as_i64().map(|n| n == 1))
            .unwrap_or(true);
        // 官方 Codex 始终使用客户端目录，目录覆盖用于 API 服务商、Google 与 WorkBuddy ACP。
        let catalog = if (sync && config["kind"] == "api")
            || matches!(config["kind"].as_str(), Some("google_account" | "workbuddy_acp"))
        {
            let entries = models.iter().map(|item| {
                let mut entry = item["catalog"].clone();
                entry["slug"] = item["upstreamModelId"].clone();
                if !item["contextWindow"].is_null() {
                    entry["context_window"] = item["contextWindow"].clone();
                }
                entry
            }).collect::<Vec<_>>();
            let mut catalog = codex_models::normalize_catalog(&json!({"models":entries}))?;
            if let Some(entries) = catalog["models"].as_array_mut() {
                for entry in entries {
                    let slug = store::text(entry, "slug");
                    let overrides = &binding["options"]["reasoningOverrides"][slug];
                    if !overrides.is_null() {
                        let effective = codex_models::effective_reasoning(slug, entry, overrides)?;
                        codex_models::project_reasoning(entry, &effective);
                    }
                }
            }
            Some(catalog)
        } else {
            None
        };
        // 只接管模型和独立 provider 节点，保留用户已有 MCP、权限和项目配置。
        let root = [
            ("model_provider", json!("ai_manager_service")),
            ("disable_response_storage", json!(true)),
        ];
        for (key, val) in root {
            content =
                runtime_provider::set_toml_root_line(&content, key, &format!("{key} = {val}"));
        }
        content = if name.is_empty() {
            runtime_provider::remove_toml_root_line(&content, "model")
        } else {
            runtime_provider::set_toml_root_line(&content, "model", &format!("model = {}", json!(name)))
        };
        if catalog.is_some() {
            content = runtime_provider::set_toml_root_line(
                &content,
                "model_catalog_json",
                &format!("model_catalog_json = {}", json!(catalog_path.to_string_lossy())),
            );
        } else {
            content = runtime_provider::remove_toml_root_line(&content, "model_catalog_json");
        }
        if config["kind"] == "codex_account" {
            clean_codex_named_catalogs(&directory, &mut content, &mut files, &mut originals, &baseline)?;
        }
        for (key, option) in [("model_reasoning_effort", "modelReasoningEffort")] {
            if let Some(effort) = codex_models::effort(&binding["options"][option]) {
                let capability = codex_models::effective_reasoning(
                    name, &model["catalog"], &binding["options"]["reasoningOverrides"][name],
                )?;
                if let Some(levels) = capability["levels"].as_array() {
                    if !levels.contains(&json!(&effort)) {
                        if config["kind"] != "codex_account" {
                            return Err(store::fail(format!("模型 {name} 不支持 {effort} 档位")));
                        }
                        content = runtime_provider::remove_toml_root_line(&content, key);
                        continue;
                    }
                }
                // 沿用旧配置中未知模型的 ultra 兼容回退。
                let effort = if effort == "ultra" && capability["state"] == "unknown" { "low" } else { &effort };
                content = runtime_provider::set_toml_root_line(
                    &content, key, &format!("{key} = {}", json!(effort)),
                );
            }
        }
        content = codex_models::project_subagent_defaults(&content, &binding["options"])?;
        if binding["options"]["serviceTierFast"] == true
            || binding["options"]["serviceTierFast"] == 1
        {
            content = runtime_provider::set_toml_root_line(
                &content,
                "service_tier",
                "service_tier = \"fast\"",
            );
        } else {
            content = runtime_provider::remove_toml_root_line(&content, "service_tier");
        }
        if binding["options"]["modelContextWindowEnabled"] == true
            || binding["options"]["modelContextWindowEnabled"] == 1
        {
            content = runtime_provider::set_toml_root_line(
                &content,
                "model_context_window",
                "model_context_window = 1000000",
            );
            let limit = binding["options"]["modelAutoCompactTokenLimit"]
                .as_i64()
                .unwrap_or(900000);
            content = runtime_provider::set_toml_root_line(
                &content,
                "model_auto_compact_token_limit",
                &format!("model_auto_compact_token_limit = {limit}"),
            );
        } else {
            for key in ["model_context_window", "model_auto_compact_token_limit"] {
                content = runtime_provider::remove_toml_root_line(&content, key);
            }
        }
        let section = "model_providers.ai_manager_service";
        if !content
            .lines()
            .any(|line| line.trim() == format!("[{section}]"))
        {
            content.push_str(&format!("\n[{section}]\n"));
        }
        for (key, val) in [
            ("name", json!("AI Manager")),
            ("base_url", json!(format!("{base_url}/v1"))),
            ("wire_api", json!("responses")),
            ("requires_openai_auth", json!(false)),
            ("experimental_bearer_token", json!(token)),
            ("supports_websockets", json!(false)),
        ] {
            content = runtime_provider::set_toml_section_line(
                &content,
                section,
                key,
                &format!("{key} = {val}"),
            );
        }
        files.push((file, format!("{}\n", content.trim_end())));
        if let Some(catalog) = catalog {
            files.push((
                catalog_path,
                format!("{}\n", serde_json::to_string_pretty(&catalog)?),
            ));
        }
    } else if agent == "claude" {
        let file = directory.join("settings.json");
        let before = read_file(&file)?;
        let original = baseline(&file, &before)?;
        let mut content: Value = serde_json::from_str(original.as_deref().unwrap_or("{}"))?;
        originals.insert(file.clone(), before);
        if !content.is_object() || content.get("env").is_some_and(|v| !v.is_object()) {
            return Err(store::fail("Claude settings.json / env 必须是对象"));
        }
        if content.get("env").is_none() {
            content["env"] = json!({});
        }
        content["env"]
            .as_object_mut()
            .unwrap()
            .remove("ANTHROPIC_API_KEY");
        for (key, val) in [
            ("ANTHROPIC_BASE_URL", base_url.as_str()),
            ("ANTHROPIC_AUTH_TOKEN", token.as_str()),
            ("ANTHROPIC_MODEL", name),
        ] {
            content["env"][key] = json!(val);
        }
        for (key, option) in [
            ("ANTHROPIC_DEFAULT_OPUS_MODEL", "opusModel"),
            ("ANTHROPIC_DEFAULT_SONNET_MODEL", "sonnetModel"),
            ("ANTHROPIC_DEFAULT_HAIKU_MODEL", "haikuModel"),
            ("CLAUDE_CODE_SUBAGENT_MODEL", "subagentModel"),
        ] {
            content["env"][key] = json!(binding["options"][option].as_str().filter(|name| !name.is_empty()).unwrap_or(name));
        }
        content["model"] = json!(name);
        files.push((
            file,
            format!("{}\n", serde_json::to_string_pretty(&content)?),
        ));
    } else {
        let mappings = store::desktop_model_mappings(&binding["options"], name);
        let desktop_models = if mappings.is_empty() {
            models.iter().map(|v|json!({"name":v["upstreamModelId"],"supports1m":v["contextWindow"].as_i64().is_some_and(|n|n>=1_000_000)})).collect::<Vec<_>>()
        } else {
            mappings.iter().map(|mapping| {
                let mut entry = json!({"name":mapping["clientModelName"],"supports1m":mapping["supports1m"]});
                if !store::text(mapping, "labelOverride").is_empty() {
                    entry["labelOverride"] = mapping["labelOverride"].clone();
                }
                entry
            }).collect()
        };
        for (path, before, content) in
            claude_desktop::service_configuration(&base_url, &token, &desktop_models)?
        {
            originals.insert(path.clone(), before);
            files.push((
                path,
                format!("{}\n", serde_json::to_string_pretty(&content)?),
            ));
        }
    }
    let instance_path = normalized(
        files
            .first()
            .ok_or_else(|| store::fail("没有可接管的文件"))?
            .0
            .parent()
            .unwrap(),
    )?;
    let existing = store::query(
        &c,
        "SELECT id,status,config_path FROM service_agent_instances WHERE agent_type=?1",
        &[&agent],
    )?
    .into_iter()
    .find(|instance|normalized(Path::new(store::text(instance,"config_path"))).is_ok_and(|path|path==instance_path));
    if let Some(item) = &existing {
        let pending:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM service_managed_files WHERE instance_id=?1 AND restore_status<>'restored')",
            [store::text(item,"id")],|r|r.get(0))?;
        if (item["status"] == "active" || pending) && refresh.is_none() {
            return Err(store::fail(
                "该实例已被接管，请使用切换或同步操作",
            ));
        }
    }
    let instance = existing
        .as_ref()
        .map(|v| store::text(v, "id").to_string())
        .unwrap_or_else(store::id);
    if refresh.is_some_and(|previous| previous["id"] != instance) {
        return Err(store::fail("客户端目录已变化，请刷新后重试"));
    }
    let operation = store::id();
    let version = targets
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| v["id"] == agent)
        .map(|v| store::text(v, "version"))
        .unwrap_or("");
    let protocol = if agent == "codex" {
        "responses"
    } else {
        "messages"
    };
    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if tx.query_row(
        "SELECT value FROM app_metadata WHERE key=?1",
        [store::MODE_KEY],
        |r| r.get::<_, String>(0),
    )? != "service"
        || store::config(&tx, provider)?["revision"] != config["revision"]
    {
        return Err(store::fail("运行模式或服务商配置已变化，请重新应用"));
    }
    if tx.query_row("SELECT EXISTS(SELECT 1 FROM service_agent_instances
        WHERE agent_type=?1 AND provider_id<>?2 AND status<>'detached' AND id<>?3
        AND config_path NOT LIKE 'internal:%' AND config_path NOT LIKE 'test:%')",
        params![agent, provider, instance], |row| row.get::<_, bool>(0))? {
        return Err(store::fail("此 Agent 正在使用其他服务商，请先切换或解除接管"));
    }
    tx.execute("INSERT INTO service_agent_instances(id,agent_type,name,config_path,agent_version,client_protocol,provider_id,model_id,status,created_at,updated_at)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,'error',?9,?9) ON CONFLICT(id) DO UPDATE SET provider_id=excluded.provider_id,
        model_id=excluded.model_id,config_path=excluded.config_path,status='error',sync_status='pending',agent_version=excluded.agent_version,revision=revision+1,updated_at=excluded.updated_at",
        params![instance,agent,value["name"].as_str().filter(|s|!s.is_empty()).unwrap_or(agent),instance_path,version,protocol,provider,model_id,store::now()])?;
    let token_key = format!("service_provider:agent_token:{agent}");
    tx.execute("INSERT INTO app_metadata(key,value) VALUES(?1,?2) ON CONFLICT(key) DO NOTHING",
        params![token_key,runtime_provider::encrypt_provider_key(&token)?])?;
    let saved: String = tx.query_row("SELECT value FROM app_metadata WHERE key=?1",[&token_key],|row|row.get(0))?;
    if runtime_provider::decrypt_provider_key(&saved)? != token {
        return Err(store::fail("Agent 令牌已由另一操作保存，请重试"));
    }
    // 关闭只暂停授权，再次启用恢复同一条令牌记录，历史请求仍可按原 Token 追溯。
    tx.execute("UPDATE service_gateway_tokens SET status='revoked',revoked_at=?2 WHERE instance_id=?1 AND status='active' AND token_hash<>?3",
        params![instance,store::now(),store::hash(&token)])?;
    tx.execute("INSERT INTO service_gateway_tokens(id,token_hash,token_prefix,instance_id,created_at) VALUES(?1,?2,?3,?4,?5)
        ON CONFLICT(token_hash) DO UPDATE SET instance_id=excluded.instance_id,status='active',expires_at=NULL,revoked_at=NULL",
        params![store::id(),store::hash(&token),&token[..14],instance,store::now()])?;
    let mut prepared = Vec::new();
    for (path, after) in files {
        let expected = originals.get(&path);
        let path = normalized(&path)?;
        let before = read_file(Path::new(&path))?;
        if expected.is_some_and(|snapshot| *snapshot != before) {
            return Err(store::fail("生成配置期间客户端文件已变化，请重新应用"));
        }
        let original = baseline(Path::new(&path), &before)?;
        let old = managed.iter().find(|file|file["file_path"]==path);
        let entry = old.map(|file|store::text(file,"id").to_string()).unwrap_or_else(store::id);
        tx.execute("INSERT INTO service_managed_files(id,operation_id,instance_id,file_path,before_exists,before_sha256,before_ciphertext,
            after_sha256,after_ciphertext,managed_fields_json,write_status,created_at,updated_at)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,'prepared',?11,?11)
            ON CONFLICT(id) DO UPDATE SET operation_id=excluded.operation_id,file_path=excluded.file_path,before_exists=excluded.before_exists,
            before_sha256=excluded.before_sha256,before_ciphertext=excluded.before_ciphertext,
            after_sha256=excluded.after_sha256,after_ciphertext=excluded.after_ciphertext,write_status='prepared',restore_status='pending',error_message='',updated_at=excluded.updated_at",
            params![entry,operation,instance,path,original.is_some(),store::hash(original.as_deref().unwrap_or("")),
                runtime_provider::encrypt_provider_key(original.as_deref().unwrap_or(""))?,store::hash(&after),
                runtime_provider::encrypt_provider_key(&after)?,json!({"agent":agent,"snapshot":"whole-file-with-hash-conflict-check"}).to_string(),store::now()])?;
        prepared.push((entry, path, before, Some(after)));
    }
    // 不再引用的模型目录也按原备份恢复，不能留下上一个服务商的接管文件。
    for file in &managed {
        let path = store::text(file,"file_path");
        if !prepared.iter().any(|(_,written,_,_)|written==path) {
            let current = read_file(Path::new(path))?;
            let restored = baseline(Path::new(path), &current)?;
            prepared.push((store::text(file,"id").to_string(),path.to_string(),current,restored));
            tx.execute("UPDATE service_managed_files SET restore_status='restored',error_message='',updated_at=?2 WHERE id=?1",
                params![store::text(file,"id"),store::now()])?;
        }
    }
    let write = |c: &rusqlite::Connection| {
        for (entry, path, before, after) in &prepared {
            if read_file(Path::new(path))? != *before {
                return Err(store::fail("准备接管期间客户端文件已发生变化"));
            }
            if before != after {
                if let Some(after) = after {
                    claude_desktop::atomic_write(Path::new(path), after.as_bytes())?;
                } else if before.is_some() {
                    std::fs::remove_file(path)?;
                }
            }
            c.execute(
                "UPDATE service_managed_files SET write_status='written',updated_at=?2 WHERE id=?1",
                params![entry, store::now()],
            )?;
        }
        if store::config(&c, provider)?["revision"] != config["revision"] || !store::active(paths)?
        {
            return Err(store::fail("写入期间运行模式或服务商配置已变化"));
        }
        let applied_hash = store::hash(
            &prepared
                .iter()
                .map(|(_, path, _, after)| format!("{path}:{}", store::hash(after.as_deref().unwrap_or(""))))
                .collect::<Vec<_>>()
                .join("\n"),
        );
        c.execute("UPDATE service_agent_instances SET status='active',sync_status='synced',applied_revision=?2,
            last_synced_at=?3,last_error='',updated_at=?3,applied_hash=?4 WHERE id=?1",params![instance,config["revision"].as_i64(),store::now(),applied_hash])?;
        // 已成功切换目录时，旧目录的暂停记录不能在下一次启用时再次接管。
        c.execute("UPDATE service_agent_instances SET provider_id=NULL,model_id=NULL,last_error=''
            WHERE agent_type=?1 AND id<>?2 AND status='detached' AND provider_id IS NOT NULL
            AND config_path NOT LIKE 'internal:%' AND config_path NOT LIKE 'test:%'",
            params![agent,instance])?;
        Ok::<_, ManagerError>(())
    };
    if refresh.is_some() {
        // 文件与后台路由在同一事务内切换，Token 行不变；失败时还原本轮已写内容和数据库。
        if let Err(error) = write(&tx) {
            let mut failures = Vec::new();
            for (_, path, before, after) in prepared.iter().rev() {
                if read_file(Path::new(path))? == *after && before != after {
                    let restored = if let Some(before) = before {
                        claude_desktop::atomic_write(Path::new(path),before.as_bytes())
                    } else { std::fs::remove_file(path).map_err(ManagerError::from) };
                    if let Err(error) = restored { failures.push(error.to_string()); }
                }
            }
            return Err(store::fail(format!("同步配置失败：{error}{}", if failures.is_empty(){String::new()}else{format!("；恢复失败：{}",failures.join("；"))})));
        }
        tx.commit()?;
        return Ok(json!({"instanceId":instance,"baseUrl":base_url}));
    }
    tx.commit()?;
    let result = write(&c);
    if let Err(error) = result {
        let restore = detach(paths, &instance);
        return Err(store::fail(format!(
            "接管失败：{error}；恢复结果：{}",
            restore
                .err()
                .map(|e| e.to_string())
                .unwrap_or_else(|| "已恢复".into())
        )));
    }
    Ok(json!({"instanceId":instance,"baseUrl":base_url}))
}

// 以接管前后快照确定撤回范围；客户端后续修改过的值保留，不再按整文件哈希拒绝恢复。
fn restoration_changes(before: Option<&Value>, after: Option<&Value>, current: Option<&Value>) -> Vec<Vec<String>> {
    if before == after {
        return Vec::new();
    }
    if current == after && !(before.is_some_and(Value::is_object) && after.is_some_and(Value::is_object)) {
        return vec![Vec::new()];
    }
    let Some(after) = after.and_then(Value::as_object) else { return Vec::new() };
    let Some(current) = current.and_then(Value::as_object) else { return Vec::new() };
    if before.is_some_and(|value| !value.is_object()) {
        return Vec::new();
    }
    let before = before.and_then(Value::as_object);
    let keys = after.keys().chain(before.into_iter().flat_map(|map| map.keys()))
        .collect::<std::collections::BTreeSet<_>>();
    let mut changes = Vec::new();
    for key in keys {
        for mut path in restoration_changes(before.and_then(|map| map.get(key)), after.get(key), current.get(key)) {
            path.insert(0, key.clone());
            changes.push(path);
        }
    }
    changes
}

fn clean_codex_named_catalogs(
    directory: &Path,
    content: &mut String,
    files: &mut Vec<(PathBuf, String)>,
    originals: &mut HashMap<PathBuf, Option<String>>,
    baseline: &impl Fn(&Path, &Option<String>) -> Result<Option<String>, ManagerError>,
) -> Result<(), ManagerError> {
    let managed_reference = |table: &mut dyn toml_edit::TableLike| {
        let owned = table.get("model_catalog_json").and_then(|item| item.as_str())
            .is_some_and(|location| {
                let path = directory.join(location);
                [".ai_manager_service_models.json", codex_models::CATALOG_FILE]
                    .iter().any(|name| {
                        path.file_name().is_some_and(|file| file == *name)
                            && normalized(&path).ok().zip(normalized(&directory.join(name)).ok())
                                .is_some_and(|(path, expected)| path == expected)
                    })
            });
        owned && table.remove("model_catalog_json").is_some()
    };
    let mut doc: toml_edit::DocumentMut = content.parse()
        .map_err(|_| store::fail("Codex config.toml 格式无效"))?;
    let mut changed = false;
    if let Some(profiles) = doc.get_mut("profiles").and_then(|item| item.as_table_like_mut()) {
        for (_, profile) in profiles.iter_mut() {
            if let Some(table) = profile.as_table_like_mut() {
                changed |= managed_reference(table);
            }
        }
    }
    if changed {
        *content = doc.to_string();
    }
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    for entry in entries {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().ends_with(".config.toml")
            || !entry.file_type()?.is_file()
        {
            continue;
        }
        let path = entry.path();
        let before = read_file(&path)?;
        let Some(original) = baseline(&path, &before)? else { continue };
        let Ok(mut profile) = original.parse::<toml_edit::DocumentMut>() else { continue };
        if managed_reference(profile.as_table_mut()) {
            originals.insert(path.clone(), before);
            files.push((path, profile.to_string()));
        }
    }
    Ok(())
}

fn restored_content(path: &Path, before: Option<&str>, after: &str, current: Option<&str>) -> Result<Option<String>, ManagerError> {
    if current == before {
        return Ok(current.map(str::to_owned));
    }
    if current == Some(after) {
        return Ok(before.map(str::to_owned));
    }
    // 文件已被外部删除，不重新创建旧配置。
    let Some(current) = current else { return Ok(None) };
    if path.extension().is_some_and(|extension| extension == "toml") {
        let parse = |text: &str| text.parse::<toml_edit::DocumentMut>()
            .map_err(|_| store::fail("配置不是有效 TOML，请修复语法后重试恢复"));
        let before_doc = parse(before.unwrap_or(""))?;
        let after_doc = parse(after)?;
        let mut current_doc = parse(current)?;
        let value = |doc: &toml_edit::DocumentMut| toml_edit::de::from_document::<Value>(doc.clone())
            .map_err(|_| store::fail("无法读取 TOML 配置字段"));
        let changes = restoration_changes(Some(&value(&before_doc)?), Some(&value(&after_doc)?), Some(&value(&current_doc)?));
        if changes.is_empty() {
            return Ok(Some(current.to_string()));
        }
        for path in changes {
            let mut original = Some(before_doc.as_item());
            for key in &path {
                original = original.and_then(|item| item.get(key));
            }
            if path.is_empty() {
                return Ok(before.map(str::to_owned));
            }
            let mut parent = current_doc.as_item_mut();
            for key in &path[..path.len() - 1] {
                parent = &mut parent[key];
            }
            let key = path.last().unwrap();
            if let Some(original) = original {
                parent[key] = original.clone();
            } else {
                parent.as_table_like_mut().unwrap().remove(key);
            }
        }
        return Ok(if before.is_none() && current_doc.as_table().is_empty() {
            None
        } else {
            Some(current_doc.to_string())
        });
    }
    let mut current_value: Value = serde_json::from_str(current)?;
    let before_value: Value = serde_json::from_str(before.unwrap_or("{}"))?;
    let after_value: Value = serde_json::from_str(after)?;
    let changes = restoration_changes(Some(&before_value), Some(&after_value), Some(&current_value));
    if changes.is_empty() {
        return Ok(Some(current.to_string()));
    }
    for path in changes {
        if path.is_empty() {
            return Ok(before.map(str::to_owned));
        }
        let mut original = Some(&before_value);
        let mut parent = &mut current_value;
        for key in &path[..path.len() - 1] {
            original = original.and_then(|value| value.get(key));
            parent = &mut parent[key];
        }
        let key = path.last().unwrap();
        if let Some(value) = original.and_then(|value| value.get(key)) {
            parent[key] = value.clone();
        } else {
            parent.as_object_mut().unwrap().remove(key);
        }
    }
    Ok(if before.is_none() && current_value.as_object().is_some_and(|map| map.is_empty()) {
        None
    } else {
        Some(format!("{}\n", serde_json::to_string_pretty(&current_value)?))
    })
}

pub(crate) fn detach(paths: &AppPaths, instance: &str) -> Result<(), ManagerError> {
    detach_instance(paths, instance, false)
}

fn detach_instance(paths: &AppPaths, instance: &str, remember: bool) -> Result<(), ManagerError> {
    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // 与网关入站共用写事务，检查在途请求和撤销 Token 之间不能再插入请求。
    if tx.query_row("SELECT EXISTS(SELECT 1 FROM service_gateway_requests WHERE instance_id=?1 AND finished_at IS NULL)",
        [instance],|r|r.get::<_,bool>(0))?{return Err(store::fail("该实例仍有请求进行中，请结束请求后重试"));}
    let files=store::query(&tx,"SELECT * FROM service_managed_files WHERE instance_id=?1 AND restore_status<>'restored' ORDER BY created_at DESC",&[&instance])?;
    let mut conflicts = Vec::new();
    let mut prepared = Vec::new();
    for file in files {
        let path = Path::new(store::text(&file, "file_path"));
        let result = (|| {
            let current = read_file(path)?;
            let before =
                runtime_provider::decrypt_provider_key(store::text(&file, "before_ciphertext"))?;
            let original = if file["before_exists"] == 1 {
                Some(before.as_str())
            } else {
                None
            };
            let after = runtime_provider::decrypt_provider_key(store::text(&file, "after_ciphertext"))?;
            let restored = restored_content(path, original, &after, current.as_deref())?;
            Ok::<_, ManagerError>((current, restored))
        })();
        match result {
            Ok((current, restored)) => {
                prepared.push((file.clone(), current, restored));
            }
            Err(e) => {
                conflicts.push(format!("{}：{e}", path.display()));
                tx.execute("UPDATE service_managed_files SET restore_status='conflict',error_message=?2,updated_at=?3 WHERE id=?1",params![file["id"].as_str(),e.to_string(),store::now()])?;
            }
        }
    }
    // 所有文件先生成恢复方案，确认可恢复后才写入；事务期间网关不能插入新请求。
    if conflicts.is_empty() {
        for (file, current, restored) in prepared {
            let path = Path::new(store::text(&file, "file_path"));
            let result = (|| {
                if read_file(path)? != current {
                    return Err(store::fail("恢复期间配置文件已变化，请重试"));
                }
                if current != restored {
                    if let Some(content) = restored {
                        claude_desktop::atomic_write(path, content.as_bytes())?;
                    } else if current.is_some() {
                        std::fs::remove_file(path)?;
                    }
                }
                Ok::<_, ManagerError>(())
            })();
            if let Err(error) = result {
                conflicts.push(format!("{}：{error}", path.display()));
                tx.execute("UPDATE service_managed_files SET restore_status='conflict',error_message=?2,updated_at=?3 WHERE id=?1",
                    params![file["id"].as_str(), error.to_string(), store::now()])?;
                break;
            }
            tx.execute("UPDATE service_managed_files SET restore_status='restored',error_message='',updated_at=?2 WHERE id=?1",
                params![file["id"].as_str(), store::now()])?;
        }
    }
    if !conflicts.is_empty() {
        tx.execute(
            "UPDATE service_agent_instances SET sync_status=CASE WHEN status='active' THEN sync_status ELSE 'conflict' END,last_error=?2 WHERE id=?1",
            params![instance, conflicts.join("；")],
        )?;
        tx.commit()?;
        return Err(store::fail(conflicts.join("；")));
    }
    // 关闭共享模式只暂停接管。手动解除接管仍然清空选择。
    tx.execute("UPDATE service_agent_instances SET status='detached',sync_status='restored',
        provider_id=CASE WHEN ?3 THEN provider_id END,model_id=CASE WHEN ?3 THEN model_id END,
        last_error='',revision=revision+1,updated_at=?2 WHERE id=?1",params![instance,store::now(),remember])?;
    // 旧版可能留下同一 Agent 的多个目录，关闭其中一个时保留其余目录的访问。
    if let Some(other) = store::query(&tx,"SELECT i.id FROM service_agent_instances i
        WHERE i.agent_type=(SELECT agent_type FROM service_agent_instances WHERE id=?1) AND i.status='active' AND i.sync_status='synced'
        AND i.config_path NOT LIKE 'internal:%' AND i.config_path NOT LIKE 'test:%' AND i.config_path NOT LIKE 'external:%'
        AND NOT EXISTS(SELECT 1 FROM service_gateway_tokens t WHERE t.instance_id=i.id AND t.status='active')
        ORDER BY i.last_synced_at DESC,i.updated_at DESC,i.id LIMIT 1",&[&instance])?.pop() {
        tx.execute("UPDATE service_gateway_tokens SET instance_id=?2 WHERE instance_id=?1 AND status='active'",
            params![instance,store::text(&other,"id")])?;
    }
    tx.execute("UPDATE service_gateway_tokens SET status='revoked',revoked_at=?2 WHERE instance_id=?1 AND status='active'",params![instance,store::now()])?;
    tx.commit()?;
    Ok(())
}

fn resume_paused_agents(paths: &AppPaths) -> Result<(), ManagerError> {
    let c = database::open(paths)?;
    for instance in store::query(&c, "SELECT id,agent_type,agent_version,config_path,provider_id,model_id
        FROM service_agent_instances WHERE status='detached' AND provider_id IS NOT NULL
        AND agent_type IN ('codex','claude','claude-desktop')
        AND config_path NOT LIKE 'internal:%' AND config_path NOT LIKE 'test:%'
        AND config_path NOT LIKE 'external:%'", &[])? {
        let agent = store::text(&instance, "agent_type");
        // 重新读取旧模式留下的文件作为备份，沿用原来的服务商、模型和固定令牌。
        if let Err(error) = apply(paths, &json!([{"id":agent,"version":instance["agent_version"]}]),
            &json!({"agentType":agent,"providerId":instance["provider_id"],"modelId":instance["model_id"],
                "configPath":instance["config_path"]}), Some(&instance)) {
            c.execute("UPDATE service_agent_instances SET last_error=?2 WHERE id=?1",
                params![store::text(&instance,"id"),format!("恢复上次接管失败：{error}")])?;
        }
    }
    Ok(())
}

pub(crate) fn ensure_service_mode(paths: &AppPaths) -> Result<(), ManagerError> {
    store::initialize(paths)?;
    if store::active(paths)? {
        return Ok(());
    }
    let c = database::open(paths)?;
    let has_legacy_data = store::table_exists(&c, "providers")?
        && c.query_row("SELECT EXISTS(SELECT 1 FROM providers)", [], |row| {
            row.get::<_, bool>(0)
        })?;
    drop(c);
    if has_legacy_data {
        // 首次从旧模式升级时自动迁移；失败直接返回错误，阻止在配置缺失状态下进入共享模式。
        store::migrate(paths)?;
    }
    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let next_generation = store::generation(&tx)? + 1;
    let operation = store::id();
    let timestamp = store::now();
    tx.execute(
        "INSERT INTO service_operations(id,operation_type,from_backend,to_backend,generation,status,created_at,completed_at)
         VALUES(?1,'switch','legacy','service',?2,'completed',?3,?3)",
        params![operation, next_generation, timestamp],
    )?;
    tx.execute(
        "INSERT INTO app_metadata(key,value) VALUES(?1,'service')
         ON CONFLICT(key) DO UPDATE SET value='service'",
        [store::MODE_KEY],
    )?;
    tx.execute(
        "INSERT INTO app_metadata(key,value) VALUES(?1,'1')
         ON CONFLICT(key) DO UPDATE SET value=CAST(CAST(value AS INTEGER)+1 AS TEXT)",
        [store::GENERATION_KEY],
    )?;
    tx.commit()?;
    Ok(())
}

pub(crate) fn switch_backend(paths: &AppPaths, backend: &str) -> Result<(), ManagerError> {
    if backend == "legacy" {
        return Err(store::fail("旧版服务商模式已移除，应用固定使用共享服务商模式"));
    }
    if backend != "service" {
        return Err(store::fail("模式无效"));
    }
    store::initialize(paths)?;
    if store::active(paths)? {
        return Ok(());
    }
    let _legacy_gate = store::pause_legacy(paths)?;
    let c = database::open(paths)?;
    let operation = store::id();
    c.execute("INSERT INTO service_operations(id,operation_type,from_backend,to_backend,generation,status,created_at)
        VALUES(?1,'switch','legacy','service',?2,'preparing',?3)",params![operation,store::generation(&c)?+1,store::now()])?;
    c.execute("INSERT INTO app_metadata(key,value) VALUES('service_provider:accepting','0') ON CONFLICT(key) DO UPDATE SET value='0'",[])?;
    let result = (|| {
        if active_requests(paths, None)? {
            return Err(store::fail(
                "仍有网关请求进行中，本次切换已取消，请结束请求后重试",
            ));
        }
        // 每次从旧模式启用时幂等复制，失败时不提交模式；新表中的编辑始终保留。
        store::migrate(paths)?;
        let mut c = database::open(paths)?;
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO app_metadata(key,value) VALUES(?1,'service') ON CONFLICT(key) DO UPDATE SET value=excluded.value",[store::MODE_KEY])?;
        tx.execute("INSERT INTO app_metadata(key,value) VALUES(?1,'1') ON CONFLICT(key) DO UPDATE SET value=CAST(CAST(value AS INTEGER)+1 AS TEXT)",[store::GENERATION_KEY])?;
        tx.execute(
            "UPDATE service_operations SET status='completed',completed_at=?2 WHERE id=?1 AND operation_type='switch'",
            params![operation, store::now()],
        )?;
        tx.commit()?;
        Ok::<_, ManagerError>(())
    })();
    if let Err(error) = &result {
        c.execute("UPDATE service_operations SET status='failed',error_message=?2,completed_at=?3 WHERE id=?1 AND operation_type='switch'",params![operation,error.to_string(),store::now()])?;
    }
    let resumed = if store::active(paths)? {
        resume_paused_agents(paths)
    } else {
        Ok(())
    };
    c.execute(
        "UPDATE app_metadata SET value='1' WHERE key='service_provider:accepting'",
        [],
    )?;
    result.and(resumed)
}

pub(crate) fn recover(paths: &AppPaths) -> Result<(), ManagerError> {
    store::initialize(paths)?;
    store::recover_requests(paths)?;
    let c = database::open(paths)?;
    c.execute("UPDATE service_gateway_tokens SET status='revoked',revoked_at=?1 WHERE instance_id IN
        (SELECT id FROM service_agent_instances WHERE config_path LIKE 'internal:%' OR config_path LIKE 'test:%')",[store::now()])?;
    c.execute("UPDATE service_agent_instances SET status='detached',sync_status='restored' WHERE config_path LIKE 'internal:%' OR config_path LIKE 'test:%'",[])?;
    c.execute("UPDATE service_operations SET status='interrupted',error_message='应用退出导致切换中断',completed_at=?1
        WHERE operation_type='switch' AND completed_at IS NULL",[store::now()])?;
    c.execute(
        "UPDATE app_metadata SET value='1' WHERE key='service_provider:accepting'",
        [],
    )?;
    let service_active = store::active(paths)?;
    for instance in store::query(&c,"SELECT DISTINCT i.id,i.status FROM service_agent_instances i JOIN service_managed_files f ON f.instance_id=i.id
        WHERE (i.status='error' OR f.write_status='prepared') AND f.restore_status<>'restored'",&[])?{
        // 首次接管的选择已提交，恢复文件后可重新生成整个投影。
        let retry = service_active && instance["status"] == "error";
        let _ = detach_instance(paths, store::text(&instance,"id"), retry);
    }
    // 启动后重试已保存但未成功写入的客户端投影，不更换现有令牌。
    for provider in store::query(&c,"SELECT DISTINCT i.provider_id FROM service_agent_instances i
        JOIN service_provider_configs p ON p.id=i.provider_id
        WHERE i.status='active' AND (i.sync_status='pending' OR i.applied_revision<>p.revision)
        AND i.config_path NOT LIKE 'external:%' AND i.config_path NOT LIKE 'internal:%' AND i.config_path NOT LIKE 'test:%'",&[])? {
        let _ = sync_provider(paths,store::text(&provider,"provider_id"));
    }
    if service_active {
        resume_paused_agents(paths)?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) enum InternalAgent {
    Nova,
    Simo,
    Text,
    Plugin,
}

impl InternalAgent {
    pub(crate) fn agent_type(self) -> &'static str {
        match self {
            Self::Nova | Self::Simo | Self::Plugin => "assistant",
            Self::Text => "codex",
        }
    }
}

pub(crate) fn internal_session(
    paths: &AppPaths,
    provider: &str,
    model: &str,
    api: &str,
    client: InternalAgent,
) -> Result<Value, ManagerError> {
    if !store::active(paths)? {
        return Err(store::fail("共享网关未启用"));
    }
    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let agent = client.agent_type();
    let source=store::query(&tx,"SELECT p.name,m.id AS modelId FROM service_provider_configs p
        JOIN service_provider_model_catalog m ON m.provider_id=p.id AND m.upstream_model_id=?2 AND m.enabled=1
        LEFT JOIN service_provider_agent_bindings b ON b.provider_id=p.id AND b.agent_type=?3
        WHERE p.id=?1 AND p.enabled=1 AND p.deleted_at IS NULL AND (?3='assistant' OR b.enabled=1)",
        &[&provider,&model,&agent])?.pop()
        .ok_or_else(||store::fail(if agent == "assistant" {"共享服务商或模型未启用"} else {"服务商、模型不可用或未授权 Codex"}))?;
    if !["responses", "chat", "messages"].contains(&api) {
        return Err(store::fail("入站协议无效"));
    }
    if agent == "assistant" {
        // 助手按共享目录签发回环令牌，服务商停用时与其他会话一并吊销。
        tx.execute("INSERT INTO service_provider_agent_bindings(provider_id,agent_type,enabled,updated_at)
            VALUES(?1,'assistant',1,?2) ON CONFLICT(provider_id,agent_type) DO UPDATE
            SET enabled=1,updated_at=excluded.updated_at WHERE enabled=0", params![provider,store::now()])?;
    }
    let instance = store::id();
    let token = format!("sk-internal-{}{}", store::id(), store::id());
    // 用量的 Session 列取实例名称，网关授权仍按 Agent 类型处理。
    let name = match client {
        InternalAgent::Nova => "NOVA",
        InternalAgent::Simo => "SIMO",
        InternalAgent::Text => "内置文本 Agent",
        InternalAgent::Plugin => "插件 AI",
    };
    tx.execute("INSERT INTO service_agent_instances(id,agent_type,name,config_path,client_protocol,provider_id,model_id,status,sync_status,created_at,updated_at)
        VALUES(?1,?2,?3,?4,?5,?6,?7,'active','synced',?8,?8)",params![instance,agent,name,
            format!("internal:{instance}"),api,provider,source["modelId"].as_str(),store::now()])?;
    tx.execute(
        "INSERT INTO service_gateway_tokens(id,token_hash,token_prefix,instance_id,created_at)
        VALUES(?1,?2,'internal',?3,?4)",
        params![store::id(), store::hash(&token), instance, store::now()],
    )?;
    tx.commit()?;
    Ok(json!({"instanceId":instance,"token":token,"providerName":source["name"]}))
}

pub(crate) fn release_session(paths: &AppPaths, instance: &str) {
    if let Ok(mut c) = database::open(paths) {
        if let Ok(tx) = c.transaction() {
            let _=tx.execute("UPDATE service_gateway_tokens SET status='revoked',revoked_at=?2 WHERE instance_id=?1",params![instance,store::now()]);
            let _=tx.execute("UPDATE service_agent_instances SET status='detached',sync_status='restored' WHERE id=?1",[instance]);
            let _ = tx.commit();
        }
    }
}
