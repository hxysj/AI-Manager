use super::{AssistantService, validate_thread_id};
use crate::api::{llm_proxy::LlmProxy, proxy};
use crate::core::{error::ManagerError, state::AppState};
use futures_util::future::{Either, select};
use serde_json::{Value, json};
use std::{collections::HashMap, path::PathBuf, sync::{Arc, atomic::{AtomicUsize, Ordering}}};
use tauri::{AppHandle, Manager};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Mutex, mpsc, oneshot},
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const HOST: &str = "com.monkeythief.browser_guide";
const ORIGIN: &str = "chrome-extension://bdgeggdaaddepidehgjdnpibdlnaghhe/";
const FRAME_LIMIT: usize = 256 * 1024;
const RESEARCH_SKILL: &str = include_str!("../../../../assets/browser-skills/web-research/SKILL.md");
const AUTOMATION_SKILL: &str = include_str!("../../../../assets/browser-skills/browser-automation/SKILL.md");

#[cfg(windows)]
const REGISTRY: &str = r"Software\Google\Chrome\NativeMessagingHosts\com.monkeythief.browser_guide";

#[derive(Clone)]
struct Connection {
    id: Uuid,
    output: mpsc::Sender<Value>,
    closed: CancellationToken,
    pending: Arc<Mutex<HashMap<String, oneshot::Sender<Value>>>>,
}

#[derive(Clone)]
struct Run {
    id: String,
    binding: String,
    operate: bool,
    connection: Connection,
    cancel: CancellationToken,
}

pub struct BrowserGuide {
    assistant: AssistantService,
    listener: Mutex<Option<CancellationToken>>,
    #[cfg(windows)]
    installer: Mutex<Option<tokio::process::Child>>,
    active: Mutex<Option<Run>>,
    connections: AtomicUsize,
}

impl Default for BrowserGuide {
    fn default() -> Self {
        Self {
            assistant: AssistantService { browser_profile: true, ..Default::default() },
            listener: Mutex::new(None),
            #[cfg(windows)]
            installer: Mutex::new(None),
            active: Mutex::new(None),
            connections: AtomicUsize::new(0),
        }
    }
}

fn error(message: &str) -> ManagerError {
    ManagerError::System(message.into())
}

impl BrowserGuide {
    pub async fn dispatch(&self, app: &AppHandle, action: &str, payload: Option<&Value>) -> Result<Value, ManagerError> {
        match action {
            "status" => Ok(json!({
                "enabled": self.listener.lock().await.is_some(),
                "connected": self.connections.load(Ordering::Relaxed) > 0,
                "available": cfg!(windows),
                "storeAvailable": store_extension_id().is_some()
            })),
            #[cfg(windows)]
            "profiles" => Ok(json!(chrome_profiles()?)),
            #[cfg(windows)]
            "install" => self.install(app).await,
            #[cfg(windows)]
            "setup" => {
                let chrome = chrome_executable()
                    .ok_or_else(|| error("找不到 Google Chrome，请先安装 Chrome"))?;
                self.start(app).await?;
                let mut command = std::process::Command::new(chrome);
                if let Some(profile) = payload.and_then(|value| value["profile"].as_str()).filter(|profile| !profile.is_empty()) {
                    if !chrome_profiles()?.iter().any(|entry| entry["id"] == profile) {
                        return Err(error("找不到所选 Chrome 配置，请刷新工具页"));
                    }
                    command.arg(format!("--profile-directory={profile}"));
                }
                if let Some(id) = store_extension_id() {
                    let url = format!("https://chromewebstore.google.com/detail/{id}");
                    command.arg(url).spawn()?;
                    return Ok(json!({"installSource":"store"}));
                }
                let directory = extension_directory(app).await?;
                command.arg("chrome://extensions/").spawn()?;
                Ok(json!({"directory": directory, "installSource":"directory"}))
            }
            #[cfg(windows)]
            "directory" => {
                let directory = extension_directory(app).await?;
                std::process::Command::new("explorer.exe").arg(&directory).spawn()?;
                Ok(json!({"directory": directory}))
            }
            "disconnect" => {
                #[cfg(windows)]
                forget_registration()?;
                self.shutdown().await;
                Ok(json!({}))
            }
            _ => Err(error("未知网页向导操作")),
        }
    }

