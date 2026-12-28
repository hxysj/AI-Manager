use crate::api::{codex_account, google_gateway, runtime_provider, service_provider::InternalAgent};
use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use crate::core::provider_key_usage::KeyRequest;
use crate::core::provider_store;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use bytes::Bytes;
use futures_util::StreamExt;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Runtime};
use tokio::net::TcpListener;
use tokio::sync::Mutex;

const PROXY_MANAGED_API_KEY: &str = "PROXY_MANAGED";
const PROXY_PROVIDER_INSTANCE_TOKEN_PREFIX: &str = "AI_MANAGER_PROVIDER:";
const CODEX_ACCOUNT_PREFIX: &str = "account:";
const CODEX_OFFICIAL_BASE_URL: &str = "https://chatgpt.com/backend-api/codex";
const PLUGIN_AI_STREAM_EVENT: &str = "tools:ai-stream";

#[derive(Clone)]
pub struct ProxyServerRegistry {
    inner: Arc<Mutex<HashMap<String, tauri::async_runtime::JoinHandle<()>>>>,
    provider_instance_inner:
        Arc<Mutex<HashMap<String, (SocketAddr, tauri::async_runtime::JoinHandle<()>)>>>,
}

#[derive(Clone)]
struct ProxyContext {
    paths: AppPaths,
    cli_targets: Value,
    cli: String,
}

#[derive(Clone)]
struct ProxyTarget {
    target_type: String,
    name: String,
    base_url: String,
    proxy: String,
    model: String,
    model_aliases: HashMap<String, String>,
    provider: Option<Value>,
}

struct ForwardResult {
    response: reqwest::Response,
    target: ProxyTarget,
    upstream_url: String,
    latency_ms: u64,
    key_request: Option<KeyRequest>,
}

// 翻译独立选择 Provider，固定本次请求的认证和模型，不切换 CLI 的当前配置。
pub(crate) struct LlmTarget {
    pub info: Value,
    client: reqwest::Client,
    upstream_url: String,
    headers: HeaderMap,
    key_id: String,
    api_key: String,
    low_reasoning: bool,
    service_instance: Option<(AppPaths,String)>,
    _legacy_request: Option<crate::core::service_provider_store::LegacyRequest>,
    _local_session: Option<crate::api::local_models::LocalModelSession>,
}

pub(crate) fn translation_target_info(
    paths: &AppPaths,
    settings: &crate::core::settings::TranslationAgentSettings,
) -> Result<Value, ManagerError> {
    if settings.target_id.is_empty() || settings.model.is_empty() {
        return Err(ManagerError::System(
            "请在设置 → 功能扩展 → 划词翻译中选择模型来源和翻译模型".to_string(),
        ));
    }
    if settings.target_language.len() > 100 {
        return Err(ManagerError::System("翻译目标语言过长".to_string()));
    }
    if settings.target_id == "local" {
        crate::api::local_models::check_translation_languages(
            &settings.source_language,
            &settings.target_language,
        )?;
        return crate::api::local_models::translation_target_info(paths, &settings.model);
    }
    if crate::core::service_provider_store::active(paths)? {
        let c=crate::core::database::open(paths)?;
        let provider_id=crate::core::service_provider_store::source_provider_id(&c,&settings.target_id)?;
        let provider=crate::core::service_provider_store::config(&c,&provider_id)?;
        return Ok(json!({"targetId":settings.target_id,"providerName":provider["name"],"model":settings.model,
            "engine":if provider["kind"]=="codex_account"{"codex"}else{"langchain"}}));
    }
    let target = get_target(paths, "codex", &json!({}), &settings.target_id)?;
    Ok(json!({
        "targetId": settings.target_id, "providerName": target.name,
        "model": settings.model, "engine": if target.target_type == "account" { "codex" } else { "langchain" }
    }))
}

pub(crate) async fn prepare_translation_target(
    paths: &AppPaths,
    cli_targets: &Value,
    settings: &crate::core::settings::TranslationAgentSettings,
) -> Result<LlmTarget, ManagerError> {
    let mut info = translation_target_info(paths, settings)?;
    let mut target =
        prepare_llm_target(paths, cli_targets, &settings.target_id, &settings.model).await?;
    // 展示信息不能丢失已解析的协议，否则发送前的推理约束无法生效。
    info["api"] = target.info["api"].clone();
    target.info = info;
    target.low_reasoning = true;
    Ok(target)
}

// 文本扩展共用服务商认证、代理、自定义请求头及用量统计，不切换当前 CLI 配置。
pub(crate) async fn prepare_llm_target(
    paths: &AppPaths,
    cli_targets: &Value,
    target_id: &str,
    model: &str,
) -> Result<LlmTarget, ManagerError> {
    prepare_text_target(paths, cli_targets, target_id, model, "codex", "responses").await
}

pub(crate) fn assistant_reasoning(paths: &AppPaths, target: &str, model: &str) -> Result<Value, ManagerError> {
    use crate::{api::codex_models, core::{database, service_provider_store as store}};
    if target.is_empty() || target == "local" || model.is_empty() {
        return Ok(json!({"levels":[]}));
    }
    if store::active(paths)? {
        let c = database::open(paths)?;
        let provider = store::source_provider_id(&c, target)?;
        let source = store::query(&c, "SELECT m.catalog_json AS catalogJson
            FROM service_provider_model_catalog m JOIN service_provider_configs p ON p.id=m.provider_id
            WHERE p.id=?1 AND p.enabled=1 AND p.deleted_at IS NULL AND m.upstream_model_id=?2 AND m.enabled=1", &[&provider, &model])?
            .pop().ok_or_else(|| ManagerError::System("所选模型未在 Provider 中启用".into()))?;
        return codex_models::effective_reasoning(model, &source["catalog"], &Value::Null);
    }
    let provider = if is_account_target(target) { Value::Null } else { runtime_provider::find_provider(paths, target)? };
    let runtime = &provider["runtimeConfig"];
    let catalog = runtime["modelCatalog"]["models"].as_array()
        .and_then(|items| items.iter().find(|item| item["slug"] == model || item["id"] == model))
        .unwrap_or(&Value::Null);
    let mut result = codex_models::reasoning(model, catalog);
    if runtime["mainModel"] == model && result["levels"].as_array()
        .is_some_and(|levels| levels.contains(&runtime["modelReasoningEffort"])) {
        result["defaultEffort"] = runtime["modelReasoningEffort"].clone();
    }
    Ok(result)
}

// 助手按 Provider 类型选择协议，也允许显式使用 OpenAI Chat 接口。
pub(crate) async fn prepare_assistant_target(
    paths: &AppPaths,
    cli_targets: &Value,
    settings: &crate::core::settings::AssistantSettings,
    local_models: &crate::api::local_models::LocalModelService,
) -> Result<LlmTarget, ManagerError> {
    prepare_assistant_target_for(paths, cli_targets, settings, local_models, InternalAgent::Nova)
        .await
}

pub(crate) async fn prepare_assistant_target_for(
    paths: &AppPaths,
    cli_targets: &Value,
    settings: &crate::core::settings::AssistantSettings,
    local_models: &crate::api::local_models::LocalModelService,
    client: InternalAgent,
) -> Result<LlmTarget, ManagerError> {
    let selected = settings.reasoning_effort.trim();
    if !selected.is_empty() && !assistant_reasoning(paths, &settings.target_id, &settings.model)?
        ["levels"].as_array().is_some_and(|levels| levels.iter().any(|level| level == selected))
    {
        return Err(ManagerError::System("当前模型不支持所选思考档位，请重新选择".into()));
    }
    if settings.target_id == "local" {
        let info = crate::api::local_models::assistant_target_info(paths, &settings.model)?;
        let session = local_models.start_assistant(paths, &settings.model).await?;
        let mut headers = HeaderMap::new();
        headers.insert("content-type", HeaderValue::from_static("application/json"));
        headers.insert("authorization", HeaderValue::from_str(&format!("Bearer {}", session.token)).map_err(|error| ManagerError::System(error.to_string()))?);
        return Ok(LlmTarget {
            info, client: reqwest::Client::builder().no_proxy().build().map_err(|error| ManagerError::System(error.to_string()))?,
            upstream_url: format!("{}/v1/chat/completions", session.base_url), headers,
            key_id: String::new(), api_key: String::new(), low_reasoning: false,
            service_instance: None, _legacy_request: None, _local_session: Some(session),
        });
    }
    if crate::core::service_provider_store::active(paths)? {
        let mut target = prepare_service_target(
            paths, &settings.target_id, &settings.model, &settings.protocol, client,
        )?;
        target.info["reasoningEffort"] = json!(selected);
        return Ok(target);
    }
    let provider = if is_account_target(&settings.target_id) {
        None
    } else {
        Some(runtime_provider::find_provider(paths, &settings.target_id)?)
    };
    let cli = if provider.is_none() {
        "codex".to_string()
    } else {
        string_value(provider.as_ref().and_then(|item| item.get("cli")))
    };
    if !matches!(cli.as_str(), "codex" | "claude") {
        return Err(ManagerError::System("助手目前支持 Codex 和 Claude 类型的 Provider API".into()));
    }
    let api = match settings.protocol.as_str() {
        "" | "auto" => {
            // 完整 Chat 地址按其协议发送，避免把 Responses 请求体发到 Chat 接口。
            let base_url = string_value(provider.as_ref().and_then(|item| item.get("baseUrl")));
            if cli == "claude" {
                "messages"
            } else if base_url.trim().trim_end_matches('/').to_ascii_lowercase().ends_with("/chat/completions") {
                "chat"
            } else {
                "responses"
            }
        },
        "responses" | "chat" if cli == "codex" => settings.protocol.as_str(),
        "messages" if cli == "claude" => "messages",
        _ => return Err(ManagerError::System("所选 API 协议与 Provider 类型不匹配".into())),
    };
    if is_account_target(&settings.target_id) && api != "responses" {
        return Err(ManagerError::System("Codex 官方账号仅支持 Responses 协议".into()));
    }
    let mut target = prepare_text_target(paths, cli_targets, &settings.target_id, &settings.model, &cli, api).await?;
    target.info["reasoningEffort"] = json!(selected);
    Ok(target)
}

async fn prepare_text_target(
    paths: &AppPaths,
    cli_targets: &Value,
    target_id: &str,
    model: &str,
    cli: &str,
    api: &str,
) -> Result<LlmTarget, ManagerError> {
    if crate::core::service_provider_store::active(paths)? {
        return prepare_service_target(paths,target_id,model,api,InternalAgent::Text);
    }
    let legacy_request=crate::core::service_provider_store::legacy_request(paths)?;
    let target = get_target(paths, cli, &json!({}), target_id)?;
    let mut headers = hyper::HeaderMap::new();
    headers.insert("content-type", HeaderValue::from_static("application/json"));
    if let Some(custom) = target
        .provider
        .as_ref()
        .and_then(|item| item["headers"].as_object())
    {
        for (key, value) in custom {
            let name = HeaderName::from_bytes(key.as_bytes())
                .map_err(|error| ManagerError::System(error.to_string()))?;
            let value = HeaderValue::from_str(&string_value(Some(value)))
                .map_err(|error| ManagerError::System(error.to_string()))?;
            headers.insert(name, value);
        }
    }
    if api == "messages" {
        headers.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));
    }
    let (headers, tracking) =
        build_forward_headers(paths, cli_targets, cli, &headers, target_id).await?;
    let key_id = tracking
        .as_ref()
        .map(|item| item.key_id().to_string())
        .unwrap_or_default();
    let api_key = if tracking.is_some() {
        headers
            .get(if cli == "claude" { "x-api-key" } else { "authorization" })
            .and_then(|item| item.to_str().ok())
            .unwrap_or("")
            .trim_start_matches("Bearer ")
            .to_string()
    } else {
        String::new()
    };
    Ok(LlmTarget {
        info: json!({"targetId": target_id, "providerName": target.name, "model": model, "api": api}),
        client: target_http_client(&target)?,
        upstream_url: if api == "messages" {
            build_anthropic_upstream_url(&target.base_url, "/messages", "")?
        } else {
            build_upstream_url(&target.base_url, if api == "chat" { "/chat/completions" } else { "/responses" }, "")?
        },
        headers,
        key_id,
        api_key,
        low_reasoning: false,
        service_instance: None,
        _legacy_request: Some(legacy_request),
        _local_session: None,
    })
}

