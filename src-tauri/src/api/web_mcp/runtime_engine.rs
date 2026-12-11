use super::{
    config, error, http, project_files, random, workspace, AppPaths, ManagerError, Provider,
    Runtime,
};
use bytes::Bytes;
use futures_util::StreamExt;
use http::{header, request::Parts, Method, StatusCode};
use hyper::body::Incoming;
use reqwest::{redirect::Policy, Client};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    env, fs, io,
    net::{Ipv4Addr, SocketAddr, TcpListener as StdTcpListener},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    process::{Child, ChildStdin, Command},
    sync::mpsc,
    time,
};

pub(super) const ENGINE_MODE_BUILTIN: &str = "builtin";
pub(super) const ENGINE_MODE_FULL: &str = "full";

const BRAND_ID: &str = "ai-manager-web-mcp";
const BRAND_TITLE: &str = "AI Manager Web MCP";
const BRAND_SHORT: &str = "Web MCP";
const MCP_APP_MIME: &str = "text/html;profile=mcp-app";

const PROXY_BODY_LIMIT: usize = 16 * 1024 * 1024;
const SERVER_STARTUP_TIMEOUT: Duration = Duration::from_secs(20);
const RUNNER_CONNECT_WAIT: Duration = Duration::from_secs(6);
const TOOL_EXPOSURE_ALL: &str = r#"{"adaptive":{"goals":true,"agent_continuation":true,"job_continuation":true},"cli":{"goals":false,"agent_continuation":false,"job_continuation":false}}"#;

const BINARY_PAIRS: &[(&str, &str)] = &[
    ("web-mcp-server", "web-mcp-runner"),
    ("webcodex-server", "webcodex-runner"),
];

const FORWARDED_REQUEST_HEADERS: &[&str] = &[
    "content-type",
    "accept",
    "mcp-protocol-version",
    "mcp-session-id",
    "mcp-method",
    "mcp-name",
    "last-event-id",
    "x-openai-session",
    "x-openai-subject",
    "x-webcodex-mcp-profile",
    "x-webcodex-mcp-budget-secs",
    "x-webcodex-mcp-surface",
    "x-webcodex-mcp-project",
];

const FORWARDED_RESPONSE_HEADERS: &[&str] = &[
    "content-type",
    "mcp-session-id",
    "mcp-protocol-version",
    "cache-control",
    "www-authenticate",
    "x-content-type-options",
    "referrer-policy",
    "vary",
];

#[derive(Clone, Debug)]
pub(super) struct ResolvedBinaries {
    pub directory: PathBuf,
    pub server: PathBuf,
    pub runner: PathBuf,
}

pub(super) struct EngineEndpoint {
    pub base_url: String,
    pub token: String,
    pub client: Client,
    pub registry_dir: PathBuf,
    pub runner_config_path: PathBuf,
}

pub(super) struct ManagedEngine {
    pub endpoint: Arc<EngineEndpoint>,
    server_child: Child,
    server_stdin: Option<ChildStdin>,
    runner_child: Child,
    runner_stdin: Option<ChildStdin>,
}

fn binary_name(base: &str) -> String {
    format!("{base}{}", env::consts::EXE_SUFFIX)
}

fn default_runtime_dir(paths: &AppPaths) -> PathBuf {
    config::directory(paths).join("runtime")
}

fn candidate_dirs(paths: &AppPaths, configured_dir: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let trimmed = configured_dir.trim();
    if !trimmed.is_empty() {
        dirs.push(PathBuf::from(trimmed));
        return dirs;
    }
    dirs.push(default_runtime_dir(paths));
    if let Ok(exe) = env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("web-mcp-runtime"));
            dirs.push(parent.to_path_buf());
        }
    }
    if let Ok(cwd) = env::current_dir() {
        for rel in [
            "web-mcp-runtime",
            "../webcodex/target/dogfood",
            "../webcodex/target/release",
            "../webcodex/target/debug",
        ] {
            dirs.push(cwd.join(rel));
        }
    }
    if let Some(path_env) = env::var_os("PATH") {
        for dir in env::split_paths(&path_env) {
            if dir.is_absolute() {
                dirs.push(dir);
            }
        }
    }
    dirs
}

