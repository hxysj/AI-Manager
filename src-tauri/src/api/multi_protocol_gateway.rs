use crate::api::{codex_account, codex_models, google_account, google_gateway, runtime_provider};
use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use crate::core::provider_key_usage::KeyRequest;
use crate::core::provider_store;
use bytes::Bytes;
use http_body_util::{combinators::UnsyncBoxBody, BodyExt, Full, StreamBody};
use hyper::body::{Frame, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::Client;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Instant;
use tokio::net::TcpListener;
use tokio::sync::Mutex;

pub(crate) mod service;
mod stream;
type GatewayBody = UnsyncBoxBody<Bytes, Infallible>;

const DEFAULT_HOST: &str = "127.0.0.1";
const DEFAULT_PORT: u64 = 8046;
const MAX_BODY_SIZE: usize = 32 * 1024 * 1024;
const AI_LOG_RETENTION_MS: u64 = 3 * 60 * 60 * 1000;
const CODEX_OFFICIAL_BASE_URL: &str = "https://chatgpt.com/backend-api/codex";
const TOKEN_PREFIX: &str = "sk-";

#[derive(Clone)]
pub struct GatewayServerRegistry {
    inner: Arc<Mutex<Option<(SocketAddr, tokio::task::JoinHandle<()>)>>>,
    store_lock: Arc<Mutex<()>>,
}

impl GatewayServerRegistry {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(None)),
            store_lock: Arc::new(Mutex::new(())),
        }
    }

    pub async fn ensure_started(
        &self,
        paths: &AppPaths,
        cli_targets: &Value,
    ) -> Result<(), ManagerError> {
        {
            let _guard = self.store_lock.lock().await;
            prune_gateway_logs(paths)?;
        }
        let config = read_config(paths)?;
        if config["enabled"] != true {
            return Ok(());
        }
        self.apply(paths, cli_targets, &config).await
    }

    async fn apply(
        &self,
        paths: &AppPaths,
        cli_targets: &Value,
        config: &Value,
    ) -> Result<(), ManagerError> {
        let address = bind_address(config)?;
        let mut guard = self.inner.lock().await;
        if guard
            .as_ref()
            .is_some_and(|(bound, task)| *bound == address && !task.is_finished())
        {
            return Ok(());
        }
        // 先绑定新端口，再替换监听任务；端口冲突时旧服务继续工作。
        let listener = TcpListener::bind(address).await?;
        let context = GatewayContext {
            paths: paths.clone(),
            cli_targets: cli_targets.clone(),
            store_lock: self.store_lock.clone(),
            service_mode: false,
            legacy_request: None,
            _service_request: None,
        };
        if let Some((_, task)) = guard.take() {
            task.abort();
            let _ = task.await;
        }
        *guard = Some((address, spawn_listener(listener, context)));
        Ok(())
    }

    pub async fn stop(&self) {
        if let Some((_, task)) = self.inner.lock().await.take() {
            task.abort();
            let _ = task.await;
        }
    }
}

#[derive(Clone)]
struct GatewayContext {
    paths: AppPaths,
    cli_targets: Value,
    store_lock: Arc<Mutex<()>>,
    service_mode: bool,
    legacy_request: Option<Arc<crate::core::service_provider_store::LegacyRequest>>,
    _service_request: Option<Arc<service::RequestLease>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Protocol {
    Chat,
    Responses,
    Claude,
    Gemini,
}

#[derive(Clone)]
struct GatewayRoute {
    protocol: Protocol,
    stream: bool,
    requested_model: String,
}

#[derive(Clone)]
struct GatewayTarget {
    id: String,
    name: String,
    provider_type: String,
    base_url: String,
    proxy: String,
    auth_field: String,
    headers: Value,
    cli: String,
    kind: TargetKind,
    service_source: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetKind {
    Provider,
    CodexAccount,
    GoogleAccount,
    WorkBuddyAcp,
}

struct TargetAuth {
    token: String,
    key_id: String,
    account_id: String,
}

#[derive(Clone)]
struct CanonicalRequest {
    protocol: Protocol,
    original: Value,
    requested_model: String,
    messages: Vec<Value>,
    tools: Vec<Value>,
    temperature: Option<Value>,
    top_p: Option<Value>,
    max_tokens: Option<Value>,
    stream: bool,
}

#[derive(Default)]
struct ModelResponse {
    text: String,
    reasoning: String,
    tool_calls: Vec<Value>,
    finish_reason: String,
    input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
    cache_input_tokens: u64,
    usage_known: bool,
    observed_usage: Value,
    upstream_model: String,
    native: Option<Value>,
}

#[derive(Default)]
struct LogBody {
    bytes: Vec<u8>,
}

impl LogBody {
    fn push(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    fn save(&self, record: &mut Value, field: &str) {
        log_body(record, field, &self.bytes);
    }
}

fn log_body(record: &mut Value, field: &str, bytes: &[u8]) {
    record[field] = json!(String::from_utf8_lossy(bytes));
}

fn headers_for_log(headers: &HeaderMap) -> Value {
    let mut logged = Map::new();
    for (name, value) in headers.iter() {
        let key = name.as_str().to_ascii_lowercase();
        let secret = matches!(
            key.as_str(),
            "authorization"
                | "proxy-authorization"
                | "x-api-key"
                | "api-key"
                | "x-goog-api-key"
                | "anthropic-api-key"
                | "cookie"
                | "set-cookie"
                | "x-auth-token"
        ) || key.contains("authorization")
            || key.contains("secret")
            || key.contains("token")
            || key.ends_with("-api-key")
            || key.ends_with("-access-token")
            || key.ends_with("-key");
        let value = if secret {
            "[REDACTED]".to_string()
        } else {
            value
                .to_str()
                .unwrap_or("[non-text header value]")
                .to_string()
        };
        logged.insert(key, json!(value));
    }
    Value::Object(logged)
}

fn sanitize_log_url(raw: &str) -> String {
    let Ok(mut url) = url::Url::parse(raw) else {
        return raw.to_string();
    };
    let _ = url.set_username("");
    let _ = url.set_password(None);
    let mut pairs = url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect::<Vec<_>>();
    for (key, value) in &mut pairs {
        let normalized = key.to_ascii_lowercase().replace('-', "_");
        if normalized == "key"
            || normalized == "apikey"
            || normalized.contains("api_key")
            || normalized.contains("token")
            || normalized.contains("secret")
            || normalized.contains("auth")
        {
            *value = "[REDACTED]".into();
        }
    }
    url.set_query(None);
    if !pairs.is_empty() {
        url.query_pairs_mut().extend_pairs(
            pairs
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str())),
        );
    }
    url.to_string()
}

fn push_log_stage(record: &mut Value, name: &str, label: &str, data: Value) {
    if !record.get("stages").is_some_and(Value::is_array) {
        record["stages"] = json!([]);
    }
    if let Some(stages) = record["stages"].as_array_mut() {
        stages.push(json!({
            "name": name,
            "label": label,
            "at": now_millis(),
            "data": data
        }));
    }
}

fn canonical_request_log(request: &CanonicalRequest) -> Value {
    json!({
        "protocol": protocol_name(request.protocol),
        "requestedModel": request.requested_model,
        "messages": request.messages,
        "tools": request.tools,
        "temperature": request.temperature,
        "topP": request.top_p,
        "maxTokens": request.max_tokens,
        "stream": request.stream
    })
}

fn model_response_log(response: &ModelResponse) -> Value {
    json!({
        "text": response.text,
        "reasoning": response.reasoning,
        "toolCalls": response.tool_calls,
        "finishReason": response.finish_reason,
        "inputTokens": response.input_tokens,
        "outputTokens": response.output_tokens,
        "cacheReadTokens": response.cache_read_tokens,
        "cacheInputTokens": response.cache_input_tokens,
        "usageKnown": response.usage_known,
        "observedUsage": response.observed_usage,
        "upstreamModel": response.upstream_model,
        "native": response.native
    })
}

fn is_recent_log(record: &Value) -> bool {
    record["createdAt"]
        .as_u64()
        .is_some_and(|created| created >= now_millis().saturating_sub(AI_LOG_RETENTION_MS))
}

struct GatewayFailure {
    status: StatusCode,
    message: String,
}

impl From<ManagerError> for GatewayFailure {
    fn from(error: ManagerError) -> Self {
        Self {
            status: StatusCode::BAD_GATEWAY,
            message: error.to_string(),
        }
    }
}

pub async fn start_enabled(
    registry: &GatewayServerRegistry,
    paths: &AppPaths,
    cli_targets: &Value,
) -> Result<(), ManagerError> {
    registry.ensure_started(paths, cli_targets).await
}

pub fn read_state(paths: &AppPaths) -> Result<Value, ManagerError> {
    let config = read_config(paths)?;
    let logs = read_logs(paths)?;
    let mut state = public_config(&config);
    state["baseUrl"] = json!(base_url(&state));
    state["models"] = json!(list_models(paths, &config)?);
    state["usage"] = config
        .get("totals")
        .cloned()
        .unwrap_or_else(|| usage_summary(&logs));
    state["byToken"] = json!(aggregate_logs(&logs, "tokenId"));
    state["byProvider"] = json!(aggregate_logs(&logs, "providerId"));
    state["byModel"] = json!(aggregate_logs(&logs, "physicalModel"));
    state["byIp"] = json!(aggregate_logs(&logs, "clientIp"));
    state["logs"] = json!(logs.iter().take(100).map(log_summary).collect::<Vec<_>>());
    Ok(state)
}

pub async fn read_ai_logs(
    registry: &GatewayServerRegistry,
    paths: &AppPaths,
) -> Result<Value, ManagerError> {
    let _guard = registry.store_lock.lock().await;
    let logs = prune_gateway_logs(paths)?;
    Ok(json!({
        "logs": logs,
        "retentionMs": AI_LOG_RETENTION_MS,
        "cutoffAt": now_millis().saturating_sub(AI_LOG_RETENTION_MS)
    }))
}

pub async fn save_config(
    registry: &GatewayServerRegistry,
    paths: &AppPaths,
    cli_targets: &Value,
    payload: Value,
) -> Result<Value, ManagerError> {
    let _guard = registry.store_lock.lock().await;
    let current = read_config(paths)?;
    let mut next = current.clone();
    for field in ["host", "port", "providerIds", "modelMappings", "enabled"] {
        if let Some(value) = payload.get(field) {
            next[field] = value.clone();
        }
    }
    validate_bind(&next)?;
    let next = normalize_config(&next);
    validate_mappings(paths, &next)?;
    if next["enabled"] == true {
        registry.apply(paths, cli_targets, &next).await?;
    }
    if let Err(error) = write_config(paths, &next).await {
        registry.stop().await;
        if current["enabled"] == true {
            registry.apply(paths, cli_targets, &current).await?;
        }
        return Err(error);
    }
    if next["enabled"] != true {
        registry.stop().await;
    }
    read_state(paths)
}

pub async fn enable(
    registry: &GatewayServerRegistry,
    paths: &AppPaths,
    cli_targets: &Value,
    mut payload: Value,
) -> Result<Value, ManagerError> {
    payload["enabled"] = json!(true);
    save_config(registry, paths, cli_targets, payload).await
}

pub async fn disable(
    registry: &GatewayServerRegistry,
    paths: &AppPaths,
) -> Result<Value, ManagerError> {
    save_config(registry, paths, &Value::Null, json!({"enabled": false})).await
}

pub async fn create_token(
    registry: &GatewayServerRegistry,
    paths: &AppPaths,
    payload: Value,
) -> Result<Value, ManagerError> {
    let _guard = registry.store_lock.lock().await;
    let mut config = read_config(paths)?;
    let mut tokens = config["tokens"].as_array().cloned().unwrap_or_default();
    let limit = token_reasoning_limit(&payload["reasoningEffortLimit"])?;
    let raw = format!("{}{}", TOKEN_PREFIX, uuid::Uuid::new_v4().simple());
    let id = uuid::Uuid::new_v4().to_string();
    let now = now_millis();
    let item = json!({
        "id": id,
        "name": string_or(payload.get("name"), "未命名调用方"),
        "description": string_value(payload.get("description")),
        "tokenHint": token_hint(&raw),
        "tokenHash": hash_token(&raw),
        "tokenEncrypted": runtime_provider::encrypt_provider_key(&raw)?,
        "reasoningEffortLimit": limit,
        "enabled": payload.get("enabled").and_then(Value::as_bool).unwrap_or(true),
        "createdAt": now,
        "expiresAt": number_value(payload.get("expiresAt"), 0),
        "requestCount": 0,
        "successCount": 0,
        "failureCount": 0,
        "inputTokens": 0,
        "outputTokens": 0,
        "cacheReadTokens": 0,
        "cacheInputTokens": 0,
        "cacheHitRequestCount": 0,
        "cacheMeasuredRequestCount": 0,
        "lastUsedAt": 0
    });
    tokens.push(item.clone());
    config["tokens"] = json!(tokens);
    write_config(paths, &normalize_config(&config)).await?;
    let mut result = read_state(paths)?;
    result["createdToken"] = json!({
        "id": id,
        "name": item["name"],
        "token": raw,
        "tokenHint": item["tokenHint"]
    });
    Ok(result)
}

pub fn read_token_value(paths: &AppPaths, payload: &Value) -> Result<Value, ManagerError> {
    let token_id = string_value(payload.get("tokenId"));
    if token_id.is_empty() {
        return Err(ManagerError::System("缺少网关 Token ID".into()));
    }
    let config = read_config(paths)?;
    let token = config["tokens"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|item| item["id"].as_str() == Some(token_id.as_str()))
        .ok_or_else(|| ManagerError::System("网关 Token 不存在，请刷新后重试".into()))?;
    let encrypted = token["tokenEncrypted"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            ManagerError::System("旧 Token 仅保存了校验值，无法还原 API Key，请重新创建".into())
        })?;
    // 明文仅通过桌面管理接口按需返回，不随网关状态或请求日志下发。
    Ok(json!({ "apiKey": runtime_provider::decrypt_provider_key(encrypted)? }))
}

pub async fn delete_token(
    registry: &GatewayServerRegistry,
    paths: &AppPaths,
    payload: Value,
) -> Result<Value, ManagerError> {
    let _guard = registry.store_lock.lock().await;
    let token_id = string_value(payload.get("tokenId"));
    if token_id.is_empty() {
        return Err(ManagerError::System("缺少网关 Token ID".into()));
    }
    let mut config = read_config(paths)?;
    let mut tokens = config["tokens"].as_array().cloned().unwrap_or_default();
    let previous = tokens.len();
    tokens.retain(|item| item["id"].as_str() != Some(token_id.as_str()));
    if previous == tokens.len() {
        return Err(ManagerError::System("网关 Token 不存在".into()));
    }
    config["tokens"] = json!(tokens);
    write_config(paths, &normalize_config(&config)).await?;
    read_state(paths)
}

pub async fn set_token_enabled(
    registry: &GatewayServerRegistry,
    paths: &AppPaths,
    payload: Value,
) -> Result<Value, ManagerError> {
    let _guard = registry.store_lock.lock().await;
    let token_id = string_value(payload.get("tokenId"));
    let enabled = payload
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut config = read_config(paths)?;
    let tokens = config["tokens"]
        .as_array_mut()
        .ok_or_else(|| ManagerError::System("网关 Token 配置损坏".into()))?;
    let token = tokens
        .iter_mut()
        .find(|item| item["id"].as_str() == Some(token_id.as_str()))
        .ok_or_else(|| ManagerError::System("网关 Token 不存在".into()))?;
    token["enabled"] = json!(enabled);
    write_config(paths, &normalize_config(&config)).await?;
    read_state(paths)
}

pub fn usage(paths: &AppPaths) -> Result<Value, ManagerError> {
    let logs = read_logs(paths)?;
    Ok(json!({
        "summary": read_config(paths)?["totals"],
        "byToken": aggregate_logs(&logs, "tokenId"),
        "byProvider": aggregate_logs(&logs, "providerId"),
        "byModel": aggregate_logs(&logs, "physicalModel"),
        "byIp": aggregate_logs(&logs, "clientIp"),
        "recent": logs.iter().take(200).map(log_summary).collect::<Vec<_>>()
    }))
}