fn prepare_service_target(paths: &AppPaths, target_id: &str, model: &str, api: &str, client: InternalAgent) -> Result<LlmTarget, ManagerError> {
    use crate::core::{database, service_provider_store as store};
    let connection = database::open(paths)?;
    let provider = store::source_provider_id(&connection, target_id)?;
    // 助手的自动协议直接沿用共享目录，避免额外的入站协议转换。
    let config;
    let api = if client.agent_type() == "assistant" && matches!(api, "" | "auto") {
        config = store::config(&connection, &provider)?;
        let raw = store::text(&config, "upstreamProtocol");
        if raw == "anthropic" { "messages" } else { raw }
    } else if api == "anthropic" {
        "messages"
    } else {
        api
    };
    let session = crate::api::service_provider::internal_session(paths, &provider, model, api, client)?;
    let mut headers=HeaderMap::new();
    headers.insert("content-type",HeaderValue::from_static("application/json"));
    headers.insert("authorization",HeaderValue::from_str(&format!("Bearer {}",session["token"].as_str().unwrap_or("")))
        .map_err(|_|ManagerError::System("共享网关 Token 无效".into()))?);
    Ok(LlmTarget{
        info:json!({"targetId":target_id,"providerName":session["providerName"],"model":model,"api":api}),
        client:reqwest::Client::builder().no_proxy().build().map_err(|e|ManagerError::System(e.to_string()))?,
        upstream_url:format!("http://127.0.0.1:{}/v1/{}",crate::core::service_provider_store::PORT,
            if api=="chat"{"chat/completions"}else{api}),
        headers,key_id:String::new(),api_key:String::new(),low_reasoning:false,
        service_instance:Some((paths.clone(),session["instanceId"].as_str().unwrap_or("").to_string())),
        _legacy_request:None,
        _local_session:None,
    })
}

impl Drop for LlmTarget{
    fn drop(&mut self){
        if let Some((paths,instance))=&self.service_instance{crate::api::service_provider::release_session(paths,instance);}
    }
}

impl LlmTarget {
    pub(crate) fn tracking(&self, paths: &AppPaths) -> Option<KeyRequest> {
        (!self.key_id.is_empty()).then(|| {
            KeyRequest::new(
                paths,
                self.info["targetId"].as_str().unwrap_or(""),
                &self.key_id,
                &self.api_key,
            )
        })
    }

    pub(crate) async fn send(&self, mut body: Value) -> Result<reqwest::Response, ManagerError> {
        // 翻译只生成文本；即使原文含指令，也不给 agent 暴露执行工具。
        body["tools"] = json!([]);
        body["tool_choice"] = json!("none");
        self.send_agent(body).await
    }

    pub(crate) async fn send_agent(&self, mut body: Value) -> Result<reqwest::Response, ManagerError> {
        body["model"] = self.info["model"].clone();
        if self.info["api"] != "messages" {
            body["store"] = json!(false);
        }
        // 在真正发送上游前统一限制，官方 CLI 和 LangChain 都不能提升翻译推理强度。
        if self.low_reasoning {
            if self.info["api"] == "chat" {
                body["reasoning_effort"] = json!("low");
            } else if self.info["api"] == "responses" {
                body["reasoning"] = json!({ "effort": "low" });
            }
        } else if let Some(effort) = self.info["reasoningEffort"].as_str().filter(|value| !value.is_empty()) {
            match self.info["api"].as_str() {
                Some("chat") => body["reasoning_effort"] = json!(effort),
                Some("responses") => body["reasoning"]["effort"] = json!(effort),
                Some("messages") => body["output_config"]["effort"] = json!(effort),
                _ => {}
            }
        }
        self.client
            .post(&self.upstream_url)
            .headers(self.headers.clone())
            .json(&body)
            .send()
            .await
            .map_err(|error| ManagerError::System(error.to_string()))
    }
}

pub(crate) async fn request_active_codex_provider<R: Runtime>(
    app: &AppHandle<R>,
    paths: &AppPaths,
    payload: Value,
) -> Result<Value, ManagerError> {
    request_active_codex_provider_with_emitter(paths, payload, |event| {
        app.emit(PLUGIN_AI_STREAM_EVENT, event)
            .map_err(|error| ManagerError::System(error.to_string()))
    })
    .await
}

async fn request_active_codex_provider_with_emitter<F>(
    paths: &AppPaths,
    payload: Value,
    mut emit: F,
) -> Result<Value, ManagerError>
where
    F: FnMut(Value) -> Result<(), ManagerError> + Send,
{
    let endpoint = string_value(payload.get("endpoint"));

    if endpoint != "/responses" {
        return Err(ManagerError::System(
            "插件 AI 仅允许调用 /responses".to_string(),
        ));
    }

    if string_value(payload.get("method")).to_ascii_uppercase() != "POST" {
        return Err(ManagerError::System(
            "插件 AI 仅允许 POST 请求".to_string(),
        ));
    }

    let request_id = string_value(payload.get("requestId"));

    if request_id.is_empty() {
        return Err(ManagerError::System(
            "插件 AI 流请求缺少 requestId".to_string(),
        ));
    }

    let requested_provider = {
        let primary = string_value(payload.get("providerId"));
        if primary.is_empty() {
            string_value(payload.get("targetId"))
        } else {
            primary
        }
    };

    if crate::core::service_provider_store::active(paths)? {
        let catalog = crate::core::service_provider_store::assistant_catalog(paths)?;
        // 共享模式下按共享服务商目录解析，不绑定特定 CLI（如 Codex）的当前配置。
        let first_available = catalog["providers"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|item| {
                if item["enabled"].as_bool() != Some(true) {
                    return None;
                }
                let id = item["id"].as_str().filter(|v| !v.is_empty())?;
                let model = item["runtimeConfig"]["mainModel"]
                    .as_str()
                    .filter(|v| !v.is_empty())
                    .or_else(|| {
                        item["runtimeConfig"]["modelList"]
                            .as_array()
                            .and_then(|list| list.first())
                            .and_then(Value::as_str)
                            .filter(|v| !v.is_empty())
                    })
                    .unwrap_or("");
                Some((id.to_string(), model.to_string()))
            })
            .or_else(|| {
                catalog["codexAccounts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find_map(|item| {
                        if item["disabled"].as_bool() == Some(true) {
                            return None;
                        }
                        let id = item["serviceProviderId"]
                            .as_str()
                            .filter(|v| !v.is_empty())
                            .or_else(|| item["id"].as_str().filter(|v| !v.is_empty()))?;
                        let model = item["modelNames"]
                            .as_array()
                            .and_then(|list| list.first())
                            .and_then(Value::as_str)
                            .filter(|v| !v.is_empty())
                            .unwrap_or("");
                        Some((id.to_string(), model.to_string()))
                    })
            });
        let provider_id = if !requested_provider.is_empty() {
            requested_provider
        } else if let Some((id, _)) = &first_available {
            id.clone()
        } else {
            return Err(ManagerError::System(
                "请先在配置中心配置并启用共享服务商".into(),
            ));
        };
        let requested = payload["model"]
            .as_str()
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .or_else(|| {
                first_available
                    .as_ref()
                    .filter(|(id, _)| id == &provider_id)
                    .map(|(_, model)| model.clone())
                    .filter(|v| !v.is_empty())
            })
            .unwrap_or_default();
        if requested.is_empty() {
            return Err(ManagerError::System("请先选择可用模型".into()));
        }
        let target = prepare_service_target(
            paths,
            &provider_id,
            &requested,
            "responses",
            InternalAgent::Plugin,
        )?;
        let mut body = payload["body"]
            .as_object()
            .cloned()
            .ok_or_else(|| ManagerError::System("插件 AI 请求体无效".into()))?;
        body.insert("stream".into(), json!(true));
        let response = target.send_agent(Value::Object(body)).await?;
        let status = response.status().as_u16();
        emit(json!({"requestId":request_id,"type":"start","status":status,"headers":{"content-type":response.headers().get("content-type").and_then(|v|v.to_str().ok())}}))?;
        let mut stream = response.bytes_stream();
        while let Some(bytes) = stream.next().await {
            let bytes = bytes.map_err(|e| ManagerError::System(e.to_string()))?;
            emit(json!({"requestId":request_id,"type":"chunk","data":BASE64_STANDARD.encode(bytes)}))?;
        }
        emit(json!({"requestId":request_id,"type":"done"}))?;
        return Ok(json!({"requestId":request_id,"status":status,"streamed":true}));
    }

    let _request = crate::core::service_provider_store::legacy_request(paths)?;
    let profile = provider_store::read_profiles(paths)?
        .into_iter()
        .find(|item| item.get("cli").and_then(Value::as_str) == Some("codex"));
    let profile_provider_id = profile
        .as_ref()
        .map(|item| string_value(item.get("providerId")))
        .unwrap_or_default();
    let provider_id = if !requested_provider.is_empty() {
        requested_provider
    } else if !profile_provider_id.is_empty() {
        profile_provider_id.clone()
    } else {
        return Err(ManagerError::System("请先配置 Codex Runtime Profile".to_string()));
    };
    let target = get_target(paths, "codex", &json!({}), &provider_id)?;
    let provider = target
        .provider
        .as_ref()
        .ok_or_else(|| ManagerError::System("插件 AI 仅支持 Codex Provider".to_string()))?;
    let mut request_body = payload
        .get("body")
        .and_then(Value::as_object)
        .cloned()
        .ok_or_else(|| ManagerError::System("插件 AI 请求体无效".to_string()))?;
    let requested_model = string_value(payload.get("model"));
    let profile_model = if provider_id == profile_provider_id {
        profile
            .as_ref()
            .map(|item| string_value(item.get("model")))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let active_model = if profile_model.is_empty() {
        target.model.clone()
    } else {
        profile_model
    };
    let model = if requested_model.is_empty() {
        active_model.clone()
    } else {
        requested_model
    };
    let model_belongs_to_provider = provider_store::read_models(paths)?.into_iter().any(|item| {
        string_value(item.get("providerId")) == provider_id
            && [string_value(item.get("id")), string_value(item.get("name"))].contains(&model)
    });
    let upstream_model = target
        .model_aliases
        .get(&model)
        .cloned()
        .unwrap_or_else(|| model.clone());

    if model.is_empty() {
        return Err(ManagerError::System(
            "当前 Codex Provider 未配置模型".to_string(),
        ));
    }

    if model != active_model
        && model != target.model
        && !model_belongs_to_provider
        && !target.model_aliases.contains_key(&model)
        && target
            .provider
            .as_ref()
            .is_some_and(runtime_provider::codex_has_custom_models)
    {
        return Err(ManagerError::System(
            "所选模型不属于当前 Codex Provider".to_string(),
        ));
    }

    request_body.insert("model".to_string(), json!(upstream_model));
    request_body.insert("stream".to_string(), json!(true));

    let upstream_url = build_upstream_url(&target.base_url, &endpoint, "")?;
    let upstream_path = url::Url::parse(&upstream_url)
        .map_err(|error| ManagerError::System(error.to_string()))?
        .path()
        .trim_end_matches('/')
        .to_ascii_lowercase();

    if !upstream_path.ends_with("/responses") {
        return Err(ManagerError::System(
            "当前 Codex Provider 不支持 Responses API".to_string(),
        ));
    }

    let mut headers = HeaderMap::new();
    headers.insert("accept", HeaderValue::from_static("text/event-stream"));
    headers.insert("content-type", HeaderValue::from_static("application/json"));
    headers.insert("accept-encoding", HeaderValue::from_static("identity"));

    if let Some(provider_headers) = provider.get("headers").and_then(Value::as_object) {
        for (key, value) in provider_headers {
            let name = key.trim().to_ascii_lowercase();

            if [
                "authorization",
                "x-api-key",
                "host",
                "content-length",
                "accept-encoding",
            ]
            .contains(&name.as_str())
            {
                continue;
            }

            if let (Ok(header_name), Ok(header_value)) = (
                HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_str(&string_value(Some(value))),
            ) {
                headers.insert(header_name, header_value);
            }
        }
    }

    google_gateway::ensure_started(paths, provider).await?;
    let (key_id, api_key) = runtime_provider::get_provider_api_key_with_id(paths, &provider_id)?;
    if api_key.is_empty() {
        return Err(ManagerError::System(
            "当前 Codex Provider 缺少 API Key".to_string(),
        ));
    }
    headers.insert(
        "authorization",
        HeaderValue::from_str(&format!("Bearer {}", api_key))
            .map_err(|error| ManagerError::System(error.to_string()))?,
    );

    let outgoing = target_http_client(&target)?
        .post(upstream_url)
        .headers(headers)
        .json(&Value::Object(request_body));
    let mut key_request = KeyRequest::new(paths, &provider_id, &key_id, &api_key);
    key_request.start();
    let response = outgoing.send().await.map_err(|error| {
        key_request.fail("network");
        ManagerError::System(error.to_string())
    })?;
    let status = response.status().as_u16();
    key_request.response(
        status,
        response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.contains("text/event-stream")),
    );
    let response_headers = response
        .headers()
        .iter()
        .filter_map(|(key, value)| {
            value
                .to_str()
                .ok()
                .map(|value| (key.as_str().to_string(), json!(value)))
        })
        .collect::<serde_json::Map<String, Value>>();
    emit(json!({
      "requestId": request_id,
      "type": "start",
      "status": status,
      "headers": response_headers
    }))?;

    let mut stream = response.bytes_stream();

    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(bytes) => {
                key_request.observe(&bytes);
                emit(json!({
                  "requestId": request_id,
                  "type": "chunk",
                  "data": BASE64_STANDARD.encode(bytes)
                }))?;
            }
            Err(error) => {
                key_request.fail("stream");
                let message = error.to_string();
                let _ = emit(json!({
                  "requestId": request_id,
                  "type": "error",
                  "message": message
                }));
                return Err(ManagerError::System(message));
            }
        }
    }

    key_request.finish();
    emit(json!({
      "requestId": request_id,
      "type": "done"
    }))?;

    Ok(json!({
      "requestId": request_id,
      "status": status,
      "streamed": true
    }))
}