    #[cfg(windows)]
    async fn install(&self, app: &AppHandle) -> Result<Value, ManagerError> {
        use std::process::Stdio;
        use tokio::io::{AsyncBufReadExt, BufReader};
        use std::os::windows::process::CommandExt;

        let mut running = self.installer.lock().await;
        let chrome = chrome_executable()
            .ok_or_else(|| error("找不到 Google Chrome，请先安装 Chrome"))?;
        let directory = extension_directory(app).await?;
        let context = app.state::<AppState>().assistant_context().await;
        let profile = PathBuf::from(&context.paths.storage_dir).join("browser-assistant").join("chrome-profile");
        std::fs::create_dir_all(&profile)?;
        let profile = std::fs::canonicalize(profile)?;
        let directory = std::fs::canonicalize(directory)?;
        self.start(app).await?;
        if let Some(child) = running.as_mut() {
            if child.try_wait()?.is_none() {
                let mut profile_arg = std::ffi::OsString::from("--user-data-dir=");
                profile_arg.push(chrome_path(&profile));
                std::process::Command::new(chrome)
                    .arg(profile_arg)
                    .arg("chrome://extensions/")
                    .creation_flags(0x08000000)
                    .spawn()?;
                return Ok(json!({"installed":true}));
            }
        }
        let script = if cfg!(debug_assertions) {
            context.workspace_root.join("src-tauri/node/browser-guide-install.mjs")
        } else {
            context.resource_dir.join("node/browser-guide-install.mjs")
        };
        let mut child = crate::api::translation::node_command(&script)
            .arg(chrome).arg(chrome_path(&profile)).arg(chrome_path(&directory))
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null())
            .creation_flags(0x08000000)
            .spawn().map_err(|cause| ManagerError::System(format!("启动扩展安装器失败，请检查 Node.js：{cause}")))?;
        let mut lines = BufReader::new(child.stdout.take().ok_or_else(|| error("安装器没有输出连接"))?).lines();
        let line = tokio::time::timeout(std::time::Duration::from_secs(18), lines.next_line()).await;
        let result = match line {
            Ok(Ok(Some(line))) => serde_json::from_str::<Value>(&line).map_err(ManagerError::from),
            Ok(Ok(None)) => Err(error("安装器退出且未返回结果")),
            Ok(Err(cause)) => Err(cause.into()),
            Err(_) => Err(error("等待 Chrome 安装结果超时")),
        };
        if let Ok(value) = &result {
            if value["installed"] == true {
                *running = Some(child);
                return result;
            }
        }
        let _ = child.kill().await;
        let value = result?;
        Err(error(value["error"].as_str().unwrap_or("Chrome 未返回安装结果")))
    }

    #[cfg(windows)]
    pub async fn restore(&self, app: &AppHandle) {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        if RegKey::predef(HKEY_CURRENT_USER).open_subkey(REGISTRY).is_ok() {
            if let Err(cause) = self.start(app).await {
                eprintln!("网页向导桥接启动失败：{cause}");
            }
        }
    }

    #[cfg(windows)]
    async fn start(&self, app: &AppHandle) -> Result<(), ManagerError> {
        let mut slot = self.listener.lock().await;
        if slot.is_some() {
            return Ok(());
        }
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let context = app.state::<AppState>().assistant_context().await;
        let directory = PathBuf::from(context.paths.storage_dir).join("browser-assistant");
        register_host(&directory, listener.local_addr()?.port(), &secret)?;
        let stop = CancellationToken::new();
        *slot = Some(stop.clone());
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                let stream = match select(Box::pin(stop.cancelled()), Box::pin(listener.accept())).await {
                    Either::Right((Ok((stream, _)), _)) => stream,
                    _ => break,
                };
                let app = handle.clone();
                let token = secret.clone();
                let closed = stop.child_token();
                tauri::async_runtime::spawn(async move {
                    app.state::<BrowserGuide>().serve(&app, stream, token, closed).await;
                });
            }
        });
        Ok(())
    }

    pub async fn shutdown(&self) {
        if let Some(stop) = self.listener.lock().await.take() {
            stop.cancel();
        }
        if let Some(run) = self.active.lock().await.as_ref() {
            run.cancel.cancel();
        }
        self.assistant.shutdown().await;
    }

    async fn serve(&self, app: &AppHandle, mut stream: TcpStream, secret: String, closed: CancellationToken) {
        // 原生宿主通过当前 Windows 用户下的注册表读取本次回环连接凭证。
        let mut supplied = [0u8; 64];
        if !matches!(tokio::time::timeout(std::time::Duration::from_secs(5), stream.read_exact(&mut supplied)).await, Ok(Ok(_))) {
            return;
        }
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, secret.as_bytes());
        let candidate = ring::hmac::sign(
            &ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &supplied),
            HOST.as_bytes(),
        );
        if ring::hmac::verify(&key, HOST.as_bytes(), candidate.as_ref()).is_err() {
            return;
        }
        self.connections.fetch_add(1, Ordering::Relaxed);
        let (mut input, mut output) = stream.into_split();
        let (tx, mut rx) = mpsc::channel(64);
        let connection = Connection {
            id: Uuid::new_v4(),
            output: tx,
            closed: closed.clone(),
            pending: Default::default(),
        };
        let writer = tauri::async_runtime::spawn(async move {
            while let Some(value) = rx.recv().await {
                if write_frame(&mut output, &value).await.is_err() {
                    break;
                }
            }
        });
        loop {
            let message = match select(Box::pin(closed.cancelled()), Box::pin(read_frame(&mut input))).await {
                Either::Right((Ok(value), _)) => value,
                _ => break,
            };
            let Some(id) = message["id"].as_str().filter(|id| Uuid::parse_str(id).is_ok()) else {
                continue;
            };
            if message["type"] == "tool-result" {
                if let Some(reply) = connection.pending.lock().await.remove(id) {
                    let _ = reply.send(message);
                }
                continue;
            }
            if message["type"] != "request" { continue; }
            let request_id = id.to_owned();
            let app = app.clone();
            let client = connection.clone();
            tauri::async_runtime::spawn(async move {
                let result = app.state::<BrowserGuide>().request(&app, &client, &request_id, &message).await;
                let response = match result {
                    Ok(data) => json!({"type":"response","id":request_id,"data":data}),
                    Err(cause) => json!({"type":"response","id":request_id,"error":cause.to_string()}),
                };
                let _ = client.output.send(response).await;
            });
        }
        closed.cancel();
        writer.abort();
        connection.pending.lock().await.clear();
        self.connections.fetch_sub(1, Ordering::Relaxed);
    }

    async fn request(&self, app: &AppHandle, client: &Connection, id: &str, request: &Value) -> Result<Value, ManagerError> {
        let params = &request["params"];
        let method = request["method"].as_str().unwrap_or("");
        if client.closed.is_cancelled() {
            return Err(error("Chrome 连接已关闭"));
        }
        if method == "cancel" {
            if let Some(run) = self.active.lock().await.as_ref().filter(|run| {
                run.connection.id == client.id && Some(run.id.as_str()) == params["runId"].as_str()
            }) {
                run.cancel.cancel();
            }
            return Ok(json!({}));
        }
        let mut context = app.state::<AppState>().assistant_context().await;
        context.settings.enabled = true;
        if method == "reasoning-options" {
            return self.assistant.dispatch(app.clone(), context, method, params.clone()).await;
        }
        if method == "catalog" {
            let catalog = self.assistant.dispatch(app.clone(), context, "catalog", Value::Null).await?;
            let accounts = catalog["codexAccounts"].as_array().map(|accounts| {
                accounts.iter().map(|account| json!({
                    "id":account["id"], "disabled":account["disabled"], "modelNames":account["modelNames"]
                })).collect::<Vec<_>>()
            }).unwrap_or_default();
            return Ok(json!({
                "providers":catalog["providers"], "codexAccounts":accounts,
                "runtimeModels":catalog["runtimeModels"].as_array().map(|models| models.iter().map(|model| json!({
                    "providerId":model["providerId"],"name":model["name"],"id":model["id"]
                })).collect::<Vec<_>>()).unwrap_or_default()
            }));
        }
        let url = params["origin"].as_str().and_then(|value| url::Url::parse(value).ok())
            .filter(|url| matches!(url.scheme(), "https" | "http"))
            .ok_or_else(|| error("请先在 Chrome 中授权当前网页"))?;
        let hostname = url.host_str().ok_or_else(|| error("缺少有效的网页域名"))?
            .trim_end_matches('.');
        let page = params["page"].as_u64().unwrap_or(0).min(500);
        match method {
            "threads" => self.assistant.rpc(app, &context, "threads", json!({"hostname":hostname,"page":page})).await,
            "messages" | "delete-thread" => {
                validate_thread_id(params)?;
                self.assistant.rpc(app, &context, method, json!({
                    "hostname":hostname,"threadId":params["threadId"],"page":page
                })).await
            }
            "send" => {
                let binding = params["bindingId"].as_str()
                    .filter(|binding| Uuid::parse_str(binding).is_ok())
                    .ok_or_else(|| error("网页授权已失效，请重新点击扩展图标"))?;
                let images = super::images::validate(&params["images"])?;
                let message = params["message"].as_str().unwrap_or("").trim();
                if (message.is_empty() && images.is_empty()) || message.chars().count() > 12_000 {
                    return Err(error("请输入 12000 字以内的问题，或添加图片"));
                }
                let target = params["targetId"].as_str().filter(|item| !item.is_empty() && item.len() <= 200)
                    .ok_or_else(|| error("请选择服务商"))?;
                let model = params["model"].as_str().filter(|item| !item.is_empty() && item.len() <= 300)
                    .ok_or_else(|| error("请选择模型"))?;
                if !params["threadId"].is_null() {
                    validate_thread_id(params)?;
                }
                context.settings.target_id = target.into();
                context.settings.model = model.into();
                context.settings.reasoning_effort = params["reasoningEffort"].as_str()
                    .filter(|effort| effort.len() <= 20).unwrap_or_default().to_owned();
                context.settings.protocol = "auto".into();
                context.settings.shared_memory_enabled = false;
                let run = Run {
                    id: id.into(), binding: binding.into(), operate: params["skill"] == "browser-automation",
                    connection: client.clone(), cancel: client.closed.child_token(),
                };
                {
                    let mut active = self.active.lock().await;
                    if active.is_some() {
                        return Err(error("网页向导正在回复，请等待当前回复结束"));
                    }
                    *active = Some(run.clone());
                }
                let result = async {
                    let target = match select(
                        Box::pin(run.cancel.cancelled()),
                        Box::pin(proxy::prepare_assistant_target(&context.paths, &context.cli_targets, &context.settings, &context.local_models)),
                    ).await {
                        Either::Left(_) => return Ok(json!({"cancelled":true})),
                        Either::Right((result, _)) => result?,
                    };
                    let api = target.info["api"].clone();
                    let provider_name = target.info["providerName"].clone();
                    let llm = LlmProxy::start_assistant(context.paths.clone(), target).await?;
                    let thread_id = if params["threadId"].is_null() {
                        self.assistant.rpc(app, &context, "create-thread", json!({
                            "hostname":hostname,"message":message
                        })).await?["id"].clone()
                    } else { params["threadId"].clone() };
                    let _ = client.output.send(json!({
                        "type":"event","runId":id,"event":{"type":"thread","threadId":thread_id}
                    })).await;
                    if run.cancel.is_cancelled() {
                        return Ok(json!({"cancelled":true}));
                    }
                    // 元素引用随提问交给 Agent，网页内容由受限读取工具按需提取。
                    let elements: Vec<&str> = params["elements"].as_array().into_iter().flatten()
                        .filter_map(Value::as_str).filter(|value| Uuid::parse_str(value).is_ok()).take(8).collect();
                    let prompt = if elements.is_empty() { message.into() } else {
                        format!("{message}\n\n[本轮用户点选的元素引用] {}", elements.join("、"))
                    };
                    let payload = json!({
                        "runId":id,"threadId":thread_id,"hostname":hostname,"message":prompt,"images":images,
                        "targetId":context.settings.target_id,"model":context.settings.model,
                        "providerName":provider_name,"api":api,"baseURL":llm.base_url,"token":llm.token,
                        "settings":context.settings,"surface":"browser",
                        "skill":if run.operate { "browser-automation" } else { "web-research" },
                        "skillInstructions":if run.operate { AUTOMATION_SKILL } else { RESEARCH_SKILL }
                    });
                    let future = Box::pin(self.assistant.rpc(app, &context, "run", payload));
                    match select(future, Box::pin(run.cancel.cancelled())).await {
                        Either::Left((result, _)) => result,
                        Either::Right((_, future)) => {
                            let _ = self.assistant.rpc(app, &context, "cancel", json!({"runId":id})).await;
                            future.await
                        }
                    }
                }.await;
                *self.active.lock().await = None;
                result
            }
            _ => Err(error("未知浏览器请求")),
        }
    }

    pub(super) async fn publish(&self, event: &Value) {
        let run = self.active.lock().await.clone();
        if let Some(run) = run.filter(|run| event["runId"] == run.id && !run.cancel.is_cancelled()) {
            // 工具内容只留在运行和会话中，侧栏只接收进度与文字。
            let data = match event["type"].as_str() {
                Some("text-delta") => json!({"type":"text-delta","text":event["text"]}),
                Some("tool-start" | "tool-end" | "tool-error") => json!({"type":event["type"],"name":event["name"]}),
                _ => return,
            };
            let _ = run.connection.output.send(json!({"type":"event","runId":run.id,"event":data})).await;
        }
    }

    pub(super) async fn execute(&self, message: &Value) -> Result<Value, ManagerError> {
        let run = self.active.lock().await.clone()
            .filter(|run| message["runId"] == run.id && !run.cancel.is_cancelled())
            .ok_or_else(|| error("网页任务已经结束"))?;
        let method = message["name"].as_str().unwrap_or("");
        if !matches!(method, "list_tabs" | "switch_tab" | "read_page" | "inspect_page" | "wait_for_page" | "scroll_page")
            && !(run.operate && matches!(method,
                "open_tab" | "close_tab" | "navigate_page" | "click_element" | "fill_element" |
                "hover_element" | "select_option" | "press_key" | "drag_element" | "capture_page" | "inspect_network"
            ))
        {
            return Err(error("当前 Skill 没有此网页工具权限"));
        }
        let id = Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();
        run.connection.pending.lock().await.insert(id.clone(), tx);
        let response = async {
            run.connection.output.send(json!({
                "type":"tool","runId":run.id,"id":id,"method":method,"bindingId":run.binding,"args":message["args"]
            })).await.map_err(|_| error("Chrome 连接已断开"))?;
            rx.await.map_err(|_| error("Chrome 连接已断开"))
        };
        let result = match select(Box::pin(run.cancel.cancelled()), Box::pin(response)).await {
            Either::Left(_) => Err(error("网页任务已停止")),
            Either::Right((result, _)) => result,
        };
        run.connection.pending.lock().await.remove(&id);
        let result = result?;
        if let Some(message) = result["error"].as_str() {
            return Err(error(message));
        }
        Ok(result["data"].clone())
    }
}