fn log_summary(log: &Value) -> Value {
    let mut summary = log.clone();
    if let Some(item) = summary.as_object_mut() {
        for field in [
            "requestHeaders",
            "requestBody",
            "canonicalRequest",
            "upstreamUrl",
            "upstreamRequestHeaders",
            "upstreamRequestBody",
            "upstreamResponseHeaders",
            "upstreamResponseBody",
            "parsedResponse",
            "clientResponseHeaders",
            "responseBody",
            "stages",
        ] {
            item.remove(field);
        }
    }
    summary
}

pub fn read_log_detail(paths: &AppPaths, payload: &Value) -> Result<Value, ManagerError> {
    let id = string_value(payload.get("logId"));
    let id = uuid::Uuid::parse_str(&id)
        .map_err(|_| ManagerError::System("无效的请求记录 ID".into()))?
        .to_string();
    let file = gateway_log_dir(paths).join(format!("{id}.json"));
    match std::fs::read_to_string(&file) {
        Ok(content) => {
            let detail: Value = serde_json::from_str(&content)?;
            if !is_recent_log(&detail) {
                let _ = std::fs::remove_file(&file);
                return Err(ManagerError::System(
                    "AI 请求日志已超过 3 小时保留期".into(),
                ));
            }
            return Ok(detail);
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    read_logs(paths)?
        .into_iter()
        .find(|log| log["id"].as_str() == Some(id.as_str()))
        .ok_or_else(|| ManagerError::System("请求记录不存在或已清理".into()))
}

fn spawn_listener(listener: TcpListener, context: GatewayContext) -> tokio::task::JoinHandle<()> {
    spawn_listener_with_catalog_refresh(listener, context, false)
}

fn spawn_listener_with_catalog_refresh(
    listener: TcpListener,
    context: GatewayContext,
    refresh_official: bool,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let paths = context.paths.clone();
        let service_mode = context.service_mode;
        let cleanup_lock = context.store_lock.clone();
        let listener_task = async move {
            let mut connections = tokio::task::JoinSet::new();
            loop {
                let Ok((stream, peer)) = listener.accept().await else {
                    break;
                };
                while connections.try_join_next().is_some() {}
                let context = context.clone();
                connections.spawn(async move {
                    let service = service_fn(move |request| {
                        let context = context.clone();
                        async move { Ok::<_, Infallible>(handle_request(request, context, peer).await) }
                    });
                    let _ = http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), service)
                        .await;
                });
            }
        };
        let cleanup_paths = paths.clone();
        let cleanup_task = tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
            loop {
                interval.tick().await;
                let _guard = cleanup_lock.lock().await;
                if let Err(error) = prune_gateway_logs(&cleanup_paths) {
                    eprintln!("AI 请求日志过期清理失败：{error}");
                }
            }
        });
        if service_mode {
            let refresh_task = async {
                let active_catalogs = service::refresh_active_catalogs(&paths);
                if refresh_official {
                    futures_util::future::join(
                        active_catalogs,
                        service::refresh_official_catalogs(&paths),
                    )
                    .await;
                } else {
                    active_catalogs.await;
                }
            };
            futures_util::pin_mut!(listener_task, refresh_task);
            let _ = futures_util::future::select(listener_task, refresh_task).await;
        } else {
            listener_task.await;
        }
        cleanup_task.abort();
    })
}

async fn handle_request(
    request: Request<Incoming>,
    mut context: GatewayContext,
    peer: SocketAddr,
) -> Response<GatewayBody> {
    if context.service_mode {
        return service::handle_request(request, context, peer).await;
    }
    context.legacy_request =
        match crate::core::service_provider_store::gateway_request(&context.paths) {
            Ok(guard) => Some(Arc::new(guard)),
            Err(error) => {
                return error_response(StatusCode::SERVICE_UNAVAILABLE, &error.to_string())
            }
        };
    let path = request.uri().path().to_string();
    if request.method() == Method::GET && path == "/health" {
        return json_response(
            StatusCode::OK,
            json!({"ok": true, "service": "multi-protocol-gateway"}),
        );
    }

    let config = match read_config(&context.paths) {
        Ok(value) => value,
        Err(error) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    };
    if config["enabled"] != true {
        return error_response(StatusCode::SERVICE_UNAVAILABLE, "统一网关未开启");
    }

    let token = match authenticate(&request, &config) {
        Ok(token) => token,
        Err(response) => return response,
    };

    if request.method() == Method::GET
        && ["/v1/models", "/models", "/v1beta/models"].contains(&path.as_str())
    {
        return model_list_response(&context.paths, &config, path == "/v1beta/models");
    }

    if request.method() != Method::POST {
        return error_response(StatusCode::NOT_FOUND, "统一网关不支持该请求");
    }
    let Some(route) = parse_route(&request) else {
        return error_response(StatusCode::NOT_FOUND, "统一网关不支持该请求路径");
    };
    let request_headers = headers_for_log(request.headers());
    let request_content_type = request
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let request_method = request.method().as_str().to_string();
    let started = Instant::now();
    let mut record = json!({
        "id": uuid::Uuid::new_v4().to_string(), "createdAt": now_millis(),
        "requestSource": "multi-protocol-gateway", "protocol": protocol_name(route.protocol),
        "clientIp": peer.ip().to_string(), "requestPath": path, "requestMethod": request_method,
        "requestHeaders": request_headers, "requestContentType": request_content_type,
        "clientRequestId": request.headers().get("x-request-id").and_then(|value| value.to_str().ok()).unwrap_or(""),
        "requestBodyCaptureComplete": false, "requestBodyLimitBytes": MAX_BODY_SIZE,
        "stages": [],
        "tokenId": token["id"], "tokenName": token["name"],
        "reasoningEffortLimit": token["reasoningEffortLimit"],
        "requestedModel": route.requested_model, "physicalModel": "", "upstreamModel": "",
        "inputTokens": 0, "outputTokens": 0, "cacheReadTokens": 0,
        "cacheInputTokens": 0, "usageKnown": false
    });
    let result = async {
        let body = http_body_util::Limited::new(request.into_body(), MAX_BODY_SIZE)
            .collect()
            .await
            .map_err(|_| GatewayFailure {
                status: StatusCode::PAYLOAD_TOO_LARGE,
                message: "请求体过大或读取失败".into(),
            })?
            .to_bytes();
        log_body(&mut record, "requestBody", &body);
        record["requestBodyCaptureComplete"] = json!(true);
        let request_stage_data = json!({
            "method": record["requestMethod"].clone(),
            "path": record["requestPath"].clone(),
            "contentType": record["requestContentType"].clone(),
            "headers": record["requestHeaders"].clone(),
            "bodyField": "requestBody"
        });
        push_log_stage(
            &mut record,
            "client_request_received",
            "收到客户端原始请求",
            request_stage_data,
        );
        let payload: Value = serde_json::from_slice(&body)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| GatewayFailure {
                status: StatusCode::BAD_REQUEST,
                message: "请求体必须是 JSON 对象".into(),
            })?;
        record["requestedModel"] = json!(if route.requested_model.is_empty() {
            string_value(payload.get("model"))
        } else {
            route.requested_model.clone()
        });
        let canonical = canonical_request(&route, &payload).map_err(|error| GatewayFailure {
            status: StatusCode::BAD_REQUEST,
            message: error.to_string(),
        })?;
        record["canonicalRequest"] = canonical_request_log(&canonical);
        push_log_stage(
            &mut record,
            "request_normalized",
            "转换为统一内部请求",
            json!({"dataField": "canonicalRequest"}),
        );
        let requested_model = record["requestedModel"].as_str().unwrap_or("");
        let target = select_target(
            &context.paths,
            &config,
            &context.cli_targets,
            requested_model,
        )
        .map_err(|error| GatewayFailure {
            status: StatusCode::SERVICE_UNAVAILABLE,
            message: error.to_string(),
        })?;
        let physical_model = mapped_model(&config, &target.id, requested_model);
        record["physicalModel"] = json!(physical_model);
        record["providerId"] = json!(target.id);
        record["providerName"] = json!(target.name);
        record["providerType"] = json!(target.provider_type);
        let target_stage_data = json!({
            "providerId": record["providerId"].clone(),
            "providerName": record["providerName"].clone(),
            "providerType": record["providerType"].clone(),
            "requestedModel": record["requestedModel"].clone(),
            "physicalModel": record["physicalModel"].clone()
        });
        push_log_stage(
            &mut record,
            "target_selected",
            "确定上游服务商与模型",
            target_stage_data,
        );
        send_to_target(
            &context,
            &target,
            &physical_model,
            &canonical,
            &mut record,
            started,
        )
        .await
    }
    .await;
    match result {
        Ok(response) => response,
        Err(error) => {
            let response_body = failure_body(&record, &error.message);
            finish_usage(
                &context,
                record,
                None,
                error.status,
                Some(&error.message),
                started,
            )
            .await;
            json_response(error.status, response_body)
        }
    }
}

// 流结束后再落账；保留上游实际报告的模型与用量，缺失用量不伪造为已统计。
async fn finish_usage(
    context: &GatewayContext,
    mut record: Value,
    response: Option<&ModelResponse>,
    status: StatusCode,
    error: Option<&str>,
    started: Instant,
) {
    record["statusCode"] = json!(status.as_u16());
    record["ok"] = json!(error.is_none() && status.is_success());
    record["latencyMs"] = json!(started.elapsed().as_millis() as u64);
    record["finishedAt"] = json!(now_millis());
    if record["clientResponseHeaders"].is_null() {
        record["clientResponseHeaders"] = json!({"content-type": "application/json"});
    }
    if record["clientResponseStatusCode"].is_null() {
        record["clientResponseStatusCode"] = json!(status.as_u16());
    }
    if let Some(error) = error {
        record["errorMessage"] = json!(error);
        if record.get("responseBody").is_none() {
            log_body(
                &mut record,
                "responseBody",
                error_body(error).to_string().as_bytes(),
            );
        }
    }
    if let Some(response) = response {
        record["inputTokens"] = json!(response.input_tokens);
        record["outputTokens"] = json!(response.output_tokens);
        record["cacheReadTokens"] = json!(response.cache_read_tokens);
        record["cacheInputTokens"] = json!(response.cache_input_tokens);
        record["usageKnown"] = json!(response.usage_known);
        record["upstreamModel"] = json!(response.upstream_model);
        if context.service_mode {
            record["upstreamResponseId"] = response
                .native
                .as_ref()
                .map(|v| v["id"].clone())
                .unwrap_or(Value::Null);
            let usage = &response.observed_usage;
            let chat = record["upstreamProtocol"] == "chat";
            let anthropic = matches!(
                record["upstreamProtocol"].as_str(),
                Some("claude" | "anthropic")
            );
            record["measuredInput"] = usage[if chat {
                "prompt_tokens"
            } else {
                "input_tokens"
            }]
            .clone();
            record["measuredOutput"] = usage[if chat {
                "completion_tokens"
            } else {
                "output_tokens"
            }]
            .clone();
            record["measuredCache"] = if anthropic {
                usage["cache_read_input_tokens"].clone()
            } else {
                usage[if chat {
                    "prompt_tokens_details"
                } else {
                    "input_tokens_details"
                }]["cached_tokens"]
                    .clone()
            };
            record["measuredReasoning"] = if anthropic {
                Value::Null
            } else {
                usage[if chat {
                    "completion_tokens_details"
                } else {
                    "output_tokens_details"
                }]["reasoning_tokens"]
                    .clone()
            };
            record["measuredCredits"] = usage["credits"]
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .map(|v| json!(v))
                .unwrap_or(Value::Null);
            record["serviceTier"] = response
                .native
                .as_ref()
                .map(|v| v["service_tier"].clone())
                .unwrap_or(Value::Null);
        }
    }
    let finish_stage_data = json!({
        "statusCode": record["statusCode"].clone(),
        "success": record["ok"].clone(),
        "durationMs": record["latencyMs"].clone(),
        "inputTokens": record["inputTokens"].clone(),
        "outputTokens": record["outputTokens"].clone(),
        "error": record["errorMessage"].clone()
    });
    push_log_stage(
        &mut record,
        "request_finished",
        "AI 请求处理完成",
        finish_stage_data,
    );
    if context.service_mode {
        if let Err(error) = service::settle(&context.paths, &record) {
            eprintln!("共享网关用量保存失败：{error}");
        }
        let _guard = context.store_lock.lock().await;
        if let Err(error) = persist_gateway_log(&context.paths, &record).await {
            eprintln!("共享网关 AI 请求日志保存失败：{error}");
        }
        return;
    }
    if let Err(error) = update_usage(context, record).await {
        eprintln!("统一网关用量保存失败：{error}");
    }
}

fn authenticate(
    request: &Request<Incoming>,
    config: &Value,
) -> Result<Value, Response<GatewayBody>> {
    let supplied = request
        .headers()
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .or_else(|| {
            request
                .headers()
                .get("x-api-key")
                .and_then(|value| value.to_str().ok())
        })
        .or_else(|| {
            request
                .headers()
                .get("x-goog-api-key")
                .and_then(|value| value.to_str().ok())
        })
        .unwrap_or("");
    if supplied.is_empty() {
        return Err(error_response(
            StatusCode::UNAUTHORIZED,
            "缺少统一网关 Token",
        ));
    }
    let hash = hash_token(supplied);
    let now = now_millis();
    let token = config["tokens"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|item| {
            item["enabled"] != false
                && item["tokenHash"].as_str() == Some(hash.as_str())
                && (number_value(item.get("expiresAt"), 0) == 0
                    || number_value(item.get("expiresAt"), 0) > now)
        })
        .cloned();
    token.ok_or_else(|| error_response(StatusCode::UNAUTHORIZED, "统一网关 Token 无效或已过期"))
}

fn parse_route(request: &Request<Incoming>) -> Option<GatewayRoute> {
    let path = request.uri().path();
    let query = request.uri().query().unwrap_or("");
    match path {
        "/v1/chat/completions" | "/chat/completions" => Some(GatewayRoute {
            protocol: Protocol::Chat,
            stream: query.contains("stream=true"),
            requested_model: String::new(),
        }),
        "/v1/responses" | "/responses" => Some(GatewayRoute {
            protocol: Protocol::Responses,
            stream: query.contains("stream=true"),
            requested_model: String::new(),
        }),
        "/v1/messages" | "/messages" => Some(GatewayRoute {
            protocol: Protocol::Claude,
            stream: query.contains("stream=true"),
            requested_model: String::new(),
        }),
        path if path.starts_with("/v1beta/models/") && path.ends_with(":generateContent") => {
            let model = path
                .trim_start_matches("/v1beta/models/")
                .trim_end_matches(":generateContent")
                .to_string();
            Some(GatewayRoute {
                protocol: Protocol::Gemini,
                stream: false,
                requested_model: model,
            })
        }
        path if path.starts_with("/v1beta/models/") && path.ends_with(":streamGenerateContent") => {
            let model = path
                .trim_start_matches("/v1beta/models/")
                .trim_end_matches(":streamGenerateContent")
                .to_string();
            Some(GatewayRoute {
                protocol: Protocol::Gemini,
                stream: true,
                requested_model: model,
            })
        }
        _ => None,
    }
}

fn canonical_request(
    route: &GatewayRoute,
    payload: &Value,
) -> Result<CanonicalRequest, ManagerError> {
    if payload
        .get("previous_response_id")
        .is_some_and(|v| !v.is_null())
        || payload.get("conversation").is_some_and(|v| !v.is_null())
    {
        return Err(ManagerError::System(
            "统一网关请发送完整历史，暂不支持远程会话引用".into(),
        ));
    }
    if payload["n"].as_u64().is_some_and(|n| n != 1) {
        return Err(ManagerError::System("统一网关每次只生成一个候选".into()));
    }
    let mut request = match route.protocol {
        Protocol::Chat => canonical_chat(payload),
        Protocol::Responses => canonical_responses(payload),
        Protocol::Claude => canonical_claude(payload),
        Protocol::Gemini => canonical_gemini(payload, &route.requested_model),
    }?;
    if request.requested_model.is_empty() {
        return Err(ManagerError::System("缺少 model".into()));
    }
    request.stream |= route.stream;
    Ok(request)
}

