use super::{apps, hash, oauth, workspace, Ingress, Runtime};
use base64::{engine::general_purpose::STANDARD, Engine};
use bytes::Bytes;
use http::{header, HeaderMap, Method, StatusCode};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{body::Incoming, Request, Response};
use serde_json::{json, Value};
use std::{
    io,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};
use tokio::sync::mpsc;

pub(super) enum ReplyBody {
    Full(Full<Bytes>),
    Stream(mpsc::Receiver<Result<Bytes, io::Error>>),
}

impl ReplyBody {
    pub(super) fn full(bytes: Bytes) -> Self {
        Self::Full(Full::new(bytes))
    }

    pub(super) fn stream(rx: mpsc::Receiver<Result<Bytes, io::Error>>) -> Self {
        Self::Stream(rx)
    }
}

impl hyper::body::Body for ReplyBody {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<hyper::body::Frame<Self::Data>, Self::Error>>> {
        match self.get_mut() {
            Self::Full(full) => match Pin::new(full).poll_frame(cx) {
                Poll::Pending => Poll::Pending,
                Poll::Ready(Some(Ok(frame))) => Poll::Ready(Some(Ok(frame))),
                Poll::Ready(Some(Err(never))) => match never {},
                Poll::Ready(None) => Poll::Ready(None),
            },
            Self::Stream(rx) => match rx.poll_recv(cx) {
                Poll::Pending => Poll::Pending,
                Poll::Ready(Some(Ok(bytes))) => Poll::Ready(Some(Ok(hyper::body::Frame::data(bytes)))),
                Poll::Ready(Some(Err(err))) => Poll::Ready(Some(Err(err))),
                Poll::Ready(None) => Poll::Ready(None),
            },
        }
    }

    fn is_end_stream(&self) -> bool {
        match self {
            Self::Full(full) => full.is_end_stream(),
            Self::Stream(_) => false,
        }
    }

    fn size_hint(&self) -> hyper::body::SizeHint {
        match self {
            Self::Full(full) => full.size_hint(),
            Self::Stream(_) => hyper::body::SizeHint::default(),
        }
    }
}

pub(super) type Reply = Response<ReplyBody>;
pub(super) const PROBE: &str = "/.well-known/ai-manager-connection";
const LEGACY: &str = "2025-11-25";
const MODERN: &str = "2026-07-28";
const VERSIONS: [&str; 3] = ["2025-06-18", LEGACY, MODERN];

pub(super) async fn handle(request: Request<Incoming>, runtime: Arc<Runtime>) -> Reply {
    let (request, body) = request.into_parts();
    let path = request.uri.path();
    let headers = &request.headers;
    let public = match &runtime.ingress {
        Ingress::Private {
            credential, host, ..
        } => {
            if single(headers, "host") != Some(host) || headers.contains_key("origin") {
                return empty(StatusCode::FORBIDDEN);
            }
            if path != "/mcp" {
                return empty(StatusCode::NOT_FOUND);
            }
            let valid = single(headers, "x-ai-manager-local-key").is_some_and(|token| {
                token.len() == 43 && subtle_eq(&hash(credential), &hash(token))
            });
            if !valid {
                return empty(StatusCode::UNAUTHORIZED);
            }
            None
        }
        Ingress::Public | Ingress::Named(_) | Ingress::Pages(_) => {
            let state = runtime.state.lock().unwrap();
            let Some(origin) = &state.origin else {
                return empty(StatusCode::SERVICE_UNAVAILABLE);
            };
            let web_origin = origin.origin().ascii_serialization();
            if single(headers, "host") != origin.host_str()
                || (headers.contains_key("origin")
                    && single(headers, "origin") != Some(web_origin.as_str()))
            {
                return empty(StatusCode::FORBIDDEN);
            }
            if path == PROBE && request.method == Method::GET {
                return json_reply(
                    StatusCode::OK,
                    json!({"generation":runtime.generation,"nonce":runtime.nonce}),
                );
            }
            if path == "/mcp" && !state.ready() {
                if state.admitted()
                    && request.method == Method::GET
                    && !headers.contains_key(header::AUTHORIZATION)
                {
                    return oauth::challenge(origin, false);
                }
                return empty(StatusCode::SERVICE_UNAVAILABLE);
            }
            Some(origin.clone())
        }
    };
    if let Some(origin) = &public {
        if path != "/mcp" {
            return oauth::handle(&runtime, origin, &request, body).await;
        }
        let Some(token) = bearer(headers).filter(|value| value.len() == 43) else {
            return oauth::challenge(origin, false);
        };
        let Some(_grant) = runtime.oauth.lock().unwrap().token_grant(token) else {
            runtime
                .state
                .lock()
                .unwrap()
                .record("bearer", Some(401), Some("invalid_token"));
            return oauth::challenge(origin, true);
        };
    }
    if public.is_some() {
        runtime
            .state
            .lock()
            .unwrap()
            .record("bearer", None, Some("token_accepted"));
    }
    if request.method != Method::POST {
        let mut response = empty(StatusCode::METHOD_NOT_ALLOWED);
        response
            .headers_mut()
            .insert(header::ALLOW, "POST".parse().unwrap());
        return response;
    }
    if !media_type(headers, "application/json") {
        return empty(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    // Streamable HTTP 可用普通 JSON 响应，Quick Tunnel 无需传递 SSE。
    if !headers
        .get_all(header::ACCEPT)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|value| {
            value.split(';').next().is_some_and(|value| {
                matches!(value.trim(), "application/json" | "application/*" | "*/*")
            })
        })
    {
        return empty(StatusCode::NOT_ACCEPTABLE);
    }
    let message = match read_body(body).await {
        Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
            Ok(message) => message,
            Err(_) => {
                return rpc_error(StatusCode::BAD_REQUEST, &Value::Null, -32700, "Parse error")
            }
        },
        Err(status) => return empty(status),
    };
    if message["method"] != "tools/call" {
        return authenticated_rpc(&runtime, public.as_ref(), headers, message);
    }
    tokio::task::spawn_blocking(move || {
        authenticated_rpc(&runtime, public.as_ref(), &request.headers, message)
    })
    .await
    .unwrap_or_else(|_| empty(StatusCode::INTERNAL_SERVER_ERROR))
}