impl ProxyServerRegistry {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            provider_instance_inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn ensure_started(
        &self,
        paths: &AppPaths,
        cli_targets: &Value,
        cli: &str,
    ) -> Result<(), ManagerError> {
        if self.inner.lock().await.contains_key(cli) {
            return Ok(());
        }

        let config = read_proxy_config(paths, cli)?;
        let host = string_value(config.get("host"));
        let port = number_value(config.get("port"), default_port(cli));
        let bind_host = if host.is_empty() {
            "127.0.0.1".to_string()
        } else {
            host
        };
        let addr: SocketAddr = format!("{}:{}", bind_host, port)
            .parse()
            .map_err(|error: std::net::AddrParseError| ManagerError::System(error.to_string()))?;
        let listener = TcpListener::bind(addr).await?;
        let context = ProxyContext {
            paths: paths.clone(),
            cli_targets: cli_targets.clone(),
            cli: cli.to_string(),
        };
        let handle = spawn_proxy_listener(listener, context);

        self.inner.lock().await.insert(cli.to_string(), handle);
        Ok(())
    }

    pub async fn stop(&self, cli: &str) {
        if let Some(handle) = self.inner.lock().await.remove(cli) {
            handle.abort();
        }
    }

    pub(crate) async fn stop_provider_instances(&self) {
        for (_,(_,handle)) in self.provider_instance_inner.lock().await.drain() {
            handle.abort();
            let _=handle.await;
        }
    }

    pub async fn ensure_provider_instance_started(
        &self,
        paths: &AppPaths,
        cli_targets: &Value,
        cli: &str,
    ) -> Result<String, ManagerError> {
        if let Some((address, _)) = self.provider_instance_inner.lock().await.get(cli) {
            return Ok(provider_instance_base_url(cli, *address));
        }

        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let address = listener.local_addr()?;
        let context = ProxyContext {
            paths: paths.clone(),
            cli_targets: cli_targets.clone(),
            cli: cli.to_string(),
        };
        let handle = spawn_proxy_listener(listener, context);

        self.provider_instance_inner
            .lock()
            .await
            .insert(cli.to_string(), (address, handle));
        Ok(provider_instance_base_url(cli, address))
    }
}

fn spawn_proxy_listener(
    listener: TcpListener,
    context: ProxyContext,
) -> tauri::async_runtime::JoinHandle<()> {
    tauri::async_runtime::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let io = TokioIo::new(stream);
            let context = context.clone();

            tauri::async_runtime::spawn(async move {
                let service =
                    service_fn(move |request| handle_proxy_request(request, context.clone()));

                if let Err(error) = http1::Builder::new().serve_connection(io, service).await {
                    eprintln!("{error}");
                }
            });
        }
    })
}

fn provider_instance_base_url(cli: &str, address: SocketAddr) -> String {
    if cli == "claude" {
        format!("http://127.0.0.1:{}", address.port())
    } else {
        format!("http://127.0.0.1:{}/v1", address.port())
    }
}

pub async fn start_enabled_servers(
    registry: &ProxyServerRegistry,
    paths: &AppPaths,
    cli_targets: &Value,
) -> Result<(), ManagerError> {
    for cli in ["claude", "codex"] {
        if read_proxy_config(paths, cli)?
            .get("enabled")
            .and_then(Value::as_bool)
            == Some(true)
        {
            registry.ensure_started(paths, cli_targets, cli).await?;
        }
    }

    Ok(())
}

pub fn read_proxy_state(paths: &AppPaths, cli: &str) -> Result<Value, ManagerError> {
    let config = read_proxy_config(paths, cli)?;
    let logs = read_logs(paths, cli)?;
    let live_backup = read_live_backup(paths, cli)?;
    let mut state = config;

    state["localBaseUrl"] = json!(if cli == "claude" {
        build_anthropic_local_base_url(&state)
    } else {
        build_local_base_url(&state)
    });
    state["hasLiveBackup"] = json!(!live_backup.is_null());
    state["logs"] = logs;
    Ok(state)
}

pub fn is_proxy_enabled(paths: &AppPaths, cli: &str) -> Result<bool, ManagerError> {
    if !["claude", "codex"].contains(&cli) {
        return Ok(false);
    }

    Ok(read_proxy_config(paths, cli)?
        .get("enabled")
        .and_then(Value::as_bool)
        == Some(true))
}

pub async fn enable_proxy(
    registry: &ProxyServerRegistry,
    paths: &AppPaths,
    cli_targets: &Value,
    cli: &str,
    payload: Value,
) -> Result<Value, ManagerError> {
    let config = read_proxy_config(paths, cli)?;
    let requested_target_id = target_id_from_payload(payload.clone());
    let active_provider_id = if requested_target_id.is_empty() {
        get_forward_provider_ids(paths, cli, &config)?
            .into_iter()
            .next()
            .unwrap_or_default()
    } else {
        requested_target_id
    };

    if active_provider_id.is_empty() {
        return Err(ManagerError::System(
            "请先把 Provider 加入代理接管列表".to_string(),
        ));
    }

    assert_target_ready(paths, cli_targets, cli, &active_provider_id).await?;
    assert_target_joined(&config, &active_provider_id)?;
    registry.ensure_started(paths, cli_targets, cli).await?;

    let cli_target = runtime_provider::find_cli_target(cli_targets, cli)?;
    let live_config = read_live_config(cli, &cli_target).await?;
    let local_base_url = if cli == "claude" {
        build_anthropic_local_base_url(&config)
    } else {
        build_local_base_url(&config)
    };
    let active_target = get_target(paths, cli, &config, &active_provider_id)?;
    let config_model = if active_target.model.is_empty() {
        read_toml_root_value(&string_value(live_config.get("config")), "model")
    } else {
        target_client_model(&active_target, cli)
    };
    let next_live_config = if cli == "claude" {
        json!({
          "settings": build_claude_proxy_settings(
            &string_value(live_config.get("settings")),
            &local_base_url,
            active_target.provider.as_ref().unwrap_or(&json!({}))
          )?
        })
    } else {
        let mut auth = live_config
            .get("auth")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        auth.insert("OPENAI_API_KEY".to_string(), json!(PROXY_MANAGED_API_KEY));
        let mut codex_config = set_codex_proxy_config_toml(
            &string_value(live_config.get("config")),
            &local_base_url,
            &config_model,
        );
        codex_config = set_codex_model_catalog_config(
            &codex_config,
            active_target
                .provider
                .as_ref()
                .is_some_and(runtime_provider::codex_has_custom_models),
        );
        if active_target
            .provider
            .as_ref()
            .is_some_and(|provider| !runtime_provider::codex_has_custom_models(provider))
        {
            codex_config = remove_toml_root_value(&codex_config, "model");
        }
        json!({
          "auth": auth,
          "config": codex_config
        })
    };
    let live_backup = merge_object(
        live_config.clone(),
        json!({
          "activeProviderId": active_provider_id,
          "previousAccountId": string_value(payload.get("previousAccountId")),
          "previousProfile": payload.get("previousProfile").cloned().unwrap_or(Value::Null),
          "createdAt": now_millis()
        }),
    );

    if cli == "codex" {
        if let Some(provider) = active_target.provider.as_ref() {
            runtime_provider::write_codex_model_catalog(
                &string_value(cli_target.get("configPath")),
                provider,
            )
            .await?;
        }
    }
    write_live_backup(paths, cli, &live_backup).await?;
    write_live_config_atomic(cli, &cli_target, &next_live_config).await?;
    write_proxy_config(
        paths,
        cli,
        &normalize_proxy_config(
            &merge_object(
                config,
                json!({
                  "enabled": true,
                  "activeProviderId": active_provider_id,
                  "updatedAt": now_millis()
                }),
            ),
            cli,
        ),
    )
    .await?;
    Ok(read_proxy_state(paths, cli)?)
}

pub async fn disable_proxy(
    registry: &ProxyServerRegistry,
    paths: &AppPaths,
    cli_targets: &Value,
    cli: &str,
) -> Result<Value, ManagerError> {
    let live_backup = read_live_backup(paths, cli)?;

    if live_backup.is_null() {
        return Err(ManagerError::System(format!(
            "{} 代理 Live 备份不存在，无法恢复",
            cli_name(cli)
        )));
    }

    let cli_target = runtime_provider::find_cli_target(cli_targets, cli)?;

    write_live_config_atomic(
        cli,
        &cli_target,
        &json!({
          "auth": live_backup.get("auth").cloned().unwrap_or(Value::Null),
          "config": live_backup.get("config").cloned().unwrap_or_else(|| json!("")),
          "settings": live_backup.get("settings").cloned().unwrap_or_else(|| json!(""))
        }),
    )
    .await?;
    write_live_backup(paths, cli, &Value::Null).await?;

    let config = read_proxy_config(paths, cli)?;
    write_proxy_config(
        paths,
        cli,
        &normalize_proxy_config(
            &merge_object(
                config,
                json!({
                  "enabled": false,
                  "activeProviderId": "",
                  "updatedAt": now_millis()
                }),
            ),
            cli,
        ),
    )
    .await?;
    registry.stop(cli).await;
    Ok(json!({
      "state": read_proxy_state(paths, cli)?,
      "previousAccountId": string_value(live_backup.get("previousAccountId")),
      "previousProfile": live_backup.get("previousProfile").cloned().unwrap_or(Value::Null)
    }))
}

pub async fn add_provider(
    paths: &AppPaths,
    cli_targets: &Value,
    cli: &str,
    payload: Value,
) -> Result<Value, ManagerError> {
    let target_id = target_id_from_payload(payload);
    let config = read_proxy_config(paths, cli)?;

    assert_target_ready(paths, cli_targets, cli, &target_id).await?;

    if !string_array(config.get("failoverProviderIds")).contains(&target_id) {
        let mut ids = string_array(config.get("failoverProviderIds"));

        ids.push(target_id);
        write_proxy_config(
            paths,
            cli,
            &normalize_proxy_config(
                &merge_object(
                    config,
                    json!({
                      "failoverProviderIds": ids,
                      "updatedAt": now_millis()
                    }),
                ),
                cli,
            ),
        )
        .await?;
    }

    Ok(read_proxy_state(paths, cli)?)
}

pub async fn remove_provider(
    paths: &AppPaths,
    cli: &str,
    payload: Value,
) -> Result<Value, ManagerError> {
    let target_id = target_id_from_payload(payload);
    let config = read_proxy_config(paths, cli)?;

    if config.get("enabled").and_then(Value::as_bool) == Some(true)
        && string_value(config.get("activeProviderId")) == target_id
    {
        return Err(ManagerError::System(
            "当前被接管的目标不能移出接管池".to_string(),
        ));
    }

    let next_provider_ids = string_array(config.get("failoverProviderIds"))
        .into_iter()
        .filter(|item| item != &target_id)
        .collect::<Vec<_>>();
    let active_provider_id = if string_value(config.get("activeProviderId")) == target_id {
        next_provider_ids.first().cloned().unwrap_or_default()
    } else {
        string_value(config.get("activeProviderId"))
    };

    write_proxy_config(
        paths,
        cli,
        &normalize_proxy_config(
            &merge_object(
                config,
                json!({
                  "activeProviderId": active_provider_id,
                  "failoverProviderIds": next_provider_ids,
                  "updatedAt": now_millis()
                }),
            ),
            cli,
        ),
    )
    .await?;
    Ok(read_proxy_state(paths, cli)?)
}