fn canonical_chat(payload: &Value) -> Result<CanonicalRequest, ManagerError> {
    let messages = payload["messages"]
        .as_array()
        .cloned()
        .ok_or_else(|| ManagerError::System("messages 必须是数组".into()))?;
    Ok(CanonicalRequest {
        protocol: Protocol::Chat,
        original: payload.clone(),
        requested_model: string_value(payload.get("model")),
        messages,
        tools: payload["tools"].as_array().cloned().unwrap_or_default(),
        temperature: payload.get("temperature").cloned(),
        top_p: payload.get("top_p").cloned(),
        max_tokens: payload
            .get("max_tokens")
            .cloned()
            .or_else(|| payload.get("max_completion_tokens").cloned()),
        stream: payload["stream"] == true,
    })
}

fn canonical_responses(payload: &Value) -> Result<CanonicalRequest, ManagerError> {
    let mut messages = Vec::new();
    if let Some(instructions) = payload.get("instructions").and_then(Value::as_str) {
        if !instructions.is_empty() {
            messages.push(json!({"role": "system", "content": instructions}));
        }
    }
    match payload.get("input") {
        Some(Value::String(text)) => messages.push(json!({"role": "user", "content": text})),
        Some(Value::Array(items)) => {
            for item in items {
                match string_value(item.get("type")).as_str() {
                    "message" | "" if item.get("role").is_some() => {
                        let role = string_or(item.get("role"), "user");
                        messages.push(json!({"role": role, "content": item["content"]}));
                    }
                    "function_call" => {
                        let call_id = string_or(item.get("call_id"), "");
                        messages.push(json!({
                            "role": "assistant",
                            "tool_calls": [{
                                "id": if call_id.is_empty() {
                                    string_or(item.get("id"), "call")
                                } else {
                                    call_id
                                },
                                "type": "function",
                                "function": {
                                    "name": string_value(item.get("name")),
                                    "arguments": string_or(item.get("arguments"), "{}")
                                }
                            }]
                        }));
                    }
                    "function_call_output" => {
                        let content = match item.get("output") {
                            Some(Value::String(text)) => text.clone(),
                            Some(Value::Array(parts)) => {
                                let texts: Vec<String> = parts
                                    .iter()
                                    .filter_map(|p| p.get("text").and_then(Value::as_str).map(str::to_owned))
                                    .collect();
                                if texts.len() == parts.len() && !texts.is_empty() {
                                    texts.join("\n")
                                } else {
                                    serde_json::to_string(parts).unwrap_or_default()
                                }
                            }
                            Some(Value::Null) | None => String::new(),
                            Some(other) => other.to_string(),
                        };
                        messages.push(json!({
                            "role": "tool",
                            "tool_call_id": string_value(item.get("call_id")),
                            "content": content
                        }));
                    }
                    _ => {} // 同协议保留原始输入项；跨协议在构建请求时验证。
                }
            }
        }
        Some(_) => return Err(ManagerError::System("Responses input 格式无效".into())),
        None => {}
    }
    Ok(CanonicalRequest {
        protocol: Protocol::Responses,
        original: payload.clone(),
        requested_model: string_value(payload.get("model")),
        messages,
        tools: payload["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|tool| {
                let mut function = tool.clone();
                if let Some(object) = function.as_object_mut() {
                    object.remove("type");
                }
                json!({"type":"function","function":function})
            })
            .collect(),
        temperature: payload.get("temperature").cloned(),
        top_p: payload.get("top_p").cloned(),
        max_tokens: payload
            .get("max_output_tokens")
            .cloned()
            .or_else(|| payload.get("max_tokens").cloned()),
        stream: payload["stream"] == true,
    })
}

fn canonical_claude(payload: &Value) -> Result<CanonicalRequest, ManagerError> {
    if !payload["messages"].is_array() {
        return Err(ManagerError::System("messages 必须是数组".into()));
    }
    // 同协议请求保留原生内容；只有选中跨协议目标后才调用现有转换器。
    Ok(CanonicalRequest {
        protocol: Protocol::Claude,
        original: payload.clone(),
        requested_model: string_value(payload.get("model")),
        messages: Vec::new(),
        tools: Vec::new(),
        temperature: payload.get("temperature").cloned(),
        top_p: payload.get("top_p").cloned(),
        max_tokens: payload.get("max_tokens").cloned(),
        stream: payload["stream"] == true,
    })
}

fn canonical_gemini(payload: &Value, route_model: &str) -> Result<CanonicalRequest, ManagerError> {
    let mut messages = Vec::new();
    let mut pending_calls: Vec<(String, String)> = Vec::new();
    if let Some(system) = payload.get("systemInstruction") {
        let text = response_item_text(system.get("parts"));
        if !text.is_empty() {
            messages.push(json!({"role": "system", "content": text}));
        }
    }
    for content in payload["contents"]
        .as_array()
        .ok_or_else(|| ManagerError::System("contents 必须是数组".into()))?
    {
        let role = if content["role"] == "model" {
            "assistant"
        } else {
            "user"
        };
        let mut text = Vec::new();
        let mut calls = Vec::new();
        for part in content["parts"].as_array().into_iter().flatten() {
            if let Some(value) = part.get("text").and_then(Value::as_str) {
                text.push(value.to_string());
            } else if let Some(call) = part.get("functionCall") {
                let name = string_value(call.get("name"));
                let id = string_or(
                    call.get("id"),
                    &format!("call_{}", uuid::Uuid::new_v4().simple()),
                );
                pending_calls.push((name, id.clone()));
                calls.push(json!({"id":id,"type":"function","function":{"name":call["name"],"arguments":call["args"].to_string()}}));
            } else if let Some(output) = part.get("functionResponse") {
                let name = string_value(output.get("name"));
                let explicit = string_value(output.get("id"));
                let matching = pending_calls.iter().position(|(call_name, id)| {
                    if explicit.is_empty() {
                        *call_name == name
                    } else {
                        *id == explicit
                    }
                });
                let id = matching
                    .map(|index| pending_calls.remove(index).1)
                    .unwrap_or(explicit);
                messages.push(json!({"role":"tool","tool_call_id":id,"content":output["response"].to_string()}));
            } else {
                messages.push(json!({"role":role,"content":[{"type":"unsupported_gemini_part"}]}));
            }
        }
        if !text.is_empty() || !calls.is_empty() {
            let mut message = json!({"role":role,"content":join_text(text)});
            if !calls.is_empty() {
                message["tool_calls"] = json!(calls);
            }
            messages.push(message);
        }
    }
    let generation = payload.get("generationConfig").unwrap_or(&Value::Null);
    Ok(CanonicalRequest {
        protocol: Protocol::Gemini,
        original: payload.clone(),
        requested_model: string_or(payload.get("model"), route_model),
        messages,
        tools: payload["tools"].as_array().into_iter().flatten().flat_map(|tool| tool["functionDeclarations"].as_array().into_iter().flatten()).map(|function| json!({"type":"function","function":{"name":function["name"],"description":function["description"],"parameters":function.get("parameters").or_else(||function.get("parametersJsonSchema")).cloned().unwrap_or_else(||json!({"type":"object","properties":{}}))}})).collect(),
        temperature: generation.get("temperature").cloned(),
        top_p: generation.get("topP").cloned(),
        max_tokens: generation.get("maxOutputTokens").cloned(),
        stream: false,
    })
}

async fn send_to_target(
    context: &GatewayContext,
    target: &GatewayTarget,
    physical_model: &str,
    request: &CanonicalRequest,
    record: &mut Value,
    started: Instant,
) -> Result<Response<GatewayBody>, GatewayFailure> {
    let requested_effort = requested_reasoning(request.protocol, &request.original);
    if record["requestedReasoningEffort"].is_null() {
        record["requestedReasoningEffort"] = json!(requested_effort);
    }
    if let Some(limit) = record["reasoningEffortLimit"].as_str() {
        check_reasoning_limit(limit, record["requestedReasoningEffort"].as_str())?;
    }
    let mut auth = target_auth(context, target).await?;
    let client = target_client(target)?;
    let (mut url, mut body, mut headers, format, mut tracking) =
        build_upstream_request(
            context,
            target,
            &auth,
            physical_model,
            request,
            Some(&record["requestHeaders"]),
        )
        .map_err(
            |error| GatewayFailure {
                status: StatusCode::BAD_REQUEST,
                message: error.to_string(),
            },
        )?;
    if context.service_mode && record["serviceCompact"] == true {
        url = format!("{url}/compact");
        body = request.original.clone();
        body["model"] = json!(physical_model);
        body.as_object_mut().unwrap().remove("stream");
    }
    let sent_reasoning_effort = if record["officialModelPassthrough"] == true {
        requested_reasoning(Protocol::Responses, &body)
    } else {
        apply_reasoning(
            &mut body,
            request,
            format,
            target,
            physical_model,
            &record["modelReasoning"],
            requested_effort.as_deref(),
        )
        .map_err(|error| GatewayFailure {
            status: StatusCode::BAD_REQUEST,
            message: error.to_string(),
        })?
    };
    record["sentReasoningEffort"] = json!(sent_reasoning_effort);
    record["sentReasoningBudget"] = body
        .pointer("/thinking/budget_tokens")
        .or_else(|| body.pointer("/generationConfig/thinkingConfig/thinkingBudget"))
        .or_else(|| body.get("thinking_budget"))
        .cloned()
        .unwrap_or(Value::Null);
    let dashscope_thinking = request.protocol == Protocol::Claude
        && format == UpstreamFormat::OpenAiChat
        && body["enable_thinking"] == true
        && dashscope_qwen_flash(target, physical_model);
    if let Some(limit) = record["reasoningEffortLimit"].as_str() {
        check_reasoning_limit(limit, record["sentReasoningEffort"].as_str())?;
    }
    record["upstreamProtocol"] = json!(match format {
        UpstreamFormat::OpenAiChat => "chat",
        UpstreamFormat::OpenAiResponses => "responses",
        UpstreamFormat::Anthropic => "claude",
        UpstreamFormat::Gemini => "gemini",
    });
    record["upstreamPath"] = json!(url::Url::parse(&url).ok().map(|url| url.path().to_string()));
    record["upstreamUrl"] = json!(sanitize_log_url(&url));
    record["upstreamMethod"] = json!("POST");
    record["upstreamRequestHeaders"] = headers_for_log(&headers);
    log_body(record, "upstreamRequestBody", body.to_string().as_bytes());
    push_log_stage(
        record,
        "upstream_request_prepared",
        "转换完成，准备发送上游请求",
        json!({
            "url": record["upstreamUrl"],
            "method": record["upstreamMethod"],
            "headersField": "upstreamRequestHeaders",
            "bodyField": "upstreamRequestBody",
            "protocol": record["upstreamProtocol"],
            "model": record["physicalModel"]
        }),
    );
    if context.service_mode {
        service::start_attempt(&context.paths, target, &auth, record)?;
    }
    {
        let _guard = context.store_lock.lock().await;
        if let Err(error) = persist_gateway_log(&context.paths, record).await {
            eprintln!("AI 请求进行中日志保存失败：{error}");
        }
    }
    if let Some(tracking) = &mut tracking {
        tracking.start();
    }
    let mut upstream = send_upstream_request(&client, &url, &headers, &body)
        .await
        .map_err(|error| {
            let detail = error.without_url().to_string();
            record["transportError"] = json!(detail);
            push_log_stage(
                record,
                "upstream_transport_error",
                "连接上游失败",
                json!({"error": record["transportError"]}),
            );
            GatewayFailure {
                status: StatusCode::BAD_GATEWAY,
                message: "无法连接上游，请检查目标地址、网络与代理配置".into(),
            }
        })?;
    if upstream.status() == StatusCode::UNAUTHORIZED
        && context.service_mode
        && target.service_source
        && target.kind == TargetKind::CodexAccount
    {
        let observed_token = auth.token.clone();
        push_log_stage(
            record,
            "official_auth_refresh_started",
            "官方上游返回 401，开始刷新 OAuth 凭据",
            json!({"providerId": target.id}),
        );
        let refreshed = codex_account::service_proxy_auth_after_unauthorized(
            &context.paths,
            &target.id,
            &observed_token,
        )
        .await
        .map_err(|error| GatewayFailure {
            status: StatusCode::UNAUTHORIZED,
            message: error.to_string(),
        })?;
        let refreshed_token = refreshed["accessToken"].as_str().unwrap_or_default();
        if !refreshed_token.is_empty() && refreshed_token != observed_token {
            auth.token = refreshed_token.to_owned();
            auth.account_id = string_value(refreshed.get("accountId"));
            headers.insert(
                "authorization",
                HeaderValue::from_str(&format!("Bearer {}", auth.token)).map_err(|error| {
                    GatewayFailure {
                        status: StatusCode::BAD_GATEWAY,
                        message: error.to_string(),
                    }
                })?,
            );
            headers.insert(
                "chatgpt-account-id",
                HeaderValue::from_str(&auth.account_id).map_err(|error| GatewayFailure {
                    status: StatusCode::BAD_GATEWAY,
                    message: error.to_string(),
                })?,
            );
            push_log_stage(
                record,
                "official_auth_refreshed",
                "官方 OAuth 凭据刷新完成，重试原始请求",
                json!({"providerId": target.id}),
            );
            if context.service_mode {
                service::update_attempt_credential(&context.paths, target, record)?;
            }
            record["upstreamRequestHeaders"] = headers_for_log(&headers);
            upstream = send_upstream_request(&client, &url, &headers, &body)
                .await
                .map_err(|error| GatewayFailure {
                    status: StatusCode::BAD_GATEWAY,
                    message: format!("官方账号凭据刷新后重试失败：{}", error.without_url()),
                })?;
        }
    }
    let status = upstream.status();
    record["upstreamResponseHeaders"] = headers_for_log(upstream.headers());
    record["upstreamRequestId"] = json!(upstream
        .headers()
        .get("x-request-id")
        .or_else(|| upstream.headers().get("x-oai-request-id"))
        .and_then(|value| value.to_str().ok())
        .unwrap_or(""));
    record["upstreamStatusCode"] = json!(status.as_u16());
    push_log_stage(
        record,
        "upstream_response_headers",
        "收到上游响应头",
        json!({
            "statusCode": record["upstreamStatusCode"],
            "headersField": "upstreamResponseHeaders"
        }),
    );
    {
        let _guard = context.store_lock.lock().await;
        if let Err(error) = persist_gateway_log(&context.paths, record).await {
            eprintln!("AI 请求上游响应头日志保存失败：{error}");
        }
    }
    let declared_sse = stream::declares_sse(upstream.headers());
    if let Some(encoding) = upstream
        .headers()
        .get("content-encoding")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("identity"))
    {
        if let Some(tracking) = &mut tracking {
            tracking.fail("encoding");
        }
        let message = format!(
            "上游返回未协商的 Content-Encoding {encoding}，当前请求要求 identity"
        );
        record["upstreamResponseEncoding"] = json!(encoding);
        push_log_stage(
            record,
            "upstream_response_encoding_rejected",
            "拒绝未协商的上游响应编码",
            json!({"encoding": encoding}),
        );
        return Err(GatewayFailure {
            status: StatusCode::BAD_GATEWAY,
            message,
        });
    }
    if context.service_mode {
        service::response_started(&context.paths, record, declared_sse)?;
    }
    if let Some(tracking) = &mut tracking {
        tracking.response(status.as_u16(), declared_sse);
    }
    if !status.is_success() {
        if let Some(tracking) = &mut tracking {
            tracking.fail("http");
        }
        use futures_util::StreamExt;
        let mut body = LogBody::default();
        let mut response_truncated = false;
        let mut response_read_error = None;
        let mut chunks = upstream.bytes_stream();
        while let Some(chunk) = chunks.next().await {
            match chunk {
                Ok(chunk) => {
                    if body.bytes.len() + chunk.len() > MAX_BODY_SIZE {
                        response_truncated = true;
                        break;
                    }
                    body.push(&chunk);
                }
                Err(error) => {
                    response_read_error = Some(error.without_url().to_string());
                    break;
                }
            }
        }
        record["upstreamResponseTruncated"] = json!(response_truncated);
        if let Some(error) = &response_read_error {
            record["upstreamResponseReadError"] = json!(error);
        }
        if target.kind == TargetKind::CodexAccount && !response_truncated && response_read_error.is_none() {
            if let Some(model_error) = codex_model_error(&body.bytes) {
                record["errorCategory"] = json!("capability_unsupported");
                record["responseBody"] = json!(model_error.to_string());
                record["modelError"] = model_error;
            }
        }
        let detail = upstream_error_detail(&body.bytes);
        body.save(record, "upstreamResponseBody");
        push_log_stage(
            record,
            "upstream_response_received",
            "收到上游错误响应原文",
            json!({
                "statusCode": record["upstreamStatusCode"],
                "headersField": "upstreamResponseHeaders",
                "bodyField": "upstreamResponseBody"
            }),
        );
        let message = match detail {
            Some(detail) => format!(
                "上游返回 HTTP {}（{}）：{}",
                status.as_u16(),
                status.canonical_reason().unwrap_or("请求失败"),
                detail
            ),
            None => format!(
                "上游返回 HTTP {}（{}）",
                status.as_u16(),
                status.canonical_reason().unwrap_or("请求失败")
            ),
        };
        let message = match response_read_error {
            Some(error) => format!("{message}，读取错误：{error}"),
            None => message,
        };
        return Err(GatewayFailure { status, message });
    }
    if request.stream {
        let upstream_request_id = record["upstreamRequestId"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        record["clientResponseStatusCode"] = json!(200);
        record["clientResponseHeaders"] = json!({
            "content-type": "text/event-stream",
            "cache-control": "no-cache",
            "x-accel-buffering": "no",
            "x-request-id": upstream_request_id.clone()
        });
        push_log_stage(
            record,
            "client_response_stream_started",
            "开始向客户端返回流式响应",
            json!({
                "statusCode": 200,
                "headersField": "clientResponseHeaders"
            }),
        );
        let context = context.clone();
        let request = request.clone();
        let model = physical_model.to_string();
        let mut record = record.clone();
        let (sender, receiver) = tokio::sync::mpsc::channel::<Result<Frame<Bytes>, Infallible>>(16);
        tokio::spawn(async move {
            let mut parser = stream::Parser::new(format);
            parser.allow_chat_reasoning = dashscope_thinking;
            let mut encoder = stream::Encoder::new(request.protocol, &model);
            if context.service_mode && request.protocol == Protocol::Claude {
                encoder.set_message_id(service::client_message_id(&record));
            }
            let result = stream::consume(
                upstream,
                declared_sse,
                &mut parser,
                Some((&sender, &mut encoder)),
                native_protocol(request.protocol, format),
                &mut tracking,
            )
            .await;
            let error = result.err();
            if let Some(tracking) = &mut tracking {
                if error.is_some() {
                    tracking.fail("stream");
                } else {
                    tracking.finish();
                }
            }
            // 客户端已经收到 200 时，记录生成失败并发送协议内错误事件。
            if let Some(error) = &error {
                let data = encoder.error(error);
                parser.client_body.push(data.as_bytes());
                let _ = sender.send(Ok(Frame::data(Bytes::from(data)))).await;
            }
            parser
                .upstream_body
                .save(&mut record, "upstreamResponseBody");
            push_log_stage(
                &mut record,
                "upstream_response_body",
                "读取上游原始响应数据",
                json!({"bodyField": "upstreamResponseBody"}),
            );
            record["parsedResponse"] = model_response_log(&parser.response);
            push_log_stage(
                &mut record,
                "response_parsed",
                "解析上游响应并提取模型结果",
                json!({"dataField": "parsedResponse"}),
            );
            parser.client_body.save(&mut record, "responseBody");
            push_log_stage(
                &mut record,
                "client_response_body",
                "转换并返回客户端响应数据",
                json!({
                    "headersField": "clientResponseHeaders",
                    "bodyField": "responseBody"
                }),
            );
            finish_usage(
                &context,
                record,
                Some(&parser.response),
                if error.is_some() {
                    StatusCode::BAD_GATEWAY
                } else {
                    status
                },
                error.as_deref(),
                started,
            )
            .await;
        });
        let stream = futures_util::stream::unfold(receiver, |mut receiver| async move {
            receiver.recv().await.map(|frame| (frame, receiver))
        });
        let mut response = Response::builder()
            .header("content-type", "text/event-stream")
            .header("cache-control", "no-cache")
            .header("x-accel-buffering", "no");
        if !upstream_request_id.is_empty() {
            response = response.header("x-request-id", upstream_request_id);
        }
        return Ok(response
            .body(StreamBody::new(stream).boxed_unsync())
            .unwrap());
    }
    let mut parser = stream::Parser::new(format);
    parser.allow_chat_reasoning = dashscope_thinking;
    let result = stream::consume(
        upstream,
        declared_sse,
        &mut parser,
        None,
        native_protocol(request.protocol, format),
        &mut tracking,
    )
    .await;
    parser.upstream_body.save(record, "upstreamResponseBody");
    push_log_stage(
        record,
        "upstream_response_body",
        "读取上游原始响应数据",
        json!({"bodyField": "upstreamResponseBody"}),
    );
    record["parsedResponse"] = model_response_log(&parser.response);
    push_log_stage(
        record,
        "response_parsed",
        "解析上游响应并提取模型结果",
        json!({"dataField": "parsedResponse"}),
    );
    if let Err(message) = result {
        record["clientResponseStatusCode"] = json!(502);
        record["clientResponseHeaders"] = json!({
            "content-type": "application/json",
            "x-request-id": record["upstreamRequestId"].clone()
        });
        push_log_stage(
            record,
            "client_response_error",
            "生成客户端错误响应",
            json!({"statusCode": 502, "headersField": "clientResponseHeaders"}),
        );
        if let Some(tracking) = &mut tracking {
            tracking.fail("response");
        }
        // 保留已经收到的部分用量，但只在这里记一次失败。
        finish_usage(
            context,
            record.clone(),
            Some(&parser.response),
            StatusCode::BAD_GATEWAY,
            Some(&message),
            started,
        )
        .await;
        return Ok(json_response_with_request_id(
            StatusCode::BAD_GATEWAY,
            error_body(&message),
            record["upstreamRequestId"].as_str(),
        ));
    }
    if let Some(tracking) = &mut tracking {
        tracking.finish();
    }
    let mut body = if native_protocol(request.protocol, format) {
        parser.response.native.clone().unwrap_or_else(|| {
            response_value(request.protocol, &parser.response, physical_model)
        })
    } else {
        if let Err(message) = validate_tool_calls(&parser.response) {
            finish_usage(
                context,
                record.clone(),
                Some(&parser.response),
                StatusCode::BAD_GATEWAY,
                Some(&message),
                started,
            )
            .await;
            return Ok(json_response_with_request_id(
                StatusCode::BAD_GATEWAY,
                error_body(&message),
                record["upstreamRequestId"].as_str(),
            ));
        }
        response_value(request.protocol, &parser.response, physical_model)
    };
    if context.service_mode && request.protocol == Protocol::Claude {
        body["id"] = json!(service::client_message_id(record));
    }
    log_body(record, "responseBody", body.to_string().as_bytes());
    record["clientResponseStatusCode"] = json!(200);
    record["clientResponseHeaders"] = json!({
        "content-type": "application/json",
        "x-request-id": record["upstreamRequestId"].clone()
    });
    push_log_stage(
        record,
        "client_response_body",
        "转换并返回客户端响应数据",
        json!({
            "headersField": "clientResponseHeaders",
            "bodyField": "responseBody"
        }),
    );
    finish_usage(
        context,
        record.clone(),
        Some(&parser.response),
        status,
        None,
        started,
    )
    .await;
    Ok(json_response_with_request_id(
        StatusCode::OK,
        body,
        record["upstreamRequestId"].as_str(),
    ))
}

