// Pages Bridge：作为 Gemini 的一种入口模式内嵌在现有连接链路里。
// 只发起出站 WSS 连接，把 Relay 的请求转发到本机 MCP 监听端口，不启动独立服务进程。
use super::{config, error, http, oauth, AppPaths, Ingress, ManagerError, Runtime};
use futures_util::{SinkExt, StreamExt};
use reqwest::{redirect::Policy, Client};
use serde_json::{json, Value};
use std::{
    env,
    net::Ipv4Addr,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{mpsc, oneshot, Semaphore},
    time,
};
use tokio_tungstenite::{
    client_async_tls_with_config, connect_async,
    tungstenite::{client::IntoClientRequest, protocol::Message},
    MaybeTlsStream, WebSocketStream,
};
use url::Url;

const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 32 * 1024;
const MAX_FRAME_BYTES: usize = MAX_BODY_BYTES + MAX_HEADER_BYTES + 4;
const MAX_IN_FLIGHT: usize = 32;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
const CHECK_INTERVAL: Duration = Duration::from_secs(5);
const PING_INTERVAL: Duration = Duration::from_secs(25);

// 与 Pages Functions 的白名单保持一致；额外包含本项目的资源发现与提交授权路径。
const ROUTES: &[(&str, &[&str])] = &[
    ("/mcp", &["GET", "POST"]),
    ("/.well-known/oauth-protected-resource", &["GET"]),
    ("/.well-known/oauth-protected-resource/mcp", &["GET"]),
    ("/.well-known/oauth-authorization-server", &["GET"]),
    ("/oauth/register", &["POST"]),
    ("/oauth/authorize", &["GET"]),
    ("/oauth/consent", &["POST"]),
    ("/oauth/token", &["POST"]),
    ("/oauth/revoke", &["POST"]),
];

const HOP_BY_HOP: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "host",
    "content-length",
    "content-encoding",
    "accept-encoding",
];

#[derive(Clone)]
struct Settings {
    origin: Url,
    relay: Url,
    port: u16,
    token: String,
    proxy: Option<Url>,
}

pub(super) async fn run(
    paths: AppPaths,
    listener: TcpListener,
    runtime: Arc<Runtime>,
    shutdown: oneshot::Receiver<()>,
) {
    let settings = match settings(&runtime) {
        Ok(settings) => settings,
        Err(cause) => {
            runtime.state.lock().unwrap().error = Some(cause.to_string());
            return;
        }
    };
    // Pages 地址在配置时固定，不依赖临时地址发现。
    runtime.state.lock().unwrap().origin = Some(settings.origin.clone());

    let server = tokio::spawn(super::tunnel::serve(listener, runtime.clone()));
    let monitor = tokio::spawn(monitor(paths, runtime.clone(), settings.clone()));

    let mut shutdown = shutdown;
    let bridge = bridge_loop(runtime.clone(), settings);
    tokio::select! {
        _ = &mut shutdown => {}
        _ = bridge => {}
    }

    server.abort();
    monitor.abort();
    {
        let mut state = runtime.state.lock().unwrap();
        state.verified = None;
        state.admitted = None;
    }
    runtime.shell.shutdown_all();
    runtime.browser.shutdown_all();
    runtime.lsp.shutdown_all();
}

fn settings(runtime: &Runtime) -> Result<Settings, ManagerError> {
    let pages = match &runtime.ingress {
        Ingress::Pages(pages) => pages,
        _ => return Err(error("Pages Bridge 入口配置无效")),
    };
    let token = String::from_utf8(config::protect(&pages.encrypted_token, false)?)
        .map_err(|_| error("Bridge Token 无法读取，请重新保存"))?;
    let proxy = pages
        .proxy
        .as_deref()
        .map(Url::parse)
        .or_else(|| {
            ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"]
                .iter()
                .find_map(|key| env::var(key).ok())
                .filter(|value| !value.trim().is_empty())
                .map(|value| Url::parse(value.trim()))
        })
        .or_else(|| {
            crate::api::network_quality::detect_system_proxy()
                .ok()
                .flatten()
                .and_then(|proxy| proxy.https)
                .map(|value| Url::parse(&value))
        })
        .transpose()
        .map_err(|_| error("出站代理地址格式无效"))?
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.host().is_some());
    Ok(Settings {
        origin: pages.origin.clone(),
        relay: pages.relay.clone(),
        port: pages.port,
        token,
        proxy,
    })
}

