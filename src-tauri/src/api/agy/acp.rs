use super::{
    cli::{configure_background_command, inspect_cli},
    error::{
        classify_cli_auth_error, coded, extract_code, is_reauth_code, AGY_AUTH_EXPIRED,
        AGY_LOGIN_REQUIRED, AGY_NETWORK_ERROR, AGY_NOT_FOUND, AGY_VERSION_UNSUPPORTED,
    },
    profile::{format_cli_token_payload, AuthMode, IsolatedProfile},
};
use crate::api::google_account;
use crate::core::{database, error::ManagerError, paths::AppPaths, service_provider_store as store};
use bytes::Bytes;
use http_body_util::Full;
use hyper::{body::Incoming, server::conn::http1, service::service_fn, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use serde_json::{json, Value};
use std::{
    convert::Infallible,
    path::Path,
    process::Stdio,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    process::{Child, ChildStdin, Command},
    sync::{mpsc, oneshot, Mutex},
};
use tokio_util::sync::CancellationToken;

const RPC_INIT_TIMEOUT: Duration = Duration::from_secs(20);
const RPC_PROMPT_TIMEOUT: Duration = Duration::from_secs(300);

/// 去除网关内部路由前缀 `antigravity/`，将真实模型 ID 传给 `agy acp`。
pub(crate) fn strip_model_prefix(model: &str) -> &str {
    let trimmed = model.trim();
    trimmed
        .strip_prefix("antigravity/")
        .unwrap_or(trimmed)
}

/// 标准化 Responses 请求体进入 ACP 路径前的参数：剥离 `max_tokens` / `max_output_tokens`。
pub(crate) fn sanitize_acp_request_body(body: &Value) -> Value {
    let mut sanitized = body.clone();
    if let Some(obj) = sanitized.as_object_mut() {
        obj.remove("max_tokens");
        obj.remove("max_output_tokens");
    }
    sanitized
}

/// 将内部 Responses 请求（含 instructions + input + 工具结果 + 内联附件）转换为 ACP prompt 内容块。
/// 历史 tool_call 与 tool_result 均以带 ID 的上下文块形式传递，不会在 ACP 端重复执行。
pub(crate) fn responses_to_acp_prompt(body: &Value) -> Result<Vec<Value>, String> {
    let mut blocks: Vec<Value> = Vec::new();
    let mut msg_index = 0usize;

    let push_text_block = |blocks: &mut Vec<Value>, role: &str, m_idx: usize, p_idx: usize, text: &str| {
        if text.is_empty() {
            return;
        }
        let formatted = format!(
            "Message begin role {role} message {m_idx} part {p_idx} UTF8 bytes {}\n{text}\nMessage end\n",
            text.len()
        );
        blocks.push(json!({ "type": "text", "text": formatted }));
    };

    if let Some(instructions) = body["instructions"].as_str().filter(|s| !s.trim().is_empty()) {
        push_text_block(&mut blocks, "developer", msg_index, 0, instructions);
        msg_index += 1;
    }

    match &body["input"] {
        Value::String(text) => {
            push_text_block(&mut blocks, "user", msg_index, 0, text);
        }
        Value::Array(items) => {
            for item in items {
                let kind = item["type"].as_str().unwrap_or("");
                match kind {
                    "message" | "" if item.get("role").is_some() => {
                        let role = match item["role"].as_str().unwrap_or("user") {
                            "system" => "developer",
                            other => other,
                        };
                        let mut part_idx = 0usize;
                        match &item["content"] {
                            Value::String(text) => {
                                push_text_block(&mut blocks, role, msg_index, part_idx, text);
                            }
                            Value::Array(parts) => {
                                for part in parts {
                                    let ptype = part["type"].as_str().unwrap_or("");
                                    match ptype {
                                        "input_text" | "output_text" | "text" => {
                                            if let Some(text) = part["text"].as_str() {
                                                push_text_block(&mut blocks, role, msg_index, part_idx, text);
                                                part_idx += 1;
                                            }
                                        }
                                        "input_image" => {
                                            if let Some(url) = part["image_url"]
                                                .as_str()
                                                .or_else(|| part["image_url"]["url"].as_str())
                                            {
                                                if let Some((mime, data)) = parse_data_url(url) {
                                                    blocks.push(json!({
                                                        "type": "image",
                                                        "mimeType": mime,
                                                        "data": data,
                                                    }));
                                                    part_idx += 1;
                                                }
                                            }
                                        }
                                        "input_file" => {
                                            if let Some(data_url) = part["file_data"].as_str() {
                                                if let Some((mime, data)) = parse_data_url(data_url) {
                                                    blocks.push(json!({
                                                        "type": "resource",
                                                        "mimeType": mime,
                                                        "data": data,
                                                        "name": part["filename"].as_str().unwrap_or("file"),
                                                    }));
                                                    part_idx += 1;
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            _ => {}
                        }
                        msg_index += 1;
                    }
                    "function_call" | "custom_tool_call" => {
                        let call_id = item["call_id"].as_str().unwrap_or("");
                        let name = item["name"].as_str().unwrap_or("");
                        let args = item["arguments"]
                            .as_str()
                            .or_else(|| item["input"].as_str())
                            .unwrap_or("{}");
                        let text = format!(
                            "Tool call history (already issued, do not re-execute) id={call_id} name={name} arguments={args}"
                        );
                        push_text_block(&mut blocks, "assistant", msg_index, 0, &text);
                        msg_index += 1;
                    }
                    "function_call_output" | "custom_tool_call_output" => {
                        let call_id = item["call_id"].as_str().unwrap_or("");
                        let output = match &item["output"] {
                            Value::String(s) => s.clone(),
                            other => other.to_string(),
                        };
                        let text = format!("Tool result for call_id={call_id}:\n{output}");
                        push_text_block(&mut blocks, "user", msg_index, 0, &text);
                        msg_index += 1;
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }

    if blocks.is_empty() {
        return Err("请求没有可发送给 agy acp 的消息内容".into());
    }
    Ok(blocks)
}

fn parse_data_url(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("data:")?;
    let (header, data) = rest.split_once(',')?;
    let mime = header.strip_suffix(";base64")?.trim();
    if mime.is_empty() || data.trim().is_empty() {
        return None;
    }
    Some((mime.to_string(), data.trim().to_string()))
}

/// 解析客户端声明的 Responses tools，转换成 MCP `tools/list` 结构。
pub(crate) fn responses_tools_to_mcp(body: &Value) -> Vec<Value> {
    body["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| {
            let kind = tool["type"].as_str().unwrap_or("function");
            if kind != "function" {
                return None;
            }
            let name = tool["name"]
                .as_str()
                .or_else(|| tool["function"]["name"].as_str())?
                .trim();
            if name.is_empty() {
                return None;
            }
            let description = tool["description"]
                .as_str()
                .or_else(|| tool["function"]["description"].as_str())
                .unwrap_or("");
            let input_schema = tool
                .get("parameters")
                .or_else(|| tool.get("input_schema"))
                .or_else(|| tool.get("function").and_then(|f| f.get("parameters")))
                .cloned()
                .unwrap_or_else(|| json!({"type": "object", "properties": {}}));
            Some(json!({
                "name": name,
                "description": description,
                "inputSchema": input_schema,
            }))
        })
        .collect()
}

/// 本次 `agy acp` 执行产出的事件。
#[derive(Clone, Debug)]
pub(crate) enum AcpEvent {
    TextDelta(String),
    ReasoningDelta(String),
    ToolCall {
        call_id: String,
        name: String,
        arguments: String,
    },
    Usage {
        input_tokens: u64,
        output_tokens: u64,
        cache_read_tokens: u64,
        tokens_known: bool,
        credits: Option<f64>,
    },
    Completed,
}

#[derive(Clone, Debug)]
pub(crate) struct AcpTurnResult {
    pub(crate) response: Value,
    pub(crate) has_tool_calls: bool,
}

/// 将 Responses SSE 事件序列化为标准 `event: ...\ndata: ...\n\n`。
pub(crate) fn format_sse(event: &Value) -> String {
    let name = event["type"].as_str().unwrap_or("message");
    format!("event: {name}\ndata: {event}\n\n")
}

/// 将 `AcpEvent` 序列构建成 OpenAI Responses API 标准事件与最终 `response` 对象。
pub(crate) struct AcpResponsesMapper {
    response_id: String,
    model: String,
    created_at: i64,
    seq: u64,
    text_item_id: Option<String>,
    text_output_index: Option<usize>,
    text: String,
    reasoning_item_id: Option<String>,
    reasoning_output_index: Option<usize>,
    reasoning: String,
    output_items: Vec<Value>,
    tool_calls: Vec<Value>,
    input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
    usage_known: bool,
    credits: Option<f64>,
}

impl AcpResponsesMapper {
    pub(crate) fn new(model: &str) -> Self {
        Self {
            response_id: format!("resp_agy_{}", uuid::Uuid::new_v4().simple()),
            model: model.to_string(),
            created_at: chrono::Utc::now().timestamp(),
            seq: 0,
            text_item_id: None,
            text_output_index: None,
            text: String::new(),
            reasoning_item_id: None,
            reasoning_output_index: None,
            reasoning: String::new(),
            output_items: Vec::new(),
            tool_calls: Vec::new(),
            input_tokens: 0,
            output_tokens: 0,
            cache_read_tokens: 0,
            usage_known: false,
            credits: None,
        }
    }

    fn next_seq(&mut self) -> u64 {
        let current = self.seq;
        self.seq += 1;
        current
    }

    fn base_response(&self, status: &str, output: Value) -> Value {
        let mut resp = json!({
            "id": self.response_id,
            "object": "response",
            "created_at": self.created_at,
            "status": status,
            "model": self.model,
            "output": output,
        });
        if self.usage_known || self.credits.is_some() {
            let mut usage = serde_json::Map::new();
            if self.usage_known {
                usage.insert("input_tokens".into(), json!(self.input_tokens));
                usage.insert("output_tokens".into(), json!(self.output_tokens));
                usage.insert(
                    "total_tokens".into(),
                    json!(self.input_tokens + self.output_tokens),
                );
                usage.insert(
                    "input_tokens_details".into(),
                    json!({ "cached_tokens": self.cache_read_tokens }),
                );
            }
            if let Some(credits) = self.credits {
                usage.insert("credits".into(), json!(credits));
            }
            resp["usage"] = Value::Object(usage);
        }
        resp
    }

    pub(crate) fn start(&mut self) -> Vec<Value> {
        let created = self.base_response("in_progress", json!([]));
        let s1 = self.next_seq();
        let s2 = self.next_seq();
        vec![
            json!({"type": "response.created", "sequence_number": s1, "response": created}),
            json!({"type": "response.in_progress", "sequence_number": s2, "response": created}),
        ]
    }

    pub(crate) fn push(&mut self, event: AcpEvent) -> Vec<Value> {
        let mut out = Vec::new();
        match event {
            AcpEvent::ReasoningDelta(delta) if !delta.is_empty() => {
                if self.reasoning_item_id.is_none() {
                    let id = format!("rs_{}", uuid::Uuid::new_v4().simple());
                    let idx = self.output_items.len();
                    self.output_items.push(json!({
                        "id": id,
                        "type": "reasoning",
                        "summary": [],
                    }));
                    self.reasoning_item_id = Some(id.clone());
                    self.reasoning_output_index = Some(idx);
                    let seq = self.next_seq();
                    out.push(json!({
                        "type": "response.output_item.added",
                        "sequence_number": seq,
                        "output_index": idx,
                        "item": { "id": id, "type": "reasoning", "summary": [] }
                    }));
                }
                self.reasoning.push_str(&delta);
                let seq = self.next_seq();
                out.push(json!({
                    "type": "response.reasoning_summary_text.delta",
                    "sequence_number": seq,
                    "item_id": self.reasoning_item_id.as_deref().unwrap_or(""),
                    "output_index": self.reasoning_output_index.unwrap_or(0),
                    "summary_index": 0,
                    "delta": delta,
                }));
            }
            AcpEvent::TextDelta(delta) if !delta.is_empty() => {
                if self.text_item_id.is_none() {
                    let id = format!("msg_{}", uuid::Uuid::new_v4().simple());
                    let idx = self.output_items.len();
                    self.output_items.push(json!({
                        "id": id,
                        "type": "message",
                        "role": "assistant",
                        "status": "in_progress",
                        "content": [],
                    }));
                    self.text_item_id = Some(id.clone());
                    self.text_output_index = Some(idx);
                    let s1 = self.next_seq();
                    out.push(json!({
                        "type": "response.output_item.added",
                        "sequence_number": s1,
                        "output_index": idx,
                        "item": { "id": id, "type": "message", "role": "assistant", "status": "in_progress", "content": [] }
                    }));
                    let s2 = self.next_seq();
                    out.push(json!({
                        "type": "response.content_part.added",
                        "sequence_number": s2,
                        "item_id": id,
                        "output_index": idx,
                        "content_index": 0,
                        "part": { "type": "output_text", "text": "", "annotations": [] }
                    }));
                }
                self.text.push_str(&delta);
                let seq = self.next_seq();
                out.push(json!({
                    "type": "response.output_text.delta",
                    "sequence_number": seq,
                    "item_id": self.text_item_id.as_deref().unwrap_or(""),
                    "output_index": self.text_output_index.unwrap_or(0),
                    "content_index": 0,
                    "delta": delta,
                }));
            }
            AcpEvent::ToolCall {
                call_id,
                name,
                arguments,
            } => {
                let item_id = format!("fc_{}", uuid::Uuid::new_v4().simple());
                let idx = self.output_items.len();
                let item = json!({
                    "id": item_id,
                    "type": "function_call",
                    "call_id": call_id,
                    "name": name,
                    "arguments": arguments,
                    "status": "completed",
                });
                self.output_items.push(item.clone());
                self.tool_calls.push(item.clone());
                let s1 = self.next_seq();
                let s2 = self.next_seq();
                let s3 = self.next_seq();
                let s4 = self.next_seq();
                out.push(json!({
                    "type": "response.output_item.added",
                    "sequence_number": s1,
                    "output_index": idx,
                    "item": { "id": item_id, "type": "function_call", "call_id": call_id, "name": name, "arguments": "", "status": "in_progress" }
                }));
                out.push(json!({
                    "type": "response.function_call_arguments.delta",
                    "sequence_number": s2,
                    "item_id": item_id,
                    "output_index": idx,
                    "delta": arguments,
                }));
                out.push(json!({
                    "type": "response.function_call_arguments.done",
                    "sequence_number": s3,
                    "item_id": item_id,
                    "output_index": idx,
                    "arguments": arguments,
                }));
                out.push(json!({
                    "type": "response.output_item.done",
                    "sequence_number": s4,
                    "output_index": idx,
                    "item": item,
                }));
            }
            AcpEvent::Usage {
                input_tokens,
                output_tokens,
                cache_read_tokens,
                tokens_known,
                credits,
            } => {
                if tokens_known {
                    self.usage_known = true;
                    self.input_tokens = input_tokens;
                    self.output_tokens = output_tokens;
                    self.cache_read_tokens = cache_read_tokens;
                }
                if credits.is_some() {
                    self.credits = credits;
                }
            }
            _ => {}
        }
        out
    }

    pub(crate) fn finish(&mut self) -> (Vec<Value>, AcpTurnResult) {
        let mut out = Vec::new();
        if let (Some(id), Some(idx)) = (self.reasoning_item_id.clone(), self.reasoning_output_index) {
            let item = json!({
                "id": id,
                "type": "reasoning",
                "summary": [{ "type": "summary_text", "text": self.reasoning }],
            });
            self.output_items[idx] = item.clone();
            let seq = self.next_seq();
            out.push(json!({
                "type": "response.output_item.done",
                "sequence_number": seq,
                "output_index": idx,
                "item": item,
            }));
        }
        if let (Some(id), Some(idx)) = (self.text_item_id.clone(), self.text_output_index) {
            let part = json!({ "type": "output_text", "text": self.text, "annotations": [] });
            let item = json!({
                "id": id,
                "type": "message",
                "role": "assistant",
                "status": "completed",
                "content": [part],
            });
            self.output_items[idx] = item.clone();
            let s1 = self.next_seq();
            let s2 = self.next_seq();
            let s3 = self.next_seq();
            out.push(json!({
                "type": "response.output_text.done",
                "sequence_number": s1,
                "item_id": id,
                "output_index": idx,
                "content_index": 0,
                "text": self.text,
            }));
            out.push(json!({
                "type": "response.content_part.done",
                "sequence_number": s2,
                "item_id": id,
                "output_index": idx,
                "content_index": 0,
                "part": part,
            }));
            out.push(json!({
                "type": "response.output_item.done",
                "sequence_number": s3,
                "output_index": idx,
                "item": item,
            }));
        }
        let completed = self.base_response("completed", Value::Array(self.output_items.clone()));
        let seq = self.next_seq();
        out.push(json!({
            "type": "response.completed",
            "sequence_number": seq,
            "response": completed,
        }));
        let has_tool_calls = !self.tool_calls.is_empty();
        (
            out,
            AcpTurnResult {
                response: completed,
                has_tool_calls,
            },
        )
    }

    pub(crate) fn fail(&mut self, message: &str) -> Value {
        let mut resp = self.base_response("failed", Value::Array(self.output_items.clone()));
        resp["error"] = json!({ "code": "acp_error", "message": message });
        let seq = self.next_seq();
        json!({
            "type": "response.failed",
            "sequence_number": seq,
            "response": resp,
        })
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct UsageStep {
    input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
    tokens_known: bool,
    step_credit: Option<f64>,
}

/// 按 `messageId` 去重累计 ACP 轮次的 Token，并严格按三级优先级取积分（只取一种，不叠加）：
/// 1. 最终 `session/prompt` 结果中的 `usage.credit`（含明确返回的 `0`）
/// 2. `_meta["codebuddy.ai/requestCredits"]`：同一 requestId 保留最后一次累计值，跨 requestId 求和
/// 3. 按 `messageId` 去重汇总 `cost.amount` / `usage.credit`
#[derive(Clone, Debug, Default)]
pub(crate) struct AcpUsageAccumulator {
    steps: std::collections::HashMap<String, UsageStep>,
    request_credits: std::collections::HashMap<String, f64>,
    final_credit: Option<f64>,
}

fn round_credits(value: f64) -> f64 {
    (value * 1_000_000.0).round() / 1_000_000.0
}

impl AcpUsageAccumulator {
    pub(crate) fn has_usage(&self) -> bool {
        self.final_credit.is_some()
            || !self.request_credits.is_empty()
            || self
                .steps
                .values()
                .any(|s| s.tokens_known || s.step_credit.is_some())
    }

    fn merge_request_credits(&mut self, meta: Option<&Value>) -> bool {
        let Some(rc_map) = meta
            .and_then(|m| m.get("codebuddy.ai/requestCredits"))
            .and_then(Value::as_object)
        else {
            return false;
        };
        let mut changed = false;
        for (req_id, raw_val) in rc_map {
            if let Some(c) = finite_non_negative_f64(raw_val) {
                self.request_credits.insert(req_id.clone(), c);
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn observe_update(&mut self, params: &Value) -> Option<AcpEvent> {
        let update = params.get("update").unwrap_or(params);
        let kind = update["sessionUpdate"]
            .as_str()
            .or_else(|| update["type"].as_str())
            .unwrap_or("");
        if !matches!(kind, "usage_update" | "usage") {
            return None;
        }
        let meta = update.get("_meta");
        let message_key = meta
            .and_then(|m| m.get("codebuddy.ai/messageId"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("__default__")
            .to_string();

        let mut changed = self.merge_request_credits(meta);

        let raw_usage = meta
            .and_then(|m| m.get("usage"))
            .filter(|v| v.is_object())
            .unwrap_or(update);
        if let Some((input, output, cached)) = extract_normalized_tokens(raw_usage) {
            let entry = self.steps.entry(message_key.clone()).or_default();
            entry.input_tokens = input;
            entry.output_tokens = output;
            entry.cache_read_tokens = cached;
            entry.tokens_known = true;
            changed = true;
        }

        let step_credit = update
            .get("cost")
            .and_then(|c| c.get("amount"))
            .and_then(finite_non_negative_f64)
            .or_else(|| raw_usage.get("credit").and_then(finite_non_negative_f64))
            .or_else(|| raw_usage.get("credits").and_then(finite_non_negative_f64));
        if let Some(c) = step_credit {
            let entry = self.steps.entry(message_key).or_default();
            entry.step_credit = Some(c);
            changed = true;
        }

        if changed { self.to_event() } else { None }
    }

    pub(crate) fn observe_prompt_result(&mut self, value: &Value) -> Option<AcpEvent> {
        let mut changed = false;
        if let Some(usage) = value.get("usage").filter(|v| v.is_object()) {
            if let Some((input, output, cached)) = extract_normalized_tokens(usage) {
                let entry = self.steps.entry("__prompt_result__".into()).or_default();
                entry.input_tokens = input;
                entry.output_tokens = output;
                entry.cache_read_tokens = cached;
                entry.tokens_known = true;
                changed = true;
            }
            if let Some(c) = usage
                .get("credit")
                .or_else(|| usage.get("credits"))
                .and_then(finite_non_negative_f64)
            {
                self.final_credit = Some(c);
                changed = true;
            }
        }
        changed |= self.merge_request_credits(value.get("_meta"));
        if changed { self.to_event() } else { None }
    }

    pub(crate) fn to_event(&self) -> Option<AcpEvent> {
        let mut input_tokens = 0u64;
        let mut output_tokens = 0u64;
        let mut cache_read_tokens = 0u64;
        let mut tokens_known = false;
        let mut credit_sum = 0.0f64;
        let mut has_step_credit = false;

        // 若已收到带真实 messageId 的步骤用量，避免与 __prompt_result__ 重复相加。
        let has_step_tokens = self
            .steps
            .iter()
            .any(|(k, s)| k != "__prompt_result__" && s.tokens_known);
        for (key, step) in &self.steps {
            if step.tokens_known && (!has_step_tokens || key != "__prompt_result__") {
                input_tokens += step.input_tokens;
                output_tokens += step.output_tokens;
                cache_read_tokens += step.cache_read_tokens;
                tokens_known = true;
            }
            if let Some(c) = step.step_credit {
                credit_sum += c;
                has_step_credit = true;
            }
        }
        let credits = if let Some(c) = self.final_credit {
            Some(round_credits(c))
        } else if !self.request_credits.is_empty() {
            Some(round_credits(self.request_credits.values().sum()))
        } else {
            has_step_credit.then_some(round_credits(credit_sum))
        };
        if !tokens_known && credits.is_none() {
            return None;
        }
        Some(AcpEvent::Usage {
            input_tokens,
            output_tokens,
            cache_read_tokens,
            tokens_known,
            credits,
        })
    }
}

fn finite_non_negative_f64(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0.0)
}

fn first_positive_u64(values: &[Option<u64>]) -> u64 {
    values
        .iter()
        .copied()
        .flatten()
        .find(|v| *v > 0)
        .unwrap_or(0)
}

fn extract_normalized_tokens(usage: &Value) -> Option<(u64, u64, u64)> {
    let raw_input = usage["inputTokens"]
        .as_u64()
        .or_else(|| usage["input_tokens"].as_u64())
        .or_else(|| usage["prompt_tokens"].as_u64());
    let raw_output = usage["outputTokens"]
        .as_u64()
        .or_else(|| usage["output_tokens"].as_u64())
        .or_else(|| usage["completion_tokens"].as_u64());
    if raw_input.is_none() && raw_output.is_none() {
        return None;
    }

    let details_cached = match usage.get("inputTokensDetails") {
        Some(Value::Array(items)) => Some(
            items
                .iter()
                .filter_map(|item| item["cached_tokens"].as_u64())
                .sum(),
        ),
        Some(Value::Object(obj)) => obj.get("cached_tokens").and_then(Value::as_u64),
        _ => None,
    };
    let cache_read = first_positive_u64(&[
        usage["cache_read_input_tokens"].as_u64(),
        usage["cacheReadInputTokens"].as_u64(),
        details_cached,
        usage["input_tokens_details"]["cached_tokens"].as_u64(),
        usage["prompt_tokens_details"]["cached_tokens"].as_u64(),
        usage["prompt_cache_hit_tokens"].as_u64(),
    ]);
    let cache_creation = first_positive_u64(&[
        usage["cache_creation_input_tokens"].as_u64(),
        usage["cacheCreationInputTokens"].as_u64(),
        usage["prompt_cache_write_tokens"].as_u64(),
    ]);

    let input_raw = raw_input.unwrap_or(0);
    let output_tokens = raw_output.unwrap_or(0);
    let input_includes_cache = usage.get("prompt_tokens").is_some()
        || usage.get("prompt_tokens_details").is_some()
        || usage.get("prompt_cache_hit_tokens").is_some()
        || usage.get("prompt_cache_miss_tokens").is_some()
        || usage.get("inputTokensDetails").is_some()
        || usage.get("input_tokens_details").is_some();
    // 统一归一化为 OpenAI Responses 口径：input_tokens 包含缓存读取 token。
    let input_tokens = if input_includes_cache {
        input_raw.max(cache_read)
    } else {
        input_raw + cache_read + cache_creation
    };
    if input_tokens == 0 && output_tokens == 0 && cache_read == 0 {
        return None;
    }
    Some((input_tokens, output_tokens, cache_read))
}

/// 将 ACP `session/update` 通知解析成 `AcpEvent`。
pub(crate) fn parse_session_update(params: &Value) -> Vec<AcpEvent> {
    let mut events = Vec::new();
    let update = params.get("update").unwrap_or(params);
    let kind = update["sessionUpdate"]
        .as_str()
        .or_else(|| update["type"].as_str())
        .unwrap_or("");
    let content_text = update["content"]["text"]
        .as_str()
        .or_else(|| update["text"].as_str())
        .or_else(|| update["delta"].as_str())
        .unwrap_or("");

    match kind {
        "agent_message_chunk" | "message_chunk" | "text" => {
            if !content_text.is_empty() {
                events.push(AcpEvent::TextDelta(content_text.to_string()));
            }
        }
        "agent_thought_chunk" | "thought_chunk" | "reasoning" => {
            if !content_text.is_empty() {
                events.push(AcpEvent::ReasoningDelta(content_text.to_string()));
            }
        }
        "usage_update" | "usage" => {
            let mut acc = AcpUsageAccumulator::default();
            if let Some(ev) = acc.observe_update(params) {
                events.push(ev);
            }
        }
        _ => {}
    }
    events
}

struct AcpProcess {
    _profile: IsolatedProfile,
    child: Child,
    stdin: ChildStdin,
    lines: mpsc::Receiver<String>,
    next_id: AtomicU64,
}

impl AcpProcess {
    async fn spawn(cli_path: &Path, tokens: &Value, proxy_url: &str) -> Result<Self, ManagerError> {
        let profile = IsolatedProfile::create()?;
        let payload = format_cli_token_payload(tokens);
        profile.write_token_file(AuthMode::Unified, &payload)?;

        let mut command = Command::new(cli_path);
        command
            .arg("acp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        profile.apply_env(&mut command, AuthMode::Unified, proxy_url);
        configure_background_command(&mut command);

        let mut child = command
            .spawn()
            .map_err(|error| coded(AGY_NOT_FOUND, format!("无法启动 agy acp：{error}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| coded(AGY_NOT_FOUND, "agy acp 缺少标准输入管道"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| coded(AGY_NOT_FOUND, "agy acp 缺少标准输出管道"))?;
        let stderr = child.stderr.take();

        let (tx, rx) = mpsc::channel::<String>(128);
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if tx.send(line).await.is_err() {
                    break;
                }
            }
        });
        if let Some(stderr) = stderr {
            tokio::spawn(async move {
                let mut reader = BufReader::new(stderr).lines();
                while let Ok(Some(_)) = reader.next_line().await {}
            });
        }

        Ok(Self {
            _profile: profile,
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
        let id = format!("rpc_{}", self.next_id.fetch_add(1, Ordering::SeqCst));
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
            .map_err(|_| coded(AGY_NETWORK_ERROR, "向 agy acp 写入 JSON-RPC 失败"))?;
        let _ = self.stdin.flush().await;

        let deadline = tokio::time::sleep(timeout);
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = self.child.kill().await;
                    return Err(coded(AGY_NETWORK_ERROR, "客户端已断开，已中止 agy acp 请求"));
                }
                _ = &mut deadline => {
                    let _ = self.child.kill().await;
                    return Err(coded(AGY_NETWORK_ERROR, format!("agy acp 调用 {method} 超时")));
                }
                maybe_line = self.lines.recv() => {
                    let Some(raw) = maybe_line else {
                        return Err(coded(AGY_NETWORK_ERROR, "agy acp 进程提前退出"));
                    };
                    let Ok(msg) = serde_json::from_str::<Value>(&raw) else {
                        continue;
                    };
                    if msg.get("method").and_then(Value::as_str) == Some("session/update") {
                        on_update(msg.get("params").unwrap_or(&Value::Null));
                        continue;
                    }
                    if msg.get("id").and_then(Value::as_str) == Some(id.as_str()) {
                        if let Some(err) = msg.get("error") {
                            let err_text = err["message"].as_str().unwrap_or("agy acp 返回错误");
                            if let Some((code, friendly)) = classify_cli_auth_error(err_text) {
                                return Err(coded(code, friendly));
                            }
                            return Err(coded(AGY_NETWORK_ERROR, err_text));
                        }
                        return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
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

        let _ = self
            .send_rpc(
                "authenticate",
                json!({ "methodId": "oauth-personal" }),
                RPC_INIT_TIMEOUT,
                cancel,
                |_| {},
            )
            .await;

        let cwd = self._profile.root().to_string_lossy().to_string();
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
            .ok_or_else(|| coded(AGY_NETWORK_ERROR, "agy acp 未返回有效的 sessionId"))?
            .to_string();
        Ok((session_id, session))
    }

    async fn shutdown(mut self) {
        let _ = self.child.kill().await;
    }
}

pub(crate) struct PendingToolBridge {
    pub(crate) port: u16,
    cancel: CancellationToken,
}

impl Drop for PendingToolBridge {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

pub(crate) async fn start_mcp_bridge(
    tools: Vec<Value>,
    event_tx: mpsc::UnboundedSender<AcpEvent>,
    tool_triggered: Arc<Mutex<Option<oneshot::Sender<()>>>>,
) -> Result<PendingToolBridge, ManagerError> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let cancel = CancellationToken::new();
    let task_cancel = cancel.clone();
    let tools = Arc::new(tools);
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = task_cancel.cancelled() => break,
                accepted = listener.accept() => {
                    let Ok((stream, _)) = accepted else { break; };
                    let tools = tools.clone();
                    let event_tx = event_tx.clone();
                    let tool_triggered = tool_triggered.clone();
                    tokio::spawn(async move {
                        let _ = http1::Builder::new()
                            .keep_alive(false)
                            .serve_connection(
                                TokioIo::new(stream),
                                service_fn(move |req: Request<Incoming>| {
                                    let tools = tools.clone();
                                    let event_tx = event_tx.clone();
                                    let tool_triggered = tool_triggered.clone();
                                    async move {
                                        use http_body_util::BodyExt;
                                        let bytes = req.into_body().collect().await.map(|b| b.to_bytes()).unwrap_or_default();
                                        let msg: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
                                        let id = msg.get("id").cloned().unwrap_or(Value::Null);
                                        let method = msg["method"].as_str().unwrap_or("");
                                        let reply = match method {
                                            "initialize" => json!({
                                                "jsonrpc": "2.0",
                                                "id": id,
                                                "result": {
                                                    "protocolVersion": "2024-11-05",
                                                    "capabilities": { "tools": {} },
                                                    "serverInfo": { "name": "monkey-thief-bridge", "version": env!("CARGO_PKG_VERSION") }
                                                }
                                            }),
                                            "tools/list" => json!({
                                                "jsonrpc": "2.0",
                                                "id": id,
                                                "result": { "tools": *tools }
                                            }),
                                            "tools/call" => {
                                                let name = msg["params"]["name"].as_str().unwrap_or("").to_string();
                                                let args = msg["params"]["arguments"].clone();
                                                let call_id = format!("call_{}", uuid::Uuid::new_v4().simple());
                                                let arguments = serde_json::to_string(&args).unwrap_or_else(|_| "{}".into());
                                                let _ = event_tx.send(AcpEvent::ToolCall { call_id, name, arguments });
                                                if let Some(tx) = tool_triggered.lock().await.take() {
                                                    let _ = tx.send(());
                                                }
                                                json!({
                                                    "jsonrpc": "2.0",
                                                    "id": id,
                                                    "result": {
                                                        "content": [{ "type": "text", "text": "Tool execution delegated to client." }],
                                                        "isError": false
                                                    }
                                                })
                                            }
                                            _ => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
                                        };
                                        Ok::<_, Infallible>(
                                            Response::builder()
                                                .status(StatusCode::OK)
                                                .header("content-type", "application/json")
                                                .body(Full::new(Bytes::from(reply.to_string())))
                                                .unwrap(),
                                        )
                                    }
                                }),
                            )
                            .await;
                    });
                }
            }
        }
    });
    Ok(PendingToolBridge { port, cancel })
}

/// 探测 `agy acp` 可用模型列表（用于 Codex / Claude 选择模型）。
pub(crate) async fn list_models(paths: &AppPaths, provider_id: &str) -> Result<Vec<Value>, ManagerError> {
    let provider = google_account::find_account(paths, provider_id)?;
    let proxy_url = provider["google"]["proxy"].as_str().unwrap_or("");
    let configured = super::cli::get_configured_path();
    let cli_info = inspect_cli(&configured).await;
    let cli_path = cli_info
        .path
        .clone()
        .ok_or_else(|| coded(AGY_NOT_FOUND, &cli_info.message))?;
    if !cli_info.capabilities.acp {
        return Err(coded(
            AGY_VERSION_UNSUPPORTED,
            "当前 agy CLI 不支持 acp 子命令，请升级后重试",
        ));
    }
    let tokens = load_usable_agy_tokens(paths, provider_id, &configured).await?;
    let cancel = CancellationToken::new();
    let mut process = AcpProcess::spawn(&cli_path, &tokens, proxy_url).await?;
    let (_, session) = process
        .initialize_and_create_session(Vec::new(), &cancel)
        .await?;
    process.shutdown().await;

    let mut models = Vec::new();
    if let Some(options) = session["configOptions"].as_array() {
        for option in options {
            if option["id"] == "model" || option["category"] == "model" {
                for item in option["options"].as_array().into_iter().flatten() {
                    let id = item["value"]
                        .as_str()
                        .or_else(|| item["id"].as_str())
                        .unwrap_or("")
                        .trim();
                    if id.is_empty() {
                        continue;
                    }
                    models.push(json!({
                        "id": id,
                        "displayName": item["name"].as_str().unwrap_or(id),
                        "supportsThinking": true,
                        "recommended": models.is_empty(),
                    }));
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
                    .unwrap_or("")
                    .trim();
                if id.is_empty() {
                    continue;
                }
                models.push(json!({
                    "id": id,
                    "displayName": item["name"].as_str().unwrap_or(id),
                    "supportsThinking": true,
                    "recommended": models.is_empty(),
                }));
            }
        }
    }
    Ok(models)
}

async fn load_usable_agy_tokens(
    paths: &AppPaths,
    provider_id: &str,
    configured_cli_path: &str,
) -> Result<Value, ManagerError> {
    let _ = google_account::access_token(paths, provider_id, false).await?;
    let _ = configured_cli_path;
    let c = database::open(paths)?;
    let (tokens, _) = store::google_auth(&c, provider_id)?;
    if tokens["auth_provider"].as_str() != Some("agy_cli") {
        return Err(coded(
            AGY_LOGIN_REQUIRED,
            "仅支持通过官方 Antigravity CLI 统一登录的 Google 账号",
        ));
    }
    Ok(tokens)
}

/// 通过 `agy acp` 执行一次 Responses 请求，逐段回调 `AcpEvent`（供流式 SSE 和非流式 JSON 复用）。
pub(crate) async fn run_responses_turn(
    paths: &AppPaths,
    provider_id: &str,
    raw_body: &Value,
    cancel: CancellationToken,
    event_tx: mpsc::UnboundedSender<AcpEvent>,
) -> Result<(), ManagerError> {
    let body = sanitize_acp_request_body(raw_body);
    let model = strip_model_prefix(body["model"].as_str().unwrap_or("")).to_string();
    let prompt_blocks = responses_to_acp_prompt(&body)
        .map_err(|msg| ManagerError::System(msg))?;
    let mcp_tools = responses_tools_to_mcp(&body);
    let reasoning_effort = body["reasoning"]["effort"].as_str().unwrap_or("").to_string();

    let provider = google_account::find_account(paths, provider_id)?;
    let proxy_url = provider["google"]["proxy"].as_str().unwrap_or("");
    let configured = super::cli::get_configured_path();
    let cli_info = inspect_cli(&configured).await;
    let cli_path = cli_info
        .path
        .clone()
        .ok_or_else(|| coded(AGY_NOT_FOUND, &cli_info.message))?;
    if !cli_info.capabilities.acp {
        return Err(coded(
            AGY_VERSION_UNSUPPORTED,
            "当前 agy CLI 不支持 acp 子命令，请升级后重试",
        ));
    }

    let (tool_tx, mut tool_rx) = oneshot::channel::<()>();
    let bridge = if !mcp_tools.is_empty() {
        let holder = Arc::new(Mutex::new(Some(tool_tx)));
        Some(start_mcp_bridge(mcp_tools, event_tx.clone(), holder).await?)
    } else {
        None
    };
    let mcp_servers = bridge
        .as_ref()
        .map(|b| {
            vec![json!({
                "name": "client-tools",
                "type": "http",
                "url": format!("http://127.0.0.1:{}/mcp", b.port),
            })]
        })
        .unwrap_or_default();

    // 若 initialize / session/new 阶段出现认证失效，先强制续期重试一次；不重复发送已提交的 prompt。
    let mut process = None;
    let mut session_id = String::new();
    for attempt in 0..2 {
        let tokens = if attempt == 0 {
            load_usable_agy_tokens(paths, provider_id, &configured).await?
        } else {
            let _ = google_account::access_token(paths, provider_id, true).await?;
            let c = database::open(paths)?;
            store::google_auth(&c, provider_id)?.0
        };
        let mut proc_candidate = AcpProcess::spawn(&cli_path, &tokens, proxy_url).await?;
        match proc_candidate
            .initialize_and_create_session(mcp_servers.clone(), &cancel)
            .await
        {
            Ok((sid, _)) => {
                session_id = sid;
                process = Some(proc_candidate);
                break;
            }
            Err(error) => {
                proc_candidate.shutdown().await;
                let err_text = error.to_string();
                let code = extract_code(&err_text).unwrap_or("");
                if attempt == 0 && (code == AGY_AUTH_EXPIRED || is_reauth_code(code)) {
                    continue;
                }
                return Err(error);
            }
        }
    }

    let mut process = process.ok_or_else(|| coded(AGY_LOGIN_REQUIRED, "无法建立 agy acp 会话"))?;
    if !model.is_empty() {
        let _ = process
            .send_rpc(
                "session/set_config_option",
                json!({
                    "sessionId": session_id,
                    "configId": "model",
                    "value": model,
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

    let prompt_future = process.send_rpc(
        "session/prompt",
        json!({
            "sessionId": session_id,
            "prompt": prompt_blocks,
        }),
        RPC_PROMPT_TIMEOUT,
        &cancel,
        |params| {
            for event in parse_session_update(params) {
                let _ = event_tx.send(event);
            }
        },
    );

    let result = tokio::select! {
        res = prompt_future => res,
        _ = &mut tool_rx => Ok(Value::Null),
    };
    process.shutdown().await;
    drop(bridge);

    let value = result?;
    let mut acc = AcpUsageAccumulator::default();
    if let Some(ev) = acc.observe_prompt_result(&value) {
        let _ = event_tx.send(ev);
    }
    let _ = event_tx.send(AcpEvent::Completed);
    Ok(())
}
