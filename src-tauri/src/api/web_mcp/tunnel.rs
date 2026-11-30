use super::{config, error, http, oauth, AppPaths, Ingress, ManagerError, Runtime};
use futures_util::{pin_mut, select, FutureExt};
use hyper::{server::conn::http1, service::service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use reqwest::{redirect::Policy, Client};
use serde_json::Value;
use std::{
    convert::Infallible,
    env,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    net::TcpListener,
    process::{Child, ChildStderr, Command},
    sync::oneshot,
    task::JoinSet,
    time::{self, MissedTickBehavior},
};
use url::Url;

pub(super) struct Connector {
    child: Child,
    work: RunFiles,
}

struct RunFiles(PathBuf);

impl Drop for RunFiles {
    fn drop(&mut self) {
        for file in ["connector.yml", "health-url"] {
            let _ = std::fs::remove_file(self.0.join(file));
        }
        let _ = std::fs::remove_dir(&self.0);
    }
}

#[cfg(not(windows))]
fn find_on_path(executable: &str) -> Result<PathBuf, ManagerError> {
    let name = format!("{executable}{}", env::consts::EXE_SUFFIX);
    env::var_os("PATH")
        .and_then(|path| {
            env::split_paths(&path)
                .filter(|dir| dir.is_absolute())
                .map(|dir| dir.join(&name))
                .find(|candidate| candidate.is_file())
        })
        .ok_or_else(|| {
            error(format!(
                "未找到 {executable}。请安装并加入 PATH，然后重新打开 AI Manager"
            ))
        })
}

pub(super) fn start(
    paths: &AppPaths,
    binary: PathBuf,
    runtime: &Runtime,
    port: u16,
    profile: Option<config::Profile>,
) -> Result<Connector, ManagerError> {
    let directory = config::directory(paths)
        .join("run")
        .join(runtime.generation.to_string());
    std::fs::create_dir_all(&directory)?;
    let work = RunFiles(directory.canonicalize()?);
    let config_file = work.0.join("connector.yml");
    std::fs::write(&config_file, "{}\n")?;
    let mut command = Command::new(&binary);
    command
        .current_dir(&work.0)
        .kill_on_drop(true)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    // 显式传递系统运行所需变量，连接器不继承桌面进程中的其他账户凭据和配置。
    for key in [
        "SystemRoot",
        "WINDIR",
        "LOCALAPPDATA",
        "USERPROFILE",
        "HOME",
        "TMP",
        "TEMP",
        "TMPDIR",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "NO_PROXY",
    ] {
        if let Some(value) = env::var_os(key) {
            command.env(key, value);
        }
    }
    #[cfg(windows)]
    command.creation_flags(0x08000000);

    match &runtime.ingress {
        Ingress::Private { credential, .. } => {
            let profile = profile.ok_or_else(|| error("缺少 ChatGPT 连接配置"))?;
            let key = String::from_utf8(config::protect(&profile.encrypted_key, false)?)
                .map_err(|_| error("Runtime API Key 无法读取，请重新保存"))?;
            let no_proxy = env::var("NO_PROXY").unwrap_or_default();
            command
                .arg("run")
                .env("TUNNEL_CLIENT_CONFIG", &config_file)
                .env("CONTROL_PLANE_TUNNEL_ID", profile.tunnel_id)
                .env("CONTROL_PLANE_API_KEY", key)
                .env("MCP_SERVER_URL", format!("http://127.0.0.1:{port}/mcp"))
                .env("MCP_OAUTH_DISCOVERY", "disabled")
                .env("MCP_RUNTIME_HEADER_VALUE", credential)
                .args([
                    "--mcp.extra-headers",
                    "X-AI-Manager-Local-Key: env:MCP_RUNTIME_HEADER_VALUE",
                ])
                .env("HEALTH_LISTEN_ADDR", "127.0.0.1:0")
                .env("HEALTH_URL_FILE", work.0.join("health-url"))
                .env("NO_PROXY", format!("127.0.0.1,localhost,{no_proxy}"))
                .stderr(Stdio::null());
        }
        Ingress::Public => {
            command
                .args(["tunnel", "--config"])
                .arg(config_file)
                .args([
                    "--no-autoupdate",
                    "--protocol",
                    "http2",
                    "--url",
                    &format!("http://127.0.0.1:{port}"),
                ])
                .stderr(Stdio::piped());
        }
    }
    let child = command
        .spawn()
        .map_err(|cause| error(format!("无法启动 {}（{cause}）", binary.display())))?;
    Ok(Connector { child, work })
}

pub(super) async fn run_connection(
    paths: AppPaths,
    listener: TcpListener,
    runtime: Arc<Runtime>,
    profile: Option<config::Profile>,
    mut shutdown: oneshot::Receiver<()>,
) {
    #[cfg(windows)]
    let binary = super::connector_files::prepare(&paths, &runtime, &mut shutdown).await;
    #[cfg(not(windows))]
    let binary = find_on_path(match &runtime.ingress {
        Ingress::Private { .. } => "tunnel-client",
        Ingress::Public => "cloudflared",
    })
    .map(Some);
    let connector = (|| {
        let Some(binary) = binary? else {
            return Ok(None);
        };
        if !matches!(shutdown.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
            return Ok(None);
        }
        start(&paths, binary, &runtime, listener.local_addr()?.port(), profile).map(Some)
    })();
    {
        let mut state = runtime.state.lock().unwrap();
        state.downloading = false;
        if let Err(cause) = &connector {
            state.error = Some(cause.to_string());
        }
    }
    if let Ok(Some(connector)) = connector {
        run(listener, runtime, connector, shutdown).await;
    }
}

pub(super) async fn run(
    listener: TcpListener,
    runtime: Arc<Runtime>,
    mut connector: Connector,
    shutdown: oneshot::Receiver<()>,
) {
    let diagnostics = connector.child.stderr.take();
    let started = Instant::now();
    let work = &connector.work.0;
    let monitor = async {
        let Ok(local) = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .build()
        else {
            return "无法初始化本机健康检查";
        };
        let Ok(public) = Client::builder().redirect(Policy::none()).build() else {
            return "无法初始化公网健康检查";
        };
        let mut checks = time::interval(Duration::from_secs(5));
        checks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            checks.tick().await;
            let verified = match &runtime.ingress {
                Ingress::Private { .. } => ready_chatgpt(&local, work).await,
                Ingress::Public => {
                    let origin = runtime.state.lock().unwrap().origin.clone();
                    if let Some(origin) = origin {
                        ready_gemini(&public, &origin, &runtime).await
                    } else {
                        false
                    }
                }
            };
            if verified {
                runtime.state.lock().unwrap().verified = Some(Instant::now());
            }
        }
    };
    let startup = async {
        time::sleep_until(time::Instant::from_std(started + Duration::from_secs(75))).await;
        if runtime.state.lock().unwrap().verified.is_some() {
            std::future::pending::<()>().await;
        }
        "连接器未通过就绪检查，请核对凭据、组件版本和网络后重试"
    };
    let message = {
        let monitor = monitor.fuse();
        let startup = startup.fuse();
        let child = connector.child.wait().fuse();
        let origin = read_origin(diagnostics, &runtime).fuse();
        let server = serve(listener, runtime.clone()).fuse();
        let shutdown = shutdown.fuse();
        pin_mut!(monitor, startup, child, origin, server, shutdown);
        select! {
            message = monitor => Some(message),
            message = startup => Some(message),
            result = child => Some(match result {
                Ok(_) => "连接器已退出，请核对凭据、组件版本和网络后重试",
                Err(_) => "无法读取连接器进程状态",
            }),
            () = origin => Some("无法读取 Cloudflare Quick Tunnel 的公网地址"),
            () = server => Some("本机 MCP 监听已停止"),
            _ = shutdown => None,
        }
    };
    {
        let mut state = runtime.state.lock().unwrap();
        state.verified = None;
        state.origin = None;
        state.error = message.map(str::to_string);
    }
    let _ = connector.child.kill().await;
}

