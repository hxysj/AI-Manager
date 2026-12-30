use crate::api::assistant::{self, AssistantService, BrowserRuntimeHooks};
use crate::api::llm_proxy::LlmProxy;
use crate::api::service_provider::InternalAgent;
use crate::core::error::ManagerError;
use futures_util::future::{select, Either};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, Command};
use tokio::sync::{oneshot, watch, Mutex};
use tokio_util::sync::CancellationToken;

fn badges()->&'static std::sync::Mutex<HashMap<String,u64>>{
 static BADGES:OnceLock<std::sync::Mutex<HashMap<String,u64>>>=OnceLock::new();
 BADGES.get_or_init(||std::sync::Mutex::new(HashMap::new()))
}
pub(crate) fn badge_snapshot()->Value{
 let values=badges().lock().unwrap_or_else(|e|e.into_inner());
 json!(values.iter().map(|(id,count)|json!({"pluginId":id,"count":count})).collect::<Vec<_>>())
}
fn set_badge(app:&AppHandle,id:&str,count:u64){
 badges().lock().unwrap_or_else(|e|e.into_inner()).insert(id.into(),count);
 let _=app.emit("plugins:badges",badge_snapshot());
}

type PendingMap = HashMap<u64, oneshot::Sender<Result<Value, String>>>;

struct SidecarHandle {
    version: String,
    command_rel: String,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    pending: Arc<Mutex<PendingMap>>,
    next_id: AtomicU64,
    shutdown_tx: Mutex<Option<oneshot::Sender<()>>>,
    exited_rx: watch::Receiver<bool>,
    browser_assistant: Mutex<Option<AssistantService>>,
    browser_runs: Arc<Mutex<HashMap<String, CancellationToken>>>,
}

