use crate::core::error::ManagerError;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, Command};
use tokio::sync::{oneshot, watch, Mutex};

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
                let call_app = stdout_app.clone();
                let call_root = stdout_data_root.clone();
                let call_plugin_id = stdout_plugin_id.clone();
                tauri::async_runtime::spawn(async move {
                    let result = handle_sidecar_host_call(
                        &call_app,
                        &call_root,
                        &call_plugin_id,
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

// 受控宿主反向调用：凭据仅在基座进程与已授权插件后端进程之间流转，不暴露给前端。
async fn handle_sidecar_host_call(
    app: &AppHandle,
    user_data_path: &Path,
    plugin_id: &str,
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
            let service_mode = crate::core::service_provider_store::active(&paths)?;

            if service_mode {
                let mut catalog =
                    crate::core::service_provider_store::assistant_catalog(&paths)?;
                catalog["routingMode"] = json!("service");
                catalog["localModels"] = json!([]);
                catalog["skills"] = json!([]);
                Ok(catalog)
            } else {
                Ok(json!({
                    "providers": crate::api::runtime_provider::read_public_providers(&paths)?,
                    "codexAccounts": super::codex_account::read_public_accounts(&paths)?,
                    "routingMode": "legacy",
                    "localModels": [],
                    "skills": [],
                    "runtimeModels": crate::core::provider_store::read_models(&paths)?,
                    "runtimeProfiles": crate::api::runtime_provider::read_public_profiles(&paths)?
                }))
            }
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