fn find_pair_in_dir(dir: &Path) -> Option<ResolvedBinaries> {
    for (server_base, runner_base) in BINARY_PAIRS {
        let server = dir.join(binary_name(server_base));
        let runner = dir.join(binary_name(runner_base));
        if server.is_file() && runner.is_file() {
            return Some(ResolvedBinaries {
                directory: dir.to_path_buf(),
                server,
                runner,
            });
        }
    }
    None
}

pub(super) fn resolve_binaries(paths: &AppPaths, configured_dir: &str) -> Option<ResolvedBinaries> {
    for dir in candidate_dirs(paths, configured_dir) {
        if let Some(found) = find_pair_in_dir(&dir) {
            return Some(found);
        }
    }
    None
}

pub(super) fn inspect_binaries(paths: &AppPaths, configured_dir: &str) -> Value {
    let trimmed = configured_dir.trim();
    if let Some(resolved) = resolve_binaries(paths, trimmed) {
        return json!({
            "ready": true,
            "serverAvailable": true,
            "runnerAvailable": true,
            "resolvedDir": resolved.directory.to_string_lossy(),
            "defaultDir": default_runtime_dir(paths).to_string_lossy()
        });
    }
    let probe_dir = if !trimmed.is_empty() {
        PathBuf::from(trimmed)
    } else {
        default_runtime_dir(paths)
    };
    let server_available = BINARY_PAIRS
        .iter()
        .any(|(server, _)| probe_dir.join(binary_name(server)).is_file());
    let runner_available = BINARY_PAIRS
        .iter()
        .any(|(_, runner)| probe_dir.join(binary_name(runner)).is_file());
    json!({
        "ready": false,
        "serverAvailable": server_available,
        "runnerAvailable": runner_available,
        "resolvedDir": Value::Null,
        "defaultDir": default_runtime_dir(paths).to_string_lossy()
    })
}

fn toml_basic_string(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t");
    format!("\"{escaped}\"")
}

fn clean_path_string(path: &Path) -> String {
    let normalized = project_files::program_path(path);
    normalized.to_string_lossy().into_owned()
}

pub(super) fn sync_registry_and_runner_config(
    workspace_db: &Path,
    provider: Provider,
    binding: &str,
    server_url: &str,
    token: &str,
    registry_dir: &Path,
    runner_config_path: &Path,
) -> Result<(), ManagerError> {
    fs::create_dir_all(registry_dir)?;
    if let Some(parent) = runner_config_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let granted = workspace::granted_projects(workspace_db, provider, binding)?;
    let mut expected_files = BTreeSet::new();
    let mut allowed_roots = BTreeSet::new();

    for item in &granted {
        let mut effective = PathBuf::from(&item.root);
        if !item.relative_root.is_empty() {
            effective.push(&item.relative_root);
        }
        let resolved = effective.canonicalize().unwrap_or(effective);
        let path_str = clean_path_string(&resolved);
        allowed_roots.insert(path_str.clone());

        let file_name = format!("{}.toml", item.id);
        expected_files.insert(file_name.clone());

        let mut content = String::new();
        content.push_str(&format!("id = {}\n", toml_basic_string(&item.id)));
        content.push_str(&format!("name = {}\n", toml_basic_string(&item.name)));
        content.push_str(&format!("path = {}\n", toml_basic_string(&path_str)));
        content.push_str("registration_source = \"explicit\"\n");
        content.push_str(&format!("allow_patch = {}\n", item.allow_write));
        fs::write(registry_dir.join(file_name), content)?;
    }

    if let Ok(entries) = fs::read_dir(registry_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("toml") {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if !expected_files.contains(name) {
                        let _ = fs::remove_file(path);
                    }
                }
            }
        }
    }

    if allowed_roots.is_empty() {
        let fallback = registry_dir
            .canonicalize()
            .unwrap_or_else(|_| registry_dir.to_path_buf());
        allowed_roots.insert(clean_path_string(&fallback));
    }

    let registry_dir_str = clean_path_string(
        &registry_dir
            .canonicalize()
            .unwrap_or_else(|_| registry_dir.to_path_buf()),
    );
    let roots_toml = allowed_roots
        .iter()
        .map(|root| toml_basic_string(root))
        .collect::<Vec<_>>()
        .join(", ");

    let runner_toml = format!(
        "server_url = {}\n\
         token = {}\n\
         client_id = \"local\"\n\
         display_name = \"AI Manager 网页 MCP 本机工作区\"\n\
         owner = \"ai-manager\"\n\
         transport = \"websocket\"\n\
         project_registry_dir = {}\n\
         poll_interval_ms = 1000\n\
         \n\
         [capabilities]\n\
         shell = true\n\
         git = true\n\
         \n\
         [policy]\n\
         allow_raw_shell = true\n\
         allow_cwd_anywhere = false\n\
         allowed_roots = [{}]\n\
         max_timeout_secs = 3600\n\
         max_output_bytes = 262144\n",
        toml_basic_string(server_url),
        toml_basic_string(token),
        toml_basic_string(&registry_dir_str),
        roots_toml,
    );
    fs::write(runner_config_path, runner_toml)?;
    Ok(())
}

