use super::{config, error, hash, http::*, random, ManagerError, Runtime, Uuid};
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use bytes::Bytes;
use http::{header, request::Parts, Method, StatusCode};
use hyper::body::Incoming;
use rusqlite::{params, Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
    time::{Duration, Instant},
};
use url::Url;

pub(super) const RESOURCE_METADATA: &str = "/.well-known/oauth-protected-resource/mcp";
pub(super) const SERVER_METADATA: &str = "/.well-known/oauth-authorization-server";
const SCOPE: &str = "runtime:read";
const OFFLINE_SCOPE: &str = "offline_access";
const SUPPORTED_SCOPES: &[&str] = &[
    "runtime:read", "project:read", "project:write", "job:run",
    "browser:read", "browser:control", "browser:launch",
    "computer:read", "computer:control", "memory:read", "memory:manage",
];
const SUPPORTED_SCOPES_WITH_OFFLINE: &[&str] = &[
    "runtime:read", "project:read", "project:write", "job:run",
    "browser:read", "browser:control", "browser:launch",
    "computer:read", "computer:control", "memory:read", "memory:manage", "offline_access",
];
const DEFAULT_SCOPES: &str = "runtime:read project:read project:write job:run browser:read browser:control browser:launch computer:read computer:control memory:read memory:manage";
const ACCESS_TTL: i64 = 3600;
const GOOGLE_CALLBACK_HOSTS: [&str; 3] = [
    "oauth-redirect.googleusercontent.com",
    "oauth-redirect-sandbox.googleusercontent.com",
    "oauth-redirect-test.googleusercontent.com",
];
type Fields = HashMap<String, String>;

#[derive(Clone, Default)]
pub(super) struct Store {
    data: Durable,
    pending: HashMap<String, Authorization>,
    pairing: Option<([u8; 32], Instant)>,
    binding: Option<Binding>,
}

#[derive(Clone)]
struct Binding {
    file: PathBuf,
    identity: String,
    origin: String,
    generation: String,
}

#[derive(Clone, Default, Deserialize, Serialize, PartialEq)]
struct Durable {
    clients: HashMap<String, Client>,
    codes: HashMap<String, Authorization>,
    grants: Vec<Grant>,
    manual: Option<String>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
struct Client {
    redirect_uris: Vec<String>,
    auth_method: String,
    secret: Option<[u8; 32]>,
    refresh: bool,
    #[serde(default = "legacy_scopes")]
    scopes: String,
    expires: i64,
}

#[derive(Clone)]
pub(super) struct TokenGrant {
    pub client_id: String,
    pub scopes: Vec<String>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
struct Authorization {
    client: String,
    redirect: String,
    #[serde(skip)]
    state: Option<String>,
    challenge: [u8; 32],
    scope: String,
    expires: i64,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
struct Grant {
    client: String,
    access: [u8; 32],
    scope: String,
    expires: i64,
    refresh: Option<([u8; 32], i64)>,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

#[derive(Deserialize)]
struct Registration {
    redirect_uris: Vec<String>,
    response_types: Option<Vec<String>>,
    grant_types: Option<Vec<String>>,
    token_endpoint_auth_method: Option<String>,
    scope: Option<String>,
}

impl Store {
    pub(super) fn restore(
        file: PathBuf,
        named: &config::NamedTunnel,
        revision: u64,
        generation: Uuid,
    ) -> Result<Self, ManagerError> {
        // 解密成功才允许当前 Windows 用户接管该配置的授权记录。
        config::protect(&named.encrypted_token, false)?;
        let mut db = Connection::open(&file)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let origin = named.origin.as_str().to_owned();
        let generation = generation.to_string();
        let blob: Option<Vec<u8>> = tx.query_row(
            "UPDATE gemini SET generation=?1 WHERE id=1 AND revision=?2 AND identity=?3 AND origin=?4 RETURNING oauth",
            params![generation, revision, named.id, origin],
            |row| row.get(0),
        )?;
        let data = if let Some(blob) = blob {
            let bytes = config::protect(&blob, false)?;
            let (identity, issuer, data): (String, String, Durable) =
                serde_json::from_slice(&bytes)?;
            if identity != named.id || issuer != origin {
                return Err(error("Gemini OAuth 授权与当前入口不匹配"));
            }
            data
        } else {
            Durable::default()
        };
        tx.commit()?;
        let mut store = Self {
            data,
            binding: Some(Binding {
                file,
                identity: named.id.clone(),
                origin,
                generation,
            }),
            ..Self::default()
        };
        store.prune();
        Ok(store)
    }

