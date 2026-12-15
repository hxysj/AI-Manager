use super::{AssistantService, validate_thread_id};
use crate::api::{llm_proxy::LlmProxy, proxy, service_provider::InternalAgent};
use crate::core::{error::ManagerError, state::AppState};
use futures_util::future::{Either, select};
use serde_json::{Value, json};
use std::{collections::HashMap, path::PathBuf, sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}}};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Mutex, mpsc, oneshot},
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[cfg(windows)]
#[path = "browser_profiles.rs"]
mod profiles;

const HOST: &str = "com.monkeythief.browser_guide";
const ORIGIN: &str = "chrome-extension://bdgeggdaaddepidehgjdnpibdlnaghhe/";
const ZHISHU_HOST: &str = "com.monkeythief.zhishu";
const ZHISHU_ORIGIN: &str = "chrome-extension://cbeagljnmjmokooifoaaefpdhhiaclkh/";
const ZHISHU_WORKSPACE_PROTOCOL: u64 = 2;
const ZHISHU_EXTENSION_UPDATE: &str = "Chrome 正在运行旧版智枢扩展，请在 chrome://extensions 重新加载智枢 1.2.0。";
const FRAME_LIMIT: usize = 256 * 1024;
const RESEARCH_SKILL: &str = include_str!("../../../../assets/browser-skills/web-research/SKILL.md");
const AUTOMATION_SKILL: &str = include_str!("../../../../assets/browser-skills/browser-automation/SKILL.md");
const BROWSER_SKILLS: [(&str, &str); 2] = [
    ("web-research", RESEARCH_SKILL),
    ("browser-automation", AUTOMATION_SKILL),
];

#[cfg(windows)]
const REGISTRY: &str = r"Software\Google\Chrome\NativeMessagingHosts\com.monkeythief.browser_guide";
#[cfg(windows)]
const ZHISHU_REGISTRY: &str = r"Software\Google\Chrome\NativeMessagingHosts\com.monkeythief.zhishu";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Target {
    #[default]
    Simo,
    Zhishu,
}

impl Target {
    fn host(self) -> &'static str {
        match self { Self::Simo => HOST, Self::Zhishu => ZHISHU_HOST }
    }

    fn origin(self) -> &'static str {
        match self { Self::Simo => ORIGIN, Self::Zhishu => ZHISHU_ORIGIN }
    }

    fn name(self) -> &'static str {
        match self { Self::Simo => "SIMO", Self::Zhishu => "智枢" }
    }

    fn storage(self) -> &'static str {
        match self { Self::Simo => "browser-assistant", Self::Zhishu => "zhishu-browser" }
    }

    #[cfg(windows)]
    fn registry(self) -> &'static str {
        match self { Self::Simo => REGISTRY, Self::Zhishu => ZHISHU_REGISTRY }
    }

    fn store_id(self) -> Option<&'static str> {
        (self == Self::Simo).then(store_extension_id).flatten()
    }

    fn extension_id(self) -> &'static str {
        self.origin().trim_start_matches("chrome-extension://").trim_end_matches('/')
    }
}

pub struct ZhishuBrowser(pub BrowserGuide);

impl Default for ZhishuBrowser {
    fn default() -> Self {
        Self(BrowserGuide { target: Target::Zhishu, ..Default::default() })
    }
}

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
    tab_id: Option<u64>,
    operate: Arc<AtomicBool>,
    connection: Connection,
    cancel: CancellationToken,
}

pub struct BrowserGuide {
    target: Target,
    assistant: AssistantService,
    listener: Mutex<Option<CancellationToken>>,
    #[cfg(windows)]
    installer: Mutex<()>,
    active: Mutex<HashMap<String, Run>>,
    connections: AtomicUsize,
    connected_profiles: Mutex<HashMap<Uuid, String>>,
    web_clients: Mutex<HashMap<Uuid, (Connection, u64)>>,
    web_window_open: Mutex<()>,
    #[cfg(windows)]
    profiles: Mutex<profiles::Pairing>,
}

impl Default for BrowserGuide {
    fn default() -> Self {
        Self {
            target: Target::Simo,
            assistant: AssistantService { browser_profile: true, ..Default::default() },
            listener: Mutex::new(None),
            #[cfg(windows)]
            installer: Mutex::new(()),
            active: Mutex::new(HashMap::new()),
            connections: AtomicUsize::new(0),
            connected_profiles: Mutex::new(HashMap::new()),
            web_clients: Mutex::new(HashMap::new()),
            web_window_open: Mutex::new(()),
            #[cfg(windows)]
            profiles: Mutex::new(profiles::Pairing::default()),
        }
    }
}

fn error(message: &str) -> ManagerError {
    ManagerError::System(message.into())
}