async fn read_frame(input: &mut (impl AsyncRead + Unpin)) -> Result<Value, ManagerError> {
    let length = input.read_u32_le().await? as usize;
    if length == 0 || length > FRAME_LIMIT {
        return Err(error("网页向导消息超过大小限制"));
    }
    let mut bytes = vec![0; length];
    input.read_exact(&mut bytes).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

async fn write_frame(output: &mut (impl AsyncWrite + Unpin), value: &Value) -> Result<(), ManagerError> {
    let mut bytes = serde_json::to_vec(value)?;
    if bytes.len() > FRAME_LIMIT && bytes.len() <= 12 * 1024 * 1024
        && value["type"] == "response" && value["id"].is_string()
    {
        // 历史含图片时分片发给扩展，避免超过原生消息帧上限。
        let response = std::str::from_utf8(&bytes).map_err(|_| error("历史消息编码无效"))?;
        let mut start = 0;
        while start < response.len() {
            let mut end = (start + 32 * 1024).min(response.len());
            while !response.is_char_boundary(end) { end -= 1; }
            let packet = serde_json::to_vec(&json!({
                "type":"response-part","id":value["id"],
                "text":&response[start..end],"last":end == response.len()
            }))?;
            write_packet(output, &packet).await?;
            start = end;
        }
        return Ok(());
    }
    if bytes.len() > FRAME_LIMIT {
        bytes = serde_json::to_vec(&json!({
            "type":"response","id":value["id"],"error":"响应内容过长，请缩小读取范围"
        }))?;
    }
    write_packet(output, &bytes).await
}

async fn write_packet(output: &mut (impl AsyncWrite + Unpin), bytes: &[u8]) -> Result<(), ManagerError> {
    output.write_u32_le(bytes.len() as u32).await?;
    output.write_all(bytes).await?;
    output.flush().await?;
    Ok(())
}

#[cfg(windows)]
async fn extension_directory(app: &AppHandle) -> Result<PathBuf, ManagerError> {
    let context = app.state::<AppState>().assistant_context().await;
    let installed = if cfg!(debug_assertions) {
        context.workspace_root.join("browser-extension")
    } else {
        context.resource_dir.join("browser-extension")
    };
    if !installed.join("manifest.json").is_file() {
        return Err(error("找不到网页向导扩展资源，请重新安装应用"));
    }
    Ok(installed)
}

#[cfg(windows)]
fn chrome_executable() -> Option<PathBuf> {
    use winreg::{RegKey, enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE}};
    let lookup = r"Software\Microsoft\Windows\CurrentVersion\App Paths\chrome.exe";
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if let Ok(key) = RegKey::predef(root).open_subkey(lookup) {
            if let Ok(value) = key.get_value::<String, _>("") {
                let path = PathBuf::from(value);
                if path.is_file() { return Some(path); }
            }
        }
    }
    ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].into_iter()
        .filter_map(std::env::var_os)
        .map(|base| PathBuf::from(base).join(r"Google\Chrome\Application\chrome.exe"))
        .find(|path| path.is_file())
}