fn registry() -> &'static Mutex<HashMap<String, Arc<SidecarHandle>>> {
    static SIDECARS: OnceLock<Mutex<HashMap<String, Arc<SidecarHandle>>>> = OnceLock::new();
    SIDECARS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn sanitize_rel_path(raw: &str) -> Option<PathBuf> {
    let mut clean = PathBuf::new();
    for component in Path::new(raw.trim()).components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if clean.as_os_str().is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn resolve_binary_path(plugin_dir: &Path, command_rel: &str) -> Result<PathBuf, ManagerError> {
    let Some(clean_rel) = sanitize_rel_path(command_rel) else {
        return Err(ManagerError::System("插件后端命令路径无效。".to_string()));
    };
    let bin_root = plugin_dir.join("bin");
    let mut candidate = plugin_dir.join(&clean_rel);
    #[cfg(windows)]
    if !candidate.is_file() && candidate.extension().is_none() {
        let with_exe = candidate.with_extension("exe");
        if with_exe.is_file() {
            candidate = with_exe;
        }
    }
    let (Ok(canon_bin), Ok(canon_exe)) =
        (std::fs::canonicalize(&bin_root), std::fs::canonicalize(&candidate))
    else {
        return Err(ManagerError::System(format!(
            "未找到插件后端程序：{}",
            clean_rel.display()
        )));
    };
    if !canon_exe.starts_with(&canon_bin) || !canon_exe.is_file() {
        return Err(ManagerError::System(
            "插件后端程序必须位于插件包的 bin 目录内。".to_string(),
        ));
    }
    Ok(canon_exe)
}

async fn fail_all_pending(pending: &Arc<Mutex<PendingMap>>, reason: &str) {
    let mut map = pending.lock().await;
    for (_, tx) in map.drain() {
        let _ = tx.send(Err(reason.to_string()));
    }
}

fn backend_paths(root: &Path, id: &str, version: &str) -> (PathBuf, PathBuf) {
    let plugins = super::plugins::plugins_root(root);
    (plugins.join("installed").join(id).join(version), plugins.join("data").join(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backend_uses_plugin_registry_workspace_root() {
        let root = Path::new("test-user-data");
        let (installed, data) = backend_paths(root, "fixture", "0.1.1");
        let plugins = super::super::plugins::plugins_root(root);
        assert_eq!(installed, plugins.join("installed/fixture/0.1.1"));
        assert_eq!(data, plugins.join("data/fixture"));
    }
}

async fn ensure_process(
    app: &AppHandle,
    user_data_path: &Path,
    plugin_id: &str,
    version: &str,
    command_rel: &str,
    allow_notifications: bool,
) -> Result<Arc<SidecarHandle>, ManagerError> {
    // 同一插件的并发首请求必须共享同一个进程。
    static START: Mutex<()> = Mutex::const_new(());
    let _start = START.lock().await;
    {
        let map = registry().lock().await;
        if let Some(existing) = map.get(plugin_id) {
            if existing.version == version && existing.command_rel == command_rel {
                return Ok(existing.clone());
            }
        }
    }

    stop(plugin_id).await;

    let (plugin_dir, data_dir) = backend_paths(user_data_path, plugin_id, version);
    let binary_path = resolve_binary_path(&plugin_dir, command_rel)?;
    std::fs::create_dir_all(&data_dir)?;

    let mut cmd = Command::new(&binary_path);
    cmd.current_dir(&plugin_dir)
        .env("MT_PLUGIN_ID", plugin_id)
        .env("MT_HOST_PID", std::process::id().to_string())
        .env("MT_HOST_DATA_DIR", user_data_path)
        .env("MT_PLUGIN_DIR", &plugin_dir)
        .env("MT_PLUGIN_DATA_DIR", &data_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);

    let mut child = cmd.spawn().map_err(|error| {
        ManagerError::System(format!("启动插件后端进程失败（{plugin_id}）：{error}"))
    })?;

    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| ManagerError::System("无法打开插件后端标准输入。".to_string()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| ManagerError::System("无法打开插件后端标准输出。".to_string()))?;
    let stderr = child.stderr.take();

    let pending: Arc<Mutex<PendingMap>> = Arc::new(Mutex::new(HashMap::new()));
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
    let (exited_tx, exited_rx) = watch::channel(false);

    let handle = Arc::new(SidecarHandle {
        version: version.to_string(),
        command_rel: command_rel.to_string(),
        stdin: Arc::new(Mutex::new(Some(stdin))),
        pending: pending.clone(),
        next_id: AtomicU64::new(1),
        shutdown_tx: Mutex::new(Some(shutdown_tx)),
        exited_rx,
        browser_assistant: Mutex::new(None),
        browser_runs: Arc::new(Mutex::new(HashMap::new())),
    });

    {
        let mut map = registry().lock().await;
        map.insert(plugin_id.to_string(), handle.clone());
    }

    // 读取插件后端 stdout 的 JSON-Lines 响应、宿主反向调用与主动事件
    let stdout_plugin_id = plugin_id.to_string();
    let stdout_data_root=user_data_path.to_path_buf();
    let stdout_pending = pending.clone();
    let stdout_app = app.clone();
    let stdout_handle = handle.clone();
    let stdout_stdin = handle.stdin.clone();
    tauri::async_runtime::spawn(async move {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            if let Some(host_call_id) = value.get("hostCallId").and_then(Value::as_u64) {
                let method = value
                    .get("method")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let call_payload = value.get("payload").cloned().unwrap_or(Value::Null);
                let reply_stdin = stdout_stdin.clone();
                let call_handle = stdout_handle.clone();
                let call_app = stdout_app.clone();
                let call_root = stdout_data_root.clone();
                let call_plugin_id = stdout_plugin_id.clone();
                tauri::async_runtime::spawn(async move {
                    let result = handle_sidecar_host_call(
                        &call_app,
                        &call_root,
                        &call_plugin_id,
                        &call_handle,
                        &method,
                        call_payload,
                    )
                    .await;
                    let reply = match result {
                        Ok(data) => json!({ "hostReplyId": host_call_id, "ok": true, "result": data }),
                        Err(err) => json!({ "hostReplyId": host_call_id, "ok": false, "error": err.to_string() }),
                    };
                    if let Ok(text) = serde_json::to_string(&reply) {
                        let line = format!("{text}\n");
                        let mut stdin = reply_stdin.lock().await;
                        if let Some(writer) = stdin.as_mut() {
                            let _ = writer.write_all(line.as_bytes()).await;
                            let _ = writer.flush().await;
                        }
                    }
                });
                continue;
            }
            if let Some(id) = value.get("id").and_then(Value::as_u64) {
                let tx = stdout_pending.lock().await.remove(&id);
                if let Some(tx) = tx {
                    if value.get("ok").and_then(Value::as_bool) == Some(true) {
                        let _ = tx.send(Ok(value.get("result").cloned().unwrap_or(Value::Null)));
                    } else {
                        let message = value
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("插件后端处理失败")
                            .to_string();
                        let _ = tx.send(Err(message));
                    }
                }
            } else if let Some(event_name) = value.get("event").and_then(Value::as_str) {
                if event_name=="host:badge" {
                    if super::plugins::has_permission(&stdout_data_root,&stdout_plugin_id,"desktop.badge"){
                        set_badge(&stdout_app,&stdout_plugin_id,value["payload"]["count"].as_u64().unwrap_or_default());
                    }
                    continue;
                }
                if event_name=="host:notification" {
                    if allow_notifications {
                        let data=&value["payload"];
                        let _=stdout_app.notification().builder()
                            .title(data["title"].as_str().unwrap_or("插件通知"))
                            .body(data["body"].as_str().unwrap_or_default()).show();
                    }
                    continue;
                }
                if event_name == "host:popup" {
                    if super::plugins::has_permission(&stdout_data_root, &stdout_plugin_id, "desktop.popup") {
                        let data = &value["payload"];
                        let mode = data.get("mode").and_then(Value::as_str).unwrap_or("");
                        let title = data.get("title").and_then(Value::as_str);
                        let width = data.get("width").and_then(Value::as_f64);
                        let height = data.get("height").and_then(Value::as_f64);
                        let _ = super::app::open_plugin_popup_window(
                            &stdout_app,
                            &stdout_plugin_id,
                            mode,
                            title,
                            width,
                            height,
                        );
                    }
                    continue;
                }

                let _ = stdout_app.emit(
                    "plugins:backend-event",
                    json!({
                        "pluginId": stdout_plugin_id,
                        "event": event_name,
                        "payload": value.get("payload").cloned().unwrap_or(Value::Null)
                    }),
                );
            }
        }
    });

    // 消费插件后端 stderr，避免缓冲区写满阻塞子进程
    if let Some(stderr) = stderr {
        let stderr_plugin_id = plugin_id.to_string();
        tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if !line.trim().is_empty() {
                    eprintln!("[plugin:{stderr_plugin_id}] {line}");
                }
            }
        });
    }

    // 监管子进程生命周期，停止时先关闭 stdin 触发优雅清理，超时再强杀并等待进程退出
    let watch_plugin_id = plugin_id.to_string();
    let watch_app = app.clone();
    let watch_handle = handle.clone();
    let watch_pending = pending.clone();
    tauri::async_runtime::spawn(async move {
        tokio::select! {
            _ = &mut shutdown_rx => {
                // 关闭 stdin 管道让插件后端执行 shutdown 释放钩子、键鼠和端口。
                watch_handle.stdin.lock().await.take();
                if tokio::time::timeout(Duration::from_millis(1200), child.wait())
                    .await
                    .is_err()
                {
                    let _ = child.start_kill();
                    let _ = child.wait().await;
                }
            }
            _ = child.wait() => {}
        }
        watch_handle.stdin.lock().await.take();
        shutdown_browser_resources(&watch_handle).await;
        {
            let mut map = registry().lock().await;
            if map
                .get(&watch_plugin_id)
                .is_some_and(|current| Arc::ptr_eq(current, &watch_handle))
            {
                map.remove(&watch_plugin_id);
            }
        }
        set_badge(&watch_app, &watch_plugin_id, 0);
        fail_all_pending(&watch_pending, "插件后端进程已停止。").await;
        let _ = exited_tx.send(true);
    });

    Ok(handle)
}