fn native_protocol(protocol: Protocol, format: UpstreamFormat) -> bool {
    matches!(
        (protocol, format),
        (Protocol::Chat, UpstreamFormat::OpenAiChat)
            | (Protocol::Responses, UpstreamFormat::OpenAiResponses)
            | (Protocol::Claude, UpstreamFormat::Anthropic)
            | (Protocol::Gemini, UpstreamFormat::Gemini)
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UpstreamFormat {
    OpenAiChat,
    OpenAiResponses,
    Anthropic,
    Gemini,
}

fn upstream_format(target: &GatewayTarget) -> UpstreamFormat {
    match target.provider_type.as_str() {
        "service-chat" => return UpstreamFormat::OpenAiChat,
        "service-anthropic" => return UpstreamFormat::Anthropic,
        "service-responses" => return UpstreamFormat::OpenAiResponses,
        _ => {}
    }
    if target.kind != TargetKind::Provider || target.cli == "codex" {
        return UpstreamFormat::OpenAiResponses;
    }
    match target.provider_type.as_str() {
        "anthropic" => UpstreamFormat::Anthropic,
        "gemini" => UpstreamFormat::Gemini,
        _ if target.cli == "claude" => UpstreamFormat::Anthropic,
        _ => UpstreamFormat::OpenAiChat,
    }
}

fn upstream_body(
    model: &str,
    request: &CanonicalRequest,
    format: UpstreamFormat,
) -> Result<Value, ManagerError> {
    // Claude 到 OpenAI 直接使用对应格式的转换器，避免经过 Chat 中间态丢失附件和工具选项。
    if request.protocol == Protocol::Claude
        && matches!(
            format,
            UpstreamFormat::OpenAiChat | UpstreamFormat::OpenAiResponses
        )
    {
        let mut body = crate::api::claude_desktop::gateway_openai_request(
            &request.original,
            format == UpstreamFormat::OpenAiResponses,
        )?;
        body["model"] = json!(model);
        body["stream"] = json!(request.stream);
        return Ok(body);
    }
    let native = native_protocol(request.protocol, format);
    let converted;
    let request = if !native && request.protocol == Protocol::Claude {
        let value = crate::api::claude_desktop::gateway_openai_request(&request.original, false)?;
        converted = CanonicalRequest {
            protocol: Protocol::Claude,
            original: request.original.clone(),
            ..canonical_chat(&value)?
        };
        &converted
    } else {
        request
    };
    let mut body = if native {
        request.original.clone()
    } else {
        // 不能无损转换的输入明确拒绝，防止图片、思考签名或结构化约束静默丢失。
        if request.protocol == Protocol::Claude
            && request.original["messages"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|message| {
                    message["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|part| {
                            matches!(
                                part["type"].as_str(),
                                Some("thinking" | "redacted_thinking")
                            )
                        })
                })
        {
            return Err(ManagerError::System(
                "跨协议暂不支持思考历史，请使用同协议目标".into(),
            ));
        }
        if request.protocol == Protocol::Gemini
            && request.original["contents"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|content| {
                    content["parts"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|part| {
                            part.as_object().is_some_and(|part| {
                                part.keys().any(|key| {
                                    !matches!(
                                        key.as_str(),
                                        "text" | "functionCall" | "functionResponse"
                                    )
                                })
                            })
                        })
                })
        {
            return Err(ManagerError::System(
                "跨协议暂不支持此 Gemini 内容块".into(),
            ));
        }
        if request.protocol == Protocol::Responses
            && request.original["input"].as_array().is_some_and(|items| {
                items.iter().any(|item| {
                    !matches!(
                        item["type"].as_str().unwrap_or("message"),
                        "message" | "function_call" | "function_call_output"
                    )
                })
            })
        {
            return Err(ManagerError::System(
                "跨协议转发不支持此 Responses 输入项".into(),
            ));
        }
        if request.protocol == Protocol::Gemini
            && request.original["tools"].as_array().is_some_and(|tools| {
                tools.iter().any(|tool| {
                    tool.as_object().is_some_and(|object| {
                        object.keys().any(|key| key != "functionDeclarations")
                    })
                })
            })
        {
            return Err(ManagerError::System(
                "跨协议转发只支持自定义函数工具".into(),
            ));
        }
        for key in [
            "response_format",
            "text",
            "audio",
            "stop",
            "stop_sequences",
            "tool_choice",
            "toolConfig",
            "parallel_tool_calls",
            "seed",
            "presence_penalty",
            "frequency_penalty",
            "logprobs",
            "top_logprobs",
            "truncation",
            "safetySettings",
            "cachedContent",
        ] {
            if request.original.get(key).is_some_and(|v| !v.is_null()) {
                return Err(ManagerError::System(format!(
                    "跨协议转发暂不支持 {key}，请使用同协议目标"
                )));
            }
        }
        if request.original["generationConfig"]
            .as_object()
            .is_some_and(|config| {
                config.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "temperature" | "topP" | "maxOutputTokens" | "thinkingConfig"
                    )
                })
            })
        {
            return Err(ManagerError::System(
                "跨协议转发暂不支持此 Gemini 生成配置".into(),
            ));
        }
        for message in &request.messages {
            if message["role"] == "tool" && string_value(message.get("tool_call_id")).is_empty() {
                return Err(ManagerError::System(
                    "工具结果缺少对应的函数调用，请发送完整历史".into(),
                ));
            }
            if let Some(parts) = message["content"].as_array() {
                if parts.iter().any(|part| {
                    !matches!(
                        part["type"].as_str(),
                        Some("text" | "input_text" | "output_text")
                    )
                }) {
                    return Err(ManagerError::System(
                        "跨协议转发目前只支持文本和自定义函数调用".into(),
                    ));
                }
            }
            for call in message["tool_calls"].as_array().into_iter().flatten() {
                if call["function"]["name"].as_str().is_none()
                    || serde_json::from_str::<Value>(
                        call["function"]["arguments"].as_str().unwrap_or(""),
                    )
                    .is_err()
                {
                    return Err(ManagerError::System(
                        "函数调用必须包含名称和有效 JSON 参数".into(),
                    ));
                }
            }
        }
        if request
            .tools
            .iter()
            .any(|tool| tool["function"]["name"].as_str().is_none())
        {
            return Err(ManagerError::System(
                "跨协议转发只支持自定义函数工具".into(),
            ));
        }
        match format {
            UpstreamFormat::OpenAiChat => chat_body(model, request),
            UpstreamFormat::OpenAiResponses => responses_body(model, request),
            UpstreamFormat::Anthropic => anthropic_body(model, request)?,
            UpstreamFormat::Gemini => gemini_body(model, request)?,
        }
    };
    if format != UpstreamFormat::Gemini {
        body["model"] = json!(model);
        body["stream"] = json!(request.stream);
        if format == UpstreamFormat::OpenAiResponses {
            body["store"] = json!(false);
        }
        if format == UpstreamFormat::OpenAiChat && request.stream {
            body["stream_options"] = json!({"include_usage":true});
        }
    } else if let Some(object) = body.as_object_mut() {
        object.remove("model");
        object.remove("stream");
    }
    Ok(body)
}

fn budget_effort(budget: i64) -> Option<&'static str> {
    Some(match budget {
        -1 => "auto",
        0 => "none",
        1..=512 => "minimal",
        513..=1024 => "low",
        1025..=8192 => "medium",
        8193..=24576 => "high",
        24577.. => "xhigh",
        _ => return None,
    })
}

fn check_reasoning_limit(limit: &str, actual: Option<&str>) -> Result<(), GatewayFailure> {
    let status = StatusCode::FORBIDDEN;
    match (reasoning_rank(limit), actual.and_then(reasoning_rank)) {
        (Some(limit), Some(actual)) if actual <= limit => Ok(()),
        (Some(_), Some(_)) => Err(GatewayFailure {
            status,
            message: "reasoning_effort_exceeds_key_limit：请求的思考强度超出此 Token 上限".into(),
        }),
        _ => Err(GatewayFailure {
            status,
            message: "reasoning_effort_unverifiable：此 Token 要求请求携带可验证的思考强度".into(),
        }),
    }
}

fn reasoning_rank(effort: &str) -> Option<usize> {
    [
        "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
    ]
    .iter()
    .position(|level| *level == effort)
}