fn browser_skills() -> Vec<Value> {
    BROWSER_SKILLS.iter().map(|(id, content)| {
        let (metadata, _) = crate::api::skills::parse_frontmatter(content);
        json!({"id":id, "name":metadata.get("display_name"), "description":metadata.get("description")})
    }).collect()
}

impl BrowserGuide {
    pub async fn dispatch(&self, app: &AppHandle, action: &str, payload: Option<&Value>) -> Result<Value, ManagerError> {
        match action {
            "direct-skill-status" if self.target == Target::Simo => {
                app.state::<AppState>().simo_bundled_skill_status().await
            }
            "install-direct-skill" if self.target == Target::Simo => {
                app.state::<AppState>().install_simo_bundled_skill(app).await
            }
            "export-direct-skill" if self.target == Target::Simo => {
                let bundle = app.state::<AppState>().simo_skill_bundle().await;
                crate::api::skills::export_simo_bundled_skill(app, &bundle).await
            }
            "web-profiles" if self.target == Target::Zhishu => {
                let profiles = self.connected_profiles.lock().await;
                let clients = self.web_clients.lock().await;
                let online = clients.keys().filter_map(|id| profiles.get(id)).cloned()
                    .collect::<std::collections::BTreeSet<_>>();
                Ok(json!(online))
            }
            "web-status" | "web-open" | "web-send" | "web-stop" if self.target == Target::Zhishu => {
                self.web_command(action, payload).await
            }
            "status" => Ok(json!({
                "enabled": self.listener.lock().await.is_some(),
                "connected": self.connections.load(Ordering::Relaxed) > 0,
                "available": cfg!(windows)
            })),
            #[cfg(windows)]
            "profiles" => {
                let connected = self.connected_profiles.lock().await;
                let mut profiles = chrome_profiles(self.target)?;
                for profile in &mut profiles {
                    let online = connected.values().any(|id| profile["id"] == *id);
                    profile["connected"] = json!(online);
                    if online { profile["installed"] = json!(true); }
                }
                Ok(json!(profiles))
            }
            #[cfg(windows)]
            "start" => {
                self.start(app).await?;
                Ok(json!({}))
            }
            #[cfg(windows)]
            "setup" | "pair" => {
                let _guard = self.installer.try_lock().map_err(|_| error(&format!("{}正在安装", self.target.name())))?;
                let profile_id = payload.and_then(|value| value["profile"].as_str())
                    .ok_or_else(|| error("请选择 Chrome 配置"))?;
                let profile = chrome_profiles(self.target)?.into_iter().find(|item| item["id"] == profile_id)
                    .ok_or_else(|| error("找不到所选 Chrome 配置，请刷新工具页"))?;
                let chrome = chrome_executable()
                    .ok_or_else(|| error("找不到 Google Chrome，请先安装 Chrome"))?;
                self.start(app).await?;
                if action == "setup" {
                    let mut command = std::process::Command::new(&chrome);
                    command.arg(format!("--profile-directory={profile_id}"));
                    install_extension(command, &chrome, &extension_directory(app, self.target).await?, self.target).await?;
                } else if profile["installed"] == false {
                    return Err(error("此 Chrome 配置尚未安装扩展"));
                }
                let stop = self.listener.lock().await.clone()
                    .ok_or_else(|| error("浏览器桥接已停止"))?;
                let ticket = self.profiles.lock().await.issue(profile_id);
                profiles::open_pairing(&chrome, profile_id, ticket, stop, self.target).await?;
                Ok(json!({}))
            }
            "history" | "history-messages" if self.target == Target::Simo => {
                let mut context = app.state::<AppState>().assistant_context().await;
                context.settings.enabled = true;
                let params = payload.cloned().unwrap_or_default();
                if action == "history-messages" {
                    validate_thread_id(&params)?;
                }
                self.assistant.rpc(app, &context, action, params).await
            }
            "disconnect" => {
                #[cfg(windows)]
                forget_registration(self.target)?;
                self.shutdown().await;
                Ok(json!({}))
            }
            _ => Err(error("未知浏览器桥接操作")),
        }
    }

