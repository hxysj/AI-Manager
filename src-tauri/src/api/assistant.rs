use crate::api::{llm_proxy::LlmProxy, proxy};
use crate::core::{
    error::ManagerError, paths::AppPaths, settings::AssistantSettings,
};
use serde_json::{json, Value};
use std::{collections::HashMap, path::PathBuf, process::Stdio, sync::Arc};
use tauri::{AppHandle, Emitter, Manager};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin},
    sync::{oneshot, Mutex},
};
use tokio_util::sync::CancellationToken;

mod project_files;
mod tools;
mod skill_library;
mod workspace;
pub(crate) mod images;
pub mod desktop;

type Reply = oneshot::Sender<Result<Value, String>>;
#[derive(Default)]
struct PendingReplies {
    replies: HashMap<String, Reply>,
    closed_error: Option<String>,
}
type Pending = Arc<Mutex<PendingReplies>>;

pub struct AssistantContext {
    pub paths: AppPaths,
    pub workspace_root: PathBuf,
    pub resource_dir: PathBuf,
    pub cli_targets: Value,
    pub settings: AssistantSettings,
    pub local_models: crate::api::local_models::LocalModelService,
}

struct AssistantRuntime {
    child: Child,
    input: Arc<Mutex<ChildStdin>>,
    pending: Pending,
    storage_dir: String,
}

pub(super) struct EditorRequest {
    payload: Value,
    reply: Reply,
}

pub(crate) type BrowserEventHandler = Arc<
    dyn Fn(Value) -> futures_util::future::BoxFuture<'static, ()> + Send + Sync,
>;
pub(crate) type BrowserToolHandler = Arc<
    dyn Fn(Value) -> futures_util::future::BoxFuture<'static, Result<Value, ManagerError>>
        + Send
        + Sync,
>;

#[derive(Clone)]
pub(crate) struct BrowserRuntimeHooks {
    pub storage_dir: PathBuf,
    pub on_event: BrowserEventHandler,
    pub on_tool: BrowserToolHandler,
}

#[derive(Clone)]
pub struct AssistantService {
    browser_hooks: Option<BrowserRuntimeHooks>,
    runtime: Arc<Mutex<Option<AssistantRuntime>>>,
    state: Arc<Mutex<Value>>,
    active: Arc<Mutex<Option<(String, CancellationToken)>>>,
    run_workspace: Arc<Mutex<Option<workspace::Scope>>>,
    editors: Arc<Mutex<HashMap<String, EditorRequest>>>,
    ui_requests: Arc<Mutex<HashMap<String, EditorRequest>>>,
    desktop_thread: Arc<Mutex<(String, String)>>,
}

impl Default for AssistantService {
    fn default() -> Self {
        Self {
            browser_hooks: None,
            runtime: Default::default(),
            state: Arc::new(Mutex::new(json!({
                "status": "idle", "runId": "", "threadId": "", "message": "",
                "text": "", "error": "", "tools": [], "petAction": "", "petMessage": "",
                "enabled": true, "ready": false, "startupError": ""
            }))),
            active: Default::default(),
            run_workspace: Default::default(),
            editors: Default::default(),
            ui_requests: Default::default(),
            desktop_thread: Default::default(),
        }
    }
}

impl AssistantService {
    pub(crate) fn new_browser(hooks: BrowserRuntimeHooks) -> Self {
        Self {
            browser_hooks: Some(hooks),
            ..Default::default()
        }
    }
    pub async fn sync(&self, app: &AppHandle, context: &AssistantContext) -> Result<(), ManagerError> {
        {
            let mut state = self.state.lock().await;
            state["enabled"] = json!(context.settings.enabled);
            state["startupError"] = json!("");
            state["ready"] = json!(false);
        }
        let result = if context.settings.enabled {
            self.rpc(app, context, "threads", json!({})).await.map(|_| ())
        } else {
            self.shutdown().await;
            Ok(())
        };
        {
            let mut state = self.state.lock().await;
            state["ready"] = json!(context.settings.enabled && result.is_ok());
            if let Err(error) = &result {
                state["startupError"] = json!(error.to_string());
            }
            if !context.settings.enabled {
                state["petAction"] = json!("");
                state["petMessage"] = json!("");
            }
        }
        self.emit_state(app).await;
        result
    }

    pub async fn shutdown(&self) {
        if let Some((_, token)) = self.active.lock().await.as_ref() {
            token.cancel();
        }
        if let Some(mut runtime) = self.runtime.lock().await.take() {
            // 关闭输入让 Node 结束会话落盘；退出应用时有界回收本次创建的子进程。
            let _ = runtime.input.lock().await.shutdown().await;
            if tokio::time::timeout(std::time::Duration::from_secs(3), runtime.child.wait()).await.is_err() {
                let _ = runtime.child.kill().await;
                let _ = runtime.child.wait().await;
            }
        }
    }