pub(super) fn token_reasoning_limit(value: &Value) -> Result<Option<String>, ManagerError> {
    if value.is_null() {
        return Ok(None);
    }
    codex_models::effort(value)
        .filter(|effort| reasoning_rank(effort).is_some())
        .map(Some)
        .ok_or_else(|| ManagerError::System("Token 的思考强度上限无效".into()))
}

fn split_reasoning_suffix(model: &str) -> Option<(&str, String, bool)> {
    let (model, suffix) = model.strip_suffix(')')?.rsplit_once('(')?;
    if model.trim().is_empty() {
        return None;
    }
    if let Ok(budget) = suffix.trim().parse::<i64>() {
        return Some((model, budget_effort(budget)?.to_owned(), true));
    }
    Some((model, codex_models::effort(&json!(suffix))?, false))
}

fn closest_reasoning_effort<'a>(capability: &'a Value, effort: &str) -> Option<&'a str> {
    let levels = capability["levels"].as_array()?;
    if levels.iter().any(|level| level == effort) {
        return Some(levels.iter().find(|level| *level == effort)?.as_str()?);
    }
    if effort == "none" {
        return levels.first()?.as_str();
    }
    let desired = reasoning_rank(if effort == "auto" { "medium" } else { effort })?;
    levels
        .iter()
        .filter_map(Value::as_str)
        .filter_map(|level| reasoning_rank(level).map(|rank| (level, rank)))
        .min_by_key(|(_, rank)| (rank.abs_diff(desired), *rank))
        .map(|(level, _)| level)
}

fn requested_reasoning(protocol: Protocol, body: &Value) -> Option<String> {
    let effort = match protocol {
        Protocol::Responses => &body["reasoning"]["effort"],
        Protocol::Chat => &body["reasoning_effort"],
        Protocol::Claude => &body["output_config"]["effort"],
        Protocol::Gemini => &body["generationConfig"]["thinkingConfig"]["thinkingLevel"],
    };
    if let Some(effort) = effort.as_str() {
        return Some(effort.trim().to_ascii_lowercase());
    }
    if matches!(protocol, Protocol::Chat | Protocol::Claude)
        && body["thinking"]["type"] == "disabled"
    {
        return Some("none".into());
    }
    let budget = match protocol {
        Protocol::Claude => body["thinking"]["budget_tokens"].as_i64(),
        Protocol::Gemini => body["generationConfig"]["thinkingConfig"]["thinkingBudget"].as_i64(),
        _ => None,
    };
    budget.and_then(budget_effort).map(str::to_owned)
}

fn dashscope_qwen_flash(target: &GatewayTarget, model: &str) -> bool {
    matches!(model, "qwen3.6-flash" | "qwen3.6-flash-2026-04-16")
        && target.kind == TargetKind::Provider
        && url::Url::parse(&target.base_url).is_ok_and(|url| {
            matches!(
                url.host_str(),
                Some("dashscope.aliyuncs.com" | "dashscope-intl.aliyuncs.com")
            )
        })
}

fn apply_reasoning(
    body: &mut Value,
    request: &CanonicalRequest,
    format: UpstreamFormat,
    target: &GatewayTarget,
    model: &str,
    capability: &Value,
    requested: Option<&str>,
) -> Result<Option<String>, ManagerError> {
    let source = request.protocol;
    let upstream_protocol = match format {
        UpstreamFormat::OpenAiResponses => Protocol::Responses,
        UpstreamFormat::OpenAiChat => Protocol::Chat,
        UpstreamFormat::Anthropic => Protocol::Claude,
        UpstreamFormat::Gemini => Protocol::Gemini,
    };
    let Some(requested) = requested else {
        return Ok(requested_reasoning(upstream_protocol, body));
    };
    let unsupported = || ManagerError::System(format!("模型 {model} 不支持 {requested} 思考档位"));
    if codex_models::effort(&json!(requested)).is_none() {
        return Err(unsupported());
    }
    let host = url::Url::parse(&target.base_url).ok();
    let host = host.as_ref().and_then(url::Url::host_str);
    let deepseek = host == Some("api.deepseek.com")
        && matches!(
            format,
            UpstreamFormat::OpenAiChat | UpstreamFormat::Anthropic
        );
    let xai = host == Some("api.x.ai")
        && matches!(
            format,
            UpstreamFormat::OpenAiChat | UpstreamFormat::OpenAiResponses
        );
    let adaptive = format == UpstreamFormat::Anthropic
        && !deepseek
        && (capability["thinking"]["levels"].is_array()
            || matches!(
                model,
                "claude-sonnet-4-6" | "claude-opus-4-6" | "claude-opus-4-7" | "claude-opus-4-8"
            ));
    let native = native_protocol(source, format);
    let xai_levels: &[&str] = if xai {
        match model {
            "grok-4.3" | "grok-build-0.1" => &["none", "low", "medium", "high"],
            "grok-4.6" | "grok-4.7" | "grok-4.7-latest" | "grok-4.7-build-fast" => {
                &["low", "medium", "high", "xhigh"]
            }
            "grok-3-mini" | "grok-3-mini-fast" | "grok-4.5" | "grok-4.20-multi-agent-0309" => {
                &["low", "medium", "high"]
            }
            _ => &[],
        }
    } else {
        &[]
    };
    let xai_capability = json!({"levels":xai_levels});
    let levels = capability["levels"].as_array();
    let effective = if deepseek {
        match requested {
            "minimal" | "low" => "low",
            "medium" | "high" | "xhigh" => "high",
            "max" | "ultra" => "max",
            value => value,
        }
    } else if !xai_levels.is_empty() {
        closest_reasoning_effort(&xai_capability, requested).ok_or_else(unsupported)?
    } else if adaptive && !native {
        match requested {
            "minimal" => "low",
            "xhigh" | "max" if levels.is_some_and(|levels| !levels.contains(&json!(requested))) => {
                if levels.is_some_and(|levels| levels.contains(&json!("max"))) {
                    "max"
                } else {
                    "high"
                }
            }
            "ultra" => return Err(unsupported()),
            value => value,
        }
    } else {
        requested
    };
    if capability["state"] == "unsupported" {
        if requested != "none" {
            return Err(unsupported());
        }
        if !native {
            return Ok(requested_reasoning(upstream_protocol, body));
        }
    }
    if levels
        .is_some_and(|levels| !levels.is_empty() && !levels.iter().any(|level| level == effective))
        && !(deepseek && effective == "none")
        && !(adaptive && matches!(effective, "none" | "auto"))
    {
        return Err(unsupported());
    }
    if native && !deepseek && effective == requested {
        return Ok(requested_reasoning(upstream_protocol, body));
    }
    match format {
        UpstreamFormat::OpenAiResponses => {
            if body["reasoning"].is_null() {
                body["reasoning"] = json!({});
            }
            body["reasoning"]
                .as_object_mut()
                .ok_or_else(unsupported)?
                .insert("effort".into(), json!(effective));
        }
        UpstreamFormat::OpenAiChat => {
            if source == Protocol::Claude && dashscope_qwen_flash(target, model) {
                const MAX_BUDGET: u64 = 131072;
                let budget = match effective {
                    "none" => 0,
                    "minimal" => 512,
                    "low" => 1024,
                    "medium" => 8192,
                    "high" => 24576,
                    "xhigh" => 32768,
                    "max" => 128000,
                    "ultra" | "auto" => MAX_BUDGET,
                    _ => return Err(unsupported()),
                };
                // 显式档位优先，否则保留 Claude 原始预算。
                let budget = request.original["thinking"]["budget_tokens"]
                    .as_u64()
                    .filter(|_| {
                        effective != "none"
                            && request.original["output_config"]["effort"].as_str().is_none()
                    })
                    .unwrap_or(budget)
                    .min(MAX_BUDGET);
                let fields = body.as_object_mut().unwrap();
                fields.remove("reasoning_effort");
                // 此模型的 max_tokens 只限制正文，和原 Responses 请求一致。
                if let Some(max_tokens) = fields.remove("max_completion_tokens") {
                    fields.insert("max_tokens".into(), max_tokens);
                }
                body["enable_thinking"] = json!(budget > 0);
                if budget > 0 {
                    body["thinking_budget"] = json!(budget);
                    body["stream"] = json!(true);
                    body["stream_options"]["include_usage"] = json!(true);
                }
                return Ok(Some(effective.to_owned()));
            } else if deepseek && effective == "none" {
                body["thinking"] = json!({"type":"disabled"});
                body.as_object_mut().unwrap().remove("reasoning_effort");
            } else {
                body["reasoning_effort"] = json!(effective);
            }
        }
        UpstreamFormat::Anthropic => {
            if effective == "none" {
                body["thinking"] = json!({"type":"disabled"});
                body.as_object_mut().unwrap().remove("output_config");
            } else if deepseek {
                body["thinking"] = json!({"type":"enabled"});
                body["output_config"]["effort"] = json!(effective);
            } else if adaptive {
                body["thinking"] = json!({"type":"adaptive"});
                if effective != "auto" {
                    body["output_config"]["effort"] = json!(effective);
                }
            } else if matches!(body["tool_choice"]["type"].as_str(), Some("any" | "tool")) {
                return Ok(requested_reasoning(upstream_protocol, body));
            } else {
                let min = capability["thinking"]["min_budget_tokens"]
                    .as_u64()
                    .unwrap_or(1024);
                let max_budget = capability["thinking"]["max_budget_tokens"]
                    .as_u64()
                    .unwrap_or(128000);
                let budget: u64 = match effective {
                    "minimal" => 512,
                    "low" => 1024,
                    "medium" => 8192,
                    "high" => 24576,
                    "xhigh" => 32768,
                    "max" => 128000,
                    "auto" => max_budget,
                    _ => return Err(unsupported()),
                };
                let max = body["max_tokens"].as_u64().unwrap_or(4096);
                if max <= min || max_budget < min {
                    return Err(ManagerError::System(format!(
                        "Claude 的最大输出 token 数必须大于最小思考预算 {min}"
                    )));
                }
                body["thinking"] = json!({"type":"enabled","budget_tokens":budget.max(min).min(max_budget).min(max-1)});
            }
        }
        UpstreamFormat::Gemini => {
            let value = match effective {
                "none" => json!({"thinkingBudget":0}),
                "auto" => json!({"thinkingBudget":-1}),
                "minimal" | "low" | "medium" | "high" if model.starts_with("gemini-3") => {
                    json!({"thinkingLevel":effective.to_ascii_uppercase()})
                }
                "minimal" | "low" => json!({"thinkingBudget":1024}),
                "medium" => json!({"thinkingBudget":8192}),
                _ => json!({"thinkingBudget":24576}),
            };
            body["generationConfig"]["thinkingConfig"] = value;
        }
    }
    Ok(requested_reasoning(upstream_protocol, body))
}

fn codex_client_headers(headers: &mut HeaderMap, incoming: &Value, body: &Value) -> Result<(), ManagerError> {
    let field = |key: &str| incoming[key].as_str().map(str::trim).filter(|s| !s.is_empty());
    let ua = field("user-agent").filter(|s| s.to_ascii_lowercase().starts_with("codex"));
    if let Some(agent) = ua {
        let (client, version) = agent.split_whitespace().next().unwrap_or_default()
            .split_once('/').unwrap_or((agent, ""));
        let origin = field("originator").filter(|s| s.starts_with("codex")).unwrap_or(client);
        for (name, value) in [
            ("originator", origin),
            ("user-agent", agent),
            ("version", field("version").unwrap_or(version)),
        ] {
            if !value.is_empty() {
                headers.insert(name, HeaderValue::from_str(value)
                    .map_err(|e| ManagerError::System(e.to_string()))?);
            }
        }
    } else {
        headers.insert("originator", HeaderValue::from_static("ai-manager"));
        headers.insert("version", HeaderValue::from_static(env!("CARGO_PKG_VERSION")));
        headers.insert("user-agent", HeaderValue::from_static(concat!("ai-manager/", env!("CARGO_PKG_VERSION"))));
    }

    let meta = &body["client_metadata"];
    let thread = field("thread-id").or_else(|| field("thread_id"))
        .or_else(|| meta["thread_id"].as_str().filter(|s| !s.trim().is_empty()));
    let session = ["session-id", "session_id", "x-session-id", "x-codex-session-id"]
        .into_iter().find_map(field)
        .or_else(|| body["session_id"].as_str().filter(|s| !s.trim().is_empty()))
        .or_else(|| meta["session_id"].as_str().filter(|s| !s.trim().is_empty()));
    let conversation = ["conversation_id", "conversation-id", "x-conversation-id"]
        .into_iter().find_map(field)
        .or_else(|| body["conversation_id"].as_str().filter(|s| !s.trim().is_empty()))
        .or(thread);
    let session = session.or(conversation).or_else(|| field("x-claude-code-session-id"))
        .map(str::to_owned).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    for (name, value) in [
        ("session_id", Some(session.as_str())),
        ("conversation_id", Some(conversation.unwrap_or(&session))),
        ("session-id", field("session-id")),
        ("thread-id", thread),
        ("x-client-request-id", field("x-client-request-id")),
    ] {
        if let Some(value) = value {
            headers.insert(name, HeaderValue::from_str(value)
                .map_err(|e| ManagerError::System(e.to_string()))?);
        }
    }
    Ok(())
}

fn build_upstream_request(
    context: &GatewayContext,
    target: &GatewayTarget,
    auth: &TargetAuth,
    model: &str,
    request: &CanonicalRequest,
    incoming_headers: Option<&Value>,
) -> Result<(String, Value, HeaderMap, UpstreamFormat, Option<KeyRequest>), ManagerError> {
    let format = upstream_format(target);
    // 百炼的 Responses 对该模型不提供预算参数，Chat Completions 支持 thinking_budget。
    let dashscope_chat = request.protocol == Protocol::Claude
        && matches!(format, UpstreamFormat::OpenAiResponses | UpstreamFormat::OpenAiChat)
        && dashscope_qwen_flash(target, model)
        && requested_reasoning(request.protocol, &request.original).is_some();
    let format = if dashscope_chat {
        UpstreamFormat::OpenAiChat
    } else {
        format
    };
    let mut body = upstream_body(model, request, format)?;
    let mut headers = HeaderMap::new();
    headers.insert(
        "accept",
        HeaderValue::from_static("application/json, text/event-stream"),
    );
    headers.insert("content-type", HeaderValue::from_static("application/json"));
    headers.insert("accept-encoding", HeaderValue::from_static("identity"));
    add_custom_headers(&mut headers, &target.headers)?;
    let auth_name =
        if format == UpstreamFormat::Anthropic && target.auth_field != "ANTHROPIC_AUTH_TOKEN" {
            "x-api-key"
        } else if format == UpstreamFormat::Gemini {
            "x-goog-api-key"
        } else {
            "authorization"
        };
    let auth_value = if auth_name == "authorization" {
        format!("Bearer {}", auth.token)
    } else {
        auth.token.clone()
    };
    headers.insert(
        auth_name,
        HeaderValue::from_str(&auth_value).map_err(|e| ManagerError::System(e.to_string()))?,
    );
    if format == UpstreamFormat::Anthropic {
        headers.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));
    }
    let url = match target.kind {
        TargetKind::CodexAccount => {
            headers.insert(
                "chatgpt-account-id",
                HeaderValue::from_str(&auth.account_id)
                    .map_err(|e| ManagerError::System(e.to_string()))?,
            );
            // Codex 官方 Responses 接口要求的客户端上下文头；与图片工作台中已验证的
            // 官方账号请求保持一致，不能只发送普通 OpenAI API 的 Bearer 头。
            codex_client_headers(&mut headers, incoming_headers.unwrap_or(&Value::Null), &request.original)?;
            headers.insert(
                "openai-beta",
                HeaderValue::from_static("responses=experimental"),
            );
            headers.insert("accept", HeaderValue::from_static("text/event-stream"));

            body["stream"] = json!(true);
            if body.get("instructions").is_none() {
                body["instructions"] = json!("");
            }
            format!("{CODEX_OFFICIAL_BASE_URL}/responses")
        }
        TargetKind::GoogleAccount => format!(
            "http://127.0.0.1:{}/v1/responses",
            google_port(context, target)?
        ),
        TargetKind::WorkBuddyAcp => format!(
            "http://127.0.0.1:{}/v1/responses",
            workbuddy_port(context, target)?
        ),
        TargetKind::Provider => match format {
            UpstreamFormat::OpenAiChat if dashscope_chat => {
                let base_url = target.base_url.trim_end_matches('/');
                append_path(
                    base_url.strip_suffix("/responses").unwrap_or(base_url),
                    "/chat/completions",
                )
            }
            UpstreamFormat::OpenAiChat => append_path(&target.base_url, "/chat/completions"),
            UpstreamFormat::OpenAiResponses => append_path(&target.base_url, "/responses"),
            UpstreamFormat::Anthropic => append_path(&target.base_url, "/messages"),
            UpstreamFormat::Gemini => {
                let url = append_gemini_path(&target.base_url, model);
                if request.stream {
                    format!(
                        "{}?alt=sse",
                        url.replace(":generateContent", ":streamGenerateContent")
                    )
                } else {
                    url
                }
            }
        },
    };
    let tracking = if target.kind == TargetKind::Provider && !target.service_source {
        Some(KeyRequest::new(
            &context.paths,
            &target.id,
            &auth.key_id,
            &auth.token,
        ))
    } else {
        None
    };
    Ok((url, body, headers, format, tracking))
}

