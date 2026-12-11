mod config;
#[cfg(windows)]
mod connector_files;
mod file_tools;
mod git_tools;
mod http;
mod oauth;
pub(super) mod project_files;
mod runtime_engine;
#[cfg(test)]
mod tests;
mod tools;
mod tunnel;
mod workspace;

pub(crate) use config::{collect_backup, restore_backup, Backup};

use crate::core::{error::ManagerError, paths::AppPaths};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::{Arc, Mutex as SyncMutex, RwLock},
    time::{Duration, Instant},
};
use tokio::{
    net::TcpListener,
    sync::{oneshot, Mutex},
    task::JoinHandle,
};
use url::Url;
use uuid::Uuid;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Provider {
    Chatgpt,
    Gemini,
}

impl Provider {
    fn name(self) -> &'static str {
        match self {
            Self::Chatgpt => "chatgpt",
            Self::Gemini => "gemini",
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Action {
    provider: Provider,
    generation: Option<Uuid>,
    expected_revision: Option<u64>,
    redirect_uri: Option<String>,
    expected_client_id: Option<String>,
}

#[derive(Default)]
pub struct WebMcp {
    inner: Mutex<Connections>,
}

#[derive(Default)]
struct Connections {
    chatgpt: Option<Launch>,
    gemini: Option<Launch>,
}

struct Launch {
    revision: u64,
    connection: Result<Connection, String>,
}

impl Launch {
    fn connection(&self) -> Option<&Connection> {
        self.connection.as_ref().ok()
    }

    fn is_active(&self) -> bool {
        self.connection()
            .is_some_and(|connection| !connection.task.is_finished())
    }

    fn snapshot(&self) -> Value {
        match &self.connection {
            Ok(connection) => {
                let mut snapshot = connection.runtime.snapshot();
                // 等连接任务释放端口并退出后，才能重新启动。
                if connection.task.is_finished() && snapshot["lifecycle"] == "error" {
                    snapshot["canRetry"] = json!(true);
                }
                snapshot
            }
            Err(error) => {
                json!({"startRequested":true,"lifecycle":"error","error":error,"canRetry":true})
            }
        }
    }

    async fn stop(self) {
        if let Ok(connection) = self.connection {
            let _ = connection.stop.send(());
            let _ = connection.task.await;
        }
    }
}

struct Connection {
    runtime: Arc<Runtime>,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

enum Ingress {
    Private {
        credential: String,
        host: String,
        tunnel_id: String,
    },
    Public,
    Named(config::NamedTunnel),
}

struct Runtime {
    generation: Uuid,
    ingress: Ingress,
    nonce: String,
    workspace: PathBuf,
    state: SyncMutex<Observation>,
    oauth: SyncMutex<oauth::Store>,
    dcr: bool,
    engine_mode: String,
    engine_dir: String,
    engine: RwLock<Option<Arc<runtime_engine::EngineEndpoint>>>,
}

#[derive(Default)]
struct Observation {
    origin: Option<Url>,
    verified: Option<Instant>,
    connected_once: bool,
    downloading: bool,
    error: Option<String>,
    last_authorized: Option<String>,
    last_tool_call: Option<String>,
    activity_error: bool,
    admitted: Option<Instant>,
    diagnostics: std::collections::BTreeMap<&'static str, Value>,
}

impl Observation {
    fn admitted(&self) -> bool {
        self.admitted
            .is_some_and(|at| at.elapsed() < Duration::from_secs(20))
    }

    fn record(&mut self, stage: &'static str, status: Option<u16>, detail: Option<&str>) {
        self.diagnostics.insert(
            stage,
            json!({
                "at": chrono::Utc::now().to_rfc3339(),
                "status": status,
                "detail": detail
            }),
        );
    }

    fn ready(&self) -> bool {
        self.verified
            .is_some_and(|at| at.elapsed() < Duration::from_secs(20))
    }
}

impl Runtime {
    #[cfg(test)]
    fn new(ingress: Ingress, paths: &AppPaths) -> Result<Self, ManagerError> {
        Self::configured(ingress, paths, true, 0)
    }

    fn configured(
        ingress: Ingress,
        paths: &AppPaths,
        dcr: bool,
        revision: u64,
    ) -> Result<Self, ManagerError> {
        let generation = Uuid::new_v4();
        let nonce = random()?;
        let engine_cfg = config::read_runtime_engine(paths)?;
        let (state, oauth) = if let Ingress::Named(named) = &ingress {
            (
                Observation {
                    origin: Some(named.origin.clone()),
                    ..Default::default()
                },
                oauth::Store::restore(config::gemini_file(paths), named, revision, generation)?,
            )
        } else {
            (Observation::default(), oauth::Store::default())
        };
        Ok(Self {
            generation,
            ingress,
            nonce,
            workspace: config::directory(paths).join("workspace.sqlite"),
            state: SyncMutex::new(state),
            oauth: SyncMutex::new(oauth),
            dcr,
            engine_mode: engine_cfg.mode,
            engine_dir: engine_cfg.runtime_dir,
            engine: RwLock::new(None),
        })
    }

    fn binding(&self) -> (Provider, &str) {
        match &self.ingress {
            Ingress::Private { tunnel_id, .. } => (Provider::Chatgpt, tunnel_id),
            Ingress::Public => (Provider::Gemini, ""),
            Ingress::Named(named) => (Provider::Gemini, &named.id),
        }
    }

    fn snapshot(&self) -> Value {
        let state = self.state.lock().unwrap();
        let ready = state.ready();
        let lifecycle = if state.error.is_some() {
            "error"
        } else if state.downloading {
            "downloading"
        } else if ready {
            "running"
        } else if state.connected_once || state.verified.is_some() {
            "disconnected"
        } else {
            "starting"
        };
        json!({
            "startRequested": true,
            "lifecycle": lifecycle,
            "generation": self.generation.to_string(),
            "mcpUrl": state.origin.as_ref().filter(|_| ready).and_then(|origin| origin.join("/mcp").ok()),
            "lastAuthorizedAt": state.last_authorized,
            "lastToolCallAt": state.last_tool_call,
            "activityError": state.activity_error,
            "manualClient": self.oauth.lock().unwrap().manual_client(),
            "diagnostics": state.diagnostics,
            "error": state.error,
            "engineMode": self.engine_mode,
            "engineReady": self.engine.read().unwrap().is_some()
        })
    }
}

impl WebMcp {
    pub async fn dispatch(
        &self,
        paths: &AppPaths,
        action: &str,
        payload: Value,
    ) -> Result<Value, ManagerError> {
        let mut connections = self.inner.lock().await;
        match action {
            "state" => {
                let profile = config::read(paths)?;
                let api_key = profile.as_ref().and_then(|profile| profile.api_key().ok());
                let gemini = config::read_gemini(paths)?;
                let engine_cfg = config::read_runtime_engine(paths)?;
                return Ok(json!({
                    "chatgpt": connections.chatgpt.as_ref().map(Launch::snapshot)
                        .unwrap_or_else(|| json!({"startRequested":false,"lifecycle":"stopped"})),
                    "gemini": connections.gemini.as_ref().map(Launch::snapshot)
                        .unwrap_or_else(|| json!({"startRequested":false,"lifecycle":"stopped"})),
                    "chatgptConfig": {
                        "revision": profile.as_ref().map_or(0, |profile| profile.revision),
                        "tunnelId": profile.as_ref().map(|profile| profile.tunnel_id.as_str()),
                        "apiKey": api_key
                    },
                    "geminiConfig": {
                        "revision": gemini.revision,
                        "dcr": gemini.dcr,
                        "mode": if gemini.named.is_some() { "named" } else { "quick" },
                        "identity": gemini.named.as_ref().map(|named| &named.id),
                        "origin": gemini.named.as_ref().map(|named| named.origin.as_str().trim_end_matches('/')),
                        "port": gemini.named.as_ref().map_or(8788, |named| named.port),
                        "lastMcpUrl": config::saved_gemini_url(paths)?
                    },
                    "engineConfig": {
                        "revision": engine_cfg.revision,
                        "mode": engine_cfg.mode,
                        "runtimeDir": engine_cfg.runtime_dir,
                        "binaries": runtime_engine::inspect_binaries(paths, &engine_cfg.runtime_dir)
                    }
                }));
            }
            "save-engine" => {
                if connections.chatgpt.as_ref().is_some_and(Launch::is_active)
                    || connections.gemini.as_ref().is_some_and(Launch::is_active)
                {
                    return Err(error("请先停止已启动的连接再切换运行引擎"));
                }
                config::save_runtime_engine(
                    paths,
                    serde_json::from_value(payload)
                        .map_err(|_| error("运行引擎配置格式无效"))?,
                )?;
                return Ok(Value::Null);
            }
            "save-gemini" => {
                if connections.gemini.as_ref().is_some_and(Launch::is_active) {
                    return Err(error("请先停止 Gemini 连接"));
                }
                config::save_gemini(paths, serde_json::from_value(payload)?)?;
                connections.gemini = None;
                return Ok(Value::Null);
            }
            "save-chatgpt" => {
                if connections.chatgpt.as_ref().is_some_and(Launch::is_active) {
                    return Err(error("请先停止 ChatGPT 连接"));
                }
                config::save(
                    paths,
                    serde_json::from_value(payload).map_err(|_| error("配置格式无效"))?,
                )?;
                connections.chatgpt = None;
                return Ok(Value::Null);
            }
            "projects"
            | "register-project"
            | "set-project-grant"
            | "unregister-project"
            | "open-project-terminal"
            | "activity" => {
                let uses_grants =
                    matches!(action, "projects" | "register-project" | "set-project-grant");
                let sync_needed = matches!(
                    action,
                    "register-project" | "set-project-grant" | "unregister-project"
                );
                let profile = if uses_grants {
                    config::read(paths)?
                } else {
                    None
                };
                let storage = config::directory(paths).join("workspace.sqlite");
                let storage_sync = storage.clone();
                let named = if uses_grants {
                    config::read_gemini(paths)?.named.map(|named| named.id)
                } else {
                    None
                };
                let action = action.to_owned();
                let result = tokio::task::spawn_blocking(move || {
                    workspace::admin(
                        &storage,
                        &action,
                        payload,
                        profile.as_ref().map(|entry| entry.tunnel_id.as_str()),
                        named.as_deref().unwrap_or(""),
                    )
                })
                .await
                .map_err(|_| error("项目或活动操作被中断"))??;
                if sync_needed {
                    for launch in [connections.chatgpt.as_ref(), connections.gemini.as_ref()]
                        .into_iter()
                        .flatten()
                    {
                        if let Some(conn) = launch.connection() {
                            if let Some(endpoint) = conn.runtime.engine.read().unwrap().clone() {
                                let (provider, binding) = conn.runtime.binding();
                                runtime_engine::sync_and_reload(
                                    &endpoint,
                                    &storage_sync,
                                    provider,
                                    binding,
                                )
                                .await;
                            }
                        }
                    }
                }
                return Ok(result);
            }
            _ => {}
        }

        let request: Action =
            serde_json::from_value(payload).map_err(|_| error("连接操作参数无效"))?;
        let launch = match request.provider {
            Provider::Chatgpt => &mut connections.chatgpt,
            Provider::Gemini => &mut connections.gemini,
        };
        if launch
            .as_ref()
            .and_then(Launch::connection)
            .map(|connection| connection.runtime.generation)
            != request.generation
        {
            return Err(error("连接状态已更新，请刷新后重试"));
        }
        match action {
            "start" => {
                if launch.as_ref().is_some_and(Launch::is_active) {
                    return Err(error("连接已启动"));
                }
                let connection =
                    Self::start(paths, request.provider, request.expected_revision, true).await?;
                *launch = Some(Launch {
                    revision: request.expected_revision.unwrap_or(0),
                    connection: Ok(connection),
                });
                Ok(Value::Null)
            }
            "stop" => {
                if launch.is_some() {
                    config::set_start_revision(paths, request.provider, None)?;
                    launch.take().unwrap().stop().await;
                }
                Ok(Value::Null)
            }
            "pairing-code" | "copy-url" | "configure-client" | "replace-client"
            | "revoke-client"
                if matches!(request.provider, Provider::Gemini) =>
            {
                let current = launch
                    .as_ref()
                    .and_then(Launch::connection)
                    .ok_or_else(|| error("请先启动 Gemini 连接"))?;
                let state = current.runtime.state.lock().unwrap();
                let origin = state
                    .origin
                    .as_ref()
                    .filter(|_| state.ready() || action == "revoke-client")
                    .ok_or_else(|| error("Gemini 公网地址尚未通过验证"))?;
                if action == "copy-url" {
                    return Ok(json!(format!("{}mcp", origin.as_str())));
                }
                let mut store = current.runtime.oauth.lock().unwrap();
                if action == "pairing-code" {
                    return Ok(json!(store.issue_pairing_code()?));
                }
                store.manage_client(
                    action,
                    request.redirect_uri.as_deref(),
                    request.expected_client_id.as_deref(),
                )
            }
            _ => Err(ManagerError::UnknownChannel(format!("web-mcp:{action}"))),
        }
    }

    async fn start(
        paths: &AppPaths,
        provider: Provider,
        expected_revision: Option<u64>,
        remember: bool,
    ) -> Result<Connection, ManagerError> {
        let gemini = if matches!(provider, Provider::Gemini) {
            let profile = config::read_gemini(paths)?;
            if expected_revision.unwrap_or(0) != profile.revision {
                return Err(error("Gemini 配置已更新，请刷新后启动"));
            }
            profile
        } else {
            config::GeminiProfile::default()
        };
        let port = gemini.named.as_ref().map_or(0, |named| named.port);
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
            .await
            .map_err(|cause| error(format!("无法监听本机 MCP 端口 {port}（{cause}）")))?;
        let (ingress, profile) = match provider {
            Provider::Chatgpt => {
                let profile = config::read(paths)?
                    .ok_or_else(|| error("请先保存 ChatGPT Tunnel ID 和 Runtime API Key"))?;
                if expected_revision != Some(profile.revision) {
                    return Err(error("ChatGPT 配置已更新，请刷新后启动"));
                }
                (
                    Ingress::Private {
                        credential: random()?,
                        host: listener.local_addr()?.to_string(),
                        tunnel_id: profile.tunnel_id.clone(),
                    },
                    Some(profile),
                )
            }
            Provider::Gemini => (gemini.named.map_or(Ingress::Public, Ingress::Named), None),
        };
        let runtime = Arc::new(Runtime::configured(ingress, paths, gemini.dcr, gemini.revision)?);
        if remember {
            config::set_start_revision(paths, provider, Some(expected_revision.unwrap_or(0)))?;
        }
        let (stop, shutdown) = oneshot::channel();
        let task = tokio::spawn(tunnel::run_connection(
            paths.clone(),
            listener,
            runtime.clone(),
            profile,
            shutdown,
        ));
        Ok(Connection { runtime, stop, task })
    }

    pub(crate) async fn restore(&self, paths: &AppPaths) {
        let mut connections = self.inner.lock().await;
        for provider in [Provider::Chatgpt, Provider::Gemini] {
            let launch = match provider {
                Provider::Chatgpt => &mut connections.chatgpt,
                Provider::Gemini => &mut connections.gemini,
            };
            if launch.is_some() {
                continue;
            }
            match config::saved_start_revision(paths, provider) {
                Ok(Some(revision)) => {
                    let connection = Self::start(paths, provider, Some(revision), false)
                        .await
                        .map_err(|cause| cause.to_string());
                    *launch = Some(Launch { revision, connection });
                }
                Ok(None) => {}
                Err(cause) => eprintln!("读取 {} 启动状态失败：{cause}", provider.name()),
            }
        }
    }

    pub(crate) async fn reconcile_chatgpt(&self, paths: &AppPaths) -> Result<(), ManagerError> {
        let mut connections = self.inner.lock().await;
        if let Some(current) = connections.chatgpt.as_ref() {
            let saved_revision = config::read(paths)?.map(|profile| profile.revision);
            if Some(current.revision) != saved_revision {
                if let Some(current) = connections.chatgpt.take() {
                    current.stop().await;
                }
            }
        }
        Ok(())
    }

    pub async fn shutdown(&self) {
        let mut connections = self.inner.lock().await;
        // 应用退出只回收运行资源，保留用户之前选择的启停状态。
        for launch in [connections.chatgpt.take(), connections.gemini.take()]
            .into_iter()
            .flatten()
        {
            launch.stop().await;
        }
    }
}

fn error(message: impl Into<String>) -> ManagerError {
    ManagerError::System(message.into())
}

fn random() -> Result<String, ManagerError> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|_| error("无法生成随机凭据"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn hash(value: &str) -> [u8; 32] {
    Sha256::digest(value.as_bytes()).into()
}