async fn send_host_event(stdin: &Arc<Mutex<Option<ChildStdin>>>, event: &str, payload: Value) {
    if let Ok(text) = serde_json::to_string(&json!({
        "hostEvent": event,
        "payload": payload
    })) {
        let line = format!("{text}\n");
        let mut guard = stdin.lock().await;
        if let Some(writer) = guard.as_mut() {
            let _ = writer.write_all(line.as_bytes()).await;
            let _ = writer.flush().await;
        }
    }
}

async fn call_handle(
    handle: &Arc<SidecarHandle>,
    method: &str,
    payload: Value,
    cli_targets: Value,
) -> Result<Value, ManagerError> {
    let id = handle.next_id.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    handle.pending.lock().await.insert(id, tx);

    let line = format!(
        "{}\n",
        serde_json::to_string(&json!({
            "id": id,
            "method": method,
            "payload": payload,
            "cliTargets": cli_targets
        }))?
    );

    let write_result = {
        let mut stdin = handle.stdin.lock().await;
        match stdin.as_mut() {
            Some(writer) => match writer.write_all(line.as_bytes()).await {
                Ok(()) => writer.flush().await,
                Err(error) => Err(error),
            },
            None => Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "插件后端标准输入已关闭",
            )),
        }
    };
    if let Err(error) = write_result {
        handle.pending.lock().await.remove(&id);
        return Err(ManagerError::System(format!(
            "向插件后端发送请求失败：{error}"
        )));
    }

    match rx.await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(message)) => Err(ManagerError::System(message)),
        Err(_) => Err(ManagerError::System("插件后端进程意外退出。".to_string())),
    }
}