async fn target_auth(
    context: &GatewayContext,
    target: &GatewayTarget,
) -> Result<TargetAuth, ManagerError> {
    if target.service_source {
        return service::target_auth(&context.paths, target).await;
    }
    match target.kind {
        TargetKind::CodexAccount => {
            let cli_target = runtime_provider::find_cli_target(&context.cli_targets, "codex")?;
            let auth = codex_account::get_proxy_auth(
                &context.paths,
                target.id.trim_start_matches("account:"),
                &cli_target,
            )
            .await?;
            Ok(TargetAuth {
                token: string_value(auth.get("accessToken")),
                key_id: String::new(),
                account_id: string_value(auth.get("accountId")),
            })
        }
        TargetKind::GoogleAccount => {
            let provider = google_account::find_account(&context.paths, &target.id)?;
            google_gateway::ensure_started(&context.paths, &provider).await?;
            let (_, token) =
                runtime_provider::get_provider_api_key_with_id(&context.paths, &target.id)?;
            Ok(TargetAuth {
                token,
                key_id: String::new(),
                account_id: String::new(),
            })
        }
        TargetKind::WorkBuddyAcp => Err(ManagerError::System(
            "WorkBuddy ACP 仅支持在服务商配置中心模式下转发".into(),
        )),
        TargetKind::Provider => {
            let (key_id, token) =
                runtime_provider::get_provider_api_key_with_id(&context.paths, &target.id)?;
            if token.is_empty() {
                return Err(ManagerError::System("Provider 缺少 API Key".into()));
            }
            Ok(TargetAuth {
                token,
                key_id,
                account_id: String::new(),
            })
        }
    }
}

async fn send_upstream_request(
    client: &Client,
    url: &str,
    headers: &HeaderMap,
    body: &Value,
) -> Result<reqwest::Response, reqwest::Error> {
    let max_retries = 2;
    let mut last_error = None;
    for attempt in 0..=max_retries {
        match client
            .post(url)
            .headers(headers.clone())
            .json(body)
            .send()
            .await
        {
            Ok(response) => return Ok(response),
            Err(error) => {
                let retryable =
                    error.is_connect() || error.is_timeout() || error.is_request();
                if !retryable || attempt == max_retries {
                    return Err(error);
                }
                last_error = Some(error);
                tokio::time::sleep(std::time::Duration::from_millis(
                    250_u64.saturating_mul(1_u64 << attempt),
                ))
                .await;
            }
        }
    }
    Err(last_error.expect("upstream retry loop must retain an error"))
}

fn target_client(target: &GatewayTarget) -> Result<Client, ManagerError> {
    let mut builder = Client::builder().redirect(reqwest::redirect::Policy::none());
    if matches!(
        target.kind,
        TargetKind::GoogleAccount | TargetKind::WorkBuddyAcp
    ) {
        builder = builder.no_proxy();
    } else if !target.proxy.is_empty() {
        builder = builder.proxy(
            reqwest::Proxy::all(&target.proxy)
                .map_err(|error| ManagerError::System(error.to_string()))?,
        );
    }
    builder
        .build()
        .map_err(|error| ManagerError::System(error.to_string()))
}

fn select_target(
    paths: &AppPaths,
    config: &Value,
    cli_targets: &Value,
    requested_model: &str,
) -> Result<GatewayTarget, ManagerError> {
    let ids = target_ids(paths, config)?;
    if ids.is_empty() {
        return Err(ManagerError::System(
            "统一网关没有可用的 Provider 或官方账号".into(),
        ));
    }
    let mapping = config["modelMappings"].get(requested_model);
    if let Some(mapping) = mapping {
        let id = string_or(
            mapping
                .get("targetId")
                .or_else(|| mapping.get("providerId")),
            "",
        );
        if !id.is_empty() {
            if !ids.contains(&id) {
                return Err(ManagerError::System("模型路由目标不在底层池中".into()));
            }
            return build_target(paths, cli_targets, &id);
        }
    }
    for id in &ids {
        let Ok(target) = build_target(paths, cli_targets, id) else {
            continue;
        };
        if model_is_available(paths, &target, requested_model) {
            return Ok(target);
        }
    }
    Err(ManagerError::System(format!(
        "底层池没有匹配模型 {requested_model}，请配置模型路由"
    )))
}

fn build_target(
    paths: &AppPaths,
    _cli_targets: &Value,
    id: &str,
) -> Result<GatewayTarget, ManagerError> {
    if crate::core::service_provider_store::active(paths)? {
        return service::configured_target(paths, id).map(|(target, _)| target);
    }
    if let Some(account_id) = id.strip_prefix("account:") {
        let account = provider_store::read_codex_accounts(paths)?
            .into_iter()
            .find(|item| string_value(item.get("id")) == account_id)
            .ok_or_else(|| ManagerError::System("Codex 官方账号不存在".into()))?;
        if account["disabled"] == true {
            return Err(ManagerError::System("Codex 官方账号已禁用".into()));
        }
        return Ok(GatewayTarget {
            id: id.to_string(),
            name: string_or(account.get("email"), account_id),
            provider_type: "codex-account".into(),
            base_url: CODEX_OFFICIAL_BASE_URL.into(),
            proxy: string_value(account.get("proxy")),
            auth_field: String::new(),
            headers: json!({}),
            cli: "codex".into(),
            kind: TargetKind::CodexAccount,
            service_source: false,
        });
    }
    let provider = runtime_provider::find_provider(paths, id)?;
    if provider["enabled"] == false {
        return Err(ManagerError::System("Provider 已禁用".into()));
    }
    let kind = if provider["type"] == "google-account" {
        TargetKind::GoogleAccount
    } else {
        TargetKind::Provider
    };
    Ok(GatewayTarget {
        id: id.to_string(),
        name: string_or(provider.get("name"), id),
        provider_type: string_or(provider.get("type"), "custom"),
        base_url: string_value(provider.get("baseUrl")),
        proxy: string_value(provider.get("proxy")),
        auth_field: string_or(provider.get("authField"), "ANTHROPIC_API_KEY"),
        headers: provider
            .get("headers")
            .cloned()
            .unwrap_or_else(|| json!({})),
        cli: string_value(provider.get("cli")),
        kind,
        service_source: false,
    })
}