    pub(super) fn owns_entry(&self) -> bool {
        self.entry_ownership().unwrap_or(false)
    }

    pub(super) fn entry_ownership(&self) -> rusqlite::Result<bool> {
        let Some(binding) = &self.binding else {
            return Ok(true);
        };
        Connection::open(&binding.file).and_then(|db| db.query_row(
                "SELECT EXISTS(SELECT 1 FROM gemini WHERE id=1 AND identity=?1 AND origin=?2 AND generation=?3)",
                params![binding.identity, binding.origin, binding.generation], |row| row.get(0),
        ))
    }

    fn persist(&self) -> Result<(), ManagerError> {
        if let Some(binding) = &self.binding {
            let bytes = serde_json::to_vec(&(&binding.identity, &binding.origin, &self.data))?;
            let blob = config::protect(&bytes, true)?;
            if Connection::open(&binding.file)?.execute(
                "UPDATE gemini SET oauth=?1 WHERE id=1 AND identity=?2 AND origin=?3 AND generation=?4",
                params![blob, binding.identity, binding.origin, binding.generation],
            )? != 1 {
                return Err(error("Gemini OAuth 入口配置已变更"));
            }
        }
        Ok(())
    }

    pub(super) fn manual_client(&self) -> Option<Value> {
        let id = self.data.manual.as_ref()?;
        let client = self.data.clients.get(id)?;
        Some(json!({"clientId":id,"redirectUri":client.redirect_uris[0],"scopes":client.scopes}))
    }

    pub(super) fn manage_client(
        &mut self,
        action: &str,
        redirect: Option<&str>,
        expected: Option<&str>,
    ) -> Result<Value, ManagerError> {
        if !self.owns_entry() || self.data.manual.as_deref() != expected {
            return Err(error("Gemini OAuth 客户端已变更，请刷新后重试"));
        }
        let previous = self.clone();
        let result = if action == "revoke-client" {
            Value::Null
        } else {
            let redirect = redirect
                .map(str::trim)
                .filter(|value| allowed_redirect(value))
                .ok_or_else(|| error("请输入 Gemini 显示的完整 Google HTTPS 回调地址"))?;
            if action == "configure-client" {
                if let Some(client) = self.manual_client() {
                    return if client["redirectUri"] == redirect {
                        Ok(client)
                    } else {
                        Err(error("更改回调地址需要替换 OAuth 客户端"))
                    };
                }
            }
            let id = random()?;
            let secret = random()?;
            self.data.clients.insert(
                id.clone(),
                Client {
                    redirect_uris: vec![redirect.to_owned()],
                    auth_method: "client_secret_post".into(),
                    secret: Some(hash(&secret)),
                    refresh: true,
                    scopes: default_scopes(),
                    expires: i64::MAX,
                },
            );
            json!({"clientId":id,"clientSecret":secret,"redirectUri":redirect,"scopes":default_scopes()})
        };
        if let Some(old) = self.data.manual.take() {
            self.data.clients.remove(&old);
            self.pending.retain(|_, auth| auth.client != old);
            self.data.codes.retain(|_, auth| auth.client != old);
            self.data.grants.retain(|grant| grant.client != old);
        }
        self.data.manual = result["clientId"].as_str().map(str::to_owned);
        if let Err(cause) = self.persist() {
            *self = previous;
            return Err(cause);
        }
        Ok(result)
    }

    pub(super) fn issue_pairing_code(&mut self) -> Result<String, ManagerError> {
        let code = random()?;
        self.pairing = Some((hash(&code), Instant::now() + Duration::from_secs(300)));
        Ok(code)
    }

    pub(super) fn token_grant(&self, token: &str) -> Option<TokenGrant> {
        if !self.owns_entry() {
            return None;
        }
        let digest = hash(token);
        let now = now();
        self.data
            .grants
            .iter()
            .find(|grant| {
                grant.access == digest
                    && grant.expires > now
                    && self
                        .data
                        .clients
                        .get(&grant.client)
                        .is_some_and(|client| client.expires > now)
            })
            .map(|grant| TokenGrant {
                client_id: grant.client.clone(),
                scopes: grant.scope.split_ascii_whitespace()
                    .filter(|scope| *scope != OFFLINE_SCOPE)
                    .map(str::to_owned).collect(),
            })
    }