// 就绪检查沿用现有 OAuth 发现与质询逻辑，只是把公网探测地址换成固定的 Pages 入口。
async fn monitor(paths: AppPaths, runtime: Arc<Runtime>, settings: Settings) {
    let local = match Client::builder().no_proxy().redirect(Policy::none()).build() {
        Ok(client) => client,
        Err(_) => return,
    };
    let mut public_builder = Client::builder().redirect(Policy::none());
    if let Some(proxy) = &settings.proxy {
        if let Ok(proxy) = reqwest::Proxy::all(proxy.as_str()) {
            public_builder = public_builder.proxy(proxy);
        }
    }
    let public = match public_builder.build() {
        Ok(client) => client,
        Err(_) => return,
    };
    let mut checks = time::interval(CHECK_INTERVAL);
    loop {
        checks.tick().await;
        // 先确认本机服务与 Relay 在线，并开放 20 秒授权窗口，
        // 现有 MCP 服务才会对公网质询返回 401 而不是 503。
        let probed = probe(&runtime, &settings, &local, &public).await;
        {
            let mut state = runtime.state.lock().unwrap();
            state.admitted = probed.then(Instant::now);
            if !probed {
                state.verified = None;
            }
        }
        let verified = probed && verify_public(&runtime, &settings, &public).await;
        let mut state = runtime.state.lock().unwrap();
        if verified {
            if !state.connected_once {
                let url = oauth::mcp_url(&settings.origin);
                if config::remember_gemini_url(&paths, &url).is_err() {
                    state.error = Some("无法保存 Gemini MCP 地址，请检查数据目录后重试".into());
                    return;
                }
            }
            state.verified = Some(Instant::now());
            state.admitted = Some(Instant::now());
            state.connected_once = true;
            state.record("ingress", Some(200), None);
        } else {
            state.verified = None;
            state.admitted = None;
        }
    }
}

async fn probe(
    runtime: &Runtime,
    settings: &Settings,
    local: &Client,
    public: &Client,
) -> bool {
    let local_url = Url::parse(&format!(
        "http://{}:{}{}",
        Ipv4Addr::LOCALHOST,
        settings.port,
        http::PROBE
    ))
    .unwrap();
    let probe = inspect_json(
        local,
        local_url,
        settings.origin.host_str(),
    )
    .await;
    if probe.0 != Some(200)
        || probe.1 != Some(json!({"generation":runtime.generation,"nonce":runtime.nonce}))
        || !runtime.oauth.lock().unwrap().owns_entry()
    {
        return false;
    }
    let health = inspect_json(public, public_url(&settings.origin, "/healthz"), None).await;
    health.0 == Some(200)
        && health.1.as_ref().and_then(|value| value["connected"].as_bool()) == Some(true)
}

// 单域名多设备时 origin 带 /d/<device> 前缀，公开探测 URL 直接拼接在该前缀之后。
fn public_url(origin: &Url, suffix: &str) -> Url {
    Url::parse(&format!(
        "{}{suffix}",
        origin.as_str().trim_end_matches('/')
    ))
    .unwrap()
}