fn target_ids(_paths: &AppPaths, config: &Value) -> Result<Vec<String>, ManagerError> {
    let configured = config["providerIds"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect::<Vec<_>>();
    Ok(configured)
}

fn model_is_available(paths: &AppPaths, target: &GatewayTarget, requested: &str) -> bool {
    list_target_models(paths, target)
        .iter()
        .any(|model| model == requested)
}

fn list_target_models(paths: &AppPaths, target: &GatewayTarget) -> Vec<String> {
    if target.service_source {
        return service::target_models(paths, target).unwrap_or_default();
    }
    if target.kind == TargetKind::CodexAccount {
        // 复用已有 Codex 模型目录，避免网关维护另一份易过期的硬编码模型名。
        return runtime_provider::codex_model_list(&json!({}));
    }
    let mut names = provider_store::read_models(paths)
        .unwrap_or_default()
        .into_iter()
        .filter(|item| item["providerId"] == target.id)
        .filter_map(|item| item["name"].as_str().map(str::to_owned))
        .collect::<Vec<_>>();
    if let Ok(provider) = runtime_provider::find_provider(paths, &target.id) {
        if let Some(model) = provider["runtimeConfig"]["mainModel"]
            .as_str()
            .filter(|s| !s.is_empty())
        {
            names.push(model.to_string());
        }
        for model in provider["google"]["models"]
            .as_array()
            .into_iter()
            .flatten()
        {
            if let Some(name) = model["id"].as_str() {
                names.push(name.to_string());
            }
        }
    }
    names
}

fn mapped_model(config: &Value, target_id: &str, requested: &str) -> String {
    config["modelMappings"]
        .get(requested)
        .and_then(|mapping| {
            if string_or(
                mapping
                    .get("targetId")
                    .or_else(|| mapping.get("providerId")),
                "",
            ) == target_id
            {
                Some(string_or(
                    mapping
                        .get("model")
                        .or_else(|| mapping.get("physicalModel")),
                    requested,
                ))
            } else {
                None
            }
        })
        .unwrap_or_else(|| requested.to_string())
}

fn chat_body(model: &str, request: &CanonicalRequest) -> Value {
    let messages = request
        .messages
        .iter()
        .map(|message| {
            let mut message = message.clone();
            if message["content"].is_array() {
                message["content"] = json!(content_text(message.get("content")));
            }
            message
        })
        .collect::<Vec<_>>();
    let mut body = json!({
        "model": model,
        "messages": messages,
        "stream": request.stream
    });
    if !request.tools.is_empty() {
        body["tools"] = json!(request.tools);
    }
    if request.stream {
        body["stream_options"] = json!({"include_usage":true});
    }
    copy_optional(&mut body, "temperature", request.temperature.clone());
    copy_optional(&mut body, "top_p", request.top_p.clone());
    copy_optional(&mut body, "max_tokens", request.max_tokens.clone());
    body
}

fn responses_body(model: &str, request: &CanonicalRequest) -> Value {
    let mut input = Vec::new();
    let mut instructions = Vec::new();
    for message in &request.messages {
        let role = string_or(message.get("role"), "user");
        let text = content_text(message.get("content"));
        if role == "system" || role == "developer" {
            instructions.push(text);
            continue;
        }
        if role != "tool" && !text.is_empty() {
            input.push(json!({
                "type": "message",
                "role": role,
                "content": [{"type": if role == "assistant" { "output_text" } else { "input_text" }, "text": text}]
            }));
        }
        for call in message["tool_calls"].as_array().into_iter().flatten() {
            input.push(json!({
                "type": "function_call",
                "call_id": string_or(call.get("id"), "call"),
                "name": string_value(call["function"].get("name")),
                "arguments": string_or(call["function"].get("arguments"), "{}")
            }));
        }
        if role == "tool" {
            input.push(json!({
                "type": "function_call_output",
                "call_id": string_value(message.get("tool_call_id")),
                "output": text
            }));
        }
    }
    let mut body =
        json!({"model": model, "input": input, "stream": request.stream, "store": false});
    if !instructions.is_empty() {
        body["instructions"] = json!(instructions.join("\n"));
    }
    if !request.tools.is_empty() {
        body["tools"] = json!(request
            .tools
            .iter()
            .map(|tool| {
                let mut function = tool["function"].clone();
                function["type"] = json!("function");
                function
            })
            .collect::<Vec<_>>());
    }
    copy_optional(&mut body, "temperature", request.temperature.clone());
    copy_optional(&mut body, "top_p", request.top_p.clone());
    copy_optional(&mut body, "max_output_tokens", request.max_tokens.clone());
    body
}

fn anthropic_body(model: &str, request: &CanonicalRequest) -> Result<Value, ManagerError> {
    let system = request
        .messages
        .iter()
        .filter(|message| message["role"] == "system" || message["role"] == "developer")
        .map(|message| content_text(message.get("content")))
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let mut messages: Vec<Value> = Vec::new();
    let push_turn = |messages: &mut Vec<Value>, role: &str, mut blocks: Vec<Value>| {
        if blocks.is_empty() {
            return;
        }
        if let Some(last) = messages.last_mut() {
            if last["role"].as_str() == Some(role) {
                if let Some(existing) = last["content"].as_array_mut() {
                    existing.append(&mut blocks);
                    return;
                }
            }
        }
        messages.push(json!({"role": role, "content": blocks}));
    };
    for message in request
        .messages
        .iter()
        .filter(|message| message["role"] != "system" && message["role"] != "developer")
    {
        let role = string_or(message.get("role"), "user");
        let text = content_text(message.get("content"));
        if role == "tool" {
            let tool_use_id = string_value(message.get("tool_call_id"));
            if tool_use_id.is_empty() {
                return Err(ManagerError::System(
                    "工具结果缺少对应的 tool_use_id，请发送完整历史".into(),
                ));
            }
            push_turn(
                &mut messages,
                "user",
                vec![json!({
                    "type": "tool_result",
                    "tool_use_id": tool_use_id,
                    "content": text
                })],
            );
            continue;
        }
        let mut content = Vec::new();
        if !text.is_empty() {
            content.push(json!({"type": "text", "text": text}));
        }
        for call in message["tool_calls"].as_array().into_iter().flatten() {
            let raw_args = call["function"]
                .get("arguments")
                .and_then(Value::as_str)
                .unwrap_or("{}");
            let parsed_input: Value = serde_json::from_str(if raw_args.trim().is_empty() {
                "{}"
            } else {
                raw_args
            })
            .map_err(|_| ManagerError::System("函数调用参数必须是有效的 JSON 对象".into()))?;
            if !parsed_input.is_object() {
                return Err(ManagerError::System(
                    "函数调用参数必须是有效的 JSON 对象".into(),
                ));
            }
            let call_id = string_value(call.get("id"));
            if call_id.is_empty() {
                return Err(ManagerError::System("函数调用缺少 call_id".into()));
            }
            content.push(json!({
                "type": "tool_use",
                "id": call_id,
                "name": string_value(call["function"].get("name")),
                "input": parsed_input
            }));
        }
        let output_role = if role == "assistant" {
            "assistant"
        } else {
            "user"
        };
        push_turn(&mut messages, output_role, content);
    }
    let mut body = json!({
        "model": model,
        "messages": messages,
        "max_tokens": request.max_tokens.clone().unwrap_or_else(|| json!(4096)),
        "stream": request.stream
    });
    if !system.is_empty() {
        body["system"] = json!(system);
    }
    if !request.tools.is_empty() {
        body["tools"] = json!(request
            .tools
            .iter()
            .map(|tool| {
                let schema = tool["function"]
                    .get("parameters")
                    .filter(|v| v.is_object())
                    .cloned()
                    .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
                json!({
                    "name": tool["function"]["name"],
                    "description": tool["function"]["description"].as_str().unwrap_or(""),
                    "input_schema": schema
                })
            })
            .collect::<Vec<_>>());
    }
    copy_optional(&mut body, "temperature", request.temperature.clone());
    copy_optional(&mut body, "top_p", request.top_p.clone());
    Ok(body)
}

fn gemini_body(model: &str, request: &CanonicalRequest) -> Result<Value, ManagerError> {
    let converted = crate::api::google_protocol::to_google(&responses_body(model, request), "")
        .map_err(ManagerError::System)?;
    Ok(converted["request"].clone())
}

fn parse_upstream_response(
    value: &Value,
    format: UpstreamFormat,
) -> Result<ModelResponse, ManagerError> {
    match format {
        UpstreamFormat::OpenAiChat => {
            let choice = value["choices"]
                .as_array()
                .and_then(|items| items.first())
                .ok_or_else(|| ManagerError::System("OpenAI 上游缺少 choices".into()))?;
            let message = &choice["message"];
            Ok(ModelResponse {
                native: Some(value.clone()),
                observed_usage: value["usage"].clone(),
                usage_known: value["usage"].is_object(),
                upstream_model: string_value(value.get("model")),
                text: content_text(message.get("content")),
                reasoning: string_value(message.get("reasoning_content")),
                tool_calls: message["tool_calls"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default(),
                finish_reason: string_or(choice.get("finish_reason"), "stop"),
                input_tokens: value["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
                output_tokens: value["usage"]["completion_tokens"].as_u64().unwrap_or(0),
                cache_read_tokens: value["usage"]["prompt_tokens_details"]["cached_tokens"]
                    .as_u64()
                    .unwrap_or(0),
                cache_input_tokens: value["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
            })
        }
        UpstreamFormat::OpenAiResponses => {
            let mut text = String::new();
            let mut reasoning = String::new();
            let mut calls = Vec::new();
            for item in value["output"].as_array().into_iter().flatten() {
                match string_value(item.get("type")).as_str() {
                    "message" => {
                        text.push_str(&response_item_text(item.get("content")));
                    }
                    "function_call" => calls.push(json!({
                        "id": string_or(item.get("call_id"), "call"),
                        "type": "function",
                        "function": {
                            "name": string_value(item.get("name")),
                            "arguments": string_or(item.get("arguments"), "{}")
                        }
                    })),
                    "reasoning" => {
                        reasoning.push_str(&response_item_text(item.get("summary")));
                        reasoning.push_str(&response_item_text(item.get("content")));
                    }
                    _ => {}
                }
            }
            Ok(ModelResponse {
                native: Some(value.clone()),
                observed_usage: value["usage"].clone(),
                usage_known: value["usage"].is_object(),
                upstream_model: string_value(value.get("model")),
                text,
                reasoning,
                tool_calls: calls,
                finish_reason: if value["status"] == "incomplete" {
                    "length".into()
                } else {
                    "stop".into()
                },
                input_tokens: value["usage"]["input_tokens"].as_u64().unwrap_or(0),
                output_tokens: value["usage"]["output_tokens"].as_u64().unwrap_or(0),
                cache_read_tokens: value["usage"]["input_tokens_details"]["cached_tokens"]
                    .as_u64()
                    .unwrap_or(0),
                cache_input_tokens: value["usage"]["input_tokens"].as_u64().unwrap_or(0),
            })
        }
        UpstreamFormat::Anthropic => {
            let mut text = String::new();
            let mut reasoning = String::new();
            let mut calls = Vec::new();
            for block in value["content"].as_array().into_iter().flatten() {
                match string_value(block.get("type")).as_str() {
                    "text" => text.push_str(block["text"].as_str().unwrap_or("")),
                    "thinking" => reasoning.push_str(block["thinking"].as_str().unwrap_or("")),
                    "tool_use" => calls.push(json!({
                        "id": string_value(block.get("id")),
                        "type": "function",
                        "function": {
                            "name": string_value(block.get("name")),
                            "arguments": block.get("input").cloned().unwrap_or_else(|| json!({})).to_string()
                        }
                    })),
                    _ => {}
                }
            }
            Ok(ModelResponse {
                native: Some(value.clone()),
                observed_usage: value["usage"].clone(),
                usage_known: value["usage"].is_object(),
                upstream_model: string_value(value.get("model")),
                text,
                reasoning,
                tool_calls: calls,
                finish_reason: string_or(value.get("stop_reason"), "end_turn"),
                input_tokens: value["usage"]["input_tokens"].as_u64().unwrap_or(0),
                output_tokens: value["usage"]["output_tokens"].as_u64().unwrap_or(0),
                cache_read_tokens: value["usage"]["cache_read_input_tokens"]
                    .as_u64()
                    .unwrap_or(0),
                cache_input_tokens: value["usage"]["input_tokens"].as_u64().unwrap_or(0)
                    + value["usage"]["cache_read_input_tokens"]
                        .as_u64()
                        .unwrap_or(0)
                    + value["usage"]["cache_creation_input_tokens"]
                        .as_u64()
                        .unwrap_or(0),
            })
        }
        UpstreamFormat::Gemini => {
            let candidate = value["candidates"]
                .as_array()
                .and_then(|items| items.first())
                .ok_or_else(|| ManagerError::System("Gemini 上游缺少 candidates".into()))?;
            let mut text = String::new();
            let mut reasoning = String::new();
            let mut calls = Vec::new();
            for part in candidate["content"]["parts"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if let Some(value) = part.get("text").and_then(Value::as_str) {
                    if part["thought"] == true {
                        reasoning.push_str(value);
                    } else {
                        text.push_str(value);
                    }
                }
                if let Some(call) = part.get("functionCall") {
                    calls.push(json!({
                        "id": call.get("id").cloned().unwrap_or_else(|| json!(format!("call_{}", uuid::Uuid::new_v4().simple()))),
                        "type": "function",
                        "function": {
                            "name": string_value(call.get("name")),
                            "arguments": call.get("args").cloned().unwrap_or_else(|| json!({})).to_string()
                        }
                    }));
                }
            }
            Ok(ModelResponse {
                native: Some(value.clone()),
                observed_usage: value["usageMetadata"].clone(),
                usage_known: value["usageMetadata"].is_object(),
                upstream_model: string_value(value.get("modelVersion")),
                text,
                reasoning,
                tool_calls: calls,
                finish_reason: string_or(candidate.get("finishReason"), "STOP"),
                input_tokens: value["usageMetadata"]["promptTokenCount"]
                    .as_u64()
                    .unwrap_or(0),
                output_tokens: value["usageMetadata"]["candidatesTokenCount"]
                    .as_u64()
                    .unwrap_or(0),
                cache_read_tokens: value["usageMetadata"]["cachedContentTokenCount"]
                    .as_u64()
                    .unwrap_or(0),
                cache_input_tokens: value["usageMetadata"]["promptTokenCount"]
                    .as_u64()
                    .unwrap_or(0),
            })
        }
    }
}

fn response_value(protocol: Protocol, response: &ModelResponse, model: &str) -> Value {
    let model = if response.upstream_model.is_empty() {
        model
    } else {
        &response.upstream_model
    };
    let finish = finish_reason(response);
    match protocol {
        Protocol::Chat => {
            let mut message = json!({"role":"assistant", "content": response.text});
            if !response.reasoning.is_empty() {
                message["reasoning_content"] = json!(response.reasoning);
            }
            if !response.tool_calls.is_empty() {
                message["tool_calls"] = json!(response.tool_calls);
            }
            json!({"id":format!("chatcmpl_{}", uuid::Uuid::new_v4().simple()), "object":"chat.completion", "created":chrono::Utc::now().timestamp(), "model":model,
                "choices":[{"index":0,"message":message,"finish_reason":finish}], "usage":openai_usage(response)})
        }
        Protocol::Responses => {
            let mut output = vec![
                json!({"id":format!("msg_{}", uuid::Uuid::new_v4().simple()),"type":"message","role":"assistant","status":"completed","content":[{"type":"output_text","text":response.text,"annotations":[]}]}),
            ];
            for call in &response.tool_calls {
                output.push(json!({"type":"function_call","id":format!("fc_{}",uuid::Uuid::new_v4().simple()),"call_id":call["id"],"name":call["function"]["name"],"arguments":call["function"]["arguments"],"status":"completed"}));
            }
            if !response.reasoning.is_empty() {
                output.push(json!({"id":format!("rs_{}", uuid::Uuid::new_v4().simple()),"type":"reasoning","summary":[{"type":"summary_text","text":response.reasoning}]}));
            }
            json!({"id":format!("resp_{}",uuid::Uuid::new_v4().simple()),"object":"response","created_at":chrono::Utc::now().timestamp(),"status":if finish == "length" {"incomplete"} else {"completed"},
                "incomplete_details":if finish == "length" {json!({"reason":"max_output_tokens"})} else {Value::Null},"model":model,"output":output,"usage":{"input_tokens":response.input_tokens,"output_tokens":response.output_tokens,"total_tokens":response.input_tokens+response.output_tokens,"input_tokens_details":{"cached_tokens":response.cache_read_tokens}}})
        }
        Protocol::Claude => {
            let mut content = Vec::new();
            if !response.reasoning.is_empty() {
                content.push(json!({"type":"thinking","thinking":response.reasoning}));
            }
            if !response.text.is_empty() {
                content.push(json!({"type":"text","text":response.text}));
            }
            for call in &response.tool_calls {
                content.push(json!({"type":"tool_use","id":call["id"],"name":call["function"]["name"],"input":serde_json::from_str::<Value>(call["function"]["arguments"].as_str().unwrap_or("{}")).unwrap_or(Value::Null)}));
            }
            json!({"id":format!("msg_{}",uuid::Uuid::new_v4().simple()),"type":"message","role":"assistant","model":model,"content":content,"stop_reason":if finish == "length" {"max_tokens"} else if finish == "tool_calls" {"tool_use"} else if finish == "content_filter" {"refusal"} else {"end_turn"},"stop_sequence":null,
                "usage":{"input_tokens":response.input_tokens,"output_tokens":response.output_tokens,"cache_read_input_tokens":response.cache_read_tokens}})
        }
        Protocol::Gemini => {
            let mut parts = Vec::new();
            if !response.reasoning.is_empty() {
                parts.push(json!({"text":response.reasoning,"thought":true}));
            }
            if !response.text.is_empty() {
                parts.push(json!({"text":response.text}));
            }
            for call in &response.tool_calls {
                parts.push(json!({"functionCall":{"id":call["id"],"name":call["function"]["name"],"args":serde_json::from_str::<Value>(call["function"]["arguments"].as_str().unwrap_or("{}")).unwrap_or(Value::Null)}}));
            }
            json!({"candidates":[{"content":{"role":"model","parts":parts},"finishReason":if finish == "length" {"MAX_TOKENS"} else {"STOP"},"index":0}],"modelVersion":model,
                "usageMetadata":{"promptTokenCount":response.input_tokens,"candidatesTokenCount":response.output_tokens,"totalTokenCount":response.input_tokens+response.output_tokens,"cachedContentTokenCount":response.cache_read_tokens}})
        }
    }
}

fn validate_tool_calls(response: &ModelResponse) -> Result<(), String> {
    for call in &response.tool_calls {
        let raw = call["function"]["arguments"].as_str().unwrap_or("{}");
        let parsed: Value = serde_json::from_str(if raw.trim().is_empty() { "{}" } else { raw })
            .map_err(|_| "上游返回了无效的函数调用 JSON 参数".to_string())?;
        if !parsed.is_object() {
            return Err("上游返回的函数调用参数不是 JSON 对象".into());
        }
    }
    Ok(())
}

fn finish_reason(response: &ModelResponse) -> &str {
    match response.finish_reason.as_str() {
        "length" | "max_tokens" | "MAX_TOKENS" => "length",
        "content_filter" | "SAFETY" | "RECITATION" => "content_filter",
        _ if !response.tool_calls.is_empty() => "tool_calls",
        _ => "stop",
    }
}

fn openai_usage(response: &ModelResponse) -> Value {
    json!({"prompt_tokens":response.input_tokens,"completion_tokens":response.output_tokens,"total_tokens":response.input_tokens+response.output_tokens,"prompt_tokens_details":{"cached_tokens":response.cache_read_tokens}})
}

fn model_list_response(paths: &AppPaths, config: &Value, gemini: bool) -> Response<GatewayBody> {
    let models = list_models(paths, config).unwrap_or_default();
    if gemini {
        let models = models
            .into_iter()
            .map(|model| {
                json!({
                    "name": format!("models/{}", string_value(model.get("id"))),
                    "displayName": string_value(model.get("id")),
                    "supportedGenerationMethods": ["generateContent", "streamGenerateContent"]
                })
            })
            .collect::<Vec<_>>();
        json_response(StatusCode::OK, json!({"models": models}))
    } else {
        json_response(StatusCode::OK, json!({"object": "list", "data": models}))
    }
}

fn list_models(paths: &AppPaths, config: &Value) -> Result<Vec<Value>, ManagerError> {
    let ids = target_ids(paths, config)?;
    let configured_aliases = config["modelMappings"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let mut names = Vec::new();
    let mut seen = HashSet::new();
    for id in ids {
        let target = match build_target(paths, &json!({}), &id) {
            Ok(target) => target,
            Err(_) => continue,
        };
        for name in list_target_models(paths, &target) {
            if seen.insert(name.clone()) {
                names.push(json!({"id":name,"object":"model","owned_by":target.name}));
            }
        }
    }
    for (alias, mapping) in configured_aliases {
        let target_id = string_value(mapping.get("targetId"));
        if !target_ids(paths, config)?.contains(&target_id)
            || build_target(paths, &Value::Null, &target_id).is_err()
        {
            continue;
        }
        if seen.insert(alias.clone()) {
            names.push(json!({"id": alias, "object": "model", "owned_by": string_or(mapping.get("targetId"), "gateway")}));
        }
    }
    Ok(names)
}

async fn update_usage(context: &GatewayContext, record: Value) -> Result<(), ManagerError> {
    let _guard = context.store_lock.lock().await;
    let mut config = read_config(&context.paths)?;
    let token_id = string_value(record.get("tokenId"));
    let increment = usage_summary(&[record.clone()]);
    for (key, value) in increment.as_object().unwrap() {
        config["totals"][key] =
            json!(number_value(config["totals"].get(key), 0)
                .saturating_add(value.as_u64().unwrap_or(0)));
    }
    if let Some(token) = config["tokens"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .find(|item| item["id"].as_str() == Some(token_id.as_str()))
    {
        for (key, value) in increment.as_object().unwrap() {
            token[key] =
                json!(number_value(token.get(key), 0).saturating_add(value.as_u64().unwrap_or(0)));
        }
        token["lastUsedAt"] = json!(now_millis());
    }
    write_config(&context.paths, &normalize_config(&config)).await?;
    persist_gateway_log(&context.paths, &record).await
}

fn usage_summary(logs: &[Value]) -> Value {
    let mut result = json!({
        "requestCount": 0,
        "successCount": 0,
        "failureCount": 0,
        "inputTokens": 0,
        "outputTokens": 0,
        "cacheReadTokens": 0,
        "cacheInputTokens": 0,
        "cacheHitRequestCount": 0,
        "cacheMeasuredRequestCount": 0
    });
    for log in logs {
        result["requestCount"] = json!(number_value(result.get("requestCount"), 0) + 1);
        if log["ok"] == true {
            result["successCount"] = json!(number_value(result.get("successCount"), 0) + 1);
        } else if log["ok"] == false {
            result["failureCount"] = json!(number_value(result.get("failureCount"), 0) + 1);
        }
        result["inputTokens"] = json!(
            number_value(result.get("inputTokens"), 0) + number_value(log.get("inputTokens"), 0)
        );
        result["outputTokens"] = json!(
            number_value(result.get("outputTokens"), 0) + number_value(log.get("outputTokens"), 0)
        );
        if log["usageKnown"] == true {
            result["cacheMeasuredRequestCount"] =
                json!(number_value(result.get("cacheMeasuredRequestCount"), 0) + 1);
            result["cacheInputTokens"] = json!(
                number_value(result.get("cacheInputTokens"), 0)
                    + number_value(log.get("cacheInputTokens"), 0)
            );
            result["cacheReadTokens"] = json!(
                number_value(result.get("cacheReadTokens"), 0)
                    + number_value(log.get("cacheReadTokens"), 0)
            );
            if number_value(log.get("cacheReadTokens"), 0) > 0 {
                result["cacheHitRequestCount"] =
                    json!(number_value(result.get("cacheHitRequestCount"), 0) + 1);
            }
        }
    }
    result
}

fn aggregate_logs(logs: &[Value], field: &str) -> Vec<Value> {
    let mut map: Map<String, Value> = Map::new();
    for log in logs {
        let key = string_or(log.get(field), "unknown");
        let item = map.entry(key.clone()).or_insert_with(|| {
            json!({
                "key": key,
                "name": if field == "tokenId" { log["tokenName"].clone() } else if field == "providerId" { log["providerName"].clone() } else { json!(key) },
                "requestCount": 0,
                "successCount": 0,
                "failureCount": 0,
                "inputTokens": 0,
                "outputTokens": 0,
                "cacheReadTokens": 0,
                "cacheInputTokens": 0,
                "cacheHitRequestCount": 0,
                "cacheMeasuredRequestCount": 0
            })
        });
        item["requestCount"] = json!(number_value(item.get("requestCount"), 0) + 1);
        if log["ok"] == true {
            item["successCount"] = json!(number_value(item.get("successCount"), 0) + 1);
        } else if log["ok"] == false {
            item["failureCount"] = json!(number_value(item.get("failureCount"), 0) + 1);
        }
        item["inputTokens"] = json!(
            number_value(item.get("inputTokens"), 0) + number_value(log.get("inputTokens"), 0)
        );
        item["outputTokens"] = json!(
            number_value(item.get("outputTokens"), 0) + number_value(log.get("outputTokens"), 0)
        );
        if log["usageKnown"] == true {
            item["cacheMeasuredRequestCount"] =
                json!(number_value(item.get("cacheMeasuredRequestCount"), 0) + 1);
            item["cacheInputTokens"] = json!(
                number_value(item.get("cacheInputTokens"), 0)
                    + number_value(log.get("cacheInputTokens"), 0)
            );
            item["cacheReadTokens"] = json!(
                number_value(item.get("cacheReadTokens"), 0)
                    + number_value(log.get("cacheReadTokens"), 0)
            );
            if number_value(log.get("cacheReadTokens"), 0) > 0 {
                item["cacheHitRequestCount"] =
                    json!(number_value(item.get("cacheHitRequestCount"), 0) + 1);
            }
        }
    }
    map.into_values().collect()
}

fn read_config(paths: &AppPaths) -> Result<Value, ManagerError> {
    match std::fs::read_to_string(&paths.storage_files.gateway_config) {
        Ok(content) => Ok(normalize_config(&serde_json::from_str(&content)?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(normalize_config(&json!({})))
        }
        Err(error) => Err(ManagerError::Io(error)),
    }
}

async fn write_config(paths: &AppPaths, config: &Value) -> Result<(), ManagerError> {
    codex_models::write_atomic(
        std::path::Path::new(&paths.storage_files.gateway_config),
        &format!("{}\n", serde_json::to_string_pretty(config)?),
    )
    .await
}

fn read_logs(paths: &AppPaths) -> Result<Vec<Value>, ManagerError> {
    let directory = gateway_log_dir(paths);
    let index_file = directory.join("index.json");
    // 兼容迁移前保存的摘要索引；任何读取路径都只返回最近 3 小时的数据。
    let source_file = if index_file.exists() {
        index_file
    } else {
        std::path::PathBuf::from(&paths.storage_files.gateway_request_logs)
    };
    let content = match std::fs::read_to_string(source_file) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(ManagerError::Io(error)),
    };
    let logs = if content.is_empty() {
        Vec::new()
    } else {
        serde_json::from_str::<Value>(&content)?
            .as_array()
            .cloned()
            .unwrap_or_default()
    };
    Ok(logs.into_iter().filter(is_recent_log).collect())
}

fn prune_gateway_logs(paths: &AppPaths) -> Result<Vec<Value>, ManagerError> {
    let mut logs = read_logs(paths)?;
    let mut known_ids = logs
        .iter()
        .filter_map(|log| log["id"].as_str().map(str::to_owned))
        .collect::<HashSet<_>>();
    let directory = gateway_log_dir(paths);
    let index_file = directory.join("index.json");
    let legacy_file = std::path::PathBuf::from(&paths.storage_files.gateway_request_logs);

    // 详情文件独立存放；同时清理过期文件，并从详情文件恢复索引中遗漏的近期请求。
    if directory.exists() {
        for entry in std::fs::read_dir(&directory)? {
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => continue,
            };
            let path = entry.path();
            if path.file_name().and_then(|name| name.to_str()) == Some("index.json")
                || path.extension().and_then(|extension| extension.to_str()) != Some("json")
            {
                continue;
            }
            let detail = std::fs::read_to_string(&path)
                .ok()
                .and_then(|content| serde_json::from_str::<Value>(&content).ok());
            if let Some(detail) = detail.filter(is_recent_log) {
                let id = string_value(detail.get("id"));
                if !id.is_empty() && known_ids.insert(id) {
                    logs.push(log_summary(&detail));
                }
            } else {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    logs.sort_by(|left, right| right["createdAt"].as_u64().cmp(&left["createdAt"].as_u64()));

    // 索引始终只包含保留期内的记录，旧版摘要也在迁移时写入新目录。
    if index_file.exists() || legacy_file.exists() || !logs.is_empty() {
        std::fs::create_dir_all(&directory)?;
        std::fs::write(&index_file, format!("{}\n", serde_json::to_string(&logs)?))?;
    }
    if legacy_file.exists() {
        let _ = std::fs::remove_file(&legacy_file);
    }
    Ok(logs)
}

async fn persist_gateway_log(paths: &AppPaths, record: &Value) -> Result<(), ManagerError> {
    let directory = gateway_log_dir(paths);
    tokio::fs::create_dir_all(&directory).await?;
    let id = string_value(record.get("id"));
    if id.is_empty() {
        return Err(ManagerError::System("AI 请求日志缺少请求 ID".into()));
    }
    codex_models::write_atomic(
        &directory.join(format!("{id}.json")),
        &serde_json::to_string(record)?,
    )
    .await?;
    let mut logs = prune_gateway_logs(paths)?;
    logs.retain(|log| log["id"].as_str() != Some(id.as_str()));
    logs.insert(0, log_summary(record));
    codex_models::write_atomic(
        &directory.join("index.json"),
        &format!("{}\n", serde_json::to_string(&logs)?),
    )
    .await
}

fn gateway_log_dir(paths: &AppPaths) -> std::path::PathBuf {
    std::path::Path::new(&paths.logs_dir).join("multi-protocol-gateway")
}

fn normalize_config(input: &Value) -> Value {
    let mut totals = usage_summary(&[]);
    if let Some(existing) = input.get("totals").and_then(Value::as_object) {
        if let Some(target) = totals.as_object_mut() {
            for (key, value) in existing {
                target.insert(key.clone(), value.clone());
            }
        }
    }
    json!({
        "enabled": input["enabled"].as_bool().unwrap_or(false),
        "host": string_or(input.get("host"), DEFAULT_HOST),
        "port": number_value(input.get("port"), DEFAULT_PORT),
        "providerIds": unique_strings(input.get("providerIds")),
        "modelMappings": input.get("modelMappings").filter(|value| value.is_object()).cloned().unwrap_or_else(|| json!({})),
        "tokens": input.get("tokens").filter(|value| value.is_array()).cloned().unwrap_or_else(|| json!([])),
        "updatedAt": number_value(input.get("updatedAt"), 0),
        "totals": totals
    })
}

fn public_config(config: &Value) -> Value {
    let tokens = config["tokens"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| {
            let mut item = item.clone();
            if let Some(object) = item.as_object_mut() {
                let can_reveal = object
                    .get("tokenEncrypted")
                    .and_then(Value::as_str)
                    .is_some_and(|value| !value.is_empty());
                let hint = string_value(object.get("tokenHint"));
                object.insert(
                    "maskedKey".into(),
                    json!(format!("{}••••••••••••", hint.trim_end_matches('…'))),
                );
                object.insert("canReveal".into(), json!(can_reveal));
                object.remove("tokenHash");
                object.remove("tokenEncrypted");
            }
            item
        })
        .collect::<Vec<_>>();
    let mut result = config.clone();
    result["tokens"] = json!(tokens);
    result
}

fn bind_address(config: &Value) -> Result<SocketAddr, ManagerError> {
    let host: IpAddr = string_or(config.get("host"), DEFAULT_HOST)
        .parse()
        .map_err(|_| ManagerError::System("监听 Host 必须是 IPv4 或 IPv6 地址".into()))?;
    let port = config["port"]
        .as_u64()
        .filter(|port| *port > 0 && *port <= 65535)
        .ok_or_else(|| ManagerError::System("端口必须是 1 到 65535 的整数".into()))?;
    Ok(SocketAddr::new(host, port as u16))
}

fn validate_bind(config: &Value) -> Result<(), ManagerError> {
    bind_address(config).map(|_| ())
}

fn validate_mappings(paths: &AppPaths, config: &Value) -> Result<(), ManagerError> {
    for (alias, mapping) in config["modelMappings"].as_object().into_iter().flatten() {
        let target_id = string_value(mapping.get("targetId"));
        if alias.is_empty()
            || string_value(mapping.get("model")).is_empty()
            || !target_ids(paths, config)?.contains(&target_id)
        {
            return Err(ManagerError::System(format!(
                "模型路由 {alias} 必须指向池中目标并填写真实模型"
            )));
        }
    }
    Ok(())
}

fn google_port(context: &GatewayContext, target: &GatewayTarget) -> Result<u64, ManagerError> {
    let provider = google_account::find_account(&context.paths, &target.id)?;
    let port = number_value(provider["google"].get("port"), 0);
    if !(1..=65535).contains(&port) {
        return Err(ManagerError::System(
            "Google 官方账号本地转发端口无效".into(),
        ));
    }
    Ok(port)
}

fn workbuddy_port(context: &GatewayContext, target: &GatewayTarget) -> Result<u64, ManagerError> {
    let c = crate::core::database::open(&context.paths)?;
    let port = crate::core::service_provider_store::workbuddy_gateway_port(&c, &target.id)?;
    Ok(u64::from(port))
}

fn add_custom_headers(headers: &mut HeaderMap, custom: &Value) -> Result<(), ManagerError> {
    if let Some(items) = custom.as_object() {
        for (name, value) in items {
            let lower = name.to_ascii_lowercase();
            if [
                "authorization",
                "x-api-key",
                "host",
                "content-length",
                "connection",
                "transfer-encoding",
                "accept-encoding",
            ]
            .contains(&lower.as_str())
            {
                continue;
            }
            let name = HeaderName::from_bytes(name.as_bytes())
                .map_err(|error| ManagerError::System(error.to_string()))?;
            let value = HeaderValue::from_str(&string_value(Some(value)))
                .map_err(|error| ManagerError::System(error.to_string()))?;
            headers.insert(name, value);
        }
    }
    Ok(())
}

fn append_path(base: &str, path: &str) -> String {
    let base = base.trim_end_matches('/');
    if base.ends_with(path) {
        return base.to_string();
    }
    // 剥离已知的不匹配端点后缀，避免拼出 /v1/chat/completions/messages 这类非法地址。
    let stripped = ["/responses/compact", "/responses", "/chat/completions", "/messages"]
        .into_iter()
        .find_map(|suffix| base.strip_suffix(suffix))
        .unwrap_or(base)
        .trim_end_matches('/');
    let root = url::Url::parse(stripped).is_ok_and(|url| url.path().is_empty() || url.path() == "/");
    format!("{stripped}{}{path}", if root { "/v1" } else { "" })
}

fn append_gemini_path(base: &str, model: &str) -> String {
    let base = base.trim_end_matches('/');
    if base.contains(":generateContent") {
        base.to_string()
    } else if base.ends_with("/v1beta") || base.ends_with("/v1") {
        format!("{base}/models/{model}:generateContent")
    } else {
        format!("{base}/v1beta/models/{model}:generateContent")
    }
}

fn error_response(status: StatusCode, message: &str) -> Response<GatewayBody> {
    json_response(status, error_body(message))
}

fn codex_model_error(bytes: &[u8]) -> Option<Value> {
    let body: Value = serde_json::from_slice(bytes).ok()?;
    let error = &body["error"];
    let code = error["code"].as_str()?;
    if !matches!(code, "model_not_found" | "model_not_supported" | "official_model_unavailable" | "capability_unsupported") {
        return None;
    }
    let mut result = json!({"error": {
        "type": error["type"].as_str().unwrap_or("invalid_request_error"),
        "code": code,
        "message": error["message"].as_str().or_else(|| body["detail"].as_str()).unwrap_or(code)
    }});
    if let Some(reason) = error["subreason"].as_str() {
        result["error"]["subreason"] = json!(reason);
    }
    Some(result)
}

fn failure_body(record: &Value, message: &str) -> Value {
    record.get("modelError").cloned().unwrap_or_else(|| error_body(message))
}

fn error_body(message: &str) -> Value {
    json!({"error": {"type": "gateway_error", "message": message}})
}

fn upstream_error_detail(bytes: &[u8]) -> Option<String> {
    let payload = serde_json::from_slice::<Value>(bytes).ok()?;
    let error = payload
        .get("error")
        .filter(|value| !value.is_null())
        .unwrap_or(&payload);
    for candidate in [
        error.get("message"),
        error.get("detail").and_then(|detail| detail.get("message")),
        payload.get("detail").and_then(|detail| detail.get("message")),
        payload
            .get("response")
            .and_then(|response| response.get("error"))
            .and_then(|nested| nested.get("message")),
        payload.get("message"),
        error.get("code"),
    ] {
        if let Some(message) = candidate.and_then(Value::as_str).filter(|v| !v.trim().is_empty()) {
            return Some(message.chars().take(800).collect());
        }
    }
    error
        .as_str()
        .filter(|value| !value.trim().is_empty())
        .map(|value| value.chars().take(800).collect())
}

fn json_response(status: StatusCode, body: Value) -> Response<GatewayBody> {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from(body.to_string())).boxed_unsync())
        .unwrap()
}

fn json_response_with_request_id(
    status: StatusCode,
    body: Value,
    request_id: Option<&str>,
) -> Response<GatewayBody> {
    let mut response = Response::builder()
        .status(status)
        .header("content-type", "application/json");
    if let Some(request_id) = request_id.filter(|value| !value.is_empty()) {
        response = response.header("x-request-id", request_id);
    }
    response
        .body(Full::new(Bytes::from(body.to_string())).boxed_unsync())
        .unwrap()
}

fn response_item_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(value)) => value.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                item["text"]
                    .as_str()
                    .or_else(|| item["refusal"].as_str())
                    .unwrap_or("")
                    .to_string()
            })
            .filter(|item| !item.is_empty())
            .collect::<Vec<_>>()
            .join(""),
        Some(value) if value.is_object() => {
            response_item_text(value.get("content").or_else(|| value.get("parts")))
        }
        _ => String::new(),
    }
}

fn content_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(value)) => value.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| {
                item.get("text")
                    .and_then(Value::as_str)
                    .or_else(|| item.get("content").and_then(Value::as_str))
            })
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

