use super::{
    acp_profile::{write_bootstrap_line, AcpBootstrapInput, WorkBuddyIsolatedProfile},
    auth, detect, error,
};
use crate::api::agy::acp::{
    parse_session_update, responses_to_acp_prompt, responses_tools_to_mcp,
    sanitize_acp_request_body, start_mcp_bridge, AcpEvent, AcpUsageAccumulator,
};
use crate::core::{
    database, error::ManagerError, paths::AppPaths, service_provider_store as store,
    workbuddy_store::{self, WorkBuddyAccount, WorkBuddyDomain},
};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin},
    sync::{mpsc, oneshot, Mutex},
};
use tokio_util::sync::CancellationToken;

const RPC_INIT_TIMEOUT: Duration = Duration::from_secs(45);
const RPC_PROMPT_TIMEOUT: Duration = Duration::from_secs(300);

pub(crate) fn strip_model_prefix(model: &str) -> &str {
    let trimmed = model.trim();
    trimmed
        .strip_prefix("workbuddy-ai/")
        .or_else(|| trimmed.strip_prefix("workbuddy/"))
        .unwrap_or(trimmed)
}

fn resolve_runtime_for_domain(
    paths: &AppPaths,
    domain: WorkBuddyDomain,
) -> Result<(PathBuf, bool, PathBuf), ManagerError> {
    let cfg = workbuddy_store::read_config(paths);
    let custom_client = match domain {
        WorkBuddyDomain::Domestic => cfg.domestic_client_path.as_str(),
        WorkBuddyDomain::International => cfg.ai_client_path.as_str(),
    };
    let client_path = detect::find_client_executable(domain, custom_client);
    let node_fallback = detect::find_node_binary(&cfg.node_path);
    let (runtime_path, runtime_kind, cli_path) =
        detect::resolve_acp_runtime_and_cli(domain, client_path.as_deref(), node_fallback.as_deref());

    let cli = cli_path.ok_or_else(|| {
        let label = match domain {
            WorkBuddyDomain::Domestic => "国内版 WorkBuddy",
            WorkBuddyDomain::International => "国际版 WorkBuddy AI",
        };
        error::coded(
            "WORKBUDDY_CLI_UNAVAILABLE",
            format!("未检测到 {label} 内置 ACP CLI（codebuddy-lite-wb.mjs），请先安装客户端或在设置中指定客户端路径"),
        )
    })?;
    let runtime = runtime_path.ok_or_else(|| {
        error::coded(
            "WORKBUDDY_CLI_UNAVAILABLE",
            "未检测到可用的 Electron 或 Node 运行时，无法启动 WorkBuddy ACP 进程",
        )
    })?;
    Ok((runtime, runtime_kind == "electron", cli))
}

async fn load_usable_account(
    paths: &AppPaths,
    wb_account_id: &str,
    force_refresh: bool,
) -> Result<WorkBuddyAccount, ManagerError> {
    let mut account = workbuddy_store::load_account(paths, wb_account_id)?;
    if account.is_enterprise() {
        return Err(error::coded(
            "WORKBUDDY_ENTERPRISE_UNSUPPORTED",
            "企业版 WorkBuddy 账号暂不支持接入 ACP 共享网关",
        ));
    }
    if account.status == error::WORKBUDDY_REAUTH_REQUIRED {
        return Err(error::coded(
            error::WORKBUDDY_REAUTH_REQUIRED,
            "WorkBuddy 账号登录态已失效，请重新授权",
        ));
    }
    let now = workbuddy_store::now_ms();
    let expired = account.expires_at > 0 && account.expires_at <= now + 30_000;
    if (force_refresh || expired) && !account.refresh_token.trim().is_empty() {
        account = auth::refresh_account_token(paths, wb_account_id).await?;
    }
    if account.access_token.trim().is_empty() {
        return Err(error::coded(
            error::WORKBUDDY_REAUTH_REQUIRED,
            "WorkBuddy 账号缺少有效 access_token，请重新登录",
        ));
    }
    Ok(account)
}

