#[cfg(windows)]
mod cloudflared;
mod config;
mod http;
mod oauth;
mod project_files;
#[cfg(test)]
mod tests;
mod tunnel;
mod workspace;

use crate::core::{error::ManagerError, paths::AppPaths};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::{Arc, Mutex as SyncMutex},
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
}

#[derive(Default)]
pub struct WebMcp {
    inner: Mutex<Connections>,
}

#[derive(Default)]
struct Connections {
    chatgpt: Option<Connection>,
    gemini: Option<Connection>,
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
}

struct Runtime {
    generation: Uuid,
    ingress: Ingress,
    nonce: String,
    workspace: PathBuf,
    state: SyncMutex<Observation>,
    oauth: SyncMutex<oauth::Store>,
}

#[derive(Default)]
struct Observation {
    origin: Option<Url>,
    verified: Option<Instant>,
    downloading: bool,
    error: Option<String>,
    last_authorized: Option<String>,
    last_tool_call: Option<String>,
    activity_error: bool,
}

impl Observation {
    fn ready(&self) -> bool {
        self.verified
            .is_some_and(|at| at.elapsed() < Duration::from_secs(20))
    }
}

impl Runtime {
    fn new(ingress: Ingress, paths: &AppPaths) -> Result<Self, ManagerError> {
        Ok(Self {
            generation: Uuid::new_v4(),
            ingress,
            nonce: random()?,
            workspace: config::directory(paths).join("workspace.sqlite"),
            state: Default::default(),
            oauth: Default::default(),
        })
    }

    fn binding(&self) -> (Provider, &str) {
        match &self.ingress {
            Ingress::Private { tunnel_id, .. } => (Provider::Chatgpt, tunnel_id),
            Ingress::Public => (Provider::Gemini, ""),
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
        } else if state.verified.is_some() {
            "disconnected"
        } else {
            "starting"
        };
        json!({
            "lifecycle": lifecycle,
            "generation": self.generation.to_string(),
            "mcpUrl": state.origin.as_ref().filter(|_| ready).and_then(|origin| origin.join("/mcp").ok()),
            "lastAuthorizedAt": state.last_authorized,
            "lastToolCallAt": state.last_tool_call,
            "activityError": state.activity_error,
            "error": state.error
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
                return Ok(json!({
                    "chatgpt": connections.chatgpt.as_ref().map(|connection| connection.runtime.snapshot())
                        .unwrap_or_else(|| json!({"lifecycle":"stopped"})),
                    "gemini": connections.gemini.as_ref().map(|connection| connection.runtime.snapshot())
                        .unwrap_or_else(|| json!({"lifecycle":"stopped"})),
                    "chatgptConfig": {
                        "revision": profile.as_ref().map_or(0, |profile| profile.revision),
                        "tunnelId": profile.as_ref().map(|profile| profile.tunnel_id.as_str()),
                        "hasApiKey": profile.is_some()
                    }
                }));
            }
            "save-chatgpt" => {
                if connections
                    .chatgpt
                    .as_ref()
                    .is_some_and(|connection| !connection.task.is_finished())
                {
                    return Err(error("请先停止 ChatGPT 连接"));
                }
                config::save(
                    paths,
                    serde_json::from_value(payload).map_err(|_| error("配置格式无效"))?,
                )?;
                connections.chatgpt = None;
                return Ok(Value::Null);
            }
            "projects" | "register-project" | "set-project-grant" | "unregister-project"
            | "activity" => {
                let profile = if action == "set-project-grant" || action == "projects" {
                    config::read(paths)?
                } else {
                    None
                };
                let storage = config::directory(paths).join("workspace.sqlite");
                let action = action.to_owned();
                return tokio::task::spawn_blocking(move || {
                    workspace::admin(
                        &storage,
                        &action,
                        payload,
                        profile.as_ref().map(|entry| entry.tunnel_id.as_str()),
                    )
                })
                .await
                .map_err(|_| error("项目或活动操作被中断"))?;
            }
            _ => {}
        }

        let request: Action =
            serde_json::from_value(payload).map_err(|_| error("连接操作参数无效"))?;
        let connection = match request.provider {
            Provider::Chatgpt => &mut connections.chatgpt,
            Provider::Gemini => &mut connections.gemini,
        };
        if connection
            .as_ref()
            .map(|current| current.runtime.generation)
            != request.generation
        {
            return Err(error("连接状态已更新，请刷新后重试"));
        }
        match action {
            "start" => {
                if connection
                    .as_ref()
                    .is_some_and(|current| !current.task.is_finished())
                {
                    return Err(error("连接已启动"));
                }
                let listener =
                    TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).await?;
                let host = listener.local_addr()?.to_string();
                let (stop, shutdown) = oneshot::channel();
                let (runtime, task) = match request.provider {
                    Provider::Chatgpt => {
                        let profile = config::read(paths)?.ok_or_else(|| {
                            error("请先保存 ChatGPT Tunnel ID 和 Runtime API Key")
                        })?;
                        if request.expected_revision != Some(profile.revision) {
                            return Err(error("ChatGPT 配置已更新，请刷新后启动"));
                        }
                        let runtime = Arc::new(Runtime::new(
                            Ingress::Private {
                                credential: random()?,
                                host,
                                tunnel_id: profile.tunnel_id.clone(),
                            },
                            paths,
                        )?);
                        let child = tunnel::start(
                            paths,
                            tunnel::find_on_path("tunnel-client")?,
                            &runtime,
                            listener.local_addr()?.port(),
                            Some(profile),
                        )?;
                        let task =
                            tokio::spawn(tunnel::run(listener, runtime.clone(), child, shutdown));
                        (runtime, task)
                    }
                    Provider::Gemini => {
                        let runtime = Arc::new(Runtime::new(Ingress::Public, paths)?);
                        let task = tokio::spawn(tunnel::run_gemini(
                            paths.clone(),
                            listener,
                            runtime.clone(),
                            shutdown,
                        ));
                        (runtime, task)
                    }
                };
                *connection = Some(Connection {
                    runtime,
                    stop,
                    task,
                });
                Ok(Value::Null)
            }
            "stop" => {
                if let Some(current) = connection.take() {
                    let _ = current.stop.send(());
                    let _ = current.task.await;
                }
                Ok(Value::Null)
            }
            "pairing-code" | "copy-url" if matches!(request.provider, Provider::Gemini) => {
                let current = connection
                    .as_ref()
                    .ok_or_else(|| error("请先启动 Gemini 连接"))?;
                let state = current.runtime.state.lock().unwrap();
                let origin = state
                    .origin
                    .as_ref()
                    .filter(|_| state.ready())
                    .ok_or_else(|| error("Gemini 公网地址尚未通过验证"))?;
                if action == "copy-url" {
                    return Ok(json!(format!("{}mcp", origin.as_str())));
                }
                Ok(json!(current
                    .runtime
                    .oauth
                    .lock()
                    .unwrap()
                    .issue_pairing_code()?))
            }
            _ => Err(ManagerError::UnknownChannel(format!("web-mcp:{action}"))),
        }
    }

    pub async fn shutdown(&self) {
        let mut connections = self.inner.lock().await;
        for connection in [connections.chatgpt.take(), connections.gemini.take()]
            .into_iter()
            .flatten()
        {
            let _ = connection.stop.send(());
            let _ = connection.task.await;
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