    #[cfg(windows)]
    pub async fn restore(&self, app: &AppHandle) {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        if RegKey::predef(HKEY_CURRENT_USER).open_subkey(self.target.registry()).is_ok() {
            if let Err(cause) = self.start(app).await {
                eprintln!("{}桥接启动失败：{cause}", self.target.name());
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
        let target = self.target;
        let directory = PathBuf::from(context.paths.storage_dir).join(target.storage());
        register_host(&directory, listener.local_addr()?.port(), &secret, target)?;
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
                    match target {
                        Target::Simo => app.state::<BrowserGuide>().serve(&app, stream, token, closed).await,
                        Target::Zhishu => app.state::<ZhishuBrowser>().0.serve(&app, stream, token, closed).await,
                    }
                });
            }
        });
        Ok(())
    }

    pub async fn shutdown(&self) {
        if let Some(stop) = self.listener.lock().await.take() {
            stop.cancel();
        }
        for run in self.active.lock().await.values() {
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
            self.target.host().as_bytes(),
        );
        if ring::hmac::verify(&key, self.target.host().as_bytes(), candidate.as_ref()).is_err() {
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
        let mut web_parts = HashMap::<String, String>::new();
        loop {
            let message = match select(Box::pin(closed.cancelled()), Box::pin(read_frame(&mut input))).await {
                Either::Right((Ok(value), _)) => value,
                _ => break,
            };
            let Some(id) = message["id"].as_str().filter(|id| Uuid::parse_str(id).is_ok()) else {
                continue;
            };
            if self.target == Target::Zhishu && message["type"] == "web-result-part" {
                let mut pending = connection.pending.lock().await;
                web_parts.retain(|key, _| pending.contains_key(key));
                if !pending.contains_key(id) { continue; }
                let Some(text) = message["text"].as_str() else { continue; };
                let buffer = web_parts.entry(id.to_owned()).or_default();
                // 长回答由扩展分片，只有当前请求收到完整结果才交给桌面端。
                let response = if buffer.len() + text.len() > 8 * 1024 * 1024 {
                    json!({"error":"回答超过原生通信容量"})
                } else {
                    buffer.push_str(text);
                    if message["last"] != true { continue; }
                    serde_json::from_str::<Value>(buffer).ok()
                        .filter(|value| value["type"] == "web-result" && value["id"] == id)
                        .unwrap_or_else(|| json!({"error":"网页回答分片无效"}))
                };
                web_parts.remove(id);
                if let Some(reply) = pending.remove(id) {
                    let _ = reply.send(response);
                }
                continue;
            }
            if (self.target == Target::Simo && message["type"] == "tool-result")
                || (self.target == Target::Zhishu && message["type"] == "web-result") {
                web_parts.remove(id);
                if let Some(reply) = connection.pending.lock().await.remove(id) {
                    let _ = reply.send(message);
                }
                continue;
            }
            if self.target == Target::Zhishu && message["type"] == "web-progress" {
                if connection.pending.lock().await.contains_key(id) {
                    let _ = app.emit("zhishu:web-progress", json!({"requestId":id,"data":message["data"]}));
                }
                continue;
            }
            if message["type"] != "request" { continue; }
            let request_id = id.to_owned();
            let app = app.clone();
            let client = connection.clone();
            let target = self.target;
            tauri::async_runtime::spawn(async move {
                let result = match target {
                    Target::Simo => app.state::<BrowserGuide>().request(&app, &client, &request_id, &message).await,
                    Target::Zhishu => app.state::<ZhishuBrowser>().0.request(&app, &client, &request_id, &message).await,
                };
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
        self.connected_profiles.lock().await.remove(&connection.id);
        self.web_clients.lock().await.remove(&connection.id);
        self.connections.fetch_sub(1, Ordering::Relaxed);
    }

    async fn request(&self, app: &AppHandle, client: &Connection, id: &str, request: &Value) -> Result<Value, ManagerError> {
        let params = &request["params"];
        let method = request["method"].as_str().unwrap_or("");
        if client.closed.is_cancelled() {
            return Err(error("Chrome 连接已关闭"));
        }
        if method == "cancel" {
            if let Some(run) = self.active.lock().await.get(params["runId"].as_str().unwrap_or(""))
                .filter(|run| run.connection.id == client.id) {
                run.cancel.cancel();
            }
            return Ok(json!({}));
        }
        let mut context = app.state::<AppState>().assistant_context().await;
        context.settings.enabled = true;
        #[cfg(windows)]
        if self.target == Target::Zhishu && method == "web-ready" {
            let key = params["profileKey"].as_str().unwrap_or_default();
            let profile = profiles::profile_by_key(&PathBuf::from(&context.paths.storage_dir), key, self.target)?
                .ok_or_else(|| error("请在 AI-Manager 配对当前 Chrome 配置"))?;
            self.connected_profiles.lock().await.insert(client.id, profile);
            let protocol = params["workspaceProtocol"].as_u64().unwrap_or_default();
            self.web_clients.lock().await.insert(client.id, (client.clone(), protocol));
            return Ok(json!({}));
        }
        #[cfg(windows)]
        if method == "pair-profile" {
            let ticket = params["ticket"].as_str().unwrap_or_default();
            let (profile_id, key) = self.profiles.lock().await.accept(
                &PathBuf::from(&context.paths.storage_dir), ticket, self.target
            )?;
            self.connected_profiles.lock().await.insert(client.id, profile_id);
            return Ok(json!({"profileKey":key}));
        }
        if self.target == Target::Zhishu {
            return Err(error("智枢扩展不支持此操作"));
        }
        if method == "reasoning-options" {
            return self.assistant.dispatch(app.clone(), context, method, params.clone()).await;
        }
        if method == "catalog" {
            #[cfg(windows)]
            if let Some(key) = params["profileKey"].as_str() {
                if let Some(profile) = profiles::profile_by_key(
                    &PathBuf::from(&context.paths.storage_dir), key, self.target
                )? {
                    self.connected_profiles.lock().await.insert(client.id, profile);
                }
            }
            // 目录与请求都按 NOVA 的当前网关模式取值，不缓存连接建立时的来源。
            let routing_mode = if crate::core::service_provider_store::active(&context.paths)? {
                "service"
            } else { "legacy" };
            let local_models = context.local_models.installed(&context.paths, "assistant").await?;
            let catalog = self.assistant.dispatch(app.clone(), context, "catalog", Value::Null).await?;
            let accounts = catalog["codexAccounts"].as_array().map(|accounts| {
                accounts.iter().map(|account| json!({
                    "id":account["id"], "email":account["email"], "accountId":account["accountId"],
                    "disabled":account["disabled"], "modelNames":account["modelNames"]
                })).collect::<Vec<_>>()
            }).unwrap_or_default();
            return Ok(json!({
                "providers":catalog["providers"], "codexAccounts":accounts,
                "routingMode":routing_mode, "localModels":local_models["models"],
                "skills":browser_skills(),
                "runtimeModels":catalog["runtimeModels"]
            }));
        }
        let url = params["origin"].as_str().and_then(|value| url::Url::parse(value).ok())
            .filter(|url| matches!(url.scheme(), "https" | "http"))
            .ok_or_else(|| error("请先在 Chrome 中授权当前网页"))?;
        let hostname = url.host_str().ok_or_else(|| error("缺少有效的网页域名"))?
            .trim_end_matches('.');
        let page = params["page"].as_u64().unwrap_or(0).min(500);
        let profile_id = self.connected_profiles.lock().await.get(&client.id).cloned();
        match method {
            "threads" => self.assistant.rpc(app, &context, "threads", json!({"hostname":hostname,"profileId":profile_id,"page":page})).await,
            "messages" | "delete-thread" => {
                validate_thread_id(params)?;
                self.assistant.rpc(app, &context, method, json!({
                    "hostname":hostname,"profileId":profile_id,"threadId":params["threadId"],"page":page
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
                let skills: Vec<_> = BROWSER_SKILLS.iter().filter(|(skill_id, _)| {
                    params["skillIds"].as_array().is_some_and(|items| {
                        items.iter().any(|item| item.as_str() == Some(*skill_id))
                    })
                }).collect();
                let run = Run {
                    id: id.into(), binding: binding.into(),
                    tab_id: params["tabId"].as_u64(),
                    operate: Arc::new(AtomicBool::new(skills.iter().any(|(id, _)| *id == "browser-automation"))),
                    connection: client.clone(), cancel: client.closed.child_token(),
                };
                {
                    let mut active = self.active.lock().await;
                    if active.contains_key(id) || active.values().any(|other| {
                        other.connection.id == client.id
                            && match (other.tab_id, run.tab_id) {
                                (Some(other), Some(current)) => other == current,
                                _ => true,
                            }
                    }) {
                        return Err(error("当前标签页的 SIMO 正在回复，请等待本轮结束"));
                    }
                    active.insert(id.to_owned(), run.clone());
                }
                let result = async {
                    let target = match select(
                        Box::pin(run.cancel.cancelled()),
                        Box::pin(proxy::prepare_assistant_target_for(
                            &context.paths,
                            &context.cli_targets,
                            &context.settings,
                            &context.local_models,
                            InternalAgent::Simo,
                        )),
                    ).await {
                        Either::Left(_) => return Ok(json!({"cancelled":true})),
                        Either::Right((result, _)) => result?,
                    };
                    let api = target.info["api"].clone();
                    let provider_name = if context.settings.target_id == "local" {
                        context.settings.context_window = context.settings.context_window
                            .min(target.info["contextWindow"].as_u64().unwrap());
                        json!("本地模型")
                    } else { target.info["providerName"].clone() };
                    let llm = LlmProxy::start_assistant(context.paths.clone(), target).await?;
                    let thread_id = if params["threadId"].is_null() {
                        self.assistant.rpc(app, &context, "create-thread", json!({
                            "hostname":hostname,"profileId":profile_id,"message":message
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
                        "runId":id,"threadId":thread_id,"hostname":hostname,"profileId":profile_id,"message":prompt,"images":images,
                        "sentAt":params["sentAt"],
                        "targetId":context.settings.target_id,"model":context.settings.model,
                        "providerName":provider_name,"api":api,"baseURL":llm.base_url,"token":llm.token,
                        "settings":context.settings,"surface":"browser",
                        "browserSkills":browser_skills(),
                        "selectedSkills":skills.iter().map(|(id, instructions)| {
                            json!({"id":id,"instructions":instructions})
                        }).collect::<Vec<_>>()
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
                self.active.lock().await.remove(id);
                result
            }
            _ => Err(error("未知浏览器请求")),
        }
    }

    async fn web_command(&self, action: &str, payload: Option<&Value>) -> Result<Value, ManagerError> {
        let params = payload.ok_or_else(|| error("缺少 Chrome 配置信息"))?;
        let profile = params["profile"].as_str().ok_or_else(|| error("请选择 Chrome 配置"))?;
        let opens_workspace = action == "web-open" && params["sessionId"].is_null();
        let _opening = if opens_workspace {
            Some(self.web_window_open.lock().await)
        } else {
            None
        };
        let (client, other_profiles) = {
            let profiles = self.connected_profiles.lock().await;
            let clients = self.web_clients.lock().await;
            let (current, protocol) = clients.iter()
                .filter(|(id, (client, _))| {
                    profiles.get(id).is_some_and(|value| value == profile) && !client.closed.is_cancelled()
                })
                .max_by_key(|(_, (_, protocol))| *protocol)
                .map(|(_, client)| client.clone()).ok_or_else(|| {
                error("智枢未连接这个 Chrome 配置，请启用智枢扩展并配对")
            })?;
            if protocol != ZHISHU_WORKSPACE_PROTOCOL {
                return Err(error(ZHISHU_EXTENSION_UPDATE));
            }
            let mut others = HashMap::new();
            if opens_workspace {
                for (id, (client, protocol)) in clients.iter() {
                    if let Some(name) = profiles.get(id).filter(|name| name.as_str() != profile) {
                        if !client.closed.is_cancelled() {
                            others.entry(name.clone()).or_insert_with(|| (client.clone(), *protocol));
                        }
                    }
                }
            }
            (current, others)
        };
        for (name, (other, protocol)) in other_profiles {
            if protocol != ZHISHU_WORKSPACE_PROTOCOL {
                return Err(error(&format!("Chrome 配置「{name}」正在运行旧版智枢扩展，请重新加载扩展以检查工作窗口。")));
            }
            if Self::request_web(&other, "web-window", &Value::Null, Uuid::new_v4().to_string()).await? == json!(true) {
                return Err(error(&format!("智枢工作窗口已在 Chrome 配置「{name}」中打开，请切回该配置或关闭那个窗口后再打开。")));
            }
        }
        let id = if action == "web-send" {
            let id = params["requestId"].as_str().filter(|id| Uuid::parse_str(id).is_ok())
                .ok_or_else(|| error("无效的网页请求编号"))?;
            if params["text"].as_str().is_none_or(|text| text.trim().is_empty() || text.len() > 96_000) {
                return Err(error("问题为空或超过长度限制"));
            }
            id.to_owned()
        } else {
            Uuid::new_v4().to_string()
        };
        Self::request_web(&client, action, params, id).await
    }

    async fn request_web(client: &Connection, action: &str, params: &Value, id: String) -> Result<Value, ManagerError> {
        let (tx, rx) = oneshot::channel();
        {
            let mut pending = client.pending.lock().await;
            if pending.contains_key(&id) { return Err(error("此网页请求已发送")); }
            pending.insert(id.clone(), tx);
        }
        let limit = std::time::Duration::from_secs(if action == "web-send" { 620 } else { 15 });
        let result = tokio::time::timeout(limit, async {
            client.output.send(json!({"type":"web-command","id":id,"method":action,"params":params}))
                .await.map_err(|_| error("Chrome 连接已断开"))?;
            rx.await.map_err(|_| error("Chrome 连接已断开"))
        }).await;
        client.pending.lock().await.remove(&id);
        let result = result.map_err(|_| error("Chrome 未及时响应，请检查网页和扩展连接"))??;
        if let Some(message) = result["error"].as_str() { return Err(error(message)); }
        Ok(result["data"].clone())
    }

    pub(super) async fn publish(&self, event: &Value) {
        let id = event["runId"].as_str().unwrap_or_default();
        let run = self.active.lock().await.get(id).cloned();
        if let Some(run) = run.filter(|run| !run.cancel.is_cancelled()) {
            let data = match event["type"].as_str() {
                Some("text-delta") => json!({"type":"text-delta","text":event["text"]}),
                Some("model-switch") => json!({"type":"model-switch","modelSwitch":event["modelSwitch"]}),
                Some("tool-start" | "tool-end" | "tool-error") => json!({
                    "type":event["type"],"id":event["id"],"name":event["name"],
                    "input":event["input"],
                    "output":trace_output(&event["output"]),
                    "error":event["error"]
                }),
                _ => return,
            };
            let _ = run.connection.output.send(json!({"type":"event","runId":run.id,"event":data})).await;
        }
    }

    pub(super) async fn execute(&self, app: &AppHandle, message: &Value) -> Result<Value, ManagerError> {
        let id = message["runId"].as_str().unwrap_or_default();
        let run = self.active.lock().await.get(id).cloned()
            .filter(|run| !run.cancel.is_cancelled())
            .ok_or_else(|| error("网页任务已经结束"))?;
        let method = message["name"].as_str().unwrap_or("");
        if method == "load_browser_skill" {
            let skill_id = message["args"]["id"].as_str().unwrap_or("");
            let (_, instructions) = BROWSER_SKILLS.iter().find(|(id, _)| *id == skill_id)
                .ok_or_else(|| error("网页技能不存在"))?;
            // 自动选择和显式引用使用同一个本轮权限开关。
            if skill_id == "browser-automation" {
                run.operate.store(true, Ordering::Relaxed);
            }
            return Ok(json!({"id":skill_id,"instructions":instructions}));
        }
        if !matches!(method, "list_tabs" | "switch_tab" | "read_page" | "read_fields" | "read_table" | "inspect_page" | "wait_for_page" | "scroll_page" | "read_action_receipts" | "reconcile_action" | "download_status")
            && !(run.operate.load(Ordering::Relaxed) && matches!(method,
                "open_tab" | "close_tab" | "navigate_page" | "click_element" | "fill_element" |
                "hover_element" | "select_option" | "press_key" | "drag_element" | "capture_page" |
                "inspect_network" | "execute_page_script" | "browser_plan" | "upload_files" | "download_file"
            ))
        {
            return Err(error("请先为当前任务加载网页操作技能"));
        }
        let mut args = message["args"].clone();
        let files = if method == "upload_files" {
            let target = Self::request_browser_tool(
                &run, "prepare_upload", &args, &message["toolCallId"], None
            ).await?;
            args["tabId"] = target["tabId"].clone();
            args["uploadTarget"] = target.clone();
            let title = format!("选择要上传到 {} 的文件",
                target["hostname"].as_str().unwrap_or("目标网页"));
            let (selected, selection) = oneshot::channel();
            app.dialog().file().set_title(title).pick_files(move |paths| {
                let _ = selected.send(paths);
            });
            let paths = match select(Box::pin(run.cancel.cancelled()), selection).await {
                Either::Left(_) => return Err(error("网页任务已停止")),
                Either::Right((result, _)) => result.ok().flatten().filter(|paths| !paths.is_empty())
                    .ok_or_else(|| error("用户取消了文件选择"))?,
            };
            if paths.len() > 20 {
                return Err(error("每次最多上传 20 个文件"));
            }
            let mut files = Vec::with_capacity(paths.len());
            let mut size = 0_u64;
            for path in paths {
                let path = path.into_path().map_err(|_| error("请选择本地普通文件"))?;
                let metadata = tokio::fs::metadata(&path).await
                    .map_err(|_| error("所选文件无法读取"))?;
                if !metadata.is_file() || !path.is_absolute() {
                    return Err(error("请选择本地普通文件"));
                }
                size = size.saturating_add(metadata.len());
                if size > 512 * 1024 * 1024 {
                    return Err(error("所选文件总大小不能超过 512 MiB"));
                }
                files.push(path);
            }
            // 路径只随原生消息传给扩展，模型参数和工具结果均不包含路径。
            Some(files)
        } else {
            None
        };
        if run.cancel.is_cancelled() {
            return Err(error("网页任务已停止"));
        }
        Self::request_browser_tool(&run, method, &args, &message["toolCallId"], files).await
    }

    async fn request_browser_tool(
        run: &Run, method: &str, args: &Value, tool_call_id: &Value, files: Option<Vec<PathBuf>>,
    ) -> Result<Value, ManagerError> {
        let id = Uuid::new_v4().to_string();
        let payload = json!({
            "type":"tool","runId":run.id,"id":id,"toolCallId":tool_call_id,
            "method":method,"bindingId":run.binding,"args":args,"files":files
        });
        if serde_json::to_vec(&payload)?.len() > FRAME_LIMIT {
            return Err(error("文件或网页操作参数超过传输上限"));
        }
        let (tx, rx) = oneshot::channel();
        run.connection.pending.lock().await.insert(id.clone(), tx);
        let response = async {
            run.connection.output.send(payload).await.map_err(|_| error("Chrome 连接已断开"))?;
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

fn trace_output(value: &Value) -> Value {
    let mut value = value.clone();
    if let Some(fields) = value.as_object_mut() {
        if fields.contains_key("mediaType") && fields.remove("data").is_some() {
            fields.insert("截图".into(), json!("已返回图像"));
        }
    }
    value
}

async fn read_frame(input: &mut (impl AsyncRead + Unpin)) -> Result<Value, ManagerError> {
    let length = input.read_u32_le().await? as usize;
    if length == 0 || length > FRAME_LIMIT {
        return Err(error("SIMO 消息超过大小限制"));
    }
    let mut bytes = vec![0; length];
    input.read_exact(&mut bytes).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

async fn write_frame(output: &mut (impl AsyncWrite + Unpin), value: &Value) -> Result<(), ManagerError> {
    let mut bytes = serde_json::to_vec(value)?;
    let route = if value["type"] == "event" { &value["runId"] } else { &value["id"] };
    if bytes.len() > FRAME_LIMIT && bytes.len() <= 12 * 1024 * 1024 && route.is_string() {
        // 会话和执行事件共用分片协议，保留长输出。
        let response = std::str::from_utf8(&bytes).map_err(|_| error("消息编码无效"))?;
        let mut start = 0;
        while start < response.len() {
            let mut end = (start + 32 * 1024).min(response.len());
            while !response.is_char_boundary(end) { end -= 1; }
            let packet = serde_json::to_vec(&json!({
                "type":"response-part","id":route,
                "text":&response[start..end],"last":end == response.len()
            }))?;
            write_packet(output, &packet).await?;
            start = end;
        }
        return Ok(());
    }
    if bytes.len() > FRAME_LIMIT {
        let overflow = if value["type"] == "event" {
            json!({
                "type":"event","runId":route,"event":{
                    "type":"tool-error","id":value["event"]["id"],"name":value["event"]["name"],
                    "error":"输出超过可显示范围，请缩小读取范围"
                }
            })
        } else {
            json!({"type":"response","id":route,"error":"响应内容过长，请缩小读取范围"})
        };
        bytes = serde_json::to_vec(&overflow)?;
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
async fn extension_directory(app: &AppHandle, target: Target) -> Result<PathBuf, ManagerError> {
    let context = app.state::<AppState>().assistant_context().await;
    // 保留安装包内的资源地址，供旧版已加载的 Chrome 扩展继续使用。
    let (source, resource) = match target {
        Target::Simo => ("simo", "browser-extension"),
        Target::Zhishu => ("zhishu", "zhishu-extension"),
    };
    let installed = if cfg!(debug_assertions) {
        context.workspace_root.join("extensions").join(source)
    } else {
        context.resource_dir.join(resource)
    };
    if !installed.join("manifest.json").is_file() {
        return Err(error(&format!("找不到{}扩展资源，请重新安装应用", target.name())));
    }
    Ok(installed)
}

#[cfg(windows)]
async fn install_extension(
    mut command: std::process::Command,
    chrome: &std::path::Path,
    directory: &std::path::Path,
    browser_target: Target,
) -> Result<(), ManagerError> {
    use base64::Engine;
    use std::process::Stdio;

    let marker = format!("ai-manager-install-{}", Uuid::new_v4());
    let mut target = url::Url::from_file_path(directory.join("manifest.json"))
        .map_err(|_| error("扩展目录无法转换为浏览器地址"))?;
    target.set_fragment(Some(&marker));
    // 由 Chrome 在指定配置的现有窗口打开安装标签，必要时再创建窗口。
    command.arg(target.as_str()).spawn()?;

    let script = format!(
        "& {{\n{}\n}} -Chrome $env:AI_MANAGER_INSTALL_CHROME -Directory $env:AI_MANAGER_INSTALL_DIRECTORY -Marker $env:AI_MANAGER_INSTALL_MARKER -ExtensionId $env:AI_MANAGER_INSTALL_EXTENSION",
        include_str!("../../../node/browser-guide-install.ps1")
    );
    let bootstrap = "[Console]::InputEncoding = [System.Text.Encoding]::UTF8; & ([scriptblock]::Create([Console]::In.ReadToEnd()))";
    let encoded = base64::engine::general_purpose::STANDARD.encode(
        bootstrap.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>()
    );
    // 固定脚本随应用编译，通过标准输入传入以避免 Windows 命令行长度限制。
    let mut helper = tokio::process::Command::new("powershell.exe");
    helper
        .args(["-NoProfile", "-NonInteractive", "-STA", "-EncodedCommand", &encoded])
        .env("AI_MANAGER_INSTALL_CHROME", chrome)
        .env("AI_MANAGER_INSTALL_DIRECTORY", directory)
        .env("AI_MANAGER_INSTALL_MARKER", marker)
        .env("AI_MANAGER_INSTALL_EXTENSION", browser_target.extension_id())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .creation_flags(0x08000000);
    let result = tokio::time::timeout(std::time::Duration::from_secs(48), async {
        let mut child = helper.spawn()?;
        let mut input = child.stdin.take()
            .ok_or_else(|| std::io::Error::other("无法创建 Chrome 安装脚本输入"))?;
        input.write_all(script.as_bytes()).await?;
        drop(input);
        child.wait_with_output().await
    })
        .await.map_err(|_| error("等待 Chrome 安装超时"))??;
    let message = String::from_utf8_lossy(&result.stdout);
    match (result.status.success(), message.trim()) {
        (true, "INSTALLED") => Ok(()),
        (_, "WINDOW_MISSING") => Err(error("没有识别到所选配置打开的安装窗口")),
        (_, "WINDOW_FOCUS") => Err(error("请解锁 Windows，并保持 Chrome 安装窗口在前台后重试")),
        (_, "EXTENSIONS_PAGE") => Err(error("无法从 Chrome 安装窗口读取扩展管理页")),
        (_, "DEVELOPER_MODE_BLOCKED" | "LOAD_BLOCKED") => Err(error("所选 Chrome 配置不允许加载本地扩展，请检查其管理策略")),
        (_, "FOLDER_DIALOG") => Err(error("未识别到 Chrome 的扩展目录选择器")),
        (_, "FOLDER_PATH") => Err(error(&format!("Chrome 无法提交扩展目录。请在加载已解压的扩展程序时选择 {}", directory.display()))),
        (_, "INSTALL_NOT_CONFIRMED") => Err(error("Chrome 尚未确认扩展已安装，请检查扩展页提示")),
        _ => Err(error("Windows 无法执行 Chrome 扩展安装")),
    }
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
fn chrome_profiles(target: Target) -> Result<Vec<Value>, ManagerError> {
    let Some(root) = std::env::var_os("LOCALAPPDATA") else { return Ok(Vec::new()); };
    let root = PathBuf::from(root).join(r"Google\Chrome\User Data");
    let content = match std::fs::read(root.join("Local State")) {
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
        .map(|(id, entry)| {
            json!({
                "id":id,
                "name":entry["name"].as_str().filter(|name| !name.is_empty()).unwrap_or(id),
                "installed":profiles::extension_installed(&root.join(id), target)
            })
        })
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
fn register_host(directory: &std::path::Path, port: u16, secret: &str, target: Target) -> Result<(), ManagerError> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    std::fs::create_dir_all(directory)?;
    let manifest = directory.join("chrome-native-host.json");
    let executable = std::env::current_exe()?;
    // Chrome 的宿主可能比开发窗口晚退出，给宿主独立的副本以释放 Cargo 的构建产物。
    #[cfg(debug_assertions)]
    let executable = {
        let metadata = std::fs::metadata(&executable)?;
        let modified = metadata.modified()?.duration_since(std::time::UNIX_EPOCH)
            .map_err(|cause| ManagerError::System(cause.to_string()))?;
        let hosts = directory.join("dev-hosts");
        std::fs::create_dir_all(&hosts)?;
        let filename = format!("simo-host-{}-{}.exe", modified.as_nanos(), metadata.len());
        let host = hosts.join(&filename);
        if std::fs::metadata(&host).map(|info| info.len()).ok() != Some(metadata.len()) {
            let temporary = hosts.join(format!("simo-host-{}.tmp", Uuid::new_v4()));
            std::fs::copy(&executable, &temporary)?;
            if let Err(cause) = std::fs::rename(&temporary, &host) {
                let _ = std::fs::remove_file(&temporary);
                return Err(cause.into());
            }
        }
        for item in std::fs::read_dir(&hosts)?.flatten() {
            let name = item.file_name();
            let label = name.to_string_lossy();
            if label != filename && label.starts_with("simo-host-") && label.ends_with(".exe") {
                let _ = std::fs::remove_file(item.path());
            }
        }
        host
    };
    let mut origins = vec![target.origin().to_owned()];
    if let Some(id) = target.store_id() {
        let origin = format!("chrome-extension://{id}/");
        if origin != ORIGIN {
            origins.push(origin);
        }
    }
    std::fs::write(&manifest, serde_json::to_vec(&json!({
        "name":target.host(), "description":format!("{} · Monkey Thief", target.name()), "type":"stdio",
        "path":executable, "allowed_origins":origins
    }))?)?;
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(target.registry())?;
    key.set_value("Endpoint", &format!("{port}:{secret}"))?;
    key.set_value("", &manifest.to_string_lossy().into_owned())?;
    Ok(())
}

#[cfg(windows)]
fn forget_registration(target: Target) -> Result<(), ManagerError> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    match RegKey::predef(HKEY_CURRENT_USER).delete_subkey(target.registry()) {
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
    let target = if origin == ZHISHU_ORIGIN {
        Target::Zhishu
    } else if origin == ORIGIN || store_extension_id().is_some_and(|id| {
        origin == format!("chrome-extension://{id}/").as_str()
    }) {
        Target::Simo
    } else {
        return true;
    };
    if let Err(cause) = relay_native_messages(target) {
        eprintln!("{}连接失败：{cause}", target.name());
    }
    true
}

#[cfg(windows)]
fn relay_native_messages(target: Target) -> Result<(), ManagerError> {
    use std::io::{Read, Write};
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let endpoint: String = RegKey::predef(HKEY_CURRENT_USER).open_subkey(target.registry())?.get_value("Endpoint")?;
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