fn join_text(values: Vec<String>) -> String {
    values
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn copy_optional(body: &mut Value, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        body[key] = value;
    }
}

fn protocol_name(protocol: Protocol) -> &'static str {
    match protocol {
        Protocol::Chat => "chat",
        Protocol::Responses => "responses",
        Protocol::Claude => "claude",
        Protocol::Gemini => "gemini",
    }
}

fn string_value(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn string_or(value: Option<&Value>, fallback: &str) -> String {
    let value = string_value(value);
    if value.is_empty() {
        fallback.to_string()
    } else {
        value
    }
}

fn number_value(value: Option<&Value>, fallback: u64) -> u64 {
    value.and_then(Value::as_u64).unwrap_or(fallback)
}

fn unique_strings(value: Option<&Value>) -> Vec<String> {
    let mut seen = HashSet::new();
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .filter(|item| !item.is_empty() && seen.insert(item.clone()))
        .collect()
}

fn hash_token(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

fn token_hint(token: &str) -> String {
    let end = token.len().min(8);
    format!("{}…", &token[..end])
}

fn base_url(config: &Value) -> String {
    let host = string_or(config.get("host"), DEFAULT_HOST);
    let host = match host.as_str() {
        "0.0.0.0" => "127.0.0.1",
        "::" => "::1",
        _ => &host,
    };
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    format!(
        "http://{host}:{}",
        number_value(config.get("port"), DEFAULT_PORT)
    )
}

fn now_millis() -> u64 {
    chrono::Utc::now().timestamp_millis().max(0) as u64
}

#[cfg(test)]
mod tests;