#[cfg(windows)]
fn chrome_profiles() -> Result<Vec<Value>, ManagerError> {
    let Some(root) = std::env::var_os("LOCALAPPDATA") else { return Ok(Vec::new()); };
    let path = PathBuf::from(root).join(r"Google\Chrome\User Data\Local State");
    let content = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(cause) => return Err(cause.into()),
    };
    // 仅返回 Chrome 界面使用的配置名称和目录标识。
    let state: Value = serde_json::from_slice(&content)?;
    let profiles = state["profile"]["info_cache"].as_object().into_iter().flatten()
        .filter(|(id, entry)| {
            entry["is_omitted"] != true && (id.as_str() == "Default" ||
                id.strip_prefix("Profile ").is_some_and(|number| number.parse::<u32>().is_ok()))
        })
        .map(|(id, entry)| json!({"id":id, "name":entry["name"].as_str().filter(|name| !name.is_empty()).unwrap_or(id)}))
        .collect();
    Ok(profiles)
}

fn store_extension_id() -> Option<&'static str> {
    // 商店条目由发布流程提供固定扩展 ID，仅接受 Chrome 扩展 ID 格式。
    option_env!("AI_MANAGER_BROWSER_GUIDE_STORE_ID").filter(|id| {
        id.len() == 32 && id.bytes().all(|byte| (b'a'..=b'p').contains(&byte))
    })
}