    fn prune(&mut self) {
        let now = now();
        self.data.clients.retain(|_, client| client.expires > now);
        self.pending.retain(|_, request| request.expires > now);
        self.data.codes.retain(|_, request| request.expires > now);
        self.data.grants.retain(|grant| {
            self.data.clients.contains_key(&grant.client)
                && (grant.expires > now || grant.refresh.is_some_and(|(_, expires)| expires > now))
        });
    }
}

// 单域名多设备时 origin 带 /d/<device> 路径：issuer/端点/resource 使用完整 base，
// 但浏览器 Origin 头与 RFC 9728/8414 的 .well-known 路径必须按站点根拼接。
pub(super) fn web_origin(origin: &Url) -> String {
    origin.origin().ascii_serialization()
}

fn base_path(origin: &Url) -> String {
    origin.path().trim_end_matches('/').to_owned()
}

pub(super) fn mcp_url(origin: &Url) -> String {
    format!("{}/mcp", origin.as_str().trim_end_matches('/'))
}

pub(super) fn resource_metadata_url(origin: &Url) -> String {
    format!(
        "{}/.well-known/oauth-protected-resource{}/mcp",
        web_origin(origin),
        base_path(origin)
    )
}

pub(super) fn server_metadata_url(origin: &Url) -> String {
    format!(
        "{}/.well-known/oauth-authorization-server{}",
        web_origin(origin),
        base_path(origin)
    )
}

pub(super) fn metadata(origin: &Url, path: &str, dcr: bool) -> Option<Value> {
    let base = origin.as_str().trim_end_matches('/');
    match path {
        RESOURCE_METADATA | "/.well-known/oauth-protected-resource" => Some(json!({
            "resource":format!("{base}/mcp"),"authorization_servers":[base],
            "bearer_methods_supported":["header"],"scopes_supported":SUPPORTED_SCOPES
        })),
        SERVER_METADATA => {
            let mut document = json!({
            "issuer":base, "authorization_endpoint":format!("{base}/oauth/authorize"),
            "token_endpoint":format!("{base}/oauth/token"),
            "revocation_endpoint":format!("{base}/oauth/revoke"), "response_types_supported":["code"],
            "grant_types_supported":["authorization_code","refresh_token"],
            "token_endpoint_auth_methods_supported":["client_secret_basic","client_secret_post","none"],
            "code_challenge_methods_supported":["S256"],"scopes_supported":SUPPORTED_SCOPES_WITH_OFFLINE,
            "authorization_response_iss_parameter_supported":true
            });
            if dcr {
                document["registration_endpoint"] = json!(format!("{base}/oauth/register"));
            }
            Some(document)
        }
        _ => None,
    }
}

pub(super) fn challenge(origin: &Url, invalid: bool) -> Reply {
    let resource = resource_metadata_url(origin);
    let invalid = if invalid {
        ", error=\"invalid_token\""
    } else {
        ""
    };
    let mut response = empty(StatusCode::UNAUTHORIZED);
    response.headers_mut().insert(
        header::WWW_AUTHENTICATE,
        format!("Bearer resource_metadata=\"{resource}\", scope=\"{DEFAULT_SCOPES}\"{invalid}")
            .parse()
            .unwrap(),
    );
    response
}

pub(super) async fn handle(
    runtime: &Runtime,
    origin: &Url,
    request: &Parts,
    body: Incoming,
) -> Reply {
    let stage = match request.uri.path() {
        RESOURCE_METADATA | "/.well-known/oauth-protected-resource" | SERVER_METADATA => {
            "discovery"
        }
        "/oauth/register" => "registration",
        "/oauth/authorize" => "authorize",
        "/oauth/consent" => "consent",
        "/oauth/token" => "token",
        "/oauth/revoke" => "revocation",
        _ => return empty(StatusCode::NOT_FOUND),
    };
    let response = handle_request(runtime, origin, request, body).await;
    // 回跳页面可能包含授权码，只记录状态和固定标识。重复提交的错误保留在提交阶段。
    let status = Some(response.status().as_u16());
    let detail = response.extensions().get::<&'static str>().copied();
    let mut state = runtime.state.lock().unwrap();
    if stage == "consent" && response.status() == StatusCode::OK {
        state.record(stage, status, None);
        state.record("callback", status, detail);
    } else {
        state.record(stage, status, detail);
    }
    response
}

async fn handle_request(runtime: &Runtime, origin: &Url, request: &Parts, body: Incoming) -> Reply {
    let path = request.uri.path();
    {
        let state = runtime.state.lock().unwrap();
        if request.method == Method::GET {
            if let Some(document) = metadata(origin, path, runtime.dcr && state.admitted()) {
                return json_reply(StatusCode::OK, document);
            }
        }
        if path == "/oauth/register" && !runtime.dcr {
            return empty(StatusCode::NOT_FOUND);
        }
        if !state.ready() || (path == "/oauth/register" && !state.admitted()) {
            return unavailable(StatusCode::SERVICE_UNAVAILABLE);
        }
    }
    let body = match (request.method.clone(), path) {
        (Method::GET, "/oauth/authorize") => {
            Bytes::copy_from_slice(request.uri.query().unwrap_or_default().as_bytes())
        }
        (Method::POST, "/oauth/register" | "/oauth/consent" | "/oauth/token" | "/oauth/revoke") => {
            let expected = if path == "/oauth/register" {
                "application/json"
            } else {
                "application/x-www-form-urlencoded"
            };
            if !media_type(&request.headers, expected) {
                return empty(StatusCode::UNSUPPORTED_MEDIA_TYPE);
            }
            let limit = if path == "/oauth/register" {
                16 * 1024
            } else {
                64 * 1024
            };
            match read_limited_body(body, limit).await {
                Ok(body) => body,
                Err(status) => return empty(status),
            }
        }
        _ => return empty(StatusCode::NOT_FOUND),
    };
    // 读完请求后在同一临界区校验当前入口，消费授权码／刷新令牌与签发一次完成。
    let mut observation = runtime.state.lock().unwrap();
    let mut store = runtime.oauth.lock().unwrap();
    if !observation.ready()
        || (path == "/oauth/register" && !observation.admitted())
        || !store.owns_entry()
    {
        return unavailable(StatusCode::SERVICE_UNAVAILABLE);
    }
    store.prune();
    let previous = store.binding.is_some().then(|| store.clone());
    let response = process(&mut store, origin, request, &body);
    if let Some(previous) = previous {
        if store.data != previous.data && store.persist().is_err() {
            *store = previous;
            return unavailable(StatusCode::SERVICE_UNAVAILABLE);
        }
    }
    if path == "/oauth/token" && response.status() == StatusCode::OK {
        observation.last_authorized = Some(chrono::Utc::now().to_rfc3339());
    }
    response
}

fn process(store: &mut Store, origin: &Url, request: &Parts, body: &[u8]) -> Reply {
    let path = request.uri.path();
    if path == "/oauth/register" {
        return register(store, body);
    }
    let mut fields = Fields::new();
    for (name, value) in url::form_urlencoded::parse(body) {
        if fields
            .insert(name.into_owned(), value.into_owned())
            .is_some()
            || fields.len() > 24
        {
            if path == "/oauth/consent" {
                return consent_error(
                    "invalid_consent_form",
                    "授权表单无效。请返回 Gemini 重新发起连接。",
                );
            }
            return oauth_error("invalid_request");
        }
    }
    let base = origin.as_str().trim_end_matches('/');
    if fields
        .get("resource")
        .is_some_and(|value| value != &format!("{base}/mcp"))
    {
        return oauth_error("invalid_target");
    }
    match path {
        "/oauth/authorize" => authorize(store, &fields, origin),
        "/oauth/consent" => {
            if single(&request.headers, "origin") != Some(web_origin(origin).as_str()) {
                return empty(StatusCode::FORBIDDEN);
            }
            consent(store, &fields, base)
        }
        "/oauth/token" | "/oauth/revoke" => {
            let Some(client_id) = authenticate(store, request, &fields) else {
                let mut response =
                    json_reply(StatusCode::UNAUTHORIZED, json!({"error":"invalid_client"}));
                response.extensions_mut().insert("invalid_client");
                if request.headers.contains_key(header::AUTHORIZATION) {
                    response.headers_mut().insert(
                        header::WWW_AUTHENTICATE,
                        "Basic realm=\"mcp\"".parse().unwrap(),
                    );
                }
                return response;
            };
            if path == "/oauth/revoke" {
                let Some(token) = fields.get("token") else {
                    return oauth_error("invalid_request");
                };
                let digest = hash(token);
                store.data.grants.retain(|grant| {
                    grant.client != client_id
                        || (grant.access != digest
                            && !grant.refresh.is_some_and(|(secret, _)| secret == digest))
                });
                return empty(StatusCode::OK);
            }
            exchange(store, client_id, &fields)
        }
        _ => empty(StatusCode::NOT_FOUND),
    }
}

fn register(store: &mut Store, body: &[u8]) -> Reply {
    let invalid = || oauth_error("invalid_client_metadata");
    let Ok(mut input) = serde_json::from_slice::<Registration>(body) else {
        return invalid();
    };
    if input.redirect_uris.is_empty() || input.redirect_uris.len() > 16 {
        return oauth_error("invalid_redirect_uri");
    }
    let mut seen = std::collections::HashSet::new();
    for uri in &mut input.redirect_uris {
        *uri = uri.trim().to_owned();
    }
    if !input.redirect_uris.iter().all(|uri| allowed_redirect(uri)) {
        return oauth_error("invalid_redirect_uri");
    }
    input.redirect_uris.retain(|uri| seen.insert(uri.clone()));
    let Some(mut scope) = normalize_scope(input.scope.as_deref()) else {
        return invalid();
    };
    if input.response_types.is_some_and(|types| types != ["code"]) {
        return invalid();
    }
    let grants = input
        .grant_types
        .unwrap_or_else(|| vec!["authorization_code".to_string()]);
    if !grants.iter().any(|grant| grant == "authorization_code")
        || grants
            .iter()
            .any(|grant| !matches!(grant.as_str(), "authorization_code" | "refresh_token"))
        || grants.len() > 2
    {
        return invalid();
    }
    let refresh = grants.iter().any(|grant| grant == "refresh_token");
    if scope.split_ascii_whitespace().any(|item| item == OFFLINE_SCOPE) && !refresh {
        return invalid();
    }
    // 声明了 refresh_token 的客户端自动获得 offline_access：Gemini 等 MCP 客户端注册时
    // 往往不传 scope 或漏掉 offline_access，但授权时会请求它。
    if refresh && !scope.split_ascii_whitespace().any(|item| item == OFFLINE_SCOPE) {
        scope.push(' ');
        scope.push_str(OFFLINE_SCOPE);
    }
    let auth_method = input
        .token_endpoint_auth_method
        .unwrap_or_else(|| "client_secret_basic".to_string());
    if !matches!(
        auth_method.as_str(),
        "none" | "client_secret_basic" | "client_secret_post"
    ) {
        return invalid();
    }
    if store.data.clients.len() - usize::from(store.data.manual.is_some()) >= 16 {
        return unavailable(StatusCode::TOO_MANY_REQUESTS);
    }
    let (Ok(id), Ok(secret)) = (random(), random()) else {
        return empty(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let secret = (auth_method != "none").then_some(secret);
    let mut result = json!({
        "client_id":id,"redirect_uris":input.redirect_uris,"token_endpoint_auth_method":auth_method,
        "grant_types":grants,"response_types":["code"],"scope":scope
    });
    if let Some(secret) = &secret {
        result["client_secret"] = json!(secret);
        result["client_secret_expires_at"] =
            json!((chrono::Utc::now() + chrono::Duration::days(30)).timestamp());
    }
    store.data.clients.insert(
        id,
        Client {
            redirect_uris: input.redirect_uris,
            auth_method,
            secret: secret.as_deref().map(hash),
            refresh,
            scopes: scope.clone(),
            expires: now() + 30 * 86400,
        },
    );
    json_reply(StatusCode::CREATED, result)
}

fn allowed_redirect(value: &str) -> bool {
    if value.len() > 1024 || value.bytes().any(|byte| byte.is_ascii_control()) {
        return false;
    }
    let Ok(uri) = Url::parse(value) else {
        return false;
    };
    uri.as_str() == value
        && uri.scheme() == "https"
        && uri.port().is_none()
        && uri.username().is_empty()
        && uri.password().is_none()
        && uri.fragment().is_none()
        && uri
            .host_str()
            .is_some_and(|host| GOOGLE_CALLBACK_HOSTS.contains(&host))
        && ["/r/", "/a/"].iter().any(|prefix| {
            uri.path()
                .strip_prefix(prefix)
                .is_some_and(|path| !path.is_empty())
        })
        && !uri
            .query_pairs()
            .any(|(key, _)| matches!(key.as_ref(), "code" | "state" | "iss" | "error"))
}

fn authorize(store: &mut Store, fields: &Fields, origin: &Url) -> Reply {
    let (Some(id), Some(redirect), Some(challenge)) = (
        fields.get("client_id"),
        fields.get("redirect_uri"),
        fields
            .get("code_challenge")
            .filter(|value| value.len() == 43)
            .and_then(|value| URL_SAFE_NO_PAD.decode(value).ok())
            .and_then(|value| <[u8; 32]>::try_from(value).ok()),
    ) else {
        return oauth_error("invalid_request");
    };
    let Some(client) = store.data.clients.get(id) else {
        return oauth_error("invalid_client");
    };
    let allowed_scopes = client.scopes.clone();
    let refresh_allowed = client.refresh;
    if !client.redirect_uris.contains(redirect) {
        return oauth_error("invalid_redirect_uri");
    }
    if field(fields, "response_type") != "code"
        || field(fields, "code_challenge_method") != "S256"
        || fields
            .get("state")
            .is_some_and(|state| state.is_empty() || state.len() > 2048)
    {
        return oauth_error("invalid_request");
    }
    let Some(scope) = (match fields.get("scope") {
        Some(requested) => normalize_scope(Some(requested)),
        None => normalize_scope(Some(&allowed_scopes)),
    }) else {
        return oauth_error("invalid_scope");
    };
    let wants_offline = scope.split_ascii_whitespace().any(|item| item == OFFLINE_SCOPE);
    let requested = scope
        .split_ascii_whitespace()
        .filter(|item| *item != OFFLINE_SCOPE)
        .collect::<Vec<_>>()
        .join(" ");
    if !scope_is_subset(&requested, &allowed_scopes) {
        return oauth_error("invalid_scope");
    }
    // 兼容既有客户端：注册时可能未声明 refresh_token 或未包含 offline_access，
    // 但 Gemini 授权时会请求 offline_access。这里补授权刷新能力并在授权时持久化。
    if wants_offline && !refresh_allowed {
        if let Some(client) = store.data.clients.get_mut(id) {
            client.refresh = true;
        }
    }
    if store.pending.len() >= 64 {
        return empty(StatusCode::TOO_MANY_REQUESTS);
    }
    let Ok(session) = random() else {
        return empty(StatusCode::INTERNAL_SERVER_ERROR);
    };
    store.pending.insert(
        session.clone(),
        Authorization {
            client: id.clone(),
            redirect: redirect.clone(),
            state: fields.get("state").cloned(),
            challenge,
            scope: scope.clone(),
            expires: now() + 300,
        },
    );
    let consent_action = format!("{}/oauth/consent", base_path(origin));
    let page = include_str!("consent.html")
        .replace("{session}", &session)
        .replace("{scopes}", &escape_html(&scope))
        .replace("{consent_action}", &consent_action);
    let mut response = reply(
        StatusCode::OK,
        "text/html; charset=utf-8",
        Bytes::from(page),
    );
    // 浏览器同源表单需要发送 Origin，跳转 Google 时不携带授权页地址。
    response
        .headers_mut()
        .insert(header::REFERRER_POLICY, "same-origin".parse().unwrap());
    response.headers_mut().insert(header::CONTENT_SECURITY_POLICY,
        "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'".parse().unwrap());
    response
}

fn consent(store: &mut Store, fields: &Fields, issuer: &str) -> Reply {
    let session = field(fields, "session");
    let decision = field(fields, "decision");
    if !matches!(decision, "allow" | "deny") {
        return consent_error(
            "invalid_consent_form",
            "授权表单缺少有效的操作。请返回授权页，点击「授权」或「拒绝」。",
        );
    }
    let Some(pending) = store.pending.get(session) else {
        return consent_error(
            "invalid_consent_session",
            "授权会话已失效或已提交。请返回 Gemini 重新发起连接，再生成一次性授权码。",
        );
    };
    if !store.data.clients.contains_key(&pending.client) {
        return oauth_error("invalid_client");
    }
    if decision == "allow" {
        let candidate = hash(field(fields, "pairing_code"));
        if !store.pairing.is_some_and(|(expected, expires)| {
            expires > Instant::now() && subtle_eq(&expected, &candidate)
        }) {
            let mut response = reply(
                StatusCode::FORBIDDEN,
                "text/plain; charset=utf-8",
                Bytes::from_static(
                    "授权码无效或已过期。请返回授权页，在桌面端重新生成授权码后再提交。".as_bytes(),
                ),
            );
            response.extensions_mut().insert("invalid_pairing_code");
            return response;
        }
        if store.data.codes.len() >= 64 {
            return empty(StatusCode::TOO_MANY_REQUESTS);
        }
    }
    let Ok(code) = random() else {
        return empty(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let mut pending = store.pending.remove(session).unwrap();
    let mut callback = Url::parse(&pending.redirect).unwrap();
    {
        let mut query = callback.query_pairs_mut();
        query.append_pair("iss", issuer);
        if let Some(state) = &pending.state {
            query.append_pair("state", state);
        }
        if decision == "allow" {
            query.append_pair("code", &code);
        } else {
            query.append_pair("error", "access_denied");
        }
    }
    if decision == "allow" {
        store.pairing = None;
        pending.expires = now() + 300;
        store
            .data
            .codes
            .insert(URL_SAFE_NO_PAD.encode(hash(&code)), pending);
    }
    let (message, detail) = if decision == "allow" {
        ("AI Manager 已确认授权。", "callback_page_sent")
    } else {
        ("你已拒绝授权。", "access_denied")
    };
    // 使用普通页面导航返回 Gemini，避免浏览器把跨站回跳继续作为表单提交检查。
    let destination = callback
        .as_str()
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let page = format!(
        r#"<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1"><title>返回 Gemini</title>
<meta http-equiv="refresh" content="0;url={destination}">
<main><p>{message} 正在返回 Gemini。</p>
<p>如果页面没有跳转，请点击 <a href="{destination}" rel="noreferrer">返回 Gemini</a>。</p></main></html>"#
    );
    let mut response = reply(StatusCode::OK, "text/html; charset=utf-8", Bytes::from(page));
    response.headers_mut().insert(header::CONTENT_SECURITY_POLICY,
        "default-src 'none'; form-action 'none'; frame-ancestors 'none'; base-uri 'none'".parse().unwrap());
    response.extensions_mut().insert(detail);
    response
}

fn consent_error(detail: &'static str, message: &'static str) -> Reply {
    let mut response = reply(
        StatusCode::BAD_REQUEST,
        "text/plain; charset=utf-8",
        Bytes::from_static(message.as_bytes()),
    );
    response.extensions_mut().insert(detail);
    response
}

fn authenticate(store: &Store, request: &Parts, fields: &Fields) -> Option<String> {
    let (client_id, secret, method) = if request.headers.contains_key(header::AUTHORIZATION) {
        if fields.contains_key("client_id") || fields.contains_key("client_secret") {
            return None;
        }
        let (scheme, credentials) = single(&request.headers, "authorization")?.split_once(' ')?;
        if !scheme.eq_ignore_ascii_case("Basic") {
            return None;
        }
        let raw = STANDARD.decode(credentials).ok()?;
        let value = std::str::from_utf8(&raw).ok()?;
        // 动态生成的标识和密钥仅含 RFC 3986 非保留字符。
        let (id, secret) = value.split_once(':')?;
        (
            id.to_owned(),
            Some(secret.to_owned()),
            "client_secret_basic",
        )
    } else {
        let secret = fields.get("client_secret").cloned();
        let method = if secret.is_some() {
            "client_secret_post"
        } else {
            "none"
        };
        (fields.get("client_id")?.clone(), secret, method)
    };
    let client = store.data.clients.get(&client_id)?;
    (client.auth_method == method
        && match (&client.secret, secret) {
            (Some(expected), Some(secret)) => subtle_eq(expected, &hash(&secret)),
            (None, None) => true,
            _ => false,
        })
    .then_some(client_id)
}

fn exchange(store: &mut Store, client: String, fields: &Fields) -> Reply {
    enum Previous {
        Code(String),
        Refresh(usize),
    }
    let grant_type = field(fields, "grant_type");
    let (previous, scope) = match grant_type {
        "authorization_code" => {
            let key = URL_SAFE_NO_PAD.encode(hash(field(fields, "code")));
            let verifier = field(fields, "code_verifier");
            let Some(code) = store
                .data
                .codes
                .get(&key)
                .filter(|code| code.client == client)
            else {
                return oauth_error("invalid_grant");
            };
            if !(43..=128).contains(&verifier.len())
                || !verifier
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte))
                || code.redirect != field(fields, "redirect_uri")
                || !subtle_eq(&code.challenge, &hash(verifier))
            {
                store.data.codes.remove(&key);
                return oauth_error("invalid_grant");
            }
            if store.data.grants.len() >= 256 {
                return empty(StatusCode::TOO_MANY_REQUESTS);
            }
            let scope = store.data.codes[&key].scope.clone();
            (Previous::Code(key), scope)
        }
        "refresh_token" => {
            let digest = hash(field(fields, "refresh_token"));
            let Some(index) = store.data.grants.iter().position(|grant| {
                grant.client == client
                    && grant
                        .refresh
                        .is_some_and(|(key, expires)| key == digest && expires > now())
            }) else {
                return oauth_error("invalid_grant");
            };
            let authorized = &store.data.grants[index].scope;
            let scope = if let Some(requested) = fields.get("scope") {
                let Some(scope) = normalize_scope(Some(requested)) else {
                    return oauth_error("invalid_scope");
                };
                if !scope_is_subset(&scope, authorized) {
                    return oauth_error("invalid_scope");
                }
                scope.to_owned()
            } else {
                authorized.clone()
            };
            (Previous::Refresh(index), scope)
        }
        _ => return oauth_error("unsupported_grant_type"),
    };
    let (Ok(access), Ok(refresh)) = (random(), random()) else {
        return empty(StatusCode::INTERNAL_SERVER_ERROR);
    };
    match previous {
        Previous::Code(key) => {
            store.data.codes.remove(&key);
        }
        Previous::Refresh(index) => {
            store.data.grants.swap_remove(index);
        }
    }
    let refresh = store.data.clients[&client].refresh.then_some(refresh);
    let now = now();
    store.data.grants.push(Grant {
        client,
        access: hash(&access),
        scope: scope.clone(),
        expires: now + ACCESS_TTL,
        refresh: refresh
            .as_deref()
            .map(|value| (hash(value), now + 30 * 86400)),
    });
    let mut result =
        json!({"access_token":access,"token_type":"Bearer","expires_in":ACCESS_TTL,"scope":scope});
    if let Some(refresh) = refresh {
        result["refresh_token"] = json!(refresh);
    }
    json_reply(StatusCode::OK, result)
}

fn field<'a>(fields: &'a Fields, name: &str) -> &'a str {
    fields.get(name).map_or("", String::as_str)
}

fn legacy_scopes() -> String {
    SCOPE.to_owned()
}

fn default_scopes() -> String {
    DEFAULT_SCOPES.to_owned()
}

fn normalize_scope(value: Option<&str>) -> Option<String> {
    let mut requested = BTreeSet::new();
    for scope in value.unwrap_or(DEFAULT_SCOPES).split_ascii_whitespace() {
        if scope == OFFLINE_SCOPE || SUPPORTED_SCOPES.contains(&scope) {
            requested.insert(scope);
        } else {
            return None;
        }
    }
    if !requested.iter().any(|scope| *scope != OFFLINE_SCOPE) {
        return None;
    }
    let mut ordered: Vec<String> = SUPPORTED_SCOPES.iter()
        .filter(|scope| requested.contains(**scope))
        .map(|scope| (*scope).to_owned())
        .collect();
    if requested.contains(OFFLINE_SCOPE) {
        ordered.push(OFFLINE_SCOPE.to_owned());
    }
    Some(ordered.join(" "))
}

fn scope_is_subset(requested: &str, authorized: &str) -> bool {
    let allowed: BTreeSet<&str> = authorized.split_ascii_whitespace().collect();
    requested.split_ascii_whitespace().all(|scope| allowed.contains(scope))
}

fn escape_html(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;").replace('\'', "&#39;")
}

fn oauth_error(code: &'static str) -> Reply {
    let mut response = json_reply(StatusCode::BAD_REQUEST, json!({"error":code}));
    response.extensions_mut().insert(code);
    response
}

fn unavailable(status: StatusCode) -> Reply {
    let mut response = json_reply(status, json!({"error":"temporarily_unavailable"}));
    response.extensions_mut().insert("temporarily_unavailable");
    response
}