async fn verify_public(runtime: &Runtime, settings: &Settings, public: &Client) -> bool {
    let probes = [
        (
            oauth::resource_metadata_url(&settings.origin),
            oauth::RESOURCE_METADATA,
        ),
        (
            oauth::server_metadata_url(&settings.origin),
            oauth::SERVER_METADATA,
        ),
    ];
    for (address, path) in probes {
        let Ok(url) = Url::parse(&address) else {
            return false;
        };
        let (status, document) = inspect_json(public, url, None).await;
        if status != Some(200) || document != oauth::metadata(&settings.origin, path, runtime.dcr) {
            return false;
        }
    }
    let expected = oauth::challenge(&settings.origin, false);
    let Ok(response) = public
        .get(public_url(&settings.origin, "/mcp"))
        .send()
        .await
    else {
        return false;
    };
    response.status() == expected.status()
        && response.headers().get(reqwest::header::WWW_AUTHENTICATE)
            == expected.headers().get(reqwest::header::WWW_AUTHENTICATE)
}

async fn inspect_json(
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
            _ => return (status, None),
        }
    }
    (status, serde_json::from_slice(&body).ok())
}

async fn bridge_loop(runtime: Arc<Runtime>, settings: Settings) {
    let mut delay = Duration::from_secs(1);
    loop {
        match connect(&settings).await {
            Ok(stream) => {
                delay = Duration::from_secs(1);
                runtime
                    .state
                    .lock()
                    .unwrap()
                    .record("bridge", None, Some("bridge_connected"));
                serve_socket(stream, &settings).await;
                runtime
                    .state
                    .lock()
                    .unwrap()
                    .record("bridge", None, Some("bridge_disconnected"));
            }
            Err(cause) => {
                runtime
                    .state
                    .lock()
                    .unwrap()
                    .record("bridge", None, Some(detail(&cause)));
            }
        }
        time::sleep(delay).await;
        delay = std::cmp::min(delay * 2, Duration::from_secs(30));
    }
}

fn detail(message: &str) -> &'static str {
    if message.contains("401") || message.contains("Unauthorized") {
        "bridge_unauthorized"
    } else {
        "bridge_connect_failed"
    }
}

async fn connect(settings: &Settings) -> Result<WebSocketStream<MaybeTlsStream<TcpStream>>, String> {
    let mut request = settings
        .relay
        .as_str()
        .into_client_request()
        .map_err(|cause| cause.to_string())?;
    request.headers_mut().insert(
        ::http::header::AUTHORIZATION,
        ::http::HeaderValue::from_str(&format!("Bearer {}", settings.token))
            .map_err(|cause| cause.to_string())?,
    );
    let stream = match &settings.proxy {
        Some(proxy) => {
            let socket = tunnel(proxy, &settings.relay).await?;
            client_async_tls_with_config(request, socket, None, None)
                .await
                .map_err(|cause| cause.to_string())?
                .0
        }
        None => connect_async(request)
            .await
            .map_err(|cause| cause.to_string())?
            .0,
    };
    Ok(stream)
}

// 通过 HTTP CONNECT 代理建立隧道，之后由 tungstenite 在隧道上完成 TLS 与 WS 握手。
async fn tunnel(proxy: &Url, relay: &Url) -> Result<TcpStream, String> {
    let host = relay.host_str().ok_or("Relay 地址无效")?;
    let port = relay.port_or_known_default().unwrap_or(443);
    let proxy_host = proxy.host_str().ok_or("代理地址无效")?;
    let proxy_port = proxy.port_or_known_default().unwrap_or(80);
    let mut socket = TcpStream::connect((proxy_host, proxy_port))
        .await
        .map_err(|cause| cause.to_string())?;
    let request = format!(
        "CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\nProxy-Connection: Keep-Alive\r\n\r\n"
    );
    socket
        .write_all(request.as_bytes())
        .await
        .map_err(|cause| cause.to_string())?;
    let mut response = Vec::new();
    let mut byte = [0u8; 1];
    while !response.ends_with(b"\r\n\r\n") {
        if response.len() > 8192 || socket.read_exact(&mut byte).await.is_err() {
            return Err("代理 CONNECT 响应无效".into());
        }
        response.push(byte[0]);
    }
    let status = std::str::from_utf8(&response)
        .ok()
        .and_then(|value| value.lines().next())
        .unwrap_or("");
    if !status.contains(" 200 ") {
        return Err(format!("代理 CONNECT 失败：{status}"));
    }
    Ok(socket)
}