pub async fn activate_provider(
    paths: &AppPaths,
    cli_targets: &Value,
    cli: &str,
    payload: Value,
) -> Result<Value, ManagerError> {
    let target_id = target_id_from_payload(payload);
    let config = read_proxy_config(paths, cli)?;

    assert_target_ready(paths, cli_targets, cli, &target_id).await?;
    assert_target_joined(&config, &target_id)?;

    let target = get_target(paths, cli, &config, &target_id)?;

    if config.get("enabled").and_then(Value::as_bool) == Some(true) {
        let cli_target = runtime_provider::find_cli_target(cli_targets, cli)?;
        let live_config = read_live_config(cli, &cli_target).await?;

        if cli == "claude" {
            write_live_config_atomic(
                cli,
                &cli_target,
                &json!({
                  "settings": build_claude_proxy_settings(
                    &string_value(live_config.get("settings")),
                    &build_anthropic_local_base_url(&config),
                    target.provider.as_ref().unwrap_or(&json!({}))
                  )?
                }),
            )
            .await?;
        } else {
            let live_backup = read_live_backup(paths, cli)?;
            let mut codex_config = set_codex_proxy_config_toml(
                &string_value(live_config.get("config")),
                &build_local_base_url(&config),
                &if target.model.is_empty() {
                    read_toml_root_value(&string_value(live_backup.get("config")), "model")
                } else {
                    target_client_model(&target, cli)
                },
            );
            codex_config = set_codex_model_catalog_config(
                &codex_config,
                target
                    .provider
                    .as_ref()
                    .is_some_and(runtime_provider::codex_has_custom_models),
            );
            if target
                .provider
                .as_ref()
                .is_some_and(|provider| !runtime_provider::codex_has_custom_models(provider))
            {
                codex_config = remove_toml_root_value(&codex_config, "model");
            }
            if cli == "codex" {
                if let Some(provider) = target.provider.as_ref() {
                    runtime_provider::write_codex_model_catalog(
                        &string_value(cli_target.get("configPath")),
                        provider,
                    )
                    .await?;
                }
            }

            write_live_config_atomic(
                cli,
                &cli_target,
                &json!({
                  "auth": live_config.get("auth").cloned().unwrap_or(Value::Null),
                  "config": codex_config
                }),
            )
            .await?;
        }
    }

    write_proxy_config(
        paths,
        cli,
        &normalize_proxy_config(
            &merge_object(
                config,
                json!({
                  "activeProviderId": target_id,
                  "updatedAt": now_millis()
                }),
            ),
            cli,
        ),
    )
    .await?;
    Ok(read_proxy_state(paths, cli)?)
}

pub async fn update_account_model(
    paths: &AppPaths,
    cli_targets: &Value,
    payload: Value,
) -> Result<Value, ManagerError> {
    let config = read_proxy_config(paths, "codex")?;
    let next_config = normalize_proxy_config(
        &merge_object(
            config.clone(),
            json!({
              "accountModel": string_value(payload.get("accountModel")),
              "updatedAt": now_millis()
            }),
        ),
        "codex",
    );

    write_proxy_config(paths, "codex", &next_config).await?;

    if next_config.get("enabled").and_then(Value::as_bool) == Some(true)
        && is_account_target(&string_value(next_config.get("activeProviderId")))
    {
        let cli_target = runtime_provider::find_cli_target(cli_targets, "codex")?;
        let live_config = read_live_config("codex", &cli_target).await?;
        let live_backup = read_live_backup(paths, "codex")?;
        let model = first_string(
            next_config.get("accountModel"),
            Some(&json!(read_toml_root_value(
                &string_value(live_backup.get("config")),
                "model"
            ))),
            "",
        );

        write_live_config_atomic(
            "codex",
            &cli_target,
            &json!({
              "auth": live_config.get("auth").cloned().unwrap_or(Value::Null),
              "config": set_codex_proxy_config_toml(
                &string_value(live_config.get("config")),
                &build_local_base_url(&next_config),
                &model
              )
            }),
        )
        .await?;
    }

    Ok(read_proxy_state(paths, "codex")?)
}

pub async fn start_provider_instance_server(
    registry: &ProxyServerRegistry,
    paths: &AppPaths,
    cli_targets: &Value,
    cli: &str,
) -> Result<String, ManagerError> {
    registry
        .ensure_provider_instance_started(paths, cli_targets, cli)
        .await
}

pub fn create_provider_instance_token(provider_id: &str) -> String {
    format!(
        "{}{}",
        PROXY_PROVIDER_INSTANCE_TOKEN_PREFIX,
        provider_id.trim()
    )
}

async fn handle_proxy_request(
    request: Request<Incoming>,
    context: ProxyContext,
) -> Result<Response<Full<Bytes>>, Infallible> {
    let response = match process_proxy_request(request, context).await {
        Ok(response) => response,
        Err(error) => json_response(
            StatusCode::BAD_GATEWAY,
            json!({
              "error": {
                "message": error.to_string()
              }
            }),
        ),
    };

    Ok(response)
}

async fn process_proxy_request(
    request: Request<Incoming>,
    context: ProxyContext,
) -> Result<Response<Full<Bytes>>, ManagerError> {
    let _request=crate::core::service_provider_store::legacy_request(&context.paths)?;
    let route = if context.cli == "claude" {
        normalize_anthropic_endpoint(&request.uri().to_string())
    } else {
        normalize_endpoint(&request.uri().to_string())
    };
    let Some(route) = route else {
        return Ok(json_response(
            StatusCode::NOT_FOUND,
            json!({
              "error": {
                "message": format!("{} 代理不支持该请求路径", cli_name(&context.cli))
              }
            }),
        ));
    };

    let config = read_proxy_config(&context.paths, &context.cli)?;
    let instance_provider_id = get_request_instance_provider_id(&request);
    let request_source = if instance_provider_id.is_empty() {
        "proxy-managed"
    } else {
        "provider-instance"
    };

    if config.get("enabled").and_then(Value::as_bool) != Some(true)
        && instance_provider_id.is_empty()
    {
        return Ok(json_response(
            StatusCode::SERVICE_UNAVAILABLE,
            json!({
              "error": {
                "message": format!("{} 代理未开启接管", cli_name(&context.cli))
              }
            }),
        ));
    }

    let (parts, body) = request.into_parts();
    let body_bytes = body
        .collect()
        .await
        .map_err(|error| ManagerError::System(error.to_string()))?
        .to_bytes();
    let provider_ids = if instance_provider_id.is_empty() {
        get_forward_provider_ids(&context.paths, &context.cli, &config)?
    } else {
        vec![instance_provider_id.clone()]
    };
    let mut last_error = None;

    for provider_id in provider_ids {
        let target = get_target(&context.paths, &context.cli, &config, &provider_id)?;
        update_active_provider_if_needed(
            &context.paths,
            &context.cli,
            &config,
            &provider_id,
            &instance_provider_id,
        )
        .await?;

        match forward_request(
            &context.paths,
            &context.cli_targets,
            &context.cli,
            &config,
            &parts.method,
            &parts.headers,
            &route,
            body_bytes.clone(),
            &provider_id,
        )
        .await
        {
            Ok(mut result) => {
                let status = result.response.status();
                let headers = result.response.headers().clone();
                let api_key_id = result
                    .key_request
                    .as_ref()
                    .map(|request| request.key_id().to_string());
                let api_key_hash = result
                    .key_request
                    .as_ref()
                    .map(|request| request.key_hash().to_string());
                let response_bytes = result.response.bytes().await.map_err(|error| {
                    if let Some(tracking) = &mut result.key_request {
                        tracking.fail("stream");
                    }
                    ManagerError::System(error.to_string())
                })?;
                if let Some(tracking) = &mut result.key_request {
                    tracking.observe(&response_bytes);
                    tracking.finish();
                }

                if !status.is_success() {
                    let error_text = String::from_utf8_lossy(&response_bytes).to_string();
                    append_log(
                        &context.paths,
                        &context.cli,
                        json!({
                          "providerId": provider_id,
                          "apiKeyId": api_key_id,
                          "apiKeyHash": api_key_hash,
                          "providerName": target.name,
                          "targetType": target.target_type,
                          "method": parts.method.as_str(),
                          "requestUrl": parts.uri.to_string(),
                          "upstreamUrl": result.upstream_url,
                          "endpoint": route["endpoint"],
                          "instanceProviderId": instance_provider_id,
                          "instanceProviderName": if instance_provider_id.is_empty() { "" } else { target.name.as_str() },
                          "requestSource": request_source,
                          "statusCode": status.as_u16(),
                          "ok": false,
                          "latencyMs": result.latency_ms,
                          "errorMessage": "上游返回非 2xx 状态",
                          "upstreamResponseText": error_text
                        }),
                    )
                    .await?;
                    last_error = Some(format!(
                        "上游返回非 2xx 状态：{} {}",
                        status.as_u16(),
                        error_text
                    ));
                    continue;
                }

                append_log(
                    &context.paths,
                    &context.cli,
                    json!({
                      "providerId": provider_id,
                      "apiKeyId": api_key_id,
                      "apiKeyHash": api_key_hash,
                      "providerName": result.target.name,
                      "targetType": result.target.target_type,
                      "method": parts.method.as_str(),
                      "requestUrl": parts.uri.to_string(),
                      "upstreamUrl": result.upstream_url,
                      "endpoint": route["endpoint"],
                      "instanceProviderId": instance_provider_id,
                      "instanceProviderName": if instance_provider_id.is_empty() { "" } else { result.target.name.as_str() },
                      "requestSource": request_source,
                      "statusCode": status.as_u16(),
                      "ok": status.is_success(),
                      "latencyMs": result.latency_ms,
                      "responseSize": response_bytes.len(),
                      "errorMessage": ""
                    }),
                )
                .await?;

                let mut builder = Response::builder().status(status);

                for (key, value) in headers.iter() {
                    if key.as_str().eq_ignore_ascii_case("transfer-encoding") {
                        continue;
                    }
                    builder = builder.header(key, value);
                }

                return builder
                    .body(Full::new(response_bytes))
                    .map_err(|error| ManagerError::System(error.to_string()));
            }
            Err(error) => {
                append_log(
                    &context.paths,
                    &context.cli,
                    json!({
                      "providerId": provider_id,
                      "providerName": target.name,
                      "targetType": target.target_type,
                      "method": parts.method.as_str(),
                      "requestUrl": parts.uri.to_string(),
                      "upstreamUrl": "",
                      "endpoint": route["endpoint"],
                      "instanceProviderId": instance_provider_id,
                      "instanceProviderName": if instance_provider_id.is_empty() { "" } else { target.name.as_str() },
                      "requestSource": request_source,
                      "statusCode": 0,
                      "ok": false,
                      "latencyMs": 0,
                      "errorMessage": error.to_string(),
                      "upstreamResponseText": ""
                    }),
                )
                .await?;
                last_error = Some(error.to_string());
            }
        }
    }

    Err(ManagerError::System(last_error.unwrap_or_else(|| {
        format!("没有可用的 {} 代理 Provider", cli_name(&context.cli))
    })))
}

async fn update_active_provider_if_needed(
    paths: &AppPaths,
    cli: &str,
    config: &Value,
    provider_id: &str,
    instance_provider_id: &str,
) -> Result<(), ManagerError> {
    if !instance_provider_id.is_empty()
        || string_value(config.get("activeProviderId")) == provider_id
    {
        return Ok(());
    }

    write_proxy_config(
        paths,
        cli,
        &normalize_proxy_config(
            &merge_object(
                config.clone(),
                json!({
                  "activeProviderId": provider_id,
                  "updatedAt": now_millis()
                }),
            ),
            cli,
        ),
    )
    .await
}

async fn forward_request(
    paths: &AppPaths,
    cli_targets: &Value,
    cli: &str,
    config: &Value,
    method: &hyper::Method,
    headers: &hyper::HeaderMap,
    route: &Value,
    body: Bytes,
    target_id: &str,
) -> Result<ForwardResult, ManagerError> {
    let target = get_target(paths, cli, config, target_id)?;
    let upstream_url = if cli == "claude" {
        build_anthropic_upstream_url(
            &target.base_url,
            &string_value(route.get("endpoint")),
            &string_value(route.get("search")),
        )?
    } else {
        build_upstream_url(
            &target.base_url,
            &string_value(route.get("endpoint")),
            &string_value(route.get("search")),
        )?
    };
    let mut request_body = body.to_vec();
    let model = if target.model.is_empty() && cli == "codex" {
        read_toml_root_value(
            &string_value(read_live_backup(paths, cli)?.get("config")),
            "model",
        )
    } else {
        target.model.clone()
    };

    let use_client_model = cli == "codex"
        && target
            .provider
            .as_ref()
            .is_some_and(|provider| !runtime_provider::codex_has_custom_models(provider));
    if method != hyper::Method::GET
        && method != hyper::Method::HEAD
        && !model.is_empty()
        && !use_client_model
    {
        let mut payload: Value = serde_json::from_slice(&request_body)?;
        let requested_model = string_value(payload.get("model"));
        let upstream_model = target
            .model_aliases
            .get(&requested_model)
            .cloned()
            .unwrap_or_else(|| {
                if requested_model.is_empty()
                    || target.model_aliases.is_empty()
                    || !target
                        .model_aliases
                        .values()
                        .any(|item| item == &requested_model)
                {
                    model.clone()
                } else {
                    requested_model
                }
            });
        payload["model"] = json!(upstream_model);
        request_body = format!("{}\n", serde_json::to_string(&payload)?).into_bytes();
    }

    let started_at = now_millis();
    let (forward_headers, mut key_request) =
        build_forward_headers(paths, cli_targets, cli, headers, target_id).await?;
    let mut request = target_http_client(&target)?
        .request(
            reqwest::Method::from_bytes(method.as_str().as_bytes())
                .map_err(|error| ManagerError::System(error.to_string()))?,
            &upstream_url,
        )
        .headers(forward_headers);

    if method != hyper::Method::GET && method != hyper::Method::HEAD {
        request = request.body(request_body);
    }

    if let Some(tracking) = &mut key_request {
        tracking.start();
    }
    let response = request.send().await.map_err(|error| {
        if let Some(tracking) = &mut key_request {
            tracking.fail("network");
        }
        ManagerError::System(error.to_string())
    })?;
    if let Some(tracking) = &mut key_request {
        tracking.response(
            response.status().as_u16(),
            response
                .headers()
                .get("content-type")
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| value.contains("text/event-stream")),
        );
    }

    Ok(ForwardResult {
        response,
        target,
        upstream_url,
        latency_ms: now_millis().saturating_sub(started_at),
        key_request,
    })
}

