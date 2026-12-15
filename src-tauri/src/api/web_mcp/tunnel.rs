use super::{
    config, error, http, oauth, AppPaths, Ingress, ManagerError, ProbeFailure, Runtime,
};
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
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader},
    net::TcpListener,
    process::{Child, Command},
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
            let key = profile.api_key()?;
            let no_proxy = env::var("NO_PROXY").unwrap_or_default();
            // Go 隧道客户端读取代理环境变量，未显式配置时沿用 Windows 系统代理。
            #[cfg(windows)]
            let no_proxy = {
                let proxy = if env::var_os("HTTPS_PROXY").is_none_or(|value| value.is_empty()) {
                    crate::api::network_quality::detect_system_proxy()?
                } else {
                    None
                };
                match proxy {
                    Some(crate::api::network_quality::SystemProxy {
                        https: Some(https),
                        no_proxy: bypass,
                        ..
                    }) => {
                        command.env("HTTPS_PROXY", https);
                        format!("{no_proxy},{}", bypass.unwrap_or_default())
                    }
                    _ => no_proxy,
                }
            };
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
        Ingress::Named(named) => {
            let token = String::from_utf8(config::protect(&named.encrypted_token, false)?)
                .map_err(|_| error("Cloudflare Tunnel Token 无法读取，请重新保存"))?;
            command
                .args(["tunnel", "--config"])
                .arg(config_file)
                .args(["--no-autoupdate", "--protocol", "http2", "run"])
                .env("TUNNEL_TOKEN", token)
                .stderr(Stdio::null());
        }
        Ingress::Pages(_) => return Err(error("Pages Bridge 不使用连接器进程")),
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
    // Pages Bridge 不需要 cloudflared 子进程，直接复用本机 MCP 监听与现有服务逻辑。
    if matches!(runtime.ingress, Ingress::Pages(_)) {
        super::pages_bridge::run(paths, listener, runtime, shutdown).await;
        return;
    }
    #[cfg(windows)]
    let binary = super::connector_files::prepare(&paths, &runtime, &mut shutdown).await;
    #[cfg(not(windows))]
    let binary = find_on_path(match &runtime.ingress {
        Ingress::Private { .. } => "tunnel-client",
        Ingress::Public | Ingress::Named(_) | Ingress::Pages(_) => "cloudflared",
    })
    .map(Some);
    let connector = (|| {
        let Some(binary) = binary? else {
            return Ok(None);
        };
        if !matches!(
            shutdown.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ) {
            return Ok(None);
        }
        start(
            &paths,
            binary,
            &runtime,
            listener.local_addr()?.port(),
            profile,
        )
        .map(Some)
    })();
    {
        let mut state = runtime.state.lock().unwrap();
        state.downloading = false;
        if let Err(cause) = &connector {
            state.error = Some(cause.to_string());
        }
    }
    if let Ok(Some(connector)) = connector {
        run(&paths, listener, runtime, connector, shutdown).await;
    }
}

async fn run(
    paths: &AppPaths,
    listener: TcpListener,
    runtime: Arc<Runtime>,
    mut connector: Connector,
    shutdown: oneshot::Receiver<()>,
) {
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
        let Ok(public) = Client::builder()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(4))
            .build()
        else {
            return "无法初始化公网健康检查";
        };
        let mut checks = time::interval(Duration::from_secs(5));
        checks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            checks.tick().await;
            match &runtime.ingress {
                Ingress::Private { .. } => {
                    if ready_chatgpt(&local, work).await {
                        let mut state = runtime.state.lock().unwrap();
                        state.verified = Some(Instant::now());
                        state.connected_once = true;
                    }
                }
                Ingress::Public | Ingress::Named(_) => {
                    let origin = runtime.state.lock().unwrap().origin.clone();
                    if let Some(origin) = origin {
                        let result = ready_gemini(&public, &origin, &runtime).await;
                        if result.is_ok() && !runtime.state.lock().unwrap().connected_once {
                            let url = origin.join("/mcp").unwrap();
                            if config::remember_gemini_url(paths, url.as_str()).is_err() {
                                return "无法保存 Gemini MCP 地址，请检查数据目录后重试";
                            }
                        }
                        runtime.state.lock().unwrap().finish_gemini_check(result);
                    }
                }
                Ingress::Pages(_) => unreachable!("Pages checks run in pages_bridge"),
            }
        }
    };
    let startup = async {
        time::sleep_until(time::Instant::from_std(started + Duration::from_secs(75))).await;
        if runtime.state.lock().unwrap().connected_once {
            std::future::pending::<()>().await;
        }
        "连接器未通过就绪检查，请核对凭据、组件版本和网络后重试"
    };
    let message = {
        let monitor = monitor.fuse();
        let startup = startup.fuse();
        let child = async {
            // Quick Tunnel 的失败原因在 stderr 中，先读完输出再处理退出。
            if let Some(stderr) = connector.child.stderr.take() {
                return read_quick_tunnel(stderr, &runtime).await;
            }
            match connector.child.wait().await {
                Ok(_) => "连接器已退出，请核对凭据、组件版本和网络后重试".into(),
                Err(_) => "无法读取连接器进程状态".into(),
            }
        }
        .fuse();
        let server = serve(listener, runtime.clone()).fuse();
        let shutdown = shutdown.fuse();
        pin_mut!(monitor, startup, child, server, shutdown);
        select! {
            message = monitor => Some(message.into()),
            message = startup => Some(message.into()),
            message = child => Some(message),
            () = server => Some("本机 MCP 监听已停止".into()),
            _ = shutdown => None,
        }
    };
    {
        let mut state = runtime.state.lock().unwrap();
        state.verified = None;
        state.admitted = None;
        state.error = message;
    }
    runtime.shell.shutdown_all();
    runtime.browser.shutdown_all();
    runtime.lsp.shutdown_all();
    let _ = connector.child.kill().await;
}