pub(super) async fn sync_and_reload(
    endpoint: &EngineEndpoint,
    workspace_db: &Path,
    provider: Provider,
    binding: &str,
) {
    if sync_registry_and_runner_config(
        workspace_db,
        provider,
        binding,
        &endpoint.base_url,
        &endpoint.token,
        &endpoint.registry_dir,
        &endpoint.runner_config_path,
    )
    .is_err()
    {
        return;
    }
    let _ = endpoint
        .client
        .post(format!("{}/api/tools/call", endpoint.base_url))
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", endpoint.token),
        )
        .json(&json!({
            "tool": "reload_runner_config",
            "params": { "client_id": "local" }
        }))
        .send()
        .await;
}

fn reserve_loopback_port() -> Result<u16, ManagerError> {
    let listener = StdTcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
        .map_err(|cause| error(format!("无法分配本机网页 MCP 完整引擎端口（{cause}）")))?;
    let port = listener
        .local_addr()
        .map_err(|cause| error(format!("无法读取网页 MCP 完整引擎端口（{cause}）")))?
        .port();
    drop(listener);
    Ok(port)
}

impl ManagedEngine {
    pub(super) async fn start(
        paths: &AppPaths,
        runtime: &Runtime,
    ) -> Result<Self, ManagerError> {
        let binaries = resolve_binaries(paths, &runtime.engine_dir).ok_or_else(|| {
            let default_dir = default_runtime_dir(paths);
            error(format!(
                "未找到网页 MCP 完整引擎组件（web-mcp-server / web-mcp-runner）。请将其放入 {}，或在高级设置中指定组件目录",
                default_dir.display()
            ))
        })?;

        let (provider, binding) = runtime.binding();
        let state_root = config::directory(paths)
            .join("runtime-state")
            .join(provider.name());
        let data_dir = state_root.join("data");
        let registry_dir = state_root.join("project-registry");
        let runner_config_path = state_root.join("runner.toml");
        fs::create_dir_all(&data_dir)?;
        fs::create_dir_all(&registry_dir)?;

        let port = reserve_loopback_port()?;
        let listen_addr = format!("127.0.0.1:{port}");
        let base_url = format!("http://{listen_addr}");
        let token = random()?;

        sync_registry_and_runner_config(
            &runtime.workspace,
            provider,
            binding,
            &base_url,
            &token,
            &registry_dir,
            &runner_config_path,
        )?;

        let mut server_cmd = Command::new(&binaries.server);
        server_cmd
            .arg("--stop-on-stdin-eof")
            .current_dir(&state_root)
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .env("WEBCODEX_ADDR", &listen_addr)
            .env("WEBCODEX_DATA", &data_dir)
            .env("WEBCODEX_TOKEN", &token)
            .env("WEBCODEX_AUTHORITY_MODE", "trusted_agent")
            .env("WEBCODEX_MCP_APPS_ENABLED", "true")
            .env("WEBCODEX_MCP_TOOL_EXPOSURE", TOOL_EXPOSURE_ALL)
            .env("WEBCODEX_INSTANCE_NAME", BRAND_TITLE);
        if let Some(origin) = runtime.state.lock().unwrap().origin.as_ref() {
            server_cmd.env("WEBCODEX_PUBLIC_URL", origin.as_str().trim_end_matches('/'));
        }
        #[cfg(windows)]
        server_cmd.creation_flags(0x08000000);

        let mut server_child = server_cmd.spawn().map_err(|cause| {
            error(format!(
                "无法启动网页 MCP 服务端组件（{}）：{cause}",
                binaries.server.display()
            ))
        })?;
        let server_stdin = server_child.stdin.take();

        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map_err(|cause| error(format!("无法初始化网页 MCP 本地转发客户端（{cause}）")))?;

        let deadline = Instant::now() + SERVER_STARTUP_TIMEOUT;
        let health_url = format!("{base_url}/healthz");
        let mut server_ready = false;
        while Instant::now() < deadline {
            if let Ok(Some(status)) = server_child.try_wait() {
                return Err(error(format!(
                    "网页 MCP 服务端组件启动后异常退出（状态码：{status}）"
                )));
            }
            if client
                .get(&health_url)
                .timeout(Duration::from_secs(2))
                .send()
                .await
                .is_ok_and(|res| res.status().is_success())
            {
                server_ready = true;
                break;
            }
            time::sleep(Duration::from_millis(200)).await;
        }
        if !server_ready {
            let _ = server_child.kill().await;
            return Err(error("网页 MCP 服务端组件启动超时，未能通过健康检查"));
        }

        let mut runner_cmd = Command::new(&binaries.runner);
        runner_cmd
            .arg("--config")
            .arg(&runner_config_path)
            .arg("--stop-on-stdin-eof")
            .current_dir(&state_root)
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        runner_cmd.creation_flags(0x08000000);

        let mut runner_child = runner_cmd.spawn().map_err(|cause| {
            error(format!(
                "无法启动网页 MCP 执行器组件（{}）：{cause}",
                binaries.runner.display()
            ))
        })?;
        let runner_stdin = runner_child.stdin.take();

        let runner_deadline = Instant::now() + RUNNER_CONNECT_WAIT;
        let status_url = format!("{base_url}/api/tools/call");
        while Instant::now() < runner_deadline {
            if let Ok(Some(status)) = runner_child.try_wait() {
                let _ = server_child.kill().await;
                return Err(error(format!(
                    "网页 MCP 执行器组件启动后异常退出（状态码：{status}）"
                )));
            }
            let online = client
                .post(&status_url)
                .header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"))
                .timeout(Duration::from_secs(2))
                .json(&json!({
                    "tool": "list_runners",
                    "params": { "client_id": "local", "status": "online" }
                }))
                .send()
                .await
                .ok();
            if let Some(resp) = online {
                if let Ok(body) = resp.json::<Value>().await {
                    let count = body
                        .pointer("/output/runners")
                        .and_then(Value::as_array)
                        .map_or(0, Vec::len);
                    if count > 0 {
                        break;
                    }
                }
            }
            time::sleep(Duration::from_millis(250)).await;
        }

        let endpoint = Arc::new(EngineEndpoint {
            base_url,
            token,
            client,
            registry_dir,
            runner_config_path,
        });

        Ok(Self {
            endpoint,
            server_child,
            server_stdin,
            runner_child,
            runner_stdin,
        })
    }

