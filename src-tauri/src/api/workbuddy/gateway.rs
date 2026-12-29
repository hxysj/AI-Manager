use super::acp;
use crate::api::{
    agy::acp::{format_sse, AcpEvent, AcpResponsesMapper},
    google_session,
};
use crate::core::{
    database, error::ManagerError, paths::AppPaths, service_provider_store as store,
};
use bytes::Bytes;
use http_body_util::{combinators::UnsyncBoxBody, BodyExt, Full, StreamBody};
use hyper::{
    body::{Frame, Incoming},
    server::conn::http1,
    service::service_fn,
    Method, Request, Response, StatusCode,
};
use hyper_util::rt::TokioIo;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    convert::Infallible,
    sync::{Arc, OnceLock},
};
use tokio::{
    net::TcpListener,
    sync::{mpsc, Mutex},
    task::{JoinHandle, JoinSet},
};
use tokio_util::sync::CancellationToken;

type Body = UnsyncBoxBody<Bytes, Infallible>;
static SERVERS: OnceLock<Mutex<HashMap<String, JoinHandle<()>>>> = OnceLock::new();

fn server_key(paths: &AppPaths, provider_id: &str) -> String {
    format!("{}:{provider_id}", paths.storage_files.database)
}

pub(crate) async fn ensure_started(
    paths: &AppPaths,
    provider_id: &str,
) -> Result<u16, ManagerError> {
    let port = {
        let c = database::open(paths)?;
        let row = store::workbuddy_provider_row(&c, provider_id)?;
        if row["enabled"] != 1 {
            return Err(ManagerError::System("WorkBuddy ACP 服务商已禁用".into()));
        }
        store::workbuddy_gateway_port(&c, provider_id)?
    };

    let key = server_key(paths, provider_id);
    let mut servers = SERVERS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .await;
    if servers.get(&key).is_some_and(|task| !task.is_finished()) {
        return Ok(port);
    }

    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))
        .await
        .map_err(|err| {
            ManagerError::System(format!(
                "WorkBuddy 本地转发端口 {port} 无法启动：{err}"
            ))
        })?;
    let paths = Arc::new(paths.clone());
    let id = Arc::new(provider_id.to_string());
    servers.insert(
        key,
        tokio::spawn(async move {
            let cancel = CancellationToken::new();
            let _guard = cancel.clone().drop_guard();
            let mut connections = JoinSet::new();
            while let Ok((stream, _)) = listener.accept().await {
                while connections.try_join_next().is_some() {}
                let paths = paths.clone();
                let id = id.clone();
                let cancel = cancel.clone();
                connections.spawn(async move {
                    let _ = http1::Builder::new()
                        .serve_connection(
                            TokioIo::new(stream),
                            service_fn(move |request| {
                                let paths = paths.clone();
                                let id = id.clone();
                                let cancel = cancel.clone();
                                async move {
                                    Ok::<_, Infallible>(handle(request, &paths, &id, cancel).await)
                                }
                            }),
                        )
                        .await;
                });
            }
        }),
    );
    Ok(port)
}

pub(crate) async fn stop(paths: &AppPaths, provider_id: &str) {
    if let Some(task) = SERVERS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .await
        .remove(&server_key(paths, provider_id))
    {
        task.abort();
        let _ = task.await;
    }
}

fn json_reply(status: StatusCode, value: Value) -> Response<Body> {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from(value.to_string())).boxed_unsync())
        .unwrap()
}

fn failure(status: StatusCode, message: &str) -> Response<Body> {
    json_reply(
        status,
        json!({ "error": { "type": "workbuddy_acp_error", "message": message } }),
    )
}

async fn handle(
    request: Request<Incoming>,
    paths: &AppPaths,
    provider_id: &str,
    cancel: CancellationToken,
) -> Response<Body> {
    let key = match database::open(paths).and_then(|c| store::workbuddy_local_key(&c, provider_id))
    {
        Ok(k) if !k.is_empty() => k,
        _ => return failure(StatusCode::UNAUTHORIZED, "WorkBuddy 本地转发凭据不存在"),
    };
    if request
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        != Some(&format!("Bearer {key}"))
    {
        return failure(StatusCode::UNAUTHORIZED, "WorkBuddy 本地转发凭据无效");
    }
    if request.headers().contains_key("origin") {
        return failure(StatusCode::FORBIDDEN, "本地转发不接受浏览器跨域请求");
    }

    let path = request.uri().path();
    if request.method() == Method::GET && path == "/v1/models" {
        let models = database::open(paths)
            .and_then(|c| {
                store::query(
                    &c,
                    "SELECT upstream_model_id AS id FROM service_provider_model_catalog
                     WHERE provider_id=?1 AND enabled=1 ORDER BY created_at,id",
                    &[&provider_id],
                )
            })
            .unwrap_or_default()
            .into_iter()
            .map(|row| json!({ "id": row["id"], "object": "model", "owned_by": "workbuddy" }))
            .collect::<Vec<_>>();
        return json_reply(StatusCode::OK, json!({ "object": "list", "data": models }));
    }

    if request.method() != Method::POST || !matches!(path, "/v1/responses" | "/responses") {
        return failure(
            StatusCode::NOT_FOUND,
            "WorkBuddy 本地转发支持 POST /v1/responses 与 GET /v1/models",
        );
    }

    let bytes = match http_body_util::Limited::new(request.into_body(), 32 * 1024 * 1024)
        .collect()
        .await
    {
        Ok(b) => b.to_bytes(),
        Err(_) => return failure(StatusCode::PAYLOAD_TOO_LARGE, "请求过大或不完整"),
    };
    let mut body: Value = match serde_json::from_slice(&bytes) {
        Ok(Value::Object(obj)) => Value::Object(obj),
        _ => return failure(StatusCode::BAD_REQUEST, "请求体必须是 JSON 对象"),
    };

    // 支持 previous_response_id 续聊上下文合并。
    let previous = body["previous_response_id"].clone();
    let parent = if let Some(prev_id) = previous.as_str() {
        match google_session::load(paths, provider_id, prev_id) {
            Ok(Some(parent)) => Some(parent),
            Ok(None) => {
                return json_reply(
                    StatusCode::BAD_REQUEST,
                    json!({
                        "error": {
                            "type": "invalid_request_error",
                            "code": "previous_response_not_found",
                            "param": "previous_response_id",
                            "message": "前序响应不存在或已过期，请清空 previous_response_id 并发送完整历史"
                        }
                    }),
                )
            }
            Err(err) => return failure(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string()),
        }
    } else if previous.is_null() {
        None
    } else {
        return failure(
            StatusCode::BAD_REQUEST,
            "previous_response_id 必须是字符串或 null",
        );
    };
    if let Err(msg) = google_session::merge(&mut body, parent) {
        return failure(StatusCode::BAD_REQUEST, &msg);
    }

    respond_acp(body, paths, provider_id, cancel).await
}

