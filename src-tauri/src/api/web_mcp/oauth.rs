use super::{hash, http::*, random, ManagerError, Runtime};
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine,
};
use bytes::Bytes;
use http::{header, request::Parts, Method, StatusCode};
use hyper::body::Incoming;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use url::Url;

pub(super) const RESOURCE_METADATA: &str = "/.well-known/oauth-protected-resource/mcp";
pub(super) const SERVER_METADATA: &str = "/.well-known/oauth-authorization-server";
const SCOPE: &str = "runtime:read";
const OFFLINE_SCOPE: &str = "offline_access";
const ACCESS_TTL: u64 = 3600;
type Fields = HashMap<String, String>;

#[derive(Default)]
pub(super) struct Store {
    clients: HashMap<String, Client>,
    pending: HashMap<String, Authorization>,
    codes: HashMap<[u8; 32], Authorization>,
    grants: Vec<Grant>,
    pairing: Option<([u8; 32], Instant)>,
}

struct Client {
    redirect_uris: Vec<String>,
    auth_method: String,
    secret: Option<[u8; 32]>,
    refresh: bool,
    expires: Instant,
}

struct Authorization {
    client: String,
    redirect: String,
    state: Option<String>,
    challenge: [u8; 32],
    scope: &'static str,
    expires: Instant,
}

struct Grant {
    client: String,
    access: [u8; 32],
    scope: &'static str,
    expires: Instant,
    refresh: Option<([u8; 32], Instant)>,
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
    pub(super) fn issue_pairing_code(&mut self) -> Result<String, ManagerError> {
        let code = random()?;
        self.pairing = Some((hash(&code), Instant::now() + Duration::from_secs(300)));
        Ok(code)
    }

    pub(super) fn client_id(&self, token: &str) -> Option<String> {
        let digest = hash(token);
        let now = Instant::now();
        self.grants.iter().find(|grant| {
            grant.access == digest
                && grant.expires > now
                && self
                    .clients
                    .get(&grant.client)
                    .is_some_and(|client| client.expires > now)
        }).map(|grant| grant.client.clone())
    }

    fn prune(&mut self) {
        let now = Instant::now();
        self.clients.retain(|_, client| client.expires > now);
        self.pending.retain(|_, request| request.expires > now);
        self.codes.retain(|_, request| request.expires > now);
        self.grants.retain(|grant| {
            self.clients.contains_key(&grant.client)
                && (grant.expires > now || grant.refresh.is_some_and(|(_, expires)| expires > now))
        });
    }
}

pub(super) fn metadata(origin: &Url, path: &str) -> Option<Value> {
    let base = origin.as_str().trim_end_matches('/');
    match path {
        RESOURCE_METADATA | "/.well-known/oauth-protected-resource" => Some(json!({
            "resource":format!("{base}/mcp"),"authorization_servers":[base],
            "bearer_methods_supported":["header"],"scopes_supported":[SCOPE]
        })),
        SERVER_METADATA => Some(json!({
            "issuer":base, "authorization_endpoint":format!("{base}/oauth/authorize"),
            "token_endpoint":format!("{base}/oauth/token"),"registration_endpoint":format!("{base}/oauth/register"),
            "revocation_endpoint":format!("{base}/oauth/revoke"), "response_types_supported":["code"],
            "grant_types_supported":["authorization_code","refresh_token"],
            "token_endpoint_auth_methods_supported":["client_secret_basic","client_secret_post","none"],
            "code_challenge_methods_supported":["S256"],"scopes_supported":[SCOPE,OFFLINE_SCOPE],
            "authorization_response_iss_parameter_supported":true
        })),
        _ => None,
    }
}