async fn build_forward_headers(
    paths: &AppPaths,
    cli_targets: &Value,
    cli: &str,
    headers: &hyper::HeaderMap,
    target_id: &str,
) -> Result<(HeaderMap, Option<KeyRequest>), ManagerError> {
    let mut next_headers = HeaderMap::new();

    for (key, value) in headers.iter() {
        let name = key.as_str().to_ascii_lowercase();
        if [
            "authorization",
            "x-api-key",
            "host",
            "content-length",
            "accept-encoding",
        ]
        .contains(&name.as_str())
        {
            continue;
        }

        if let Ok(header_name) = HeaderName::from_bytes(key.as_str().as_bytes()) {
            if let Ok(header_value) = HeaderValue::from_bytes(value.as_bytes()) {
                next_headers.insert(header_name, header_value);
            }
        }
    }

    next_headers.insert("accept-encoding", HeaderValue::from_static("identity"));
    let auth = get_target_auth(paths, cli_targets, cli, target_id).await?;
    let token = string_value(auth.get("token"));
    let account_id = string_value(auth.get("accountId"));

    if !account_id.is_empty() {
        next_headers.insert(
            "chatgpt-account-id",
            HeaderValue::from_str(&account_id)
                .map_err(|error| ManagerError::System(error.to_string()))?,
        );
        next_headers.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {}", token))
                .map_err(|error| ManagerError::System(error.to_string()))?,
        );
        return Ok((next_headers, None));
    }

    if cli == "claude" {
        next_headers.insert(
            "x-api-key",
            HeaderValue::from_str(&token)
                .map_err(|error| ManagerError::System(error.to_string()))?,
        );
        return Ok((
            next_headers,
            Some(KeyRequest::new(
                paths,
                target_id,
                &string_value(auth.get("apiKeyId")),
                &token,
            )),
        ));
    }

    next_headers.insert(
        "authorization",
        HeaderValue::from_str(&format!("Bearer {}", token))
            .map_err(|error| ManagerError::System(error.to_string()))?,
    );
    Ok((
        next_headers,
        Some(KeyRequest::new(
            paths,
            target_id,
            &string_value(auth.get("apiKeyId")),
            &token,
        )),
    ))
}

async fn get_target_auth(
    paths: &AppPaths,
    cli_targets: &Value,
    cli: &str,
    target_id: &str,
) -> Result<Value, ManagerError> {
    if is_account_target(target_id) {
        let cli_target = runtime_provider::find_cli_target(cli_targets, "codex")?;
        let auth =
            codex_account::get_proxy_auth(paths, &account_id_from_target(target_id), &cli_target)
                .await?;

        return Ok(json!({
          "token": auth["accessToken"],
          "accountId": auth["accountId"]
        }));
    }

    google_gateway::ensure_started(paths, &runtime_provider::find_provider(paths, target_id)?)
        .await?;
    let (key_id, api_key) = runtime_provider::get_provider_api_key_with_id(paths, target_id)?;
    if api_key.is_empty() {
        return Err(ManagerError::System(format!(
            "当前 {} Provider 缺少 API Key",
            cli_name(cli)
        )));
    }
    Ok(json!({
      "token": api_key,
      "apiKeyId": key_id,
      "accountId": ""
    }))
}

async fn assert_target_ready(
    paths: &AppPaths,
    cli_targets: &Value,
    cli: &str,
    target_id: &str,
) -> Result<(), ManagerError> {
    get_target(paths, cli, &read_proxy_config(paths, cli)?, target_id)?;

    if is_account_target(target_id) {
        let cli_target = runtime_provider::find_cli_target(cli_targets, "codex")?;
        codex_account::get_proxy_auth(paths, &account_id_from_target(target_id), &cli_target)
            .await?;
        return Ok(());
    }

    google_gateway::ensure_started(paths, &runtime_provider::find_provider(paths, target_id)?)
        .await?;
    get_provider_api_key(paths, cli, target_id)?;
    Ok(())
}

fn target_client_model(target: &ProxyTarget, cli: &str) -> String {
    if cli == "codex" {
        if let Some(provider) = target
            .provider
            .as_ref()
            .filter(|provider| runtime_provider::codex_has_custom_models(provider))
        {
            if let Some((client_model, _)) = runtime_provider::codex_model_aliases(provider)
                .into_iter()
                .find(|(_, upstream_model)| upstream_model == &target.model)
            {
                return client_model;
            }
        }
    }

    target.model.clone()
}

fn get_target(
    paths: &AppPaths,
    cli: &str,
    config: &Value,
    target_id: &str,
) -> Result<ProxyTarget, ManagerError> {
    if is_account_target(target_id) {
        if cli != "codex" {
            return Err(ManagerError::System(format!(
                "{} 代理不支持官方账号",
                cli_name(cli)
            )));
        }

        let account_id = account_id_from_target(target_id);
        let accounts = provider_store::read_codex_accounts(paths)?;
        let account = accounts
            .into_iter()
            .find(|account| string_value(account.get("id")) == account_id)
            .ok_or_else(|| ManagerError::System("Codex 官方账号不存在".to_string()))?;

        if account.get("disabled").and_then(Value::as_bool) == Some(true) {
            return Err(ManagerError::System("Codex 官方账号已禁用".to_string()));
        }

        return Ok(ProxyTarget {
            target_type: "account".to_string(),
            name: first_string(account.get("email"), account.get("accountId"), &account_id),
            base_url: CODEX_OFFICIAL_BASE_URL.to_string(),
            proxy: string_value(account.get("proxy")),
            model: string_value(config.get("accountModel")),
            model_aliases: HashMap::new(),
            provider: None,
        });
    }

    let provider = runtime_provider::find_provider(paths, target_id)?;

    if string_value(provider.get("cli")) != cli {
        return Err(ManagerError::System(format!(
            "{} Provider 不存在",
            cli_name(cli)
        )));
    }

    if provider.get("enabled").and_then(Value::as_bool) == Some(false) {
        return Err(ManagerError::System(format!(
            "{} Provider 已禁用",
            cli_name(cli)
        )));
    }

    let runtime_config = provider
        .get("runtimeConfig")
        .cloned()
        .unwrap_or_else(|| json!({}));

    let model_aliases = if cli == "codex" && runtime_provider::codex_has_custom_models(&provider) {
        runtime_provider::codex_model_aliases(&provider)
            .into_iter()
            .collect::<HashMap<_, _>>()
    } else {
        HashMap::new()
    };
    let model = first_string(
        runtime_config.get("mainModel"),
        provider_store::read_models(paths)?
            .iter()
            .find(|item| item.get("providerId").and_then(Value::as_str) == Some(target_id))
            .and_then(|item| item.get("name")),
        "",
    );

    Ok(ProxyTarget {
        target_type: "provider".to_string(),
        name: string_value(provider.get("name")),
        base_url: string_value(provider.get("baseUrl")),
        proxy: string_value(provider.get("proxy")),
        model,
        model_aliases,
        provider: Some(provider),
    })
}

fn get_provider_api_key(
    paths: &AppPaths,
    cli: &str,
    provider_id: &str,
) -> Result<String, ManagerError> {
    let api_key = runtime_provider::get_provider_api_key(paths, provider_id)?;

    if api_key.is_empty() {
        return Err(ManagerError::System(format!(
            "当前 {} Provider 缺少 API Key",
            cli_name(cli)
        )));
    }

    Ok(api_key)
}

fn get_forward_provider_ids(
    paths: &AppPaths,
    cli: &str,
    config: &Value,
) -> Result<Vec<String>, ManagerError> {
    let mut ids = Vec::new();
    let active_provider_id = string_value(config.get("activeProviderId"));

    if !active_provider_id.is_empty() {
        ids.push(active_provider_id);
    }

    ids.extend(string_array(config.get("failoverProviderIds")));
    ids.dedup();

    Ok(ids
        .into_iter()
        .filter(|target_id| is_target_enabled(paths, cli, target_id))
        .collect())
}

fn is_target_enabled(paths: &AppPaths, cli: &str, target_id: &str) -> bool {
    if is_account_target(target_id) {
        return provider_store::read_codex_accounts(paths)
            .map(|accounts| {
                accounts.into_iter().any(|account| {
                    string_value(account.get("id")) == account_id_from_target(target_id)
                        && account.get("disabled").and_then(Value::as_bool) != Some(true)
                })
            })
            .unwrap_or(false);
    }

    runtime_provider::find_provider(paths, target_id)
        .map(|provider| {
            string_value(provider.get("cli")) == cli
                && provider.get("enabled").and_then(Value::as_bool) != Some(false)
        })
        .unwrap_or(false)
}

fn assert_target_joined(config: &Value, target_id: &str) -> Result<(), ManagerError> {
    if !string_array(config.get("failoverProviderIds")).contains(&target_id.to_string()) {
        return Err(ManagerError::System(
            "请先把该目标加入代理接管池".to_string(),
        ));
    }

    Ok(())
}

fn read_proxy_config(paths: &AppPaths, cli: &str) -> Result<Value, ManagerError> {
    let path = proxy_config_path(paths, cli);
    let value = match std::fs::read_to_string(path) {
        Ok(content) => serde_json::from_str(&content)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(error) => return Err(ManagerError::Io(error)),
    };

    Ok(normalize_proxy_config(&value, cli))
}

async fn write_proxy_config(
    paths: &AppPaths,
    cli: &str,
    config: &Value,
) -> Result<(), ManagerError> {
    runtime_provider::write_json(proxy_config_path(paths, cli), config).await
}