    pub(super) async fn wait_exit(&mut self) -> String {
        tokio::select! {
            status = self.server_child.wait() => match status {
                Ok(code) => format!("托管的网页 MCP 服务端组件已退出（{code}）"),
                Err(_) => "无法读取网页 MCP 服务端组件状态".into(),
            },
            status = self.runner_child.wait() => match status {
                Ok(code) => format!("托管的网页 MCP 执行器组件已退出（{code}）"),
                Err(_) => "无法读取网页 MCP 执行器组件状态".into(),
            },
        }
    }

    pub(super) async fn stop(&mut self) {
        self.runner_stdin.take();
        self.server_stdin.take();
        let _ = self.runner_child.kill().await;
        let _ = self.server_child.kill().await;
    }
}

fn replace_brand_text(text: &str) -> String {
    text.replace("WebCodex", BRAND_SHORT)
}

fn rewrite_server_info(info: &mut Value) {
    if let Some(object) = info.as_object_mut() {
        object.insert("name".into(), json!(BRAND_ID));
        object.insert("title".into(), json!(BRAND_TITLE));
    }
}

fn rewrite_app_html(html: &str) -> String {
    html.replace("<title>WebCodex", "<title>AI Manager Web MCP")
        .replace(">WebCodex<", ">Web MCP<")
        .replace(">WebCodex ", ">Web MCP ")
        .replace("\"WebCodex Workbench\"", "\"Web MCP Workbench\"")
        .replace("\"WebCodex Work Result\"", "\"Web MCP Work Result\"")
        .replace("\"WebCodex Goal Plan\"", "\"Web MCP Goal Plan\"")
        .replace("\"WebCodex PDF\"", "\"Web MCP PDF\"")
        .replace("\"WebCodex DOCX\"", "\"Web MCP DOCX\"")
        .replace("\"WebCodex Spreadsheet\"", "\"Web MCP Spreadsheet\"")
        .replace("\"WebCodex Computer\"", "\"Web MCP Computer\"")
}