fn classify_http_status(msg: &str) -> StatusCode {
    if msg.contains("WORKBUDDY_AUTH_EXPIRED") || msg.contains("WORKBUDDY_REAUTH_REQUIRED") {
        StatusCode::UNAUTHORIZED
    } else if msg.contains("WORKBUDDY_ENTERPRISE_UNSUPPORTED") {
        StatusCode::FORBIDDEN
    } else if msg.contains("WORKBUDDY_CLI_UNAVAILABLE") {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::BAD_GATEWAY
    }
}

async fn respond_acp(
    body: Value,
    paths: &AppPaths,
    provider_id: &str,
    cancel: CancellationToken,
) -> Response<Body> {
    let model = body["model"].as_str().unwrap_or("").to_string();
    let streaming = body["stream"] == true;
    let (event_tx, mut event_rx) = mpsc::unbounded_channel::<AcpEvent>();

    if !streaming {
        let run_result =
            acp::run_responses_turn(paths, provider_id, &body, cancel, event_tx).await;
        if let Err(err) = run_result {
            let msg = err.to_string();
            return failure(classify_http_status(&msg), &msg);
        }
        let mut mapper = AcpResponsesMapper::new(&model);
        let _ = mapper.start();
        while let Ok(event) = event_rx.try_recv() {
            if matches!(event, AcpEvent::Completed) {
                break;
            }
            let _ = mapper.push(event);
        }
        let (_, turn) = mapper.finish();
        if turn.response["status"] == "completed" && body["store"] != false {
            if let Some(resp_id) = turn.response["id"].as_str() {
                let snapshot = google_session::snapshot(&body, &turn.response);
                let _ = google_session::save(paths, provider_id, resp_id, &snapshot);
            }
        }
        return json_reply(StatusCode::OK, turn.response);
    }

    let (sender, receiver) = mpsc::channel::<Result<Frame<Bytes>, Infallible>>(32);
    let paths = paths.clone();
    let id = provider_id.to_owned();
    tokio::spawn(async move {
        let mut mapper = AcpResponsesMapper::new(&model);
        for event in mapper.start() {
            if sender
                .send(Ok(Frame::data(Bytes::from(format_sse(&event)))))
                .await
                .is_err()
            {
                return;
            }
        }
        let task_paths = paths.clone();
        let task_id = id.clone();
        let task_body = body.clone();
        let task_cancel = cancel.clone();
        let runner = tokio::spawn(async move {
            acp::run_responses_turn(&task_paths, &task_id, &task_body, task_cancel, event_tx).await
        });
        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    runner.abort();
                    return;
                }
                maybe_event = event_rx.recv() => {
                    match maybe_event {
                        Some(AcpEvent::Completed) => break,
                        Some(event) => {
                            for sse_event in mapper.push(event) {
                                if sender
                                    .send(Ok(Frame::data(Bytes::from(format_sse(&sse_event)))))
                                    .await
                                    .is_err()
                                {
                                    runner.abort();
                                    return;
                                }
                            }
                        }
                        None => break,
                    }
                }
            }
        }
        let run_result = runner
            .await
            .unwrap_or_else(|_| Err(ManagerError::System("WorkBuddy ACP 执行任务异常中断".into())));
        if let Err(err) = run_result {
            let fail_event = mapper.fail(&err.to_string());
            let _ = sender
                .send(Ok(Frame::data(Bytes::from(format_sse(&fail_event)))))
                .await;
            return;
        }
        let (terminal_events, turn) = mapper.finish();
        if turn.response["status"] == "completed" && body["store"] != false {
            if let Some(resp_id) = turn.response["id"].as_str() {
                let snapshot = google_session::snapshot(&body, &turn.response);
                let _ = google_session::save(&paths, &id, resp_id, &snapshot);
            }
        }
        for sse_event in terminal_events {
            if sender
                .send(Ok(Frame::data(Bytes::from(format_sse(&sse_event)))))
                .await
                .is_err()
            {
                return;
            }
        }
    });

    let stream = futures_util::stream::unfold(receiver, |mut rx| async move {
        rx.recv().await.map(|item| (item, rx))
    });
    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "text/event-stream")
        .header("cache-control", "no-cache")
        .header("x-accel-buffering", "no")
        .body(StreamBody::new(stream).boxed_unsync())
        .unwrap()
}