    pub(crate) async fn rpc(
        &self,
        app: &AppHandle,
        context: &AssistantContext,
        method: &str,
        params: Value,
    ) -> Result<Value, ManagerError> {
        if self.browser_hooks.is_none() && !context.settings.enabled {
            return Err(ManagerError::System("NOVA 已关闭，请在设置 → 功能扩展中启用".into()));
        }
        let target_storage_dir = self
            .browser_hooks
            .as_ref()
            .map(|hooks| hooks.storage_dir.clone())
            .unwrap_or_else(|| PathBuf::from(&context.paths.storage_dir).join("assistant"));
        let target_storage_key = target_storage_dir.to_string_lossy().to_string();
        let mut runtime = self.runtime.lock().await;
        if runtime.as_ref().is_some_and(|previous| previous.storage_dir != target_storage_key)
            && self.active.lock().await.is_some()
        {
            return Err(ManagerError::System("助手正在执行任务，请结束后再切换数据目录".into()));
        }
        let replace = match runtime.as_mut() {
            Some(runtime) => runtime.storage_dir != target_storage_key
                || runtime.child.try_wait()?.is_some(),
            None => true,
        };
        if replace {
            if let Some(mut previous) = runtime.take() {
                let _ = previous.child.kill().await;
                let _ = previous.child.wait().await;
            }
            let development_entry = context.workspace_root.join("src-tauri/node/assistant/agent.mjs");
            let entry = [
                // 开发时从源码资源启动，避免常驻原生模块锁住 Cargo 正在复制的资源。
                if cfg!(debug_assertions) { development_entry.clone() } else { context.resource_dir.join("node/assistant/agent.mjs") },
                context.resource_dir.join("node/assistant/agent.mjs"),
                development_entry,
                std::env::current_exe()?.parent().unwrap_or(std::path::Path::new(""))
                    .join("resources/node/assistant/agent.mjs"),
            ].into_iter().find(|path| path.is_file()).ok_or_else(|| ManagerError::System(
                "NOVA 运行文件缺失，请重新构建或安装应用".into(),
            ))?;
            let mut command = crate::api::translation::node_command(&entry);
            command
                .env_remove("OPENAI_API_KEY").env_remove("ANTHROPIC_API_KEY")
                .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
                .kill_on_drop(true);
            #[cfg(windows)]
            command.creation_flags(0x08000000);
            let mut child = command.spawn().map_err(|error| ManagerError::System(format!(
                "无法启动 NOVA，请安装 Node.js 22.13 或更高版本：{error}",
            )))?;
            let input = Arc::new(Mutex::new(child.stdin.take().unwrap()));
            let pending: Pending = Default::default();
            let output = child.stdout.take().unwrap();
            let errors = child.stderr.take().unwrap();
            // 保留有限的进程错误尾部，启动失败时返回真实原因，不落盘对话或工具内容。
            let errors_task = tauri::async_runtime::spawn(async move {
                let mut lines = BufReader::new(errors).lines();
                let mut tail = String::new();
                while let Ok(Some(line)) = lines.next_line().await {
                    tail.push_str(&line);
                    tail.push('\n');
                    if tail.len() > 8192 {
                        let mut start = tail.len() - 8192;
                        while !tail.is_char_boundary(start) { start += 1; }
                        tail.drain(..start);
                    }
                }
                tail
            });
            let service = self.clone();
            let handle = app.clone();
            let writer = input.clone();
            let replies = pending.clone();
            tauri::async_runtime::spawn(async move {
                let mut lines = BufReader::new(output).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
                    if let Some(id) = message["id"].as_str() {
                        if message["type"] != "tool" {
                            if let Some(reply) = replies.lock().await.replies.remove(id) {
                                let result = if let Some(error) = message["error"].as_str() {
                                    Err(error.to_string())
                                } else {
                                    Ok(message["result"].clone())
                                };
                                let _ = reply.send(result);
                            }
                            continue;
                        }
                    }
                    match message["type"].as_str() {
                        Some("event") => {
                            if let Some(hooks) = &service.browser_hooks {
                                (hooks.on_event)(message["event"].clone()).await;
                            } else {
                                service.publish(&handle, message["event"].clone()).await;
                            }
                        }
                        Some("tool") => {
                            let service = service.clone();
                            let app = handle.clone();
                            let writer = writer.clone();
                            tauri::async_runtime::spawn(async move {
                                let id = message["id"].clone();
                                let result = if let Some(hooks) = &service.browser_hooks {
                                    (hooks.on_tool)(message).await
                                } else {
                                    tools::execute(&service, &app, &message).await
                                };
                                let response = match result {
                                    Ok(result) => json!({"type": "tool-result", "id": id, "result": result}),
                                    Err(error) => json!({"type": "tool-result", "id": id, "error": error.to_string()}),
                                };
                                let _ = write_message(&writer, &response).await;
                            });
                        }
                        _ => {}
                    }
                }
                let details = errors_task.await.unwrap_or_default();
                let error = if details.trim().is_empty() {
                    "NOVA 进程已退出，请重试".to_string()
                } else {
                    format!("NOVA 进程已退出：\n{}", details.trim())
                };
                let mut pending = replies.lock().await;
                pending.closed_error = Some(error.clone());
                for (_, reply) in pending.replies.drain() {
                    let _ = reply.send(Err(error.clone()));
                }
            });
            let next = AssistantRuntime {
                child, input, pending, storage_dir: target_storage_key,
            };
            let profile = if self.browser_hooks.is_some() { "browser" } else { "desktop" };
            let initialized = request_on(&next.input, &next.pending, "initialize", json!({
                "storageDir": target_storage_dir,
                "profile": profile
            })).await;
            if let Err(error) = initialized {
                return Err(error);
            }
            *runtime = Some(next);
        }
        let connection = runtime.as_ref().unwrap();
        let input = connection.input.clone();
        let pending = connection.pending.clone();
        drop(runtime);
        // 释放运行时锁后再等待模型，取消、历史查询和工具回包可并行处理。
        request_on(&input, &pending, method, params).await
    }

    pub async fn dispatch(
        &self,
        app: AppHandle,
        context: AssistantContext,
        action: &str,
        payload: Value,
    ) -> Result<Value, ManagerError> {
        match action {
            "state" => Ok(self.state.lock().await.clone()),
            "register-model" => {
                use crate::core::{database, service_provider_store as store};
                let model = payload["model"].as_str().unwrap_or("").trim();
                let target = payload["targetId"].as_str().unwrap_or("");
                if target.is_empty() || target == "local" || model.is_empty() || model.chars().count() > 200
                    || model.chars().any(char::is_whitespace)
                {
                    return Err(ManagerError::System("请输入有效的自定义模型标识".into()));
                }
                if store::active(&context.paths)? {
                    let mut connection = database::open(&context.paths)?;
                    let transaction = connection.transaction()?;
                    let provider_id = store::source_provider_id(&transaction, target)?;
                    let provider = store::config(&transaction, &provider_id)?;
                    if provider["enabled"] != 1 || !provider["deletedAt"].is_null() {
                        return Err(ManagerError::System("服务商已停用或移除".into()));
                    }
                    // 回车确认的新模型进入共享目录，原有的模型启用状态继续生效。
                    let id = store::save_model(&transaction, &provider_id, &json!(model))?;
                    let enabled: i64 = transaction.query_row(
                        "SELECT enabled FROM service_provider_models WHERE id=?1",
                        [&id],
                        |row| row.get(0),
                    )?;
                    if enabled != 1 {
                        return Err(ManagerError::System("所选模型已在目录中停用".into()));
                    }
                    transaction.commit()?;
                }
                Ok(json!({"model":model}))
            }
            "reasoning-options" => proxy::assistant_reasoning(
                &context.paths,
                payload["targetId"].as_str().unwrap_or(""),
                payload["model"].as_str().unwrap_or(""),
            ),
            "workspace-list" | "workspace-preview" => {
                let operation = action.strip_prefix("workspace-").unwrap().to_owned();
                tauri::async_runtime::spawn_blocking(move || {
                    let scope = workspace::scope(&context.paths, payload["workspaceId"].as_str())?;
                    workspace::execute(&scope, &operation, &payload)
                })
                    .await.map_err(|cause| ManagerError::System(cause.to_string()))?
            }
            "workspace-replace-selection" => {
                tauri::async_runtime::spawn_blocking(move || {
                    let scope = workspace::scope(&context.paths, payload["workspaceId"].as_str())?;
                    workspace::replace_selection(&scope, &payload)
                }).await.map_err(|cause| ManagerError::System(cause.to_string()))?
            }
            "workspace-entry" => {
                tauri::async_runtime::spawn_blocking(move || {
                    let id = payload["workspaceId"].as_str()
                        .ok_or_else(|| ManagerError::System("缺少工作区标识".into()))?;
                    let operation = payload["operation"].as_str().unwrap_or("");
                    if !matches!(operation, "create" | "mkdir" | "move" | "delete") {
                        return Err(ManagerError::System("不支持的文件操作".into()));
                    }
                    let scope = workspace::scope(&context.paths, Some(id))?;
                    workspace::execute(&scope, operation, &payload)
                }).await.map_err(|cause| ManagerError::System(cause.to_string()))?
            }
            "workspace-rewrite" | "workspace-ask" => {
                let ask = action == "workspace-ask";
                let text = payload["text"].as_str()
                    .filter(|text| !text.trim().is_empty() && text.chars().count() <= 12_000)
                    .ok_or_else(|| ManagerError::System("请选择 12000 字以内的文本".into()))?;
                let instruction = payload[if ask { "question" } else { "instruction" }].as_str().map(str::trim)
                    .filter(|text| !text.is_empty() && text.chars().count() <= 2_000)
                    .ok_or_else(|| ManagerError::System(
                        if ask { "请输入 2000 字以内的问题" } else { "请输入 2000 字以内的改写要求" }.into()
                    ))?;
                if !context.settings.enabled || context.settings.target_id.is_empty() || context.settings.model.is_empty() {
                    return Err(ManagerError::System("请启用 NOVA 并选择模型".into()));
                }
                let target = proxy::prepare_assistant_target(
                    &context.paths, &context.cli_targets, &context.settings, &context.local_models,
                ).await?;
                let api = target.info["api"].clone();
                let proxy = LlmProxy::start_assistant(context.paths.clone(), target).await?;
                let mut params = json!({
                    "text": text, "instruction": instruction,
                    "format": payload["format"].as_str().unwrap_or("").chars().take(24).collect::<String>(),
                    "model": context.settings.model, "baseURL": proxy.base_url, "token": proxy.token, "api": api,
                });
                if ask {
                    // 仅转发当前预览的选区和有长度上限的邻近内容。
                    let before: Vec<_> = payload["before"].as_str().unwrap_or("").chars().rev().take(2_000).collect();
                    params["before"] = json!(before.into_iter().rev().collect::<String>());
                    params["after"] = json!(payload["after"].as_str().unwrap_or("").chars().take(2_000).collect::<String>());
                    params["startLine"] = json!(payload["startLine"].as_u64().unwrap_or(1));
                    params["endLine"] = json!(payload["endLine"].as_u64().unwrap_or(1));
                }
                self.rpc(&app, &context, if ask { "ask" } else { "rewrite" }, params).await
            }
            "workspace-attach" => {
                tauri::async_runtime::spawn_blocking(move || {
                    let scope = workspace::scope(&context.paths, payload["workspaceId"].as_str())?;
                    workspace::attach(&scope, &payload)
                }).await.map_err(|cause| ManagerError::System(cause.to_string()))?
            }
            "workspace-catalog" | "workspace-add" | "workspace-edit" | "workspace-select" | "workspace-remove"
            | "workspace-recategorize" | "workspace-category-add" | "workspace-category-rename" | "workspace-category-remove" => {
                let action = action.to_owned();
                let notify = action != "workspace-catalog";
                let result = tauri::async_runtime::spawn_blocking(move || workspace::manage(&context.paths, &action, &payload))
                    .await.map_err(|cause| ManagerError::System(cause.to_string()))??;
                if notify {
                    let _ = app.emit("state:changed", json!({"assistantWorkspaces":result}));
                }
                Ok(result)
            }
            "ui-pending" | "ui-claim" | "ui-result" =>
                tools::ui::dispatch(self, action, payload).await,
            "editor-pending" => Ok(json!(self.editors.lock().await.values()
                .map(|request| request.payload.clone()).collect::<Vec<_>>())),
            "editor-result" => {
                let id = payload["id"].as_str().unwrap_or("");
                if let Some(request) = self.editors.lock().await.remove(id) {
                    let result = if let Some(error) = payload["error"].as_str() {
                        Err(error.to_string())
                    } else {
                        Ok(payload["result"].clone())
                    };
                    let _ = request.reply.send(result);
                }
                Ok(json!(true))
            }
            "editor-claim" => {
                let active = self.active.lock().await;
                let allowed = active.as_ref().is_some_and(|(id, token)| {
                    payload["runId"] == *id && !token.is_cancelled()
                });
                let mut editors = self.editors.lock().await;
                let request = editors.get_mut(payload["id"].as_str().unwrap_or(""));
                if allowed {
                    if let Some(request) = request {
                        if request.payload["claimed"] != true {
                            request.payload["claimed"] = json!(true);
                            return Ok(json!(true));
                        }
                    }
                }
                Ok(json!(false))
            }
            "catalog" => {
                let snapshot = app.state::<crate::core::state::AppState>().state_snapshot().await;
                let catalog = snapshot.get("assistantCatalog").filter(|catalog| catalog.is_object()).unwrap_or(&snapshot);
                Ok(json!({
                    "tools": tools::catalog(),
                    "providers": catalog["providers"].as_array().map(|items| items.iter().map(|item| json!({"id": item["id"], "name": item["name"], "cli": item["cli"], "enabled": item["enabled"], "serviceManaged": item["serviceManaged"], "runtimeConfig": {"mainModel": item["runtimeConfig"]["mainModel"]}})).collect::<Vec<_>>()).unwrap_or_default(),
                    "codexAccounts": catalog["codexAccounts"].as_array().map(|items| items.iter().map(|item| json!({"id": item["id"], "email": item["email"], "accountId": item["accountId"], "disabled": item["disabled"], "modelNames": item["modelNames"]})).collect::<Vec<_>>()).unwrap_or_default(),
                    "runtimeModels": catalog["runtimeModels"],
                    "softwareSkills": skill_library::software_catalog(&snapshot),
                    "builtinSkills": skill_library::builtin_catalog(&context)?,
                }))
            }
            "skill-import" | "skill-save" | "skill-read" | "skill-folder" => {
                let action = action.to_owned();
                tauri::async_runtime::spawn_blocking(move || {
                    let id = payload["id"].as_str().unwrap_or("");
                    match action.as_str() {
                        "skill-import" => {
                            let path = payload["path"].as_str().unwrap_or("");
                            skill_library::import(&context, std::path::Path::new(path))
                        }
                        "skill-save" => skill_library::save(&context, &payload),
                        "skill-read" => skill_library::read(&context, &Value::Null, "managed", id, &payload),
                        _ => Ok(json!({"path":skill_library::reveal(&context, id)?})),
                    }
                }).await.map_err(|cause| ManagerError::System(cause.to_string()))?
            }
            "bootstrap" => {
                let snapshot = app.state::<crate::core::state::AppState>().state_snapshot().await;
                let software_skills = skill_library::software_catalog(&snapshot);
                let builtin_skills = skill_library::builtin_catalog(&context)?;
                let workspaces = workspace::manage(&context.paths, "workspace-catalog", &Value::Null)?;
                if !context.settings.enabled {
                    return Ok(json!({"threads": {"threads": [], "hasMore": false},
                        "state": self.state.lock().await.clone(), "settings": context.settings,
                        "softwareSkills":software_skills,"builtinSkills":builtin_skills,"assistantWorkspaces":workspaces,
                        "tools":tools::catalog()}));
                }
                let threads = self.rpc(&app, &context, "threads", json!({})).await?;
                Ok(json!({"threads": threads, "state": self.state.lock().await.clone(),
                    "settings": context.settings, "softwareSkills":software_skills,
                    "builtinSkills":builtin_skills,"assistantWorkspaces":workspaces,"tools":tools::catalog()}))
            }
            "public-memory" | "save-public-memory" | "context" => {
                let mut params = payload;
                if action == "context" {
                    validate_thread_id(&params)?;
                    params["settings"] = json!(context.settings);
                }
                self.rpc(&app, &context, action, params).await
            }
            "threads" | "create-thread" | "messages" | "delete-thread" => {
                if matches!(action, "messages" | "delete-thread") {
                    validate_thread_id(&payload)?;
                }
                if action == "delete-thread" {
                    let state = self.state.lock().await;
                    if is_running(&state) && state["threadId"] == payload["threadId"] {
                        return Err(ManagerError::System("请先停止当前会话的任务".into()));
                    }
                    drop(state);
                    let mut thread = self.desktop_thread.lock().await;
                    if payload["threadId"] == thread.1 {
                        thread.1.clear();
                    }
                }
                self.rpc(&app, &context, action, payload).await
            }
            "send" | "desktop-send" | "compress" => {
                let desktop = action == "desktop-send";
                let compress = action == "compress";
                if !context.settings.enabled {
                    return Err(ManagerError::System("NOVA 已关闭，请在设置 → 功能扩展中启用".into()));
                }
                if compress || (!desktop && !payload["threadId"].is_null()) {
                    validate_thread_id(&payload)?;
                }
                let message = payload["message"].as_str().unwrap_or("").trim().to_string();
                let images = if compress { Vec::new() } else { images::validate(&payload["images"])? };
                if !compress && ((message.is_empty() && images.is_empty()) || message.chars().count() > 30_000) {
                    return Err(ManagerError::System("请输入消息或粘贴图片，文字最多 30000 个字符".into()));
                }
                if context.settings.target_id == "local" && !images.is_empty() {
                    return Err(ManagerError::System("当前本地助手模型仅支持文本，请移除图片后重试".into()));
                }
                if context.settings.target_id.is_empty() || context.settings.model.is_empty() {
                    return Err(ManagerError::System("请先选择模型来源和模型".into()));
                }
                let mut active = self.active.lock().await;
                if active.is_some() {
                    return Err(ManagerError::System("已有任务正在执行，请先停止或等待完成".into()));
                }
                let reply_at_pet = if desktop {
                    app.state::<crate::core::state::AppState>().show_assistant_reply(&app, true).await?
                } else { false };
                let mut selected_skills = Vec::new();
                if !compress {
                    let references = skill_references(&payload)?;
                    let snapshot = if references.iter().any(|(source, _)| *source == "software") {
                        app.state::<crate::core::state::AppState>().state_snapshot().await
                    } else {
                        Value::Null
                    };
                    for (source, id) in references {
                        let mut skill = skill_library::read(&context, &snapshot, source, id, &Value::Null)?;
                        skill["source"] = json!(source);
                        selected_skills.push(skill);
                    }
                }
                let run_id = uuid::Uuid::new_v4().to_string();
                let cancel = CancellationToken::new();
                let workspace_enabled = !compress
                    && !context.settings.disabled_tools.iter().any(|id| id == "assistant_workspace_files");
                let workspace_mode = !compress && !desktop && payload["workspaceMode"] == true;
                let regenerate = !desktop && !compress && !payload["threadId"].is_null() && payload["regenerate"] == true;
                let workspace = (workspace_enabled || workspace_mode).then(|| workspace::scope(
                    &context.paths, payload["workspaceId"].as_str(),
                )).transpose()?;
                let workspace_name = workspace.as_ref().map(|scope| scope.name.clone());
                *self.run_workspace.lock().await = workspace.clone();
                *active = Some((run_id.clone(), cancel.clone()));
                drop(active);
                // 首条有效消息通过校验后才创建会话，并在发送回包中返回正式记录。
                let created_thread = if !desktop && !compress && payload["threadId"].is_null() {
                    let workspace_id = workspace.as_ref().filter(|_| workspace_mode).map(|scope| &scope.id);
                    match self.rpc(&app, &context, "create-thread", json!({"message": message, "workspaceId": workspace_id})).await {
                        Ok(thread) => thread,
                        Err(error) => {
                            *self.active.lock().await = None;
                            *self.run_workspace.lock().await = None;
                            return Err(error);
                        }
                    }
                } else { Value::Null };
                let thread_id = if created_thread.is_null() { payload["threadId"].clone() } else { created_thread["id"].clone() };
                {
                    let mut state = self.state.lock().await;
                    state["status"] = json!("thinking");
                    state["runId"] = json!(run_id);
                    state["threadId"] = thread_id.clone();
                    state["message"] = json!(message);
                    state["images"] = json!(images);
                    state["modelSwitch"] = Value::Null;
                    state["text"] = json!("");
                    state["error"] = json!("");
                    state["finishedAt"] = json!(0);
                    state["tools"] = json!([]);
                    state["surface"] = json!(if desktop { "desktop" } else { "panel" });
                    state["replyAtPet"] = json!(reply_at_pet);
                    state["operation"] = json!(if compress { "compress" } else { "chat" });
                    state["contextPhase"] = json!("");
                    state["workspaceNotice"] = json!("");
                    state["workspaceMode"] = json!(workspace_mode);
                }
                self.emit_state(&app).await;
                let service = self.clone();
                let mut response = self.state.lock().await.clone();
                if !created_thread.is_null() { response["createdThread"] = created_thread; }
                tauri::async_runtime::spawn(async move {
                    let result = async {
                        // 桌面对话复用同一会话；先返回任务，再在后台建会话，输入框可继续编辑。
                        let thread_id = if desktop {
                            let mut thread = service.desktop_thread.lock().await;
                            if thread.0 != context.paths.storage_dir || thread.1.is_empty() {
                                let created = service.rpc(&app, &context, "create-thread", json!({})).await?;
                                *thread = (context.paths.storage_dir.clone(), created["id"].as_str().unwrap_or("").to_string());
                            }
                            let id = json!(thread.1);
                            service.state.lock().await["threadId"] = id.clone();
                            drop(thread);
                            service.emit_state(&app).await;
                            id
                        } else { thread_id };
                        let target = match futures_util::future::select(
                            Box::pin(cancel.cancelled()),
                            Box::pin(proxy::prepare_assistant_target(&context.paths, &context.cli_targets, &context.settings, &context.local_models)),
                        ).await {
                            futures_util::future::Either::Left(_) => return Ok(json!({"cancelled":true})),
                            futures_util::future::Either::Right((result, _)) => result?,
                        };
                        let api = target.info["api"].clone();
                        let provider_name = if context.settings.target_id == "local" {
                            json!("本地模型")
                        } else {
                            target.info["providerName"].clone()
                        };
                        let mut settings = context.settings.clone();
                        if settings.target_id == "local" {
                            settings.context_window = settings.context_window.min(target.info["contextWindow"].as_u64().unwrap());
                        }
                        if cancel.is_cancelled() {
                            return Ok(json!({"cancelled": true}));
                        }
                        let workspace_evidence = if let Some(scope) = workspace.filter(|_| !message.is_empty()) {
                            match futures_util::future::select(
                                Box::pin(cancel.cancelled()),
                                Box::pin(service.workspace_index(&app, &context, scope, &message)),
                            ).await {
                                futures_util::future::Either::Left(_) => return Ok(json!({"cancelled":true})),
                                futures_util::future::Either::Right((Ok(index), _)) => index["evidence"].clone(),
                                futures_util::future::Either::Right((Err(cause), _)) => {
                                    service.state.lock().await["workspaceNotice"] = json!(cause.to_string());
                                    Value::Null
                                }
                            }
                        } else { Value::Null };
                        if cancel.is_cancelled() {
                            return Ok(json!({"cancelled":true}));
                        }
                        let proxy = LlmProxy::start_assistant(context.paths.clone(), target).await?;
                        service.rpc(&app, &context, if compress { "compress" } else { "run" }, json!({
                            "runId": run_id, "threadId": thread_id, "message": message, "images": images,
                            "targetId": context.settings.target_id, "model": context.settings.model,
                            "providerName": provider_name,
                            "baseURL": proxy.base_url, "token": proxy.token, "api": api,
                            "surface": if desktop { "desktop" } else { "panel" },
                            "workspaceAvailable": workspace_enabled,
                            "workspaceMode": workspace_mode,
                            "regenerate": regenerate,
                            "workspaceName": workspace_name,
                            "selectedSkills": selected_skills,
                            "workspaceEvidence": workspace_evidence,
                            "settings": settings
                        })).await
                    }.await;
                    {
                        let mut state = service.state.lock().await;
                        match result {
                            _ if cancel.is_cancelled() => state["status"] = json!("cancelled"),
                            Ok(result) if result["cancelled"] == true => state["status"] = json!("cancelled"),
                            Ok(result) => {
                                state["status"] = json!("completed");
                                if let Some(text) = result["text"].as_str() {
                                    state["text"] = json!(text);
                                }
                            }
                            Err(error) => {
                                state["status"] = json!("failed");
                                state["error"] = json!(error.to_string());
                            }
                        }
                    }
                    service.state.lock().await["finishedAt"] = json!(std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64);
                    let mut active = service.active.lock().await;
                    *service.run_workspace.lock().await = None;
                    *active = None;
                    drop(active);
                    service.emit_state(&app).await;
                });
                Ok(response)
            }
            "cancel" => {
                let active = self.active.lock().await;
                let run_id = if let Some((id, token)) = active.as_ref() {
                    if payload["runId"].as_str().is_some_and(|expected| expected != id) {
                        return Err(ManagerError::System("任务已更新，请刷新后重试".into()));
                    }
                    token.cancel();
                    id.clone()
                } else {
                    return Ok(self.state.lock().await.clone());
                };
                drop(active);
                {
                    let mut state = self.state.lock().await;
                    if state["runId"] == run_id && is_running(&state) {
                        state["status"] = json!("cancelling");
                    }
                }
                self.emit_state(&app).await;
                self.rpc(&app, &context, "cancel", json!({"runId": run_id})).await?;
                Ok(self.state.lock().await.clone())
            }
            _ => Err(ManagerError::System("未知助手操作".into())),
        }
    }

    async fn workspace_index(&self, app: &AppHandle, context: &AssistantContext, scope: workspace::Scope, query: &str) -> Result<Value, ManagerError> {
        let workspace_id = scope.id.clone();
        let mut snapshot = tauri::async_runtime::spawn_blocking(move || workspace::snapshot(&scope))
            .await.map_err(|cause| ManagerError::System(cause.to_string()))??;
        snapshot["workspaceId"] = json!(workspace_id);
        snapshot["query"] = json!(query.chars().take(600).collect::<String>());
        snapshot["storageDir"] = json!(context.paths.storage_dir);
        let packaged = context.resource_dir.join("assets/workspace-embedding");
        let development = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/workspace-embedding");
        snapshot["modelDirectory"] = json!(if cfg!(debug_assertions) && development.is_dir() {
            development
        } else {
            packaged
        });
        self.rpc(app, context, "workspace-index", snapshot).await
    }

    async fn publish(&self, app: &AppHandle, event: Value) {
        let mut state = self.state.lock().await;
        if event["runId"] != state["runId"] || !is_running(&state) {
            return;
        }
        match event["type"].as_str() {
            Some("context") => {
                state["contextPhase"] = event["phase"].clone();
            }
            Some("model-switch") => {
                state["modelSwitch"] = event["modelSwitch"].clone();
            }
            Some("text-delta") => {
                let text = state["text"].as_str().unwrap_or("").to_string()
                    + event["text"].as_str().unwrap_or("");
                state["text"] = json!(text);
                if state["status"] != "cancelling" {
                    state["status"] = json!("replying");
                }
                drop(state);
                let _ = app.emit("assistant:event", event);
                return;
            }
            Some("tool-start") => {
                if state["status"] != "cancelling" {
                    state["status"] = json!("working");
                }
                let mut tool = event.clone();
                tool["status"] = json!("running");
                state["tools"].as_array_mut().unwrap().push(tool);
            }
            Some("tool-end" | "tool-error") => {
                if let Some(tool) = state["tools"].as_array_mut().unwrap().iter_mut()
                    .find(|tool| tool["id"] == event["id"])
                {
                    tool["status"] = json!(if event["type"] == "tool-error" { "failed" } else { "completed" });
                    tool["output"] = event["output"].clone();
                    tool["error"] = event["error"].clone();
                }
                if state["status"] != "cancelling" {
                    state["status"] = json!("thinking");
                }
            }
            _ => return,
        }
        drop(state);
        self.emit_state(app).await;
    }

    pub(super) async fn emit_state(&self, app: &AppHandle) {
        let _ = app.emit("assistant:event", json!({
            "type": "state", "state": self.state.lock().await.clone()
        }));
    }
}