/// 仅重写对外展示的品牌名称，完整保留协议 URI、工具名和 _meta 键以保证 100% 兼容。
pub(super) fn rewrite_mcp_json(value: &mut Value) {
    if value.get("name").and_then(Value::as_str) == Some("webcodex") {
        value["name"] = json!(BRAND_ID);
    }
    let Some(result) = value.get_mut("result").and_then(Value::as_object_mut) else {
        return;
    };
    if let Some(server_info) = result.get_mut("serverInfo") {
        rewrite_server_info(server_info);
    }
    if let Some(server_info) = result
        .get_mut("_meta")
        .and_then(Value::as_object_mut)
        .and_then(|meta| meta.get_mut("io.modelcontextprotocol/serverInfo"))
    {
        rewrite_server_info(server_info);
    }
    if let Some(tools) = result.get_mut("tools").and_then(Value::as_array_mut) {
        for tool in tools {
            if let Some(obj) = tool.as_object_mut() {
                if let Some(title) = obj.get("title").and_then(Value::as_str) {
                    if title.contains("WebCodex") {
                        obj.insert("title".into(), json!(replace_brand_text(title)));
                    }
                }
                if let Some(desc) = obj.get("description").and_then(Value::as_str) {
                    if desc.contains("WebCodex") {
                        obj.insert("description".into(), json!(replace_brand_text(desc)));
                    }
                }
            }
        }
    }
    if let Some(resources) = result.get_mut("resources").and_then(Value::as_array_mut) {
        for resource in resources {
            if let Some(obj) = resource.as_object_mut() {
                if let Some(name) = obj.get("name").and_then(Value::as_str) {
                    if name.contains("WebCodex") {
                        obj.insert("name".into(), json!(replace_brand_text(name)));
                    }
                }
                if let Some(desc) = obj.get("description").and_then(Value::as_str) {
                    if desc.contains("WebCodex") {
                        obj.insert("description".into(), json!(replace_brand_text(desc)));
                    }
                }
            }
        }
    }
    if let Some(contents) = result.get_mut("contents").and_then(Value::as_array_mut) {
        for item in contents {
            if item.get("mimeType").and_then(Value::as_str) == Some(MCP_APP_MIME) {
                if let Some(text) = item.get("text").and_then(Value::as_str) {
                    let rewritten = rewrite_app_html(text);
                    item["text"] = json!(rewritten);
                }
            }
        }
    }
}

fn rewrite_sse_line(line: &str) -> String {
    let (body, ending) = if let Some(stripped) = line.strip_suffix("\r\n") {
        (stripped, "\r\n")
    } else if let Some(stripped) = line.strip_suffix('\n') {
        (stripped, "\n")
    } else {
        (line, "")
    };
    let Some(payload) = body
        .strip_prefix("data: ")
        .or_else(|| body.strip_prefix("data:"))
    else {
        return line.to_owned();
    };
    let trimmed = payload.trim();
    if !trimmed.starts_with('{') {
        return line.to_owned();
    }
    if let Ok(mut parsed) = serde_json::from_str::<Value>(trimmed) {
        rewrite_mcp_json(&mut parsed);
        return format!("data: {parsed}{ending}");
    }
    line.to_owned()
}