fn looks_auth_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("401")
        || lower.contains("unauthorized")
        || lower.contains("invalid token")
        || lower.contains("token expired")
        || text.contains("登录态")
        || text.contains("未授权")
}

fn extract_acp_meta_error(result: &Value) -> Option<String> {
    let raw = result
        .get("_meta")
        .and_then(|m| m.get("codebuddy.ai/errorMessage"))
        .and_then(Value::as_str)?;
    let cleaned = serde_json::from_str::<Value>(raw)
        .ok()
        .and_then(|inner| {
            inner
                .get("message")
                .or_else(|| inner.get("msg"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| raw.to_string());
    (!cleaned.trim().is_empty()).then_some(cleaned)
}

struct WorkBuddyAcpProcess {
    profile: WorkBuddyIsolatedProfile,
    child: Child,
    stdin: ChildStdin,
    lines: mpsc::Receiver<String>,
    next_id: AtomicU64,
}

impl WorkBuddyAcpProcess {
    async fn spawn(
        runtime_exe: &PathBuf,
        is_electron: bool,
        proxy_url: &str,
        bootstrap: AcpBootstrapInput<'_>,
    ) -> Result<Self, ManagerError> {
        let profile = WorkBuddyIsolatedProfile::create()?;
        let mut command = profile.build_command(runtime_exe, is_electron, proxy_url);
        command.kill_on_drop(true);

        let mut child = command.spawn().map_err(|err| {
            error::coded(
                "WORKBUDDY_CLI_UNAVAILABLE",
                format!("无法启动 WorkBuddy ACP 隔离进程：{err}"),
            )
        })?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| error::coded("WORKBUDDY_CLI_UNAVAILABLE", "ACP 进程缺少 stdin 管道"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| error::coded("WORKBUDDY_CLI_UNAVAILABLE", "ACP 进程缺少 stdout 管道"))?;

        // 匿名 stdin 第一行投递 bootstrap JSON（含 token），绝不暴露在命令行参数中。
        write_bootstrap_line(&mut stdin, bootstrap).await?;

        let (tx, rx) = mpsc::channel::<String>(128);
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if tx.send(line).await.is_err() {
                    break;
                }
            }
        });

        Ok(Self {
            profile,
            child,
            stdin,
            lines: rx,
            next_id: AtomicU64::new(1),
        })
    }

    async fn send_rpc(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
        cancel: &CancellationToken,
        mut on_update: impl FnMut(&Value),
    ) -> Result<Value, ManagerError> {
        let id = format!("wb_{}", self.next_id.fetch_add(1, Ordering::SeqCst));
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        let mut line = serde_json::to_string(&request)?;
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|_| error::coded(error::WORKBUDDY_NETWORK_ERROR, "向 WorkBuddy ACP 写入请求失败"))?;
        let _ = self.stdin.flush().await;

        let deadline = tokio::time::sleep(timeout);
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = self.child.kill().await;
                    return Err(error::coded(error::WORKBUDDY_NETWORK_ERROR, "客户端已断开，已终止 WorkBuddy ACP 请求"));
                }
                _ = &mut deadline => {
                    let _ = self.child.kill().await;
                    return Err(error::coded(error::WORKBUDDY_NETWORK_ERROR, format!("WorkBuddy ACP 调用 {method} 超时")));
                }
                maybe_line = self.lines.recv() => {
                    let Some(raw) = maybe_line else {
                        return Err(error::coded(error::WORKBUDDY_NETWORK_ERROR, "WorkBuddy ACP 进程提前退出"));
                    };
                    let Ok(msg) = serde_json::from_str::<Value>(&raw) else {
                        continue;
                    };
                    if msg.get("method").and_then(Value::as_str) == Some("session/update") {
                        on_update(msg.get("params").unwrap_or(&Value::Null));
                        continue;
                    }
                    let resp_id = msg.get("id").and_then(|v| {
                        v.as_str()
                            .map(str::to_string)
                            .or_else(|| v.as_i64().map(|n| n.to_string()))
                    });
                    if resp_id.as_deref() == Some(id.as_str()) {
                        if let Some(err) = msg.get("error") {
                            let base_text = err["message"]
                                .as_str()
                                .unwrap_or("WorkBuddy ACP 返回错误");
                            let err_text = match err.get("data").filter(|v| !v.is_null()) {
                                Some(data) => format!("{method}: {base_text} ({data})"),
                                None => format!("{method}: {base_text}"),
                            };
                            if looks_auth_error(&err_text) {
                                return Err(error::coded(error::WORKBUDDY_AUTH_EXPIRED, err_text));
                            }
                            return Err(error::coded(error::WORKBUDDY_NETWORK_ERROR, err_text));
                        }
                        let result = msg.get("result").cloned().unwrap_or(Value::Null);
                        if let Some(meta_err) = extract_acp_meta_error(&result) {
                            if looks_auth_error(&meta_err) {
                                return Err(error::coded(error::WORKBUDDY_AUTH_EXPIRED, meta_err));
                            }
                            return Err(error::coded(error::WORKBUDDY_NETWORK_ERROR, meta_err));
                        }
                        return Ok(result);
                    }
                }
            }
        }
    }

    async fn initialize_and_create_session(
        &mut self,
        mcp_servers: Vec<Value>,
        cancel: &CancellationToken,
    ) -> Result<(String, Value), ManagerError> {
        self.send_rpc(
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": {},
                "clientInfo": {
                    "name": "monkey-thief",
                    "version": env!("CARGO_PKG_VERSION"),
                }
            }),
            RPC_INIT_TIMEOUT,
            cancel,
            |_| {},
        )
        .await?;

        let cwd = self.profile.workspace_dir().to_string_lossy().to_string();
        let session = self
            .send_rpc(
                "session/new",
                json!({
                    "cwd": cwd,
                    "mcpServers": mcp_servers,
                }),
                RPC_INIT_TIMEOUT,
                cancel,
                |_| {},
            )
            .await?;
        let session_id = session["sessionId"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                error::coded(
                    error::WORKBUDDY_NETWORK_ERROR,
                    "WorkBuddy ACP 未返回有效的 sessionId",
                )
            })?
            .to_string();
        Ok((session_id, session))
    }

    async fn shutdown(mut self) {
        let _ = self.child.kill().await;
    }
}