async fn ensure_browser_assistant(
    handle: &Arc<SidecarHandle>,
    data_dir: &Path,
) -> AssistantService {
    let mut guard = handle.browser_assistant.lock().await;
    if let Some(existing) = guard.as_ref() {
        return existing.clone();
    }
    let event_stdin = handle.stdin.clone();
    let weak_handle = Arc::downgrade(handle);
    let hooks = BrowserRuntimeHooks {
        storage_dir: data_dir.join("browser-assistant"),
        on_event: Arc::new(move |event| {
            let stdin = event_stdin.clone();
            Box::pin(async move {
                send_host_event(&stdin, "ai.browser.event", event).await;
            })
        }),
        on_tool: Arc::new(move |message| {
            let weak = weak_handle.clone();
            Box::pin(async move {
                let Some(handle) = weak.upgrade() else {
                    return Err(ManagerError::System("插件后端进程已停止。".into()));
                };
                call_handle(&handle, "browser-tool", message, json!([])).await
            })
        }),
    };
    let service = AssistantService::new_browser(hooks);
    *guard = Some(service.clone());
    service
}

async fn shutdown_browser_resources(handle: &Arc<SidecarHandle>) {
    let tokens: Vec<CancellationToken> = {
        let mut runs = handle.browser_runs.lock().await;
        runs.drain().map(|(_, token)| token).collect()
    };
    for token in tokens {
        token.cancel();
    }
    if let Some(assistant) = handle.browser_assistant.lock().await.take() {
        assistant.shutdown().await;
    }
}