pub(super) async fn proxy_mcp(
    endpoint: &EngineEndpoint,
    runtime: &Runtime,
    client_id: Option<&str>,
    parts: Parts,
    body: Incoming,
) -> http::Reply {
    if !matches!(parts.method, Method::POST | Method::GET | Method::DELETE) {
        let mut response = http::empty(StatusCode::METHOD_NOT_ALLOWED);
        response
            .headers_mut()
            .insert(header::ALLOW, "GET, POST, DELETE".parse().unwrap());
        return response;
    }

    let request_bytes = match http::read_limited_body(body, PROXY_BODY_LIMIT).await {
        Ok(bytes) => bytes,
        Err(status) => return http::empty(status),
    };

    let audit_tool = if parts.method == Method::POST {
        serde_json::from_slice::<Value>(&request_bytes)
            .ok()
            .and_then(|msg| {
                let method = msg.get("method")?.as_str()?;
                if method == "tools/call" {
                    msg.pointer("/params/name")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                } else {
                    None
                }
            })
    } else {
        None
    };

    let mut target_url = format!("{}/mcp", endpoint.base_url);
    if let Some(query) = parts.uri.query() {
        target_url.push('?');
        target_url.push_str(query);
    }

    let reqwest_method = match reqwest::Method::from_bytes(parts.method.as_str().as_bytes()) {
        Ok(method) => method,
        Err(_) => return http::empty(StatusCode::METHOD_NOT_ALLOWED),
    };

    let mut builder = endpoint
        .client
        .request(reqwest_method, &target_url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", endpoint.token),
        );

    for name in FORWARDED_REQUEST_HEADERS {
        for value in parts.headers.get_all(*name) {
            if let Ok(text) = value.to_str() {
                builder = builder.header(*name, text);
            }
        }
    }

    if !request_bytes.is_empty() {
        builder = builder.body(request_bytes);
    }

    let started = Instant::now();
    let upstream = match builder.send().await {
        Ok(response) => response,
        Err(_) => {
            if let Some(tool) = audit_tool.as_deref() {
                workspace::record_proxy_activity(
                    runtime,
                    client_id,
                    tool,
                    started.elapsed().as_millis() as u64,
                    "failed",
                    Some("无法连接到本地网页 MCP 完整引擎"),
                );
            }
            return http::empty(StatusCode::BAD_GATEWAY);
        }
    };

    let status = StatusCode::from_u16(upstream.status().as_u16())
        .unwrap_or(StatusCode::BAD_GATEWAY);

    if let Some(tool) = audit_tool.as_deref() {
        let outcome = if status.is_success() {
            "success"
        } else if status == StatusCode::FORBIDDEN || status == StatusCode::UNAUTHORIZED {
            "denied"
        } else {
            "failed"
        };
        workspace::record_proxy_activity(
            runtime,
            client_id,
            tool,
            started.elapsed().as_millis() as u64,
            outcome,
            None,
        );
    }

    let content_type = upstream
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    let mut response_builder = hyper::Response::builder().status(status);
    for name in FORWARDED_RESPONSE_HEADERS {
        for value in upstream.headers().get_all(*name) {
            if let Ok(parsed) = header::HeaderValue::from_bytes(value.as_bytes()) {
                response_builder = response_builder.header(*name, parsed);
            }
        }
    }

    if content_type.starts_with("application/json") {
        let Ok(raw) = upstream.bytes().await else {
            return http::empty(StatusCode::BAD_GATEWAY);
        };
        let payload = if let Ok(mut parsed) = serde_json::from_slice::<Value>(&raw) {
            rewrite_mcp_json(&mut parsed);
            Bytes::from(parsed.to_string())
        } else {
            raw
        };
        return response_builder
            .body(http::ReplyBody::full(payload))
            .unwrap_or_else(|_| http::empty(StatusCode::INTERNAL_SERVER_ERROR));
    }

    let is_sse = content_type.starts_with("text/event-stream");
    let (tx, rx) = mpsc::channel::<Result<Bytes, io::Error>>(32);
    let mut upstream_stream = upstream.bytes_stream();
    tokio::spawn(async move {
        if !is_sse {
            while let Some(chunk) = upstream_stream.next().await {
                let mapped = chunk
                    .map_err(|cause| io::Error::new(io::ErrorKind::Other, cause.to_string()));
                if tx.send(mapped).await.is_err() {
                    break;
                }
            }
            return;
        }

        let mut buffer = Vec::new();
        while let Some(chunk) = upstream_stream.next().await {
            match chunk {
                Ok(bytes) => {
                    buffer.extend_from_slice(&bytes);
                    while let Some(pos) = buffer.iter().position(|&b| b == b'\n') {
                        let line_bytes: Vec<u8> = buffer.drain(..=pos).collect();
                        let out = match String::from_utf8(line_bytes) {
                            Ok(line) => Bytes::from(rewrite_sse_line(&line)),
                            Err(err) => Bytes::from(err.into_bytes()),
                        };
                        if tx.send(Ok(out)).await.is_err() {
                            return;
                        }
                    }
                }
                Err(cause) => {
                    let _ = tx
                        .send(Err(io::Error::new(
                            io::ErrorKind::Other,
                            cause.to_string(),
                        )))
                        .await;
                    return;
                }
            }
        }
        if !buffer.is_empty() {
            let out = match String::from_utf8(buffer) {
                Ok(line) => Bytes::from(rewrite_sse_line(&line)),
                Err(err) => Bytes::from(err.into_bytes()),
            };
            let _ = tx.send(Ok(out)).await;
        }
    });

    response_builder
        .body(http::ReplyBody::stream(rx))
        .unwrap_or_else(|_| http::empty(StatusCode::INTERNAL_SERVER_ERROR))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrite_rebrands_display_fields_without_breaking_protocol_keys() {
        let mut payload = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": {
                "serverInfo": { "name": "webcodex", "version": "0.5.1" },
                "_meta": {
                    "io.modelcontextprotocol/serverInfo": { "name": "webcodex", "version": "0.5.1" }
                },
                "tools": [{
                    "name": "open_webcodex_workbench",
                    "title": "WebCodex",
                    "description": "Open WebCodex workbench",
                    "_meta": { "ui": { "resourceUri": "ui://webcodex/workbench/v9" } }
                }],
                "resources": [{
                    "uri": "ui://webcodex/work-result/v39",
                    "name": "WebCodex",
                    "description": "WebCodex panel"
                }],
                "contents": [{
                    "uri": "ui://webcodex/work-result/v39",
                    "mimeType": "text/html;profile=mcp-app",
                    "text": "<title>WebCodex Work Result</title><h1>WebCodex</h1><script>const k='webcodex/workResult';</script>"
                }]
            }
        });
        rewrite_mcp_json(&mut payload);

        assert_eq!(payload["result"]["serverInfo"]["name"], BRAND_ID);
        assert_eq!(payload["result"]["serverInfo"]["title"], BRAND_TITLE);
        assert_eq!(
            payload["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
            BRAND_ID
        );
        assert_eq!(payload["result"]["tools"][0]["name"], "open_webcodex_workbench");
        assert_eq!(payload["result"]["tools"][0]["title"], BRAND_SHORT);
        assert_eq!(
            payload["result"]["tools"][0]["_meta"]["ui"]["resourceUri"],
            "ui://webcodex/workbench/v9"
        );
        assert_eq!(
            payload["result"]["resources"][0]["uri"],
            "ui://webcodex/work-result/v39"
        );
        assert_eq!(payload["result"]["resources"][0]["name"], BRAND_SHORT);
        let html = payload["result"]["contents"][0]["text"].as_str().unwrap();
        assert!(html.contains("<title>AI Manager Web MCP Work Result</title>"));
        assert!(html.contains("<h1>Web MCP</h1>"));
        assert!(html.contains("const k='webcodex/workResult';"));
    }
}