fn authenticated_rpc(
    runtime: &Runtime,
    public: Option<&url::Url>,
    headers: &HeaderMap,
    message: Value,
) -> Reply {
    let client = if let Some(origin) = public {
        if !runtime.state.lock().unwrap().ready() {
            return empty(StatusCode::SERVICE_UNAVAILABLE);
        }
        let grant =
            bearer(headers).and_then(|token| runtime.oauth.lock().unwrap().token_grant(token));
        if grant.is_none() {
            runtime
                .state
                .lock()
                .unwrap()
                .record("bearer", Some(401), Some("invalid_token"));
            return oauth::challenge(origin, true);
        }
        runtime
            .state
            .lock()
            .unwrap()
            .record("bearer", None, Some("token_accepted"));
        grant
    } else {
        None
    };
    rpc(runtime, client.as_ref(), headers, message)
}

pub(super) fn subtle_eq(left: &[u8; 32], right: &[u8; 32]) -> bool {
    let difference = left
        .iter()
        .zip(right)
        .fold(0u8, |difference, (a, b)| difference | (a ^ b));
    std::hint::black_box(difference) == 0
}

fn rpc(runtime: &Runtime, auth: Option<&oauth::TokenGrant>, headers: &HeaderMap, message: Value) -> Reply {
    let id = message.get("id").unwrap_or(&Value::Null);
    let Some(method) = message["method"]
        .as_str()
        .filter(|_| message["jsonrpc"] == "2.0")
    else {
        return rpc_error(
            StatusCode::BAD_REQUEST,
            &Value::Null,
            -32600,
            "Invalid Request",
        );
    };
    if message.get("id").is_some() && !(id.is_string() || id.is_i64() || id.is_u64()) {
        return rpc_error(
            StatusCode::BAD_REQUEST,
            &Value::Null,
            -32600,
            "Invalid Request",
        );
    }
    let params = &message["params"];
    let version = single(headers, "mcp-protocol-version");
    if headers.contains_key("mcp-protocol-version") && version.is_none() {
        return empty(StatusCode::BAD_REQUEST);
    }
    let meta = &params["_meta"];
    let body_version = meta["io.modelcontextprotocol/protocolVersion"].as_str();
    let modern = version == Some(MODERN)
        || headers.contains_key("mcp-method")
        || body_version.is_some()
        || method == "server/discover";
    if modern {
        if version.is_none()
            || version != body_version
            || single(headers, "mcp-method") != Some(method)
        {
            return rpc_error(StatusCode::BAD_REQUEST, id, -32020, "Header mismatch");
        }
        if version != Some(MODERN) {
            return json_reply(
                StatusCode::BAD_REQUEST,
                json!({"jsonrpc":"2.0","id":id,"error":{
                "code":-32022,"message":"Unsupported protocol version","data":{"supportedVersions":[MODERN]}
                }}),
            );
        }
        let name = match method {
            "tools/call" | "prompts/get" => params["name"].as_str(),
            "resources/read" => params["uri"].as_str(),
            _ => None,
        };
        if let Some(name) = name {
            let matching = single(headers, "mcp-name").is_some_and(|value| {
                if let Some(encoded) = value
                    .strip_prefix("=?base64?")
                    .and_then(|value| value.strip_suffix("?="))
                {
                    return STANDARD
                        .decode(encoded)
                        .is_ok_and(|decoded| decoded == name.as_bytes());
                }
                value == name
            });
            if !matching {
                return rpc_error(StatusCode::BAD_REQUEST, id, -32020, "Header mismatch");
            }
        }
    } else if version.is_some_and(|value| !VERSIONS.contains(&value)) {
        return empty(StatusCode::BAD_REQUEST);
    }
    if id.is_null() {
        return empty(StatusCode::ACCEPTED);
    }

    let server =
        json!({"name":"ai-manager","title":"AI Manager","version":env!("CARGO_PKG_VERSION")});
    let mut result = match method {
        "initialize" if !modern => {
            let Some(requested) = params["protocolVersion"].as_str() else {
                return rpc_error(StatusCode::OK, id, -32602, "Invalid params");
            };
            let selected = if VERSIONS.contains(&requested) && requested != MODERN {
                requested
            } else {
                LEGACY
            };
            json!({"protocolVersion":selected,"capabilities":{"tools":{"listChanged":false},"resources":{"subscribe":false,"listChanged":false}},"serverInfo":server})
        }
        "server/discover" if modern => json!({
            "supportedVersions":[MODERN],
            "capabilities":{"tools":{"listChanged":false},"resources":{"subscribe":false,"listChanged":false}}
        }),
        "ping" => json!({}),
        "tools/list" => workspace::definitions(auth.map(|grant| grant.scopes.as_slice())),
        "resources/list" => apps::list_resources(),
        "resources/read" => match params["uri"].as_str().and_then(apps::read_resource) {
            Some(value) => value,
            None => return rpc_error(StatusCode::OK, id, -32602, "Resource not found"),
        },
        "tools/call" => workspace::call(
            runtime,
            auth,
            params["name"].as_str(),
            params.get("arguments"),
        ),
        _ => return rpc_error(StatusCode::OK, id, -32601, "Method not found"),
    };
    if modern {
        result["resultType"] = json!("complete");
        result["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion":MODERN,
            "io.modelcontextprotocol/serverInfo":server
        });
    }
    json_reply(
        StatusCode::OK,
        json!({"jsonrpc":"2.0","id":id,"result":result}),
    )
}