async fn read_quick_tunnel(stderr: impl AsyncRead + Unpin, runtime: &Runtime) -> String {
    let mut reader = BufReader::new(stderr);
    let matcher =
        regex::Regex::new(r"\|\s*(https://[a-z0-9]+(?:-[a-z0-9]+)+\.trycloudflare\.com)\s*\|\s*$")
            .unwrap();
    let mut line = Vec::new();
    let mut resolved = false;
    let mut message = "Cloudflare Quick Tunnel 在生成公网地址前退出".to_owned();
    loop {
        line.clear();
        match (&mut reader).take(8192).read_until(b'\n', &mut line).await {
            Ok(0) => return message,
            Ok(_) => {}
            Err(_) => return "无法读取 cloudflared 的运行输出".into(),
        }
        if resolved {
            continue;
        }
        let line = String::from_utf8_lossy(&line);
        if let Some(url) = matcher
            .captures(&line)
            .and_then(|captures| captures.get(1))
            .and_then(|value| Url::parse(value.as_str()).ok())
        {
            runtime.state.lock().unwrap().origin = Some(url);
            message = "Cloudflare Quick Tunnel 连接器已退出".into();
            resolved = true;
        } else if let Some(status) = line
            .split_once("quick tunnel provisioning failed with status ")
            .and_then(|(_, suffix)| suffix.split([':', ' ', '\r', '\n']).next())
            .and_then(|status| status.parse::<u16>().ok())
            .filter(|status| (400..=599).contains(status))
        {
            message = if status == 429 {
                "Cloudflare Quick Tunnel 申请被限流（HTTP 429），请稍后重试".into()
            } else {
                format!("Cloudflare Quick Tunnel 申请失败（HTTP {status}）")
            };
        } else if line.contains("failed to request quick Tunnel") {
            message = "无法访问 Cloudflare Quick Tunnel 申请接口，请检查网络后重试".into();
        } else if line.contains("quick tunnel provisioning failed") {
            message = "Cloudflare Quick Tunnel 申请失败，请稍后重试".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_tunnel_reports_provisioning_errors_before_exit() {
        let fixture = crate::core::paths::resolve_app_paths(&std::env::temp_dir());
        let runtime = Runtime::new(Ingress::Public, &fixture).unwrap();
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                let message = read_quick_tunnel(
                    &b"quick tunnel provisioning failed with status 429: [10000] Tunnelstore request failed"[..],
                    &runtime,
                ).await;
                assert_eq!(message, "Cloudflare Quick Tunnel 申请被限流（HTTP 429），请稍后重试");

                let message = read_quick_tunnel(
                    &b"quick tunnel provisioning failed with status 503\r\n"[..],
                    &runtime,
                ).await;
                assert_eq!(message, "Cloudflare Quick Tunnel 申请失败（HTTP 503）");
                assert!(runtime.state.lock().unwrap().origin.is_none());

                let message = read_quick_tunnel(
                    &b"INF |  https://example-quick.trycloudflare.com  |\r\n"[..],
                    &runtime,
                ).await;
                assert_eq!(message, "Cloudflare Quick Tunnel 连接器已退出");
                assert_eq!(
                    runtime.state.lock().unwrap().origin.as_ref().unwrap().host_str(),
                    Some("example-quick.trycloudflare.com")
                );
            });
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
    let ready = client
        .get(base.join("/readyz").unwrap())
        .send()
        .await
        .is_ok_and(|response| response.status().is_success());
    // 本机 /readyz 通过时，隧道仍可能一次也未成功轮询 OpenAI。
    ready
        && fetch_json(client, base.join("/health/control-plane").unwrap())
            .await
            .is_some_and(|health| health["status"] == "ok")
}

async fn ready_gemini(client: &Client, origin: &Url, runtime: &Runtime) -> Result<(), ProbeFailure> {
    check_route(
        runtime,
        client,
        origin.join(http::PROBE).unwrap(),
        "ingress",
        None,
    )
    .await?;
    runtime.state.lock().unwrap().admitted = Some(Instant::now());
    verify_gemini_oauth(runtime, client, origin).await
}

pub(super) async fn check_route(
    runtime: &Runtime,
    client: &Client,
    url: Url,
    stage: &'static str,
    host: Option<&str>,
) -> Result<(), ProbeFailure> {
    let (status, probe) = inspect_json(client, url, host).await;
    let valid =
        probe == Some(serde_json::json!({"generation":runtime.generation,"nonce":runtime.nonce}));
    let detail = probe_detail(status, 200, valid).or_else(
        || match runtime.oauth.lock().unwrap().entry_ownership() {
            Ok(true) => None,
            Ok(false) => Some("entry_changed"),
            Err(_) => Some("entry_read_failed"),
        },
    );
    record_probe(runtime, stage, status, detail)
}

pub(super) async fn verify_gemini_oauth(
    runtime: &Runtime,
    client: &Client,
    origin: &Url,
) -> Result<(), ProbeFailure> {
    for (stage, address, path) in [
        (
            "resourceMetadata",
            oauth::resource_metadata_url(origin),
            oauth::RESOURCE_METADATA,
        ),
        (
            "serverMetadata",
            oauth::server_metadata_url(origin),
            oauth::SERVER_METADATA,
        ),
    ] {
        let (status, document) = inspect_json(client, Url::parse(&address).unwrap(), None).await;
        let valid = document == oauth::metadata(origin, path, runtime.dcr);
        record_probe(runtime, stage, status, probe_detail(status, 200, valid))?;
    }
    let response = client.get(oauth::mcp_url(origin)).send().await.ok();
    let status = response.as_ref().map(|response| response.status().as_u16());
    let expected = oauth::challenge(origin, false);
    let valid = response.is_some_and(|response| {
        response.status() == expected.status()
            && response.headers().get(reqwest::header::WWW_AUTHENTICATE)
                == expected.headers().get(reqwest::header::WWW_AUTHENTICATE)
    });
    record_probe(runtime, "challenge", status, probe_detail(status, 401, valid))
}

pub(super) fn record_probe(
    runtime: &Runtime,
    stage: &'static str,
    status: Option<u16>,
    detail: Option<&'static str>,
) -> Result<(), ProbeFailure> {
    runtime.state.lock().unwrap().record(stage, status, detail);
    match detail {
        Some(detail) => Err(ProbeFailure {
            stage,
            status,
            detail,
        }),
        None => Ok(()),
    }
}

pub(super) fn probe_detail(status: Option<u16>, expected: u16, valid: bool) -> Option<&'static str> {
    match status {
        None => Some("network_error"),
        Some(actual) if actual != expected => Some("http_error"),
        Some(_) if !valid => Some("unexpected_response"),
        Some(_) => None,
    }
}

async fn fetch_json(client: &Client, url: Url) -> Option<Value> {
    inspect_json(client, url, None).await.1
}

pub(super) async fn inspect_json(
    client: &Client,
    url: Url,
    host: Option<&str>,
) -> (Option<u16>, Option<Value>) {
    let mut request = client
        .get(url)
        .header(reqwest::header::CACHE_CONTROL, "no-cache");
    if let Some(host) = host {
        request = request.header(reqwest::header::HOST, host);
    }
    let Ok(mut response) = request.send().await else {
        return (None, None);
    };
    let status = Some(response.status().as_u16());
    if !response.status().is_success() {
        return (status, None);
    }
    let mut body = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) if body.len() + chunk.len() <= 8192 => body.extend_from_slice(&chunk),
            Ok(None) => break,
            Err(_) => return (None, None),
            Ok(Some(_)) => return (status, None),
        }
    }
    (status, serde_json::from_slice(&body).ok())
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