fn parse_discovered_models(domain: WorkBuddyDomain, session: &Value) -> Vec<Value> {
    let prefix = domain.acp_model_prefix();
    let mut efforts: Vec<String> = Vec::new();
    if let Some(options) = session["configOptions"].as_array() {
        for opt in options {
            if matches!(
                opt["id"].as_str(),
                Some("reasoning_effort" | "effort" | "thinking")
            ) || opt["category"].as_str() == Some("reasoning_effort")
            {
                for item in opt["options"].as_array().into_iter().flatten() {
                    if let Some(val) = item["value"]
                        .as_str()
                        .or_else(|| item["id"].as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        if !efforts.iter().any(|e| e == val) {
                            efforts.push(val.to_string());
                        }
                    }
                }
            }
        }
    }

    let mut models = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let push_model = |models: &mut Vec<Value>,
                      seen: &mut std::collections::HashSet<String>,
                      raw_id: &str,
                      name: &str| {
        let cleaned = strip_model_prefix(raw_id).trim();
        if cleaned.is_empty() || !seen.insert(cleaned.to_string()) {
            return;
        }
        models.push(json!({
            "id": format!("{prefix}{cleaned}"),
            "rawId": cleaned,
            "displayName": if name.trim().is_empty() { cleaned } else { name.trim() },
            "reasoningEfforts": efforts,
            "recommended": models.is_empty(),
        }));
    };

    if let Some(options) = session["configOptions"].as_array() {
        for option in options {
            if option["id"] == "model" || option["category"] == "model" {
                for item in option["options"].as_array().into_iter().flatten() {
                    let id = item["value"]
                        .as_str()
                        .or_else(|| item["id"].as_str())
                        .unwrap_or("");
                    let name = item["name"].as_str().unwrap_or(id);
                    push_model(&mut models, &mut seen, id, name);
                }
            }
        }
    }
    if models.is_empty() {
        if let Some(list) = session["models"]["availableModels"].as_array() {
            for item in list {
                let id = item["modelId"]
                    .as_str()
                    .or_else(|| item["id"].as_str())
                    .unwrap_or("");
                let name = item["name"].as_str().unwrap_or(id);
                push_model(&mut models, &mut seen, id, name);
            }
        }
    }
    models
}