fn read_live_backup(paths: &AppPaths, cli: &str) -> Result<Value, ManagerError> {
    match std::fs::read_to_string(proxy_live_backup_path(paths, cli)) {
        Ok(content) => Ok(serde_json::from_str(&content)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(error) => Err(ManagerError::Io(error)),
    }
}

async fn write_live_backup(
    paths: &AppPaths,
    cli: &str,
    payload: &Value,
) -> Result<(), ManagerError> {
    runtime_provider::write_json(proxy_live_backup_path(paths, cli), payload).await
}

pub(crate) fn read_logs(paths: &AppPaths, cli: &str) -> Result<Value, ManagerError> {
    match std::fs::read_to_string(proxy_logs_path(paths, cli)) {
        Ok(content) => Ok(serde_json::from_str(&content)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(json!([])),
        Err(error) => Err(ManagerError::Io(error)),
    }
}

pub(crate) async fn append_log(
    paths: &AppPaths,
    cli: &str,
    input: Value,
) -> Result<(), ManagerError> {
    let mut logs = read_logs(paths, cli)?
        .as_array()
        .cloned()
        .unwrap_or_default();
    let log = merge_object(
        json!({
          "id": uuid::Uuid::new_v4().to_string(),
          "appType": cli,
          "dataSource": "proxy",
          "createdAt": now_millis()
        }),
        input,
    );

    logs.insert(0, log);
    logs.truncate(500);
    runtime_provider::write_json(proxy_logs_path(paths, cli), &json!(logs)).await
}

async fn read_live_config(cli: &str, cli_target: &Value) -> Result<Value, ManagerError> {
    let config_path = string_value(cli_target.get("configPath"));

    if config_path.is_empty() {
        return Err(ManagerError::System(format!(
            "{} 配置目录不存在",
            cli_name(cli)
        )));
    }

    if cli == "claude" {
        let settings_path = Path::new(&config_path).join("settings.json");
        let settings = match tokio::fs::read_to_string(settings_path).await {
            Ok(content) => content,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => "{}\n".to_string(),
            Err(error) => return Err(ManagerError::Io(error)),
        };

        return Ok(json!({ "settings": settings }));
    }

    let auth_path = Path::new(&config_path).join("auth.json");
    let auth_content = tokio::fs::read_to_string(auth_path).await?;
    let auth = serde_json::from_str::<Value>(&auth_content)?;
    let toml_path = Path::new(&config_path).join("config.toml");
    let config = match tokio::fs::read_to_string(toml_path).await {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(ManagerError::Io(error)),
    };

    Ok(json!({
      "auth": auth,
      "config": config
    }))
}

async fn write_live_config_atomic(
    cli: &str,
    cli_target: &Value,
    live_config: &Value,
) -> Result<(), ManagerError> {
    let config_path = string_value(cli_target.get("configPath"));

    if cli == "claude" {
        let settings_path = Path::new(&config_path).join("settings.json");

        if let Some(parent) = settings_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(settings_path, string_value(live_config.get("settings"))).await?;
        return Ok(());
    }

    let auth_path = Path::new(&config_path).join("auth.json");
    let toml_path = Path::new(&config_path).join("config.toml");
    let previous_auth = match tokio::fs::read_to_string(&auth_path).await {
        Ok(content) => Some(content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(ManagerError::Io(error)),
    };

    if let Some(parent) = auth_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    tokio::fs::write(
        &auth_path,
        format!(
            "{}\n",
            serde_json::to_string_pretty(live_config.get("auth").unwrap_or(&Value::Null))?
        ),
    )
    .await?;

    if let Err(error) = tokio::fs::write(&toml_path, string_value(live_config.get("config"))).await
    {
        if let Some(previous_auth) = previous_auth {
            tokio::fs::write(&auth_path, previous_auth).await?;
        } else {
            match tokio::fs::remove_file(&auth_path).await {
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(ManagerError::Io(error)),
            }
        }

        return Err(ManagerError::Io(error));
    }

    Ok(())
}

fn normalize_proxy_config(input: &Value, cli: &str) -> Value {
    let host = first_string(input.get("host"), Some(&json!("127.0.0.1")), "127.0.0.1");
    let port = number_value(input.get("port"), default_port(cli));

    json!({
      "enabled": input.get("enabled").and_then(Value::as_bool).unwrap_or(false),
      "host": host,
      "port": port,
      "activeProviderId": string_value(input.get("activeProviderId")),
      "failoverProviderIds": string_array(input.get("failoverProviderIds")),
      "accountModel": string_value(input.get("accountModel")),
      "retryCount": number_value(input.get("retryCount"), 1),
      "streamTimeoutMs": number_value(input.get("streamTimeoutMs"), 120000),
      "requestTimeoutMs": number_value(input.get("requestTimeoutMs"), 120000),
      "updatedAt": number_value(input.get("updatedAt"), 0)
    })
}

fn build_local_base_url(config: &Value) -> String {
    format!(
        "http://{}:{}/v1",
        format_host_for_url(&normalize_host_for_client(&string_value(
            config.get("host")
        ))),
        number_value(config.get("port"), 15721)
    )
}

fn build_anthropic_local_base_url(config: &Value) -> String {
    format!(
        "http://{}:{}",
        format_host_for_url(&normalize_host_for_client(&string_value(
            config.get("host")
        ))),
        number_value(config.get("port"), 15722)
    )
}

fn build_upstream_url(
    base_url: &str,
    endpoint: &str,
    search: &str,
) -> Result<String, ManagerError> {
    let clean_base = base_url.trim().trim_end_matches('/').to_string();

    if clean_base.is_empty() {
        return Err(ManagerError::System(
            "当前 Codex Provider 缺少请求地址".to_string(),
        ));
    }

    let lower_base = clean_base.to_lowercase();

    if lower_base.ends_with("/chat/completions")
        || lower_base.ends_with("/responses")
        || lower_base.ends_with("/responses/compact")
    {
        return Ok(format!("{}{}", clean_base, search));
    }

    let url =
        url::Url::parse(&clean_base).map_err(|error| ManagerError::System(error.to_string()))?;
    let base_path = url.path().trim_end_matches('/');
    let path_prefix = if !base_path.is_empty() && base_path != "/" {
        ""
    } else {
        "/v1"
    };

    Ok(format!("{}{}{}{}", clean_base, path_prefix, endpoint, search).replace("/v1/v1/", "/v1/"))
}

pub(crate) fn build_anthropic_upstream_url(
    base_url: &str,
    endpoint: &str,
    search: &str,
) -> Result<String, ManagerError> {
    let clean_base = base_url.trim().trim_end_matches('/').to_string();

    if clean_base.is_empty() {
        return Err(ManagerError::System(
            "当前 Claude Provider 缺少请求地址".to_string(),
        ));
    }

    let lower_base = clean_base.to_lowercase();

    if lower_base.ends_with("/messages") || lower_base.ends_with("/messages/count_tokens") {
        return Ok(format!("{}{}", clean_base, search));
    }

    let url =
        url::Url::parse(&clean_base).map_err(|error| ManagerError::System(error.to_string()))?;
    let base_path = url.path().trim_end_matches('/');
    let path_prefix = if base_path.to_lowercase().ends_with("/v1") {
        ""
    } else {
        "/v1"
    };

    Ok(format!("{}{}{}{}", clean_base, path_prefix, endpoint, search).replace("/v1/v1/", "/v1/"))
}

fn normalize_endpoint(request_url: &str) -> Option<Value> {
    let url = url::Url::parse(&format!("http://127.0.0.1{}", request_url)).ok()?;
    let pathname = regex::Regex::new(r"/+")
        .ok()?
        .replace_all(url.path(), "/")
        .to_string();

    for endpoint in ["/chat/completions", "/responses", "/responses/compact"] {
        if pathname == endpoint
            || pathname == format!("/v1{}", endpoint)
            || pathname == format!("/v1/v1{}", endpoint)
            || pathname == format!("/codex/v1{}", endpoint)
        {
            return Some(json!({
              "endpoint": endpoint,
              "search": url.query().map(|query| format!("?{}", query)).unwrap_or_default()
            }));
        }
    }

    None
}

fn normalize_anthropic_endpoint(request_url: &str) -> Option<Value> {
    let url = url::Url::parse(&format!("http://127.0.0.1{}", request_url)).ok()?;
    let pathname = regex::Regex::new(r"/+")
        .ok()?
        .replace_all(url.path(), "/")
        .to_string();

    for endpoint in ["/messages", "/messages/count_tokens"] {
        if pathname == endpoint || pathname == format!("/v1{}", endpoint) {
            return Some(json!({
              "endpoint": endpoint,
              "search": url.query().map(|query| format!("?{}", query)).unwrap_or_default()
            }));
        }
    }

    None
}

fn build_claude_proxy_settings(
    content: &str,
    local_base_url: &str,
    provider: &Value,
) -> Result<String, ManagerError> {
    let mut settings: Value = if content.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(content)?
    };
    let runtime_config = provider
        .get("runtimeConfig")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let mut env = settings
        .get("env")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    env.insert(
        "ANTHROPIC_AUTH_TOKEN".to_string(),
        json!(PROXY_MANAGED_API_KEY),
    );
    env.insert("ANTHROPIC_BASE_URL".to_string(), json!(local_base_url));

    for (config_key, env_key) in [
        ("mainModel", "ANTHROPIC_MODEL"),
        ("haikuModel", "ANTHROPIC_DEFAULT_HAIKU_MODEL"),
        ("sonnetModel", "ANTHROPIC_DEFAULT_SONNET_MODEL"),
        ("opusModel", "ANTHROPIC_DEFAULT_OPUS_MODEL"),
    ] {
        let value = string_value(runtime_config.get(config_key));

        if value.is_empty() {
            env.remove(env_key);
        } else {
            env.insert(env_key.to_string(), json!(value));
        }
    }

    settings["env"] = Value::Object(env);
    Ok(format!("{}\n", serde_json::to_string_pretty(&settings)?))
}

fn set_codex_proxy_config_toml(content: &str, local_base_url: &str, model: &str) -> String {
    let model_provider = read_toml_root_value(content, "model_provider");
    let next_content = if model.is_empty() {
        remove_toml_root_value(content, "model")
    } else {
        set_toml_root_value(content, "model", model)
    };

    if model_provider.is_empty() {
        return set_toml_root_value(
            &set_toml_root_value(&next_content, "base_url", local_base_url),
            "wire_api",
            "responses",
        );
    }

    let section_name = format!("model_providers.{}", model_provider);

    set_toml_section_value(
        &set_toml_section_value(&next_content, &section_name, "base_url", local_base_url),
        &section_name,
        "wire_api",
        "responses",
    )
}

fn set_codex_model_catalog_config(content: &str, enabled: bool) -> String {
    if enabled {
        set_toml_root_value(
            content,
            "model_catalog_json",
            ".monkey_thief_model_catalog.json",
        )
    } else {
        let mut content = content.to_string();
        for key in [
            "model_catalog_json",
            "model_context_window",
            "model_auto_compact_token_limit",
        ] {
            content = remove_toml_root_value(&content, key);
        }
        content
    }
}

fn read_toml_root_value(content: &str, key: &str) -> String {
    for line in content.lines() {
        let text = line.trim();

        if text.is_empty() || text.starts_with('#') || text.starts_with('[') {
            continue;
        }

        let Some((left, right)) = text.split_once('=') else {
            continue;
        };

        if left.trim() == key {
            return parse_toml_string(right);
        }
    }

    String::new()
}

fn parse_toml_string(value: &str) -> String {
    let text = value.trim();

    if text.starts_with('"') && text.ends_with('"') {
        return serde_json::from_str(text).unwrap_or_else(|_| text.trim_matches('"').to_string());
    }

    text.to_string()
}

fn set_toml_root_value(content: &str, key: &str, value: &str) -> String {
    let mut lines = content.lines().map(str::to_string).collect::<Vec<_>>();
    let next_line = format!(
        "{} = {}",
        key,
        runtime_provider::to_toml_string(value.to_string())
    );

    if let Some(index) = lines.iter().position(|line| {
        let text = line.trim();

        !text.is_empty()
            && !text.starts_with('#')
            && !text.starts_with('[')
            && text.split('=').next().map(str::trim) == Some(key)
    }) {
        lines[index] = next_line;
        return format!("{}\n", lines.join("\n").trim_end());
    }

    let insert_index = lines
        .iter()
        .position(|line| line.trim().starts_with('['))
        .unwrap_or(lines.len());

    lines.insert(insert_index, next_line);
    format!("{}\n", lines.join("\n").trim_end())
}

fn remove_toml_root_value(content: &str, key: &str) -> String {
    let mut next_lines = Vec::new();
    let mut in_section = false;

    for line in content.lines() {
        let text = line.trim();

        if text.starts_with('[') {
            in_section = true;
            next_lines.push(line.to_string());
            continue;
        }

        if !in_section
            && text
                .split_once('=')
                .map(|(left, _)| left.trim() == key)
                .unwrap_or(false)
        {
            continue;
        }

        next_lines.push(line.to_string());
    }

    format!("{}\n", next_lines.join("\n").trim_end())
}

fn set_toml_section_value(content: &str, section_name: &str, key: &str, value: &str) -> String {
    let mut lines = content.lines().map(str::to_string).collect::<Vec<_>>();
    let section_header = format!("[{}]", section_name);
    let next_line = format!(
        "{} = {}",
        key,
        runtime_provider::to_toml_string(value.to_string())
    );
    let Some(section_index) = lines.iter().position(|line| line.trim() == section_header) else {
        let trimmed = lines.join("\n").trim_end().to_string();
        let prefix = if trimmed.is_empty() {
            String::new()
        } else {
            format!("{}\n\n", trimmed)
        };

        return format!("{}{}\n{}\n", prefix, section_header, next_line);
    };
    let mut insert_index = section_index + 1;

    while insert_index < lines.len() && !lines[insert_index].trim().starts_with('[') {
        if lines[insert_index]
            .trim()
            .split_once('=')
            .map(|(left, _)| left.trim() == key)
            .unwrap_or(false)
        {
            lines[insert_index] = next_line;
            return format!("{}\n", lines.join("\n").trim_end());
        }

        insert_index += 1;
    }

    lines.insert(insert_index, next_line);
    format!("{}\n", lines.join("\n").trim_end())
}

fn target_http_client(target: &ProxyTarget) -> Result<reqwest::Client, ManagerError> {
    if target
        .provider
        .as_ref()
        .is_some_and(|provider| provider["type"] == "google-account")
    {
        return reqwest::Client::builder()
            .no_proxy()
            .build()
            .map_err(|error| ManagerError::System(error.to_string()));
    }
    http_client(&target.proxy)
}

pub(crate) fn http_client(proxy: &str) -> Result<reqwest::Client, ManagerError> {
    let mut builder = reqwest::Client::builder();
    let proxy = proxy.trim();

    if !proxy.is_empty() {
        builder = builder.proxy(
            reqwest::Proxy::all(proxy).map_err(|error| ManagerError::System(error.to_string()))?,
        );
    }

    builder
        .build()
        .map_err(|error| ManagerError::System(error.to_string()))
}

fn json_response(status: StatusCode, payload: Value) -> Response<Full<Bytes>> {
    Response::builder()
        .status(status)
        .header("content-type", "application/json; charset=utf-8")
        .body(Full::new(Bytes::from(format!("{}\n", payload))))
        .unwrap_or_else(|_| Response::new(Full::new(Bytes::from(format!("{}\n", payload)))))
}

fn get_request_instance_provider_id(request: &Request<Incoming>) -> String {
    let authorization = request
        .headers()
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .trim()
        .to_string();
    let token = regex::Regex::new(r"(?i)^Bearer\s+(.+)$")
        .ok()
        .and_then(|regex| regex.captures(&authorization))
        .and_then(|captures| captures.get(1).map(|value| value.as_str().to_string()))
        .unwrap_or_else(|| {
            request
                .headers()
                .get("x-api-key")
                .and_then(|value| value.to_str().ok())
                .unwrap_or("")
                .trim()
                .to_string()
        });

    provider_id_from_instance_token(&token)
}

fn provider_id_from_instance_token(token: &str) -> String {
    let text = token.trim();

    if !text.starts_with(PROXY_PROVIDER_INSTANCE_TOKEN_PREFIX) {
        return String::new();
    }

    text[PROXY_PROVIDER_INSTANCE_TOKEN_PREFIX.len()..].to_string()
}

fn target_id_from_payload(payload: Value) -> String {
    let account_id = string_value(payload.get("accountId"));

    if !account_id.is_empty() {
        return format!("{}{}", CODEX_ACCOUNT_PREFIX, account_id);
    }

    string_value(payload.get("providerId"))
}

fn is_account_target(target_id: &str) -> bool {
    target_id.starts_with(CODEX_ACCOUNT_PREFIX)
}

fn account_id_from_target(target_id: &str) -> String {
    target_id
        .trim_start_matches(CODEX_ACCOUNT_PREFIX)
        .to_string()
}

fn proxy_config_path<'a>(paths: &'a AppPaths, cli: &str) -> &'a str {
    if cli == "claude" {
        &paths.storage_files.claude_proxy_config
    } else {
        &paths.storage_files.codex_proxy_config
    }
}