async fn read_origin(stderr: Option<ChildStderr>, runtime: &Runtime) {
    let Some(stderr) = stderr else {
        return std::future::pending::<()>().await;
    };
    let mut reader = BufReader::new(stderr);
    let matcher =
        regex::Regex::new(r"\|\s*(https://[a-z0-9]+(?:-[a-z0-9]+)+\.trycloudflare\.com)\s*\|\s*$")
            .unwrap();
    let mut line = Vec::new();
    let mut resolved = false;
    loop {
        line.clear();
        let read = match (&mut reader).take(8192).read_until(b'\n', &mut line).await {
            Ok(read) => read,
            Err(_) => return,
        };
        if read == 0 {
            if resolved {
                std::future::pending::<()>().await;
            }
            return;
        }
        if !resolved && line.last() == Some(&b'\n') {
            if let Some(url) = matcher
                .captures(&String::from_utf8_lossy(&line))
                .and_then(|captures| captures.get(1))
                .and_then(|value| Url::parse(value.as_str()).ok())
            {
                runtime.state.lock().unwrap().origin = Some(url);
                resolved = true;
            }
        }
    }
}

async fn ready_chatgpt(client: &Client, work: &Path) -> bool {
    let Ok(bytes) = tokio::fs::read(work.join("health-url")).await else {
        return false;
    };
    let Ok(base) = std::str::from_utf8(&bytes) else {
        return false;
    };
    let Ok(base) = Url::parse(base.trim()) else {
        return false;
    };
    if base.scheme() != "http"
        || base.host() != Some(url::Host::Ipv4(Ipv4Addr::LOCALHOST))
        || base.port().is_none()
        || !base.username().is_empty()
        || base.password().is_some()
    {
        return false;
    }
    client
        .get(base.join("/readyz").unwrap())
        .send()
        .await
        .is_ok_and(|response| response.status().is_success())
}