fn rpc_error(status: StatusCode, id: &Value, code: i32, message: &str) -> Reply {
    json_reply(
        status,
        json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}}),
    )
}

pub(super) fn single<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let first = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(first)
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    let (scheme, token) = single(headers, "authorization")?.split_once(' ')?;
    scheme.eq_ignore_ascii_case("Bearer").then_some(token)
}

pub(super) fn media_type(headers: &HeaderMap, expected: &str) -> bool {
    single(headers, "content-type")
        .and_then(|value| value.split(';').next())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case(expected))
}

pub(super) async fn read_body(body: Incoming) -> Result<Bytes, StatusCode> {
    // Supports the largest bounded batch edit payload plus JSON framing.
    read_limited_body(body, 20 * 1024 * 1024).await
}

pub(super) async fn read_limited_body(body: Incoming, limit: usize) -> Result<Bytes, StatusCode> {
    Limited::new(body, limit)
        .collect()
        .await
        .map(|body| body.to_bytes())
        .map_err(|error| {
            if error.is::<http_body_util::LengthLimitError>() {
                StatusCode::PAYLOAD_TOO_LARGE
            } else {
                StatusCode::BAD_REQUEST
            }
        })
}

pub(super) fn empty(status: StatusCode) -> Reply {
    reply(status, "text/plain; charset=utf-8", Bytes::new())
}

pub(super) fn json_reply(status: StatusCode, value: Value) -> Reply {
    reply(status, "application/json", Bytes::from(value.to_string()))
}

pub(super) fn reply(status: StatusCode, content_type: &'static str, body: Bytes) -> Reply {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-content-type-options", "nosniff")
        .header("referrer-policy", "no-referrer")
        .body(ReplyBody::full(body))
        .unwrap()
}