fn proxy_live_backup_path<'a>(paths: &'a AppPaths, cli: &str) -> &'a str {
    if cli == "claude" {
        &paths.storage_files.claude_proxy_live_backup
    } else {
        &paths.storage_files.codex_proxy_live_backup
    }
}

fn proxy_logs_path<'a>(paths: &'a AppPaths, cli: &str) -> &'a str {
    if cli == "claude-desktop" {
        &paths.storage_files.claude_desktop_request_logs
    } else if cli == "claude" {
        &paths.storage_files.claude_proxy_request_logs
    } else {
        &paths.storage_files.codex_proxy_request_logs
    }
}

fn default_port(cli: &str) -> u64 {
    if cli == "claude" {
        15722
    } else {
        15721
    }
}

fn cli_name(cli: &str) -> &'static str {
    if cli == "claude" {
        "Claude"
    } else {
        "Codex"
    }
}

fn normalize_host_for_client(host: &str) -> String {
    match host {
        "0.0.0.0" => "127.0.0.1".to_string(),
        "::" => "::1".to_string(),
        _ => host.to_string(),
    }
}

fn format_host_for_url(host: &str) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{}]", host)
    } else {
        host.to_string()
    }
}

fn merge_object(left: Value, right: Value) -> Value {
    let mut map = left.as_object().cloned().unwrap_or_default();

    if let Some(right_map) = right.as_object() {
        for (key, value) in right_map {
            map.insert(key.clone(), value.clone());
        }
    }

    Value::Object(map)
}

fn string_array(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|value| string_value(Some(&value)))
        .filter(|value| !value.is_empty())
        .collect()
}

fn number_value(value: Option<&Value>, fallback: u64) -> u64 {
    value.and_then(Value::as_u64).unwrap_or(fallback)
}

fn string_value(value: Option<&Value>) -> String {
    runtime_provider::string_value(value)
}

fn first_string(value: Option<&Value>, fallback: Option<&Value>, default_value: &str) -> String {
    let value = string_value(value);

    if !value.is_empty() {
        return value;
    }

    let fallback = string_value(fallback);

    if !fallback.is_empty() {
        fallback
    } else {
        default_value.to_string()
    }
}

fn now_millis() -> u64 {
    runtime_provider::now_millis()
}