#[cfg(windows)]
fn chrome_path(path: &std::path::Path) -> std::ffi::OsString {
    let path = path.to_string_lossy();
    if let Some(path) = path.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{path}").into();
    }
    path.strip_prefix(r"\\?\").unwrap_or(&path).into()
}

#[cfg(windows)]
fn register_host(directory: &std::path::Path, port: u16, secret: &str) -> Result<(), ManagerError> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    std::fs::create_dir_all(directory)?;
    let manifest = directory.join("chrome-native-host.json");
    let mut origins = vec![ORIGIN.to_owned()];
    if let Some(id) = store_extension_id() {
        let origin = format!("chrome-extension://{id}/");
        if origin != ORIGIN {
            origins.push(origin);
        }
    }
    std::fs::write(&manifest, serde_json::to_vec(&json!({
        "name":HOST, "description":"网页向导 · Monkey Thief", "type":"stdio",
        "path":std::env::current_exe()?, "allowed_origins":origins
    }))?)?;
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(REGISTRY)?;
    key.set_value("Endpoint", &format!("{port}:{secret}"))?;
    key.set_value("", &manifest.to_string_lossy().into_owned())?;
    Ok(())
}

#[cfg(windows)]
fn forget_registration() -> Result<(), ManagerError> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    match RegKey::predef(HKEY_CURRENT_USER).delete_subkey(REGISTRY) {
        Ok(()) => Ok(()),
        Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(cause) => Err(cause.into()),
    }
}