async fn serve_socket(stream: WebSocketStream<MaybeTlsStream<TcpStream>>, settings: &Settings) {
    let (sink, mut source) = stream.split();
    let (tx, mut rx) = mpsc::channel::<Vec<u8>>(64);
    let writer = tokio::spawn(async move {
        let mut sink = sink;
        let mut ping = time::interval(PING_INTERVAL);
        loop {
            tokio::select! {
                frame = rx.recv() => match frame {
                    Some(frame) => {
                        if sink.send(Message::Binary(frame.into())).await.is_err() { break; }
                    }
                    None => break,
                },
                _ = ping.tick() => {
                    if sink.send(Message::Text("ping".into())).await.is_err() { break; }
                }
            }
        }
    });

    let Ok(client) = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(REQUEST_TIMEOUT)
        .build()
    else {
        writer.abort();
        return;
    };
    let base = Url::parse(&format!("http://{}:{}/", Ipv4Addr::LOCALHOST, settings.port)).unwrap();
    let host = settings.origin.host_str().unwrap_or("").to_owned();
    let permits = Arc::new(Semaphore::new(MAX_IN_FLIGHT));

    while let Some(message) = source.next().await {
        let data = match message {
            Ok(Message::Binary(data)) => data,
            Ok(Message::Close(_)) | Err(_) => break,
            _ => continue,
        };
        let Some((meta, body)) = decode_frame(&data) else {
            break;
        };
        if meta["type"] != "request" {
            break;
        }
        let Ok(permit) = permits.clone().acquire_owned().await else {
            break;
        };
        tokio::spawn(forward(
            client.clone(),
            base.clone(),
            host.clone(),
            meta,
            body,
            tx.clone(),
            permit,
        ));
    }
    writer.abort();
}