/// 探测 WorkBuddy ACP 实际可用模型目录（同时支持国内版 workbuddy/* 与国际版 workbuddy-ai/*）。
pub(crate) async fn list_models(
    paths: &AppPaths,
    wb_account_id: &str,
) -> Result<Vec<Value>, ManagerError> {
    let cancel = CancellationToken::new();
    for attempt in 0..2 {
        let account = load_usable_account(paths, wb_account_id, attempt == 1).await?;
        let domain = account.parsed_domain();
        let (runtime_exe, is_electron, cli_path) = resolve_runtime_for_domain(paths, domain)?;
        let mut proc_candidate = WorkBuddyAcpProcess::spawn(
            &runtime_exe,
            is_electron,
            "",
            AcpBootstrapInput {
                access_token: &account.access_token,
                domestic: domain == WorkBuddyDomain::Domestic,
                cli_path: &cli_path,
                model: "",
                effort: "",
                persist_session: false,
                web_search: false,
                full_access: false,
                client_capabilities: json!({}),
            },
        )
        .await?;

        match proc_candidate
            .initialize_and_create_session(Vec::new(), &cancel)
            .await
        {
            Ok((_, session)) => {
                proc_candidate.shutdown().await;
                return Ok(parse_discovered_models(domain, &session));
            }
            Err(err) => {
                proc_candidate.shutdown().await;
                let msg = err.to_string();
                if attempt == 0
                    && msg.contains(error::WORKBUDDY_AUTH_EXPIRED)
                    && !account.refresh_token.trim().is_empty()
                {
                    continue;
                }
                return Err(err);
            }
        }
    }
    Err(error::coded(
        error::WORKBUDDY_AUTH_EXPIRED,
        "WorkBuddy ACP 模型探测认证失败，请重新授权账号",
    ))
}

/// 构造符合 ACP v1 `McpServerHttp` schema 的条目（`headers` 为必填数组字段）。
fn http_mcp_server_entry(port: u16) -> Value {
    json!({
        "name": "client-tools",
        "type": "http",
        "url": format!("http://127.0.0.1:{port}/mcp"),
        "headers": [],
    })
}