#[cfg(windows)]
pub fn run_browser_host() -> bool {
    let mut args = std::env::args_os().skip(1);
    let Some(origin) = args.next() else { return false; };
    if !origin.to_string_lossy().starts_with("chrome-extension://") {
        return false;
    }
    if origin != ORIGIN && !store_extension_id().is_some_and(|id| {
        origin == format!("chrome-extension://{id}/").as_str()
    }) {
        return true;
    }
    if let Err(cause) = relay_native_messages() {
        eprintln!("网页向导连接失败：{cause}");
    }
    true
}

#[cfg(windows)]
fn relay_native_messages() -> Result<(), ManagerError> {
    use std::io::{Read, Write};
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let endpoint: String = RegKey::predef(HKEY_CURRENT_USER).open_subkey(REGISTRY)?.get_value("Endpoint")?;
    let (port, token) = endpoint.split_once(':').ok_or_else(|| error("本地连接配置无效"))?;
    let port: u16 = port.parse().map_err(|_| error("本地连接端口无效"))?;
    if token.len() != 64 { return Err(error("本地连接凭证无效")); }
    let mut stream = std::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port))
        .map_err(|_| error("请先启动 AI-Manager"))?;
    stream.write_all(token.as_bytes())?;
    let mut writer = stream.try_clone()?;
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut writer);
        let _ = writer.shutdown(std::net::Shutdown::Write);
    });
    let mut output = std::io::stdout().lock();
    let mut bytes = [0; 8192];
    loop {
        let count = stream.read(&mut bytes)?;
        if count == 0 { break; }
        output.write_all(&bytes[..count])?;
        output.flush()?;
    }
    Ok(())
}