async fn forward(
    client: Client,
    base: Url,
    host: String,
    meta: Value,
    body: Vec<u8>,
    tx: mpsc::Sender<Vec<u8>>,
    _permit: tokio::sync::OwnedSemaphorePermit,
) {
    let request_id = meta["requestId"].as_str().unwrap_or("invalid").to_owned();
    let method = meta["method"].as_str().unwrap_or("").to_uppercase();
    let path = meta["path"].as_str().unwrap_or("");
    let query = meta["query"].as_str().unwrap_or("");
    if !ROUTES
        .iter()
        .any(|(route, methods)| *route == path && methods.contains(&method.as_str()))
        || query.len() > 16_384
        || body.len() > MAX_BODY_BYTES
    {
        send_error(&tx, &request_id, 404, "route_not_allowed", "Route is not allowed").await;
        return;
    }
    let Ok(mut target) = base.join(path.trim_start_matches('/')) else {
        send_error(&tx, &request_id, 400, "invalid_target", "Invalid local request target").await;
        return;
    };
    target.set_query((!query.is_empty()).then_some(query));
    if target.origin() != base.origin() {
        send_error(
            &tx,
            &request_id,
            400,
            "invalid_target",
            "Local request target is outside the local origin",
        )
        .await;
        return;
    }
    let mut request = client.request(
        ::http::Method::from_bytes(method.as_bytes()).unwrap_or(::http::Method::GET),
        target,
    );
    // Pages 删除了 host 头，这里按固定公网入口补齐，交给现有 MCP 服务校验。
    request = request.header(::http::header::HOST, host);
    if let Some(entries) = meta["headers"].as_array() {
        for entry in entries {
            let Some(pair) = entry.as_array() else { continue };
            let (Some(name), Some(value)) = (
                pair.first().and_then(Value::as_str),
                pair.get(1).and_then(Value::as_str),
            ) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if HOP_BY_HOP.contains(&lower.as_str()) || lower.starts_with("x-wc-relay-") {
                continue;
            }
            if let (Ok(name), Ok(value)) = (
                ::http::HeaderName::from_bytes(name.as_bytes()),
                ::http::HeaderValue::from_str(value),
            ) {
                request = request.header(name, value);
            }
        }
    }
    if method != "GET" && method != "HEAD" {
        request = request.body(body);
    }
    let Ok(response) = request.send().await else {
        send_error(
            &tx,
            &request_id,
            502,
            "local_unavailable",
            "Local MCP service is unavailable",
        )
        .await;
        return;
    };
    let status = response.status().as_u16();
    let mut headers: Vec<[String; 2]> = Vec::new();
    for (name, value) in response.headers() {
        let lower = name.as_str().to_ascii_lowercase();
        if lower == "set-cookie" || HOP_BY_HOP.contains(&lower.as_str()) {
            continue;
        }
        if let Ok(value) = value.to_str() {
            headers.push([name.as_str().to_owned(), value.to_owned()]);
        }
    }
    let mut response = response;
    let mut response_body = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) if response_body.len() + chunk.len() <= MAX_BODY_BYTES => {
                response_body.extend_from_slice(&chunk)
            }
            Ok(None) => break,
            _ => {
                send_error(
                    &tx,
                    &request_id,
                    502,
                    "response_too_large",
                    "Local response exceeds 8 MiB",
                )
                .await;
                return;
            }
        }
    }
    if let Some(frame) = encode_frame(
        json!({"type":"response","requestId":request_id,"status":status,"headers":headers}),
        &response_body,
    ) {
        let _ = tx.send(frame).await;
    }
}

async fn send_error(
    tx: &mpsc::Sender<Vec<u8>>,
    request_id: &str,
    status: u16,
    code: &str,
    message: &str,
) {
    let body = serde_json::to_vec(&json!({"error":code,"message":message})).unwrap_or_default();
    if let Some(frame) = encode_frame(
        json!({
            "type":"response","requestId":request_id,"status":status,
            "headers":[["content-type","application/json; charset=utf-8"],
                       ["cache-control","no-store"],
                       ["x-content-type-options","nosniff"]]
        }),
        &body,
    ) {
        let _ = tx.send(frame).await;
    }
}

fn decode_frame(data: &[u8]) -> Option<(Value, Vec<u8>)> {
    if data.len() < 4 || data.len() > MAX_FRAME_BYTES {
        return None;
    }
    let header_length = u32::from_be_bytes(data[..4].try_into().ok()?) as usize;
    if header_length == 0 || header_length > MAX_HEADER_BYTES || 4 + header_length > data.len() {
        return None;
    }
    let meta: Value = serde_json::from_slice(&data[4..4 + header_length]).ok()?;
    let body = data[4 + header_length..].to_vec();
    if meta["bodyLength"].as_u64() != Some(body.len() as u64) {
        return None;
    }
    Some((meta, body))
}