// 受控宿主反向调用：凭据仅在基座进程与已授权插件后端进程之间流转，不暴露给前端。
async fn handle_sidecar_host_call(
    app: &AppHandle,
    user_data_path: &Path,
    plugin_id: &str,
    handle: &Arc<SidecarHandle>,
    method: &str,
    payload: Value,
) -> Result<Value, ManagerError> {
    match method {
        "codex.accounts.list" => {
            if !super::plugins::has_permission(user_data_path, plugin_id, "codex.accounts") {
                return Err(ManagerError::System("插件未声明权限：codex.accounts".into()));
            }
            let paths = crate::core::paths::resolve_app_paths(user_data_path);
            super::codex_account::read_public_accounts(&paths)
        }
        "ai.catalog" => {
            if !super::plugins::has_permission(user_data_path, plugin_id, "ai.context") {
                return Err(ManagerError::System("插件未声明权限：ai.context".into()));
            }
            let paths = crate::core::paths::resolve_app_paths(user_data_path);
            let context = app
                .state::<crate::core::state::AppState>()
                .assistant_context()
                .await;
            let local_models = context
                .local_models
                .installed(&paths, "assistant")
                .await
                .ok()
                .and_then(|value| value.get("models").cloned())
                .unwrap_or_else(|| json!([]));
            let service_mode = crate::core::service_provider_store::active(&paths)?;

            if service_mode {
                let mut catalog =
                    crate::core::service_provider_store::assistant_catalog(&paths)?;
                catalog["routingMode"] = json!("service");
                catalog["localModels"] = local_models;
                catalog["skills"] = json!([]);
                Ok(catalog)
            } else {
                Ok(json!({
                    "providers": crate::api::runtime_provider::read_public_providers(&paths)?,
                    "codexAccounts": super::codex_account::read_public_accounts(&paths)?,
                    "routingMode": "legacy",
                    "localModels": local_models,
                    "skills": [],
                    "runtimeModels": crate::core::provider_store::read_models(&paths)?,
                    "runtimeProfiles": crate::api::runtime_provider::read_public_profiles(&paths)?
                }))
            }
        }
        "ai.reasoning_options" => {
            if !super::plugins::has_permission(user_data_path, plugin_id, "ai.context") {
                return Err(ManagerError::System("插件未声明权限：ai.context".into()));
            }
            let paths = crate::core::paths::resolve_app_paths(user_data_path);
            crate::api::proxy::assistant_reasoning(
                &paths,
                payload["targetId"].as_str().unwrap_or(""),
                payload["model"].as_str().unwrap_or(""),
            )
        }
        "ai.browser.rpc" => {
            if !super::plugins::has_permission(user_data_path, plugin_id, "ai.request") {
                return Err(ManagerError::System("插件未声明权限：ai.request".into()));
            }
            let rpc_method = payload["method"].as_str().unwrap_or("").trim();
            if !matches!(
                rpc_method,
                "threads" | "create-thread" | "messages" | "delete-thread" | "history" | "history-messages"
            ) {
                return Err(ManagerError::System("不支持的浏览器助手会话操作".into()));
            }
            let rpc_params = payload.get("params").cloned().unwrap_or_else(|| json!({}));
            if matches!(rpc_method, "messages" | "delete-thread" | "history-messages") {
                assistant::validate_thread_id(&rpc_params)?;
            }
            let mut context = app
                .state::<crate::core::state::AppState>()
                .assistant_context()
                .await;
            context.settings.enabled = true;
            let (_, data_dir) = backend_paths(user_data_path, plugin_id, &handle.version);
            let service = ensure_browser_assistant(handle, &data_dir).await;
            service.rpc(app, &context, rpc_method, rpc_params).await
        }
        "ai.browser.cancel" => {
            if !super::plugins::has_permission(user_data_path, plugin_id, "ai.request") {
                return Err(ManagerError::System("插件未声明权限：ai.request".into()));
            }
            let run_id = payload["runId"].as_str().unwrap_or("").trim();
            if !run_id.is_empty() {
                if let Some(token) = handle.browser_runs.lock().await.get(run_id).cloned() {
                    token.cancel();
                }
                let service = handle.browser_assistant.lock().await.clone();
                if let Some(service) = service {
                    let mut context = app
                        .state::<crate::core::state::AppState>()
                        .assistant_context()
                        .await;
                    context.settings.enabled = true;
                    let _ = service
                        .rpc(app, &context, "cancel", json!({ "runId": run_id }))
                        .await;
                }
            }
            Ok(json!({}))
        }
        "ai.browser.send" => {
            if !super::plugins::has_permission(user_data_path, plugin_id, "ai.request") {
                return Err(ManagerError::System("插件未声明权限：ai.request".into()));
            }
            let run_id = payload["runId"]
                .as_str()
                .filter(|value| uuid::Uuid::parse_str(value).is_ok())
                .ok_or_else(|| ManagerError::System("任务标识无效".into()))?
                .to_string();
            let hostname = payload["hostname"]
                .as_str()
                .map(str::trim)
                .filter(|value| !value.is_empty() && value.len() <= 253)
                .ok_or_else(|| ManagerError::System("缺少有效的网页域名".into()))?
                .to_string();
            let images = assistant::images::validate(&payload["images"])?;
            let message = payload["message"].as_str().unwrap_or("").trim();
            if (message.is_empty() && images.is_empty()) || message.chars().count() > 12_000 {
                return Err(ManagerError::System(
                    "请输入 12000 字以内的消息或附加图片".into(),
                ));
            }
            let target_id = payload["targetId"]
                .as_str()
                .filter(|item| !item.is_empty() && item.len() <= 200)
                .ok_or_else(|| ManagerError::System("请选择模型来源".into()))?;
            let model = payload["model"]
                .as_str()
                .filter(|item| !item.is_empty() && item.len() <= 300)
                .ok_or_else(|| ManagerError::System("请选择模型".into()))?;
            if target_id == "local" && !images.is_empty() {
                return Err(ManagerError::System(
                    "当前本地助手模型仅支持文本，请移除图片后重试".into(),
                ));
            }
            if !payload["threadId"].is_null() {
                assistant::validate_thread_id(&payload)?;
            }
            let mut context = app
                .state::<crate::core::state::AppState>()
                .assistant_context()
                .await;
            context.settings.enabled = true;
            context.settings.target_id = target_id.into();
            context.settings.model = model.into();
            context.settings.reasoning_effort = payload["reasoningEffort"]
                .as_str()
                .filter(|effort| effort.len() <= 20)
                .unwrap_or_default()
                .to_owned();
            context.settings.protocol = "auto".into();
            context.settings.shared_memory_enabled = false;

            let cancel = CancellationToken::new();
            {
                let mut runs = handle.browser_runs.lock().await;
                if runs.contains_key(&run_id) {
                    return Err(ManagerError::System("当前任务正在执行".into()));
                }
                runs.insert(run_id.clone(), cancel.clone());
            }

            let (_, data_dir) = backend_paths(user_data_path, plugin_id, &handle.version);
            let service = ensure_browser_assistant(handle, &data_dir).await;
            let profile_id = payload.get("profileId").cloned().unwrap_or(Value::Null);

            let result = async {
                let target = match select(
                    Box::pin(cancel.cancelled()),
                    Box::pin(crate::api::proxy::prepare_assistant_target_for(
                        &context.paths,
                        &context.cli_targets,
                        &context.settings,
                        &context.local_models,
                        InternalAgent::Simo,
                    )),
                )
                .await
                {
                    Either::Left(_) => return Ok(json!({ "cancelled": true })),
                    Either::Right((result, _)) => result?,
                };
                let api = target.info["api"].clone();
                let provider_name = if context.settings.target_id == "local" {
                    if let Some(window) = target.info["contextWindow"].as_u64() {
                        context.settings.context_window =
                            context.settings.context_window.min(window);
                    }
                    json!("本地模型")
                } else {
                    target.info["providerName"].clone()
                };
                let llm = LlmProxy::start_assistant(context.paths.clone(), target).await?;
                let thread_id = if payload["threadId"].is_null() {
                    service
                        .rpc(
                            app,
                            &context,
                            "create-thread",
                            json!({
                                "hostname": hostname,
                                "profileId": profile_id,
                                "message": message
                            }),
                        )
                        .await?["id"]
                        .clone()
                } else {
                    payload["threadId"].clone()
                };
                send_host_event(
                    &handle.stdin,
                    "ai.browser.event",
                    json!({
                        "type": "thread",
                        "runId": run_id,
                        "threadId": thread_id
                    }),
                )
                .await;
                if cancel.is_cancelled() {
                    return Ok(json!({ "cancelled": true }));
                }
                let elements: Vec<&str> = payload["elements"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter(|value| uuid::Uuid::parse_str(value).is_ok())
                    .take(8)
                    .collect();
                let prompt = if elements.is_empty() {
                    message.to_string()
                } else {
                    format!(
                        "{message}\n\n[本轮用户点选的元素引用] {}",
                        elements.join("、")
                    )
                };
                let run_payload = json!({
                    "runId": run_id,
                    "threadId": thread_id,
                    "hostname": hostname,
                    "profileId": profile_id,
                    "message": prompt,
                    "images": images,
                    "sentAt": payload["sentAt"],
                    "targetId": context.settings.target_id,
                    "model": context.settings.model,
                    "providerName": provider_name,
                    "api": api,
                    "baseURL": llm.base_url,
                    "token": llm.token,
                    "settings": context.settings,
                    "surface": "browser",
                    "browserSkills": payload.get("browserSkills").cloned().unwrap_or_else(|| json!([])),
                    "selectedSkills": payload.get("selectedSkills").cloned().unwrap_or_else(|| json!([]))
                });
                let future = Box::pin(service.rpc(app, &context, "run", run_payload));
                match select(future, Box::pin(cancel.cancelled())).await {
                    Either::Left((result, _)) => result,
                    Either::Right((_, future)) => {
                        let _ = service
                            .rpc(app, &context, "cancel", json!({ "runId": run_id }))
                            .await;
                        future.await
                    }
                }
            }
            .await;

            handle.browser_runs.lock().await.remove(&run_id);
            result
        }
        "system.pick_files" => {
            if !super::plugins::has_permission(user_data_path, plugin_id, "system.selectFiles") {
                return Err(ManagerError::System(
                    "插件未声明权限：system.selectFiles".into(),
                ));
            }
            let title = payload["title"]
                .as_str()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or("选择要上传的文件")
                .to_string();
            let run_id = payload["runId"].as_str().unwrap_or("").trim();
            let cancel = if !run_id.is_empty() {
                handle.browser_runs.lock().await.get(run_id).cloned()
            } else {
                None
            };
            let (selected, selection) = oneshot::channel();
            app.dialog().file().set_title(title).pick_files(move |paths| {
                let _ = selected.send(paths);
            });
            let paths = if let Some(cancel) = cancel {
                match select(Box::pin(cancel.cancelled()), selection).await {
                    Either::Left(_) => return Err(ManagerError::System("任务已停止".into())),
                    Either::Right((result, _)) => result
                        .ok()
                        .flatten()
                        .filter(|paths| !paths.is_empty())
                        .ok_or_else(|| ManagerError::System("已取消选择上传文件".into()))?,
                }
            } else {
                selection
                    .await
                    .ok()
                    .flatten()
                    .filter(|paths| !paths.is_empty())
                    .ok_or_else(|| ManagerError::System("已取消选择上传文件".into()))?
            };
            if paths.len() > 20 {
                return Err(ManagerError::System("单次最多选择 20 个文件".into()));
            }
            let mut files = Vec::with_capacity(paths.len());
            let mut size = 0_u64;
            for path in paths {
                let path = path
                    .into_path()
                    .map_err(|_| ManagerError::System("所选文件路径无效".into()))?;
                let metadata = tokio::fs::metadata(&path)
                    .await
                    .map_err(|_| ManagerError::System("无法读取所选文件".into()))?;
                if !metadata.is_file() || !path.is_absolute() {
                    return Err(ManagerError::System("只能上传本地常规文件".into()));
                }
                size = size.saturating_add(metadata.len());
                if size > 512 * 1024 * 1024 {
                    return Err(ManagerError::System(
                        "所选文件总大小不能超过 512 MiB".into(),
                    ));
                }
                files.push(path);
            }
            Ok(json!({ "files": files }))
        }
        "codex.accounts.auth" => {
            if !super::plugins::has_permission(user_data_path, plugin_id, "codex.accounts") {
                return Err(ManagerError::System("插件未声明权限：codex.accounts".into()));
            }
            let account_id = payload
                .get("accountId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if account_id.is_empty() {
                return Err(ManagerError::System("缺少官方账号 ID".into()));
            }
            let paths = crate::core::paths::resolve_app_paths(user_data_path);
            let cli_targets = app
                .state::<crate::core::state::AppState>()
                .plugin_cli_paths()
                .await;
            let cli_target = cli_targets
                .as_array()
                .and_then(|items| items.iter().find(|item| item["id"] == "codex"))
                .cloned()
                .unwrap_or_else(|| json!({ "id": "codex" }));
            super::codex_account::get_proxy_auth(&paths, account_id, &cli_target).await
        }
        _ => Err(ManagerError::System(format!("不支持的宿主反向调用：{method}"))),
    }
}

pub async fn call(
    app: &AppHandle,
    user_data_path: &Path,
    plugin_id: &str,
    version: &str,
    command_rel: &str,
    method: &str,
    payload: Value,
    cli_targets: Value,
    allow_notifications: bool,
) -> Result<Value, ManagerError> {
    let handle = ensure_process(app, user_data_path, plugin_id, version, command_rel, allow_notifications).await?;
    let id = handle.next_id.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    handle.pending.lock().await.insert(id, tx);

    let line = format!(
        "{}\n",
        serde_json::to_string(&json!({
            "id": id,
            "method": method,
            "payload": payload,
            "cliTargets": cli_targets
        }))?
    );

    let write_result = {
        let mut stdin = handle.stdin.lock().await;
        match stdin.as_mut() {
            Some(writer) => match writer.write_all(line.as_bytes()).await {
                Ok(()) => writer.flush().await,
                Err(error) => Err(error),
            },
            None => Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "插件后端标准输入已关闭",
            )),
        }
    };
    if let Err(error) = write_result {
        handle.pending.lock().await.remove(&id);
        stop(plugin_id).await;
        return Err(ManagerError::System(format!(
            "向插件后端发送请求失败：{error}"
        )));
    }

    match rx.await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(message)) => Err(ManagerError::System(message)),
        Err(_) => Err(ManagerError::System("插件后端进程意外退出。".to_string())),
    }
}

async fn stop_handle(handle: Arc<SidecarHandle>, reason: &str) {
    handle.stdin.lock().await.take();
    shutdown_browser_resources(&handle).await;
    if let Some(tx) = handle.shutdown_tx.lock().await.take() {
        let _ = tx.send(());
    }
    fail_all_pending(&handle.pending, reason).await;
    let mut exited = handle.exited_rx.clone();
    if !*exited.borrow() {
        let _ = tokio::time::timeout(Duration::from_secs(2), exited.wait_for(|done| *done)).await;
    }
}

pub async fn stop(plugin_id: &str) {
    let removed = registry().lock().await.remove(plugin_id);
    if let Some(handle) = removed {
        stop_handle(handle, "插件后端进程已停止。").await;
    }
}

pub async fn shutdown_all() {
    let handles: Vec<Arc<SidecarHandle>> = {
        let mut map = registry().lock().await;
        map.drain().map(|(_, handle)| handle).collect()
    };
    let tasks = handles
        .into_iter()
        .map(|handle| stop_handle(handle, "应用正在退出。"));
    futures_util::future::join_all(tasks).await;
}