fn is_running(state: &Value) -> bool {
    matches!(state["status"].as_str(), Some("thinking" | "working" | "replying" | "cancelling"))
}

pub(crate) fn validate_thread_id(payload: &Value) -> Result<(), ManagerError> {
    uuid::Uuid::parse_str(payload["threadId"].as_str().unwrap_or(""))
        .map_err(|_| ManagerError::System("会话标识无效".into()))?;
    Ok(())
}

// 保留引用顺序，旧版调用中的单个 Skill 标识也走同一读取流程。
fn skill_references(payload: &Value) -> Result<Vec<(&str, &str)>, ManagerError> {
    if let Some(value) = payload.get("skills") {
        let invalid = || ManagerError::System("Skill 引用格式无效".into());
        let mut seen = std::collections::HashSet::new();
        let mut references = Vec::new();
        for item in value.as_array().ok_or_else(invalid)? {
            let source = item["source"].as_str()
                .filter(|source| matches!(*source, "assistant" | "software"))
                .ok_or_else(invalid)?;
            let id = item["id"].as_str()
                .filter(|id| !id.is_empty() && id.len() <= 200)
                .ok_or_else(invalid)?;
            if seen.insert((source, id)) {
                references.push((source, id));
            }
        }
        return Ok(references);
    }
    Ok(if let Some(id) = payload["softwareSkillId"].as_str() {
        vec![("software", id)]
    } else if let Some(id) = payload["skillId"].as_str() {
        vec![("assistant", id)]
    } else {
        Vec::new()
    })
}