fn encode_frame(mut meta: Value, body: &[u8]) -> Option<Vec<u8>> {
    if body.len() > MAX_BODY_BYTES {
        return None;
    }
    meta["bodyLength"] = json!(body.len());
    let header = serde_json::to_vec(&meta).ok()?;
    if header.len() > MAX_HEADER_BYTES {
        return None;
    }
    let mut frame = Vec::with_capacity(4 + header.len() + body.len());
    frame.extend_from_slice(&(header.len() as u32).to_be_bytes());
    frame.extend_from_slice(&header);
    frame.extend_from_slice(body);
    Some(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_frames_round_trip_with_body_length() {
        let body = b"{\"jsonrpc\":\"2.0\",\"id\":1}".to_vec();
        let frame = encode_frame(
            json!({"type":"response","requestId":"abc","status":200,"headers":[]}),
            &body,
        )
        .unwrap();
        let (meta, decoded) = decode_frame(&frame).unwrap();
        assert_eq!(meta["bodyLength"], json!(body.len()));
        assert_eq!(meta["requestId"], "abc");
        assert_eq!(decoded, body);
        assert!(decode_frame(&frame[..frame.len() - 1]).is_none());
    }

    #[test]
    fn only_gateway_routes_are_forwarded() {
        let allowed = |method: &str, path: &str| {
            ROUTES
                .iter()
                .any(|(route, methods)| *route == path && methods.contains(&method))
        };
        assert!(allowed("POST", "/mcp"));
        assert!(allowed("GET", "/.well-known/oauth-protected-resource/mcp"));
        assert!(allowed("POST", "/oauth/consent"));
        assert!(!allowed("POST", "/api/users/create"));
        assert!(!allowed("GET", "/admin"));
        assert!(!allowed("DELETE", "/mcp"));
    }
}

#[cfg(test)]
#[cfg(windows)]
mod forwarding_tests {
    use super::*;
    use crate::core::paths::resolve_app_paths;
    use uuid::Uuid;

    #[test]
    fn relay_frames_are_forwarded_to_the_existing_mcp_service() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let root = std::env::temp_dir().join(format!("ai-manager-pages-{}", Uuid::new_v4()));
                let paths = resolve_app_paths(&root);
                let origin = "https://cloudflare-mcp.pages.dev";
                config::save_gemini(
                    &paths,
                    serde_json::from_value(json!({
                        "expectedRevision": 0, "mode": "pages", "dcr": true,
                        "origin": origin, "port": 8788,
                        "token": "0123456789abcdef0123456789abcdef0123456789abc",
                        "relayUrl": "wss://cloudflare-mcp-relay.example.workers.dev/bridge/connect"
                    }))
                    .unwrap(),
                )
                .unwrap();
                let profile = config::read_gemini(&paths).unwrap();
                let origin = profile.pages.as_ref().unwrap().origin.clone();
                let runtime = Arc::new(
                    Runtime::configured(
                        Ingress::Pages(profile.pages.unwrap()),
                        &paths,
                        profile.dcr,
                        profile.revision,
                    )
                    .unwrap(),
                );
                runtime.state.lock().unwrap().origin = Some(origin.clone());
                let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
                let base = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
                let server = tokio::spawn(super::super::tunnel::serve(listener, runtime.clone()));
                let client = Client::builder().no_proxy().redirect(Policy::none()).build().unwrap();
                let permits = Arc::new(Semaphore::new(4));
                let (tx, mut rx) = mpsc::channel(4);

                let forward = |meta: Value| {
                    let client = client.clone();
                    let base = base.clone();
                    let host = origin.host_str().unwrap().to_owned();
                    let tx = tx.clone();
                    let permit = permits.clone().try_acquire_owned().unwrap();
                    tokio::spawn(forward(client, base, host, meta, Vec::new(), tx, permit))
                };
                let request = |path: &str| {
                    json!({"type":"request","requestId":"r1","method":"GET","path":path,
                           "query":"","headers":[]})
                };
                forward(request("/.well-known/oauth-protected-resource/mcp")).await.unwrap();
                let frame = rx.recv().await.unwrap();
                let (meta, body) = decode_frame(&frame).unwrap();
                assert_eq!(meta["status"], 200);
                assert!(String::from_utf8_lossy(&body).contains("cloudflare-mcp.pages.dev"));

                forward(request("/api/admin")).await.unwrap();
                let frame = rx.recv().await.unwrap();
                let (meta, _) = decode_frame(&frame).unwrap();
                assert_eq!(meta["status"], 404);
                server.abort();
                let _ = std::fs::remove_dir_all(&root);
            });
    }
}