async fn ready_gemini(client: &Client, origin: &Url, runtime: &Runtime) -> bool {
    let Some(probe) = fetch_json(client, origin.join(http::PROBE).unwrap()).await else {
        return false;
    };
    if probe != serde_json::json!({"generation":runtime.generation,"nonce":runtime.nonce}) {
        return false;
    }
    for path in [oauth::RESOURCE_METADATA, oauth::SERVER_METADATA] {
        if fetch_json(client, origin.join(path).unwrap()).await != oauth::metadata(origin, path) {
            return false;
        }
    }
    true
}

async fn fetch_json(client: &Client, url: Url) -> Option<Value> {
    let mut response = client
        .get(url)
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if body.len() + chunk.len() > 8192 {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).ok()
}

pub(super) async fn serve(listener: TcpListener, runtime: Arc<Runtime>) {
    let mut connections = JoinSet::new();
    loop {
        let available = !connections.is_empty();
        let stream = {
            let accept = listener.accept().fuse();
            let completed = async {
                if available {
                    connections.join_next().await;
                } else {
                    std::future::pending::<()>().await;
                }
            }
            .fuse();
            pin_mut!(accept, completed);
            select! {
                result = accept => Some(result),
                () = completed => None,
            }
        };
        let Some(result) = stream else {
            continue;
        };
        let Ok((stream, _)) = result else {
            return;
        };
        if connections.len() >= 32 {
            continue;
        }
        let runtime = runtime.clone();
        connections.spawn(async move {
            let handler = service_fn(move |request| {
                let runtime = runtime.clone();
                async move { Ok::<_, Infallible>(http::handle(request, runtime).await) }
            });
            let _ = http1::Builder::new()
                .timer(TokioTimer::new())
                .keep_alive(false)
                .max_headers(48)
                .serve_connection(TokioIo::new(stream), handler)
                .await;
        });
    }
}