async fn write_message(input: &Arc<Mutex<ChildStdin>>, value: &Value) -> Result<(), ManagerError> {
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(b'\n');
    input.lock().await.write_all(&bytes).await?;
    Ok(())
}

async fn request_on(
    input: &Arc<Mutex<ChildStdin>>,
    pending: &Pending,
    method: &str,
    params: Value,
) -> Result<Value, ManagerError> {
    let id = uuid::Uuid::new_v4().to_string();
    let (sender, receiver) = oneshot::channel();
    {
        let mut pending = pending.lock().await;
        if let Some(error) = &pending.closed_error {
            return Err(ManagerError::System(error.clone()));
        }
        pending.replies.insert(id.clone(), sender);
    }
    if let Err(error) = write_message(input, &json!({"id": id, "method": method, "params": params})).await {
        pending.lock().await.replies.remove(&id);
        return Err(error);
    }
    receiver.await.map_err(|_| ManagerError::System("助手连接已关闭".into()))?
        .map_err(ManagerError::System)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn assistant_starts_from_tauri_extended_resource_path() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let root = std::env::temp_dir().join(format!("assistant-startup-{}", uuid::Uuid::new_v4()));
            let entry = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("node/assistant/agent.mjs").canonicalize().unwrap();
            assert!(entry.to_string_lossy().starts_with(r"\\?\"));
            let mut command = crate::api::translation::node_command(&entry);
            command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
                .kill_on_drop(true).creation_flags(0x08000000);
            let mut child = command.spawn().unwrap();
            let mut input = child.stdin.take().unwrap();
            let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
            let request = json!({"id": "startup", "method": "initialize", "params": {"storageDir": root}});
            input.write_all(format!("{request}\n").as_bytes()).await.unwrap();
            let line = tokio::time::timeout(std::time::Duration::from_secs(15), lines.next_line())
                .await.unwrap().unwrap().expect("助手应从真实资源路径启动");
            let response: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(response["result"]["ready"], true, "{response}");
            drop(input);
            assert!(tokio::time::timeout(std::time::Duration::from_secs(5), child.wait())
                .await.unwrap().unwrap().success());
            let resolved = root.canonicalize().unwrap();
            assert_eq!(resolved.parent().unwrap(), std::env::temp_dir().canonicalize().unwrap());
            std::fs::remove_dir_all(resolved).unwrap();
        });
    }
}