/// 通过隔离 WorkBuddy CLI 执行单轮 Responses 请求，向网关逐段推送 AcpEvent。
pub(crate) async fn run_responses_turn(
    paths: &AppPaths,
    provider_id: &str,
    raw_body: &Value,
    cancel: CancellationToken,
    event_tx: mpsc::UnboundedSender<AcpEvent>,
) -> Result<(), ManagerError> {
    let (wb_account_id, proxy_url) = {
        let c = database::open(paths)?;
        let row = store::workbuddy_provider_row(&c, provider_id)?;
        if row["enabled"] != 1 {
            return Err(ManagerError::System("WorkBuddy ACP 服务商已禁用".into()));
        }
        (
            store::text(&row, "accountId").to_string(),
            store::text(&row, "proxy").to_string(),
        )
    };

    let body = sanitize_acp_request_body(raw_body);
    let raw_model = strip_model_prefix(body["model"].as_str().unwrap_or("")).to_string();
    let prompt_blocks =
        responses_to_acp_prompt(&body).map_err(ManagerError::System)?;
    let mcp_tools = responses_tools_to_mcp(&body);
    let reasoning_effort = body["reasoning"]["effort"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string();

    let (tool_tx, mut tool_rx) = oneshot::channel::<()>();
    let bridge = if !mcp_tools.is_empty() {
        let holder = Arc::new(Mutex::new(Some(tool_tx)));
        Some(start_mcp_bridge(mcp_tools, event_tx.clone(), holder).await?)
    } else {
        None
    };
    let mcp_servers = bridge
        .as_ref()
        .map(|b| vec![http_mcp_server_entry(b.port)])
        .unwrap_or_default();

    let mut process = None;
    let mut session_id = String::new();
    let mut bound_uid = String::new();
    let mut bound_gen = 0u64;

    for attempt in 0..2 {
        let account = load_usable_account(paths, &wb_account_id, attempt == 1).await?;
        let domain = account.parsed_domain();
        let (runtime_exe, is_electron, cli_path) = resolve_runtime_for_domain(paths, domain)?;
        let mut proc_candidate = WorkBuddyAcpProcess::spawn(
            &runtime_exe,
            is_electron,
            &proxy_url,
            AcpBootstrapInput {
                access_token: &account.access_token,
                domestic: domain == WorkBuddyDomain::Domestic,
                cli_path: &cli_path,
                model: &raw_model,
                effort: &reasoning_effort,
                persist_session: false,
                web_search: false,
                full_access: false,
                client_capabilities: json!({}),
            },
        )
        .await?;

        match proc_candidate
            .initialize_and_create_session(mcp_servers.clone(), &cancel)
            .await
        {
            Ok((sid, _)) => {
                session_id = sid;
                bound_uid = account.uid.clone();
                bound_gen = account.token_generation;
                process = Some(proc_candidate);
                break;
            }
            Err(err) => {
                proc_candidate.shutdown().await;
                let msg = err.to_string();
                if attempt == 0
                    && msg.contains(error::WORKBUDDY_AUTH_EXPIRED)
                    && !account.refresh_token.trim().is_empty()
                {
                    continue;
                }
                return Err(err);
            }
        }
    }

    let mut process = process.ok_or_else(|| {
        error::coded(
            error::WORKBUDDY_AUTH_EXPIRED,
            "无法建立 WorkBuddy ACP 会话，请检查账号授权状态",
        )
    })?;

    // 发送 prompt 前二次校验账号身份与代数，防止请求期间账号被删除、切号或重登串话。
    let latest = workbuddy_store::load_account(paths, &wb_account_id)?;
    if latest.uid != bound_uid || latest.token_generation != bound_gen {
        process.shutdown().await;
        return Err(error::coded(
            error::WORKBUDDY_TARGET_MISMATCH,
            "关联的 WorkBuddy 账号状态已变化，已中止本次请求以防串号",
        ));
    }

    if !raw_model.is_empty() {
        let _ = process
            .send_rpc(
                "session/set_config_option",
                json!({
                    "sessionId": session_id,
                    "configId": "model",
                    "value": raw_model,
                }),
                RPC_INIT_TIMEOUT,
                &cancel,
                |_| {},
            )
            .await;
    }
    if !reasoning_effort.is_empty() {
        let _ = process
            .send_rpc(
                "session/set_config_option",
                json!({
                    "sessionId": session_id,
                    "configId": "reasoning_effort",
                    "value": reasoning_effort,
                }),
                RPC_INIT_TIMEOUT,
                &cancel,
                |_| {},
            )
            .await;
    }

    let usage_acc = Arc::new(std::sync::Mutex::new(AcpUsageAccumulator::default()));
    let usage_seen = Arc::new(tokio::sync::Notify::new());
    let update_acc = usage_acc.clone();
    let update_seen = usage_seen.clone();

    let result = {
        let prompt_future = process.send_rpc(
            "session/prompt",
            json!({
                "sessionId": session_id,
                "prompt": prompt_blocks,
            }),
            RPC_PROMPT_TIMEOUT,
            &cancel,
            |params| {
                let update = params.get("update").unwrap_or(params);
                let kind = update["sessionUpdate"]
                    .as_str()
                    .or_else(|| update["type"].as_str())
                    .unwrap_or("");
                if matches!(kind, "usage_update" | "usage") {
                    if let Ok(mut acc) = update_acc.lock() {
                        if let Some(ev) = acc.observe_update(params) {
                            let _ = event_tx.send(ev);
                            update_seen.notify_waiters();
                        }
                    }
                    return;
                }
                for event in parse_session_update(params) {
                    let _ = event_tx.send(event);
                }
            },
        );
        tokio::pin!(prompt_future);

        let (result, stopped_for_tool) = tokio::select! {
            res = &mut prompt_future => (res, false),
            _ = &mut tool_rx => (Ok(Value::Null), true),
        };
        // WorkBuddy ACP 会对 usage_update 做 250ms 节流；工具调用触发提前结束时若尚未收到用量，短暂等待补齐。
        let has_usage = usage_acc.lock().map(|acc| acc.has_usage()).unwrap_or(false);
        if stopped_for_tool && !has_usage {
            let grace = tokio::time::sleep(Duration::from_millis(350));
            tokio::pin!(grace);
            tokio::select! {
                _ = &mut prompt_future => {}
                _ = usage_seen.notified() => {}
                _ = &mut grace => {}
            }
        }
        result
    };
    process.shutdown().await;
    drop(bridge);

    let value = result?;
    if let Ok(mut acc) = usage_acc.lock() {
        if !value.is_null() {
            let _ = acc.observe_prompt_result(&value);
        }
        if let Some(ev) = acc.to_event() {
            let _ = event_tx.send(ev);
        }
    }
    let _ = event_tx.send(AcpEvent::Completed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_domestic_and_international_prefixes() {
        assert_eq!(strip_model_prefix("workbuddy/deepseek-v4"), "deepseek-v4");
        assert_eq!(strip_model_prefix("workbuddy-ai/gpt-5"), "gpt-5");
        assert_eq!(strip_model_prefix("claude-sonnet"), "claude-sonnet");
    }

    #[test]
    fn parses_discovered_models_with_domain_prefix_and_efforts() {
        let session = json!({
            "configOptions": [
                {
                    "id": "reasoning_effort",
                    "options": [{ "value": "low" }, { "value": "high" }]
                },
                {
                    "id": "model",
                    "options": [
                        { "value": "deepseek-v4", "name": "DeepSeek V4" },
                        { "value": "gpt-5", "name": "GPT-5" }
                    ]
                }
            ]
        });
        let cn = parse_discovered_models(WorkBuddyDomain::Domestic, &session);
        assert_eq!(cn.len(), 2);
        assert_eq!(cn[0]["id"], "workbuddy/deepseek-v4");
        assert_eq!(cn[0]["reasoningEfforts"], json!(["low", "high"]));

        let intl = parse_discovered_models(WorkBuddyDomain::International, &session);
        assert_eq!(intl[0]["id"], "workbuddy-ai/deepseek-v4");
    }

    #[test]
    fn http_mcp_server_entry_includes_required_headers_array() {
        let entry = http_mcp_server_entry(12345);
        assert_eq!(entry["name"], "client-tools");
        assert_eq!(entry["type"], "http");
        assert_eq!(entry["url"], "http://127.0.0.1:12345/mcp");
        assert_eq!(entry["headers"], json!([]));
    }
}