pub(super) fn challenge(origin: &Url, invalid: bool) -> Reply {
    let resource = origin.join(RESOURCE_METADATA).unwrap();
    let invalid = if invalid {
        ", error=\"invalid_token\""
    } else {
        ""
    };
    let mut response = empty(StatusCode::UNAUTHORIZED);
    response.headers_mut().insert(
        header::WWW_AUTHENTICATE,
        format!("Bearer resource_metadata=\"{resource}\", scope=\"{SCOPE}\"{invalid}")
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
    let path = request.uri.path();
    if request.method == Method::GET {
        if let Some(document) = metadata(origin, path) {
            return json_reply(StatusCode::OK, document);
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
            match read_body(body).await {
                Ok(body) => body,
                Err(status) => return empty(status),
            }
        }
        _ => return empty(StatusCode::NOT_FOUND),
    };
    // 读完请求后在同一临界区校验当前入口，消费授权码／刷新令牌与签发一次完成。
    let mut observation = runtime.state.lock().unwrap();
    if !observation.ready() {
        return empty(StatusCode::SERVICE_UNAVAILABLE);
    }
    let mut store = runtime.oauth.lock().unwrap();
    store.prune();
    if path == "/oauth/register" {
        return register(&mut store, &body);
    }
    let mut fields = Fields::new();
    for (name, value) in url::form_urlencoded::parse(&body) {
        if fields
            .insert(name.into_owned(), value.into_owned())
            .is_some()
            || fields.len() > 24
        {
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
        "/oauth/authorize" => authorize(&mut store, &fields),
        "/oauth/consent" => {
            if single(&request.headers, "origin") != Some(base) {
                return empty(StatusCode::FORBIDDEN);
            }
            consent(&mut store, &fields, base)
        }
        "/oauth/token" | "/oauth/revoke" => {
            let Some(client_id) = authenticate(&store, request, &fields) else {
                let mut response =
                    json_reply(StatusCode::UNAUTHORIZED, json!({"error":"invalid_client"}));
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
                store.grants.retain(|grant| {
                    grant.client != client_id
                        || (grant.access != digest
                            && !grant.refresh.is_some_and(|(secret, _)| secret == digest))
                });
                return empty(StatusCode::OK);
            }
            let response = exchange(&mut store, client_id, &fields);
            if response.status() == StatusCode::OK {
                observation.last_authorized = Some(chrono::Utc::now().to_rfc3339());
            }
            response
        }
        _ => empty(StatusCode::NOT_FOUND),
    }
}

fn register(store: &mut Store, body: &[u8]) -> Reply {
    let invalid = || oauth_error("invalid_client_metadata");
    let Ok(input) = serde_json::from_slice::<Registration>(body) else {
        return invalid();
    };
    if input.redirect_uris.is_empty()
        || input.redirect_uris.len() > 8
        || !input.redirect_uris.iter().all(|uri| allowed_redirect(uri))
    {
        return oauth_error("invalid_redirect_uri");
    }
    let Some(scope) = normalize_scope(input.scope.as_deref()) else {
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
    if scope != SCOPE && !refresh {
        return invalid();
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
    if store.clients.len() >= 128 {
        return empty(StatusCode::TOO_MANY_REQUESTS);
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
    store.clients.insert(
        id,
        Client {
            redirect_uris: input.redirect_uris,
            auth_method,
            secret: secret.as_deref().map(hash),
            refresh,
            expires: Instant::now() + Duration::from_secs(30 * 86400),
        },
    );
    json_reply(StatusCode::CREATED, result)
}

fn allowed_redirect(value: &str) -> bool {
    if value.len() > 1024 {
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
        && uri.host_str() == Some("oauth-redirect.googleusercontent.com")
        && uri.path() != "/"
        && !uri
            .query_pairs()
            .any(|(key, _)| matches!(key.as_ref(), "code" | "state" | "iss" | "error"))
}

fn authorize(store: &mut Store, fields: &Fields) -> Reply {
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
    let Some(client) = store.clients.get(id) else {
        return oauth_error("invalid_client");
    };
    if !client.redirect_uris.contains(redirect)
        || field(fields, "response_type") != "code"
        || field(fields, "code_challenge_method") != "S256"
        || fields
            .get("state")
            .is_some_and(|state| state.is_empty() || state.len() > 2048)
    {
        return oauth_error("invalid_request");
    }
    let Some(scope) = normalize_scope(fields.get("scope").map(String::as_str)) else {
        return oauth_error("invalid_scope");
    };
    if scope != SCOPE && !client.refresh {
        return oauth_error("invalid_scope");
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
            scope,
            expires: Instant::now() + Duration::from_secs(300),
        },
    );
    let page = format!(
        r#"<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1"><title>授权 Gemini 连接 AI Manager</title>
<style>body{{font:16px/1.6 system-ui,sans-serif;margin:10vh auto;padding:0 24px;max-width:34rem;color:#14243d;background:#f5f7fa}}main{{padding:24px;background:white;border:1px solid #d5deec;border-radius:14px}}label,input{{display:block}}input{{box-sizing:border-box;width:100%;margin:8px 0 16px;padding:8px;font:inherit}}button{{padding:7px 14px;margin-right:8px;font:inherit}}</style>
<main><h1>授权 Gemini 连接 AI Manager</h1><p>Gemini 可以读取 MCP 服务状态，以及桌面端授予 Gemini 的项目目录。项目范围可在桌面端查看和撤销。</p>
<form method="post" action="/oauth/consent"><input type="hidden" name="session" value="{session}">
<label>从 AI Manager 工具箱生成一次性授权码<input type="password" name="pairing_code" autocomplete="off" maxlength="43" required></label>
<button name="decision" value="allow">授权</button><button name="decision" value="deny" formnovalidate>拒绝</button></form></main></html>"#
    );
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
        "default-src 'none'; style-src 'unsafe-inline'; form-action 'self' https://oauth-redirect.googleusercontent.com; frame-ancestors 'none'; base-uri 'none'".parse().unwrap());
    response
}

fn consent(store: &mut Store, fields: &Fields, issuer: &str) -> Reply {
    let session = field(fields, "session");
    let decision = field(fields, "decision");
    if !matches!(decision, "allow" | "deny") {
        return oauth_error("invalid_request");
    }
    let Some(pending) = store.pending.get(session) else {
        return oauth_error("invalid_request");
    };
    if !store.clients.contains_key(&pending.client) {
        return oauth_error("invalid_client");
    }
    if decision == "allow" {
        let candidate = hash(field(fields, "pairing_code"));
        if !store.pairing.is_some_and(|(expected, expires)| {
            expires > Instant::now() && subtle_eq(&expected, &candidate)
        }) {
            return reply(
                StatusCode::FORBIDDEN,
                "text/plain; charset=utf-8",
                Bytes::from_static(
                    "授权码无效或已过期。请返回授权页，在桌面端重新生成授权码后再提交。".as_bytes(),
                ),
            );
        }
        if store.codes.len() >= 64 {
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
        pending.expires = Instant::now() + Duration::from_secs(300);
        store.codes.insert(hash(&code), pending);
    }
    let mut response = empty(StatusCode::SEE_OTHER);
    response
        .headers_mut()
        .insert(header::LOCATION, callback.as_str().parse().unwrap());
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
    let client = store.clients.get(&client_id)?;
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
        Code([u8; 32]),
        Refresh(usize),
    }
    let grant_type = field(fields, "grant_type");
    let (previous, scope) = match grant_type {
        "authorization_code" => {
            let key = hash(field(fields, "code"));
            let verifier = field(fields, "code_verifier");
            if !(43..=128).contains(&verifier.len())
                || !verifier
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte))
                || !store.codes.get(&key).is_some_and(|code| {
                    code.client == client
                        && code.redirect == field(fields, "redirect_uri")
                        && subtle_eq(&code.challenge, &hash(verifier))
                })
            {
                return oauth_error("invalid_grant");
            }
            if store.grants.len() >= 256 {
                return empty(StatusCode::TOO_MANY_REQUESTS);
            }
            (Previous::Code(key), store.codes[&key].scope)
        }
        "refresh_token" => {
            let digest = hash(field(fields, "refresh_token"));
            let Some(index) = store.grants.iter().position(|grant| {
                grant.client == client
                    && grant
                        .refresh
                        .is_some_and(|(key, expires)| key == digest && expires > Instant::now())
            }) else {
                return oauth_error("invalid_grant");
            };
            let authorized = store.grants[index].scope;
            let scope = if let Some(requested) = fields.get("scope") {
                let Some(scope) = normalize_scope(Some(requested)) else {
                    return oauth_error("invalid_scope");
                };
                if scope != SCOPE && scope != authorized {
                    return oauth_error("invalid_scope");
                }
                scope
            } else {
                authorized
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
            store.codes.remove(&key);
        }
        Previous::Refresh(index) => {
            store.grants.swap_remove(index);
        }
    }
    let refresh = store.clients[&client].refresh.then_some(refresh);
    let now = Instant::now();
    store.grants.push(Grant {
        client,
        access: hash(&access),
        scope,
        expires: now + Duration::from_secs(ACCESS_TTL),
        refresh: refresh
            .as_deref()
            .map(|value| (hash(value), now + Duration::from_secs(30 * 86400))),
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

fn normalize_scope(value: Option<&str>) -> Option<&'static str> {
    let mut read = false;
    let mut offline = false;
    for scope in value.unwrap_or(SCOPE).split_ascii_whitespace() {
        match scope {
            SCOPE => read = true,
            OFFLINE_SCOPE => offline = true,
            _ => return None,
        }
    }
    if !read {
        return None;
    }
    Some(if offline {
        "runtime:read offline_access"
    } else {
        SCOPE
    })
}

fn oauth_error(code: &str) -> Reply {
    json_reply(StatusCode::BAD_REQUEST, json!({"error":code}))
}