#[cfg(test)]
mod tests {
    use super::request_active_codex_provider_with_emitter;
    use crate::api::runtime_provider;
    use crate::core::paths::{resolve_app_paths, AppPaths};
    use crate::core::provider_store;
    use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
    use base64::Engine;
    use bytes::Bytes;
    use http_body_util::{BodyExt, Full};
    use hyper::server::conn::http1;
    use hyper::service::service_fn;
    use hyper::Response;
    use hyper_util::rt::TokioIo;
    use serde_json::{json, Map, Value};
    use std::convert::Infallible;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex as StdMutex};
    use tokio::net::TcpListener;

    fn create_json_agent_paths() -> (AppPaths, PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "monkey-thief-json-agent-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(root.join("workspace/storage")).unwrap();
        std::fs::create_dir_all(root.join("workspace/logs")).unwrap();
        (resolve_app_paths(Path::new(&root)), root)
    }

    fn write_json_agent_provider(paths: &AppPaths, base_url: &str) {
        let providers = vec![json!({
          "id": "provider-active",
          "cli": "codex",
          "name": "Active Provider",
          "baseUrl": base_url,
          "proxy": "",
          "headers": { "x-provider-header": "provider-value" },
          "enabled": true,
          "runtimeConfig": { "mainModel": "model-active", "syncModelList": true }
        })];
        let models = vec![json!({
          "id": "model-active",
          "providerId": "provider-active",
          "name": "model-active"
        })];
        let profiles = vec![json!({
          "id": "codex",
          "cli": "codex",
          "providerId": "provider-active",
          "model": "model-active"
        })];
        let mut keys = Map::new();
        runtime_provider::set_provider_key(
            &mut keys,
            "provider-active",
            "secret-test-key".to_string(),
        )
        .unwrap();
        provider_store::write_provider_bundle(paths, &providers, &models, &profiles, &keys)
            .unwrap();
    }

    #[test]
    fn assistant_proxy_preserves_tools_streams_and_uses_provider_auth() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            for (cli, protocol, api, base_path, endpoint) in [
                ("codex", "responses", "responses", "/v1", "/v1/responses"),
                ("codex", "chat", "chat", "/v1", "/v1/chat/completions"),
                ("claude", "auto", "messages", "/v1", "/v1/messages"),
                ("codex", "auto", "responses", "/v1", "/v1/responses"),
                ("codex", "auto", "chat", "/v1/chat/completions/", "/v1/chat/completions"),
            ] {
                let (paths, root) = create_json_agent_paths();
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                write_json_agent_provider(&paths, &format!("http://{}{base_path}", listener.local_addr().unwrap()));
                let mut providers = provider_store::read_providers(&paths).unwrap();
                providers[0]["cli"] = json!(cli);
                provider_store::write_provider_bundle(
                    &paths, &providers, &provider_store::read_models(&paths).unwrap(),
                    &provider_store::read_profiles(&paths).unwrap(), &provider_store::read_keys(&paths).unwrap(),
                ).unwrap();
                let (release, wait) = tokio::sync::oneshot::channel::<()>();
                let wait = Arc::new(tokio::sync::Mutex::new(Some(wait)));
                let server = tokio::spawn(async move {
                    let (stream, _) = listener.accept().await.unwrap();
                    http1::Builder::new().serve_connection(TokioIo::new(stream), service_fn(
                        move |request: hyper::Request<hyper::body::Incoming>| {
                            let wait = wait.clone();
                            async move {
                                assert_eq!(request.uri().path(), endpoint);
                                assert_eq!(
                                    request.headers().get(if cli == "claude" { "x-api-key" } else { "authorization" }).unwrap(),
                                    if cli == "claude" { "secret-test-key" } else { "Bearer secret-test-key" },
                                );
                                let bytes = request.into_body().collect().await.unwrap().to_bytes();
                                let body: Value = serde_json::from_slice(&bytes).unwrap();
                                assert_eq!(body["model"], "assistant-model");
                                assert_eq!(body["tools"][0]["name"], "read_app_config");
                                assert_eq!(body["tool_choice"], "auto");
                                assert_eq!(body.get("store"), if cli == "claude" { None } else { Some(&json!(false)) });
                                let wait = wait.lock().await.take().unwrap();
                                let chunks = futures_util::stream::unfold((0, Some(wait)), |(step, wait)| async move {
                                    match step {
                                        0 => Some((Ok::<_, Infallible>(hyper::body::Frame::data(Bytes::from_static(b"data: first\n\n"))), (1, wait))),
                                        1 => {
                                            let _ = wait.unwrap().await;
                                            Some((Ok(hyper::body::Frame::data(Bytes::from_static(b"data: last\n\n"))), (2, None)))
                                        }
                                        _ => None,
                                    }
                                });
                                Ok::<_, Infallible>(Response::builder()
                                    .header("content-type", "text/event-stream").header("connection", "close")
                                    .body(http_body_util::StreamBody::new(chunks)).unwrap())
                            }
                        }
                    )).await.unwrap();
                });
                let settings = crate::core::settings::AssistantSettings {
                    enabled: true,
                    target_id: "provider-active".into(), model: "assistant-model".into(), protocol: protocol.into(),
                    ..Default::default()
                };
                let target = super::prepare_assistant_target(&paths, &json!([]), &settings, &crate::api::local_models::LocalModelService::default()).await.unwrap();
                assert_eq!(target.info["api"], api);
                let proxy = crate::api::llm_proxy::LlmProxy::start_assistant(paths.clone(), target).await.unwrap();
                let client = reqwest::Client::new();
                let url = format!("{}{endpoint}", proxy.base_url.trim_end_matches("/v1"));
                assert_eq!(client.post(&url).json(&json!({})).send().await.unwrap().status(), 401);
                assert_eq!(client.post(format!("{}/wrong", proxy.base_url)).bearer_auth(&proxy.token)
                    .json(&json!({})).send().await.unwrap().status(), 404);
                let mut request = client.post(&url).json(&json!({
                    "model": "ignored", "tools": [{"name": "read_app_config"}], "tool_choice": "auto",
                }));
                request = if cli == "claude" { request.header("x-api-key", &proxy.token) } else { request.bearer_auth(&proxy.token) };
                let mut response = request.send().await.unwrap();
                assert_eq!(response.chunk().await.unwrap().unwrap(), Bytes::from_static(b"data: first\n\n"));
                release.send(()).unwrap();
                assert_eq!(response.bytes().await.unwrap(), Bytes::from_static(b"data: last\n\n"));
                server.await.unwrap();
                assert!(proxy.records.lock().await.is_empty(), "助手不应写入翻译记录");
                drop(proxy);
                std::fs::remove_dir_all(&root).unwrap();
            }
        });
    }

    #[test]
    fn translation_enforces_low_reasoning_without_changing_provider_configuration() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let (paths, root) = create_json_agent_paths();
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            write_json_agent_provider(&paths, &format!("http://{}/v1", listener.local_addr().unwrap()));
            let before = provider_store::read_providers(&paths).unwrap();
            let server = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                http1::Builder::new().serve_connection(TokioIo::new(stream), service_fn(
                    |request: hyper::Request<hyper::body::Incoming>| async move {
                        assert_eq!(request.uri().path(), "/v1/responses");
                        let bytes = request.into_body().collect().await.unwrap().to_bytes();
                        let body: Value = serde_json::from_slice(&bytes).unwrap();
                        assert_eq!(body["reasoning"], json!({ "effort": "low" }));
                        assert_eq!(body["model"], "translation-model");
                        assert_eq!(body["input"], "Hello");
                        assert_eq!(body["tools"], json!([]));
                        assert_eq!(body["tool_choice"], "none");
                        assert_eq!(body["store"], false);
                        Ok::<_, Infallible>(Response::builder()
                            .header("connection", "close")
                            .body(Full::new(Bytes::from_static(b"{}"))).unwrap())
                    }
                )).await.unwrap();
            });
            let settings = crate::core::settings::TranslationAgentSettings {
                enabled: true, source_language: "auto".into(), target_id: "provider-active".into(), model: "translation-model".into(), target_language: "简体中文".into(),
                shortcut: "Ctrl+Alt+T".into(), clipboard_shortcut: "Ctrl+Alt+Shift+T".into(),
            };
            let target = super::prepare_translation_target(&paths, &json!([]), &settings).await.unwrap();
            let response = target.send(json!({
                "model": "other-model", "input": "Hello", "reasoning": { "effort": "high", "mode": "pro", "summary": "auto" },
                "tools": [{"type": "web_search"}], "tool_choice": "auto", "store": true
            })).await.unwrap();
            assert!(response.status().is_success());
            response.bytes().await.unwrap();
            server.await.unwrap();
            assert_eq!(provider_store::read_providers(&paths).unwrap(), before);
            std::fs::remove_dir_all(&root).unwrap();
        });
    }

    #[test]
    fn json_agent_uses_active_provider_and_rejects_out_of_scope_requests() {
        tauri::async_runtime::block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let server = tauri::async_runtime::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                http1::Builder::new()
                    .serve_connection(
                        TokioIo::new(stream),
                        service_fn(
                            |request: hyper::Request<hyper::body::Incoming>| async move {
                                let path = request.uri().path().to_string();
                                let authorization = request
                                    .headers()
                                    .get("authorization")
                                    .and_then(|value| value.to_str().ok())
                                    .unwrap_or_default()
                                    .to_string();
                                let provider_header = request
                                    .headers()
                                    .get("x-provider-header")
                                    .and_then(|value| value.to_str().ok())
                                    .unwrap_or_default()
                                    .to_string();
                                let body = request.into_body().collect().await.unwrap().to_bytes();
                                let payload: Value = serde_json::from_slice(&body).unwrap();
                                let response_body = json!({
                                  "path": path,
                                  "authorization": authorization,
                                  "providerHeader": provider_header,
                                  "model": payload["model"],
                                  "stream": payload["stream"]
                                });
                                Ok::<_, Infallible>(
                                    Response::builder()
                                        .header("content-type", "text/event-stream")
                                        .body(Full::new(Bytes::from(format!(
                                            "data: {}\n\n",
                                            response_body
                                        ))))
                                        .unwrap(),
                                )
                            },
                        ),
                    )
                    .await
                    .unwrap();
            });
            let (paths, root) = create_json_agent_paths();
            write_json_agent_provider(&paths, &format!("http://{}/v1", address));
            let stream_events = Arc::new(StdMutex::new(Vec::<Value>::new()));
            let observed_events = stream_events.clone();
            let emit = move |event| {
                observed_events.lock().unwrap().push(event);
                Ok(())
            };

            let result = request_active_codex_provider_with_emitter(
                &paths,
                json!({
                  "requestId": "request-active",
                  "endpoint": "/responses",
                  "method": "POST",
                  "model": "model-active",
                  "body": {
                    "model": "untrusted-model",
                    "input": "repair json",
                    "stream": true
                  }
                }),
                emit,
            )
            .await
            .unwrap();

            assert_eq!(result["status"], 200);
            assert_eq!(result["streamed"], true);
            let events = stream_events.lock().unwrap();
            assert_eq!(events.len(), 3);
            assert_eq!(events[0]["type"], "start");
            assert_eq!(events[0]["requestId"], "request-active");
            assert_eq!(events[1]["type"], "chunk");
            assert_eq!(events[2]["type"], "done");
            let chunk = BASE64_STANDARD
                .decode(events[1]["data"].as_str().unwrap())
                .unwrap();
            let chunk_text = String::from_utf8(chunk).unwrap();
            let response_body: Value =
                serde_json::from_str(chunk_text.trim().strip_prefix("data: ").unwrap()).unwrap();
            assert_eq!(response_body["path"], "/v1/responses");
            assert_eq!(response_body["authorization"], "Bearer secret-test-key");
            assert_eq!(response_body["providerHeader"], "provider-value");
            assert_eq!(response_body["model"], "model-active");
            assert_eq!(response_body["stream"], true);
            drop(events);

            let model_error = request_active_codex_provider_with_emitter(
                &paths,
                json!({
                  "requestId": "request-model-error",
                  "endpoint": "/responses",
                  "method": "POST",
                  "model": "foreign-model",
                  "body": {}
                }),
                |_| Ok(()),
            )
            .await
            .unwrap_err()
            .to_string();
            assert!(model_error.contains("不属于当前 Codex Provider"));

            let endpoint_error = request_active_codex_provider_with_emitter(
                &paths,
                json!({
                  "requestId": "request-endpoint-error",
                  "endpoint": "/models",
                  "method": "POST",
                  "model": "model-active",
                  "body": {}
                }),
                |_| Ok(()),
            )
            .await
            .unwrap_err()
            .to_string();
            assert!(endpoint_error.contains("仅允许调用 /responses"));
            let usage = runtime_provider::read_provider_key_usage(
                &paths,
                &json!({"providerId": "provider-active", "cli": "codex"}),
            )
            .unwrap();
            let active = usage["activeApiKeyId"].as_str().unwrap();
            assert_eq!(usage["keys"][active]["requestCount"], 1);
            assert_eq!(usage["keys"][active]["successCount"], 1);
            assert!(!usage.to_string().contains("secret-test-key"));

            server.await.unwrap();
            std::fs::remove_dir_all(root).unwrap();
        });
    }

    #[test]
    fn codex_default_catalog_keeps_the_model_chosen_by_the_client() {
        tauri::async_runtime::block_on(async {
            let (paths, root) = create_json_agent_paths();
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            write_json_agent_provider(&paths, &format!("http://{address}/v1"));
            let mut providers = provider_store::read_providers(&paths).unwrap();
            providers[0]["runtimeConfig"] = json!({ "modelList": ["disabled-upstream-model"], "mainModel": "disabled-upstream-model", "syncModelList": false });
            provider_store::write_provider_bundle(
                &paths,
                &providers,
                &provider_store::read_models(&paths).unwrap(),
                &provider_store::read_profiles(&paths).unwrap(),
                &provider_store::read_keys(&paths).unwrap(),
            )
            .unwrap();
            let upstream = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                http1::Builder::new()
                    .serve_connection(
                        TokioIo::new(stream),
                        service_fn(
                            |request: hyper::Request<hyper::body::Incoming>| async move {
                                let body = request.into_body().collect().await.unwrap().to_bytes();
                                assert_eq!(
                                    serde_json::from_slice::<Value>(&body).unwrap()["model"],
                                    "new-official-model"
                                );
                                Ok::<_, Infallible>(
                                    Response::builder()
                                        .header("connection", "close")
                                        .body(Full::new(Bytes::from_static(b"{}")))
                                        .unwrap(),
                                )
                            },
                        ),
                    )
                    .await
                    .unwrap();
            });
            let result = super::forward_request(
                &paths,
                &json!([]),
                "codex",
                &json!({}),
                &hyper::Method::POST,
                &hyper::HeaderMap::new(),
                &json!({ "endpoint": "/responses" }),
                Bytes::from_static(br#"{"model":"new-official-model"}"#),
                "provider-active",
            )
            .await
            .unwrap();
            assert!(result.target.model_aliases.is_empty());
            result.response.bytes().await.unwrap();
            upstream.await.unwrap();
            let config = super::set_codex_model_catalog_config("model_catalog_json = 'old.json'\nmodel_context_window = 1000000\nmodel_auto_compact_token_limit = 900000\n[mcp_servers.demo]\ncommand = 'keep'\n", false);
            assert!(!config.contains("model_catalog_json"));
            assert!(!config.contains("model_context_window"));
            assert!(!config.contains("model_auto_compact_token_limit"));
            assert!(config.contains("[mcp_servers.demo]"));
            std::fs::remove_dir_all(root).unwrap();
        });
    }

    #[test]
    fn proxy_failover_and_mid_request_key_switch_keep_exact_attribution() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let (paths, root) = create_json_agent_paths();
            let upstream_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let upstream_address = upstream_listener.local_addr().unwrap();
            let mut keys = Map::new();
            runtime_provider::set_provider_keys(&mut keys, "first-provider", &[
                json!({"id": "first", "apiKey": "first-secret"}),
                json!({"id": "second", "apiKey": "unused-secret"})
            ], "first".to_string()).unwrap();
            runtime_provider::set_provider_keys(&mut keys, "backup-provider", &[
                json!({"id": "backup", "apiKey": "backup-secret"})
            ], "backup".to_string()).unwrap();
            let providers = ["first-provider", "backup-provider"].map(|id| json!({
                "id": id, "cli": "codex", "name": id, "enabled": true,
                "baseUrl": format!("http://{upstream_address}/v1"), "runtimeConfig": {"mainModel": "test-model"}
            }));
            provider_store::write_provider_bundle(&paths, &providers, &[], &[], &keys).unwrap();
            super::write_proxy_config(&paths, "codex", &json!({
                "enabled": true, "activeProviderId": "first-provider", "failoverProviderIds": ["backup-provider"]
            })).await.unwrap();
            let upstream_paths = paths.clone();
            let upstream = tokio::spawn(async move {
                for index in 0..3 {
                    let (stream, _) = upstream_listener.accept().await.unwrap();
                    let source_paths = upstream_paths.clone();
                    http1::Builder::new().serve_connection(TokioIo::new(stream), service_fn(move |request: hyper::Request<hyper::body::Incoming>| {
                        let source_paths = source_paths.clone();
                        async move {
                            let expected = if index == 0 { "Bearer first-secret" } else { "Bearer backup-secret" };
                            assert_eq!(request.headers()["authorization"], expected);
                            request.into_body().collect().await.unwrap();
                            if index == 0 {
                                let mut keys = provider_store::read_keys(&source_paths).unwrap();
                                keys["first-provider"]["activeKeyId"] = json!("second");
                                provider_store::write_keys(&source_paths, &keys).unwrap();
                            }
                            let body = if index == 1 { "data: {\"type\":\"error\",\"error\":{\"message\":\"private\"}}\n\n" } else { "{\"ok\":true}" };
                            Ok::<_, Infallible>(Response::builder()
                                .status(if index == 0 { 401 } else { 200 })
                                .header("connection", "close")
                                .header("content-type", if index == 1 { "text/event-stream" } else { "application/json" })
                                .body(Full::new(Bytes::from_static(body.as_bytes()))).unwrap())
                        }
                    })).await.unwrap();
                }
            });
            let gateway_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let gateway_address = gateway_listener.local_addr().unwrap();
            let context = super::ProxyContext { paths: paths.clone(), cli_targets: json!([]), cli: "codex".to_string() };
            let gateway = tokio::spawn(async move {
                for _ in 0..2 {
                    let (stream, _) = gateway_listener.accept().await.unwrap();
                    let context = context.clone();
                    http1::Builder::new().serve_connection(TokioIo::new(stream), service_fn(move |request| {
                        super::handle_proxy_request(request, context.clone())
                    })).await.unwrap();
                }
            });
            let client = reqwest::Client::builder().no_proxy().build().unwrap();
            for _ in 0..2 {
                let response = client.post(format!("http://{gateway_address}/v1/responses"))
                    .json(&json!({"model": "test-model"})).send().await.unwrap();
                assert_eq!(response.status(), 200);
                response.bytes().await.unwrap();
            }
            let first = runtime_provider::read_provider_key_usage(&paths, &json!({"providerId": "first-provider"})).unwrap();
            assert_eq!(first["activeApiKeyId"], "second");
            assert_eq!(first["keys"]["first"]["requestCount"], 1);
            assert_eq!(first["keys"]["first"]["lastErrorKind"], "auth");
            assert_eq!(first["keys"]["second"]["requestCount"], 0);
            let backup = runtime_provider::read_provider_key_usage(&paths, &json!({"providerId": "backup-provider"})).unwrap();
            assert_eq!(backup["keys"]["backup"]["requestCount"], 2);
            assert_eq!(backup["keys"]["backup"]["failureCount"], 1);
            assert_eq!(backup["keys"]["backup"]["successCount"], 1);
            assert_eq!(backup["keys"]["backup"]["consecutiveFailures"], 0);
            upstream.await.unwrap();
            gateway.await.unwrap();
            let resolved = root.canonicalize().unwrap();
            assert!(resolved.starts_with(std::env::temp_dir().canonicalize().unwrap()));
            std::fs::remove_dir_all(resolved).unwrap();
        });
    }

    #[test]
    fn proxy_connection_failure_is_counted_for_the_selected_key() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let (paths, root) = create_json_agent_paths();
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let address = listener.local_addr().unwrap();
                let upstream = tokio::spawn(async move {
                    use tokio::io::AsyncReadExt;
                    let (mut stream, _) = listener.accept().await.unwrap();
                    let mut buffer = [0u8; 64];
                    stream.read(&mut buffer).await.unwrap();
                });
                write_json_agent_provider(&paths, &format!("http://{address}/v1"));
                let mut providers = provider_store::read_providers(&paths).unwrap();
                providers[0]["proxy"] = json!(format!("http://{address}"));
                provider_store::write_provider_bundle(
                    &paths,
                    &providers,
                    &provider_store::read_models(&paths).unwrap(),
                    &provider_store::read_profiles(&paths).unwrap(),
                    &provider_store::read_keys(&paths).unwrap(),
                )
                .unwrap();
                assert!(super::forward_request(
                    &paths,
                    &json!([]),
                    "codex",
                    &json!({}),
                    &hyper::Method::POST,
                    &hyper::HeaderMap::new(),
                    &json!({"endpoint": "/responses", "search": ""}),
                    Bytes::from_static(b"{}"),
                    "provider-active"
                )
                .await
                .is_err());
                let usage = runtime_provider::read_provider_key_usage(
                    &paths,
                    &json!({"providerId": "provider-active"}),
                )
                .unwrap();
                let key_id = usage["activeApiKeyId"].as_str().unwrap();
                assert_eq!(usage["keys"][key_id]["requestCount"], 1);
                assert_eq!(usage["keys"][key_id]["failureCount"], 1);
                assert_eq!(usage["keys"][key_id]["lastErrorKind"], "network");
                assert_eq!(usage["keys"][key_id]["inFlightCount"], 0);
                upstream.await.unwrap();
                let resolved = root.canonicalize().unwrap();
                assert!(resolved.starts_with(std::env::temp_dir().canonicalize().unwrap()));
                std::fs::remove_dir_all(resolved).unwrap();
            });
    }
}
