use super::*;
use futures_util::{FutureExt, StreamExt};
use std::collections::BTreeMap;
use tokio::sync::mpsc;

enum Delta {
    Text(String),
    Reasoning(String),
    Tool(usize, Value),
}

pub(super) struct Parser {
    format: UpstreamFormat,
    pub allow_chat_reasoning: bool,
    pub response: ModelResponse,
    done: bool,
    calls: BTreeMap<usize, usize>,
    pub upstream_body: LogBody,
    pub client_body: LogBody,
}

impl Parser {
    pub fn new(format: UpstreamFormat) -> Self {
        Self {
            format,
            allow_chat_reasoning: false,
            response: ModelResponse::default(),
            done: false,
            calls: BTreeMap::new(),
            upstream_body: LogBody::default(),
            client_body: LogBody::default(),
        }
    }

    fn text(&mut self, text: &str, deltas: &mut Vec<Delta>) {
        if !text.is_empty() {
            self.response.text.push_str(text);
            deltas.push(Delta::Text(text.to_string()));
        }
    }

    fn reasoning(&mut self, text: &str, deltas: &mut Vec<Delta>) {
        if !text.is_empty() {
            self.response.reasoning.push_str(text);
            deltas.push(Delta::Reasoning(text.to_string()));
        }
    }

    fn tool(
        &mut self,
        source_index: usize,
        id: &str,
        name: &str,
        args: &str,
        deltas: &mut Vec<Delta>,
    ) {
        let index = *self.calls.entry(source_index).or_insert_with(|| {
            let index = self.response.tool_calls.len();
            self.response
                .tool_calls
                .push(json!({"id":"","type":"function","function":{"name":"","arguments":""}}));
            index
        });
        let call = &mut self.response.tool_calls[index];
        if !id.is_empty() {
            call["id"] = json!(id);
        }
        if !name.is_empty() {
            call["function"]["name"] = json!(name);
        }
        let mut arguments = call["function"]["arguments"]
            .as_str()
            .unwrap_or("")
            .to_string();
        arguments.push_str(args);
        call["function"]["arguments"] = json!(arguments);
        deltas.push(Delta::Tool(index, json!({"id":call["id"],"type":"function","function":{"name":call["function"]["name"],"arguments":args}})));
    }

    fn usage(&mut self, usage: &Value, input: &str, output: &str, cache: u64) {
        if !usage.is_object() {
            return;
        }
        self.response.usage_known = true;
        if !self.response.observed_usage.is_object() { self.response.observed_usage=json!({}); }
        self.response.observed_usage.as_object_mut().unwrap().extend(usage.as_object().unwrap().clone());
        if let Some(value) = usage[input].as_u64() {
            self.response.input_tokens = value;
        }
        if let Some(value) = usage[output].as_u64() {
            self.response.output_tokens = value;
        }
        self.response.cache_read_tokens = self.response.cache_read_tokens.max(cache);
        self.response.cache_input_tokens = if self.format == UpstreamFormat::Anthropic {
            self.response.input_tokens
                + self.response.cache_read_tokens
                + usage["cache_creation_input_tokens"].as_u64().unwrap_or(0)
        } else {
            self.response.input_tokens
        };
    }

    fn snapshot(&mut self, value: &Value, native: bool) -> Result<Vec<Delta>, String> {
        if self.format == UpstreamFormat::OpenAiResponses && value["status"] == "failed" {
            return Err("上游 Responses 生成失败".into());
        }
        if native {
            self.response.native = Some(value.clone());
        }
        if !native {
            let unsupported = match self.format {
                UpstreamFormat::OpenAiChat => {
                    self.unsupported_chat_content(&value["choices"][0]["message"])
                }
                UpstreamFormat::OpenAiResponses => value["output"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|item| {
                        // 可见思考和拒绝文本参与转换；加密思考状态不当作正文输出。
                        !matches!(
                            item["type"].as_str(),
                            Some("message" | "function_call" | "reasoning")
                        ) || item["content"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .any(|part| {
                                !matches!(
                                    part["type"].as_str(),
                                    Some("output_text" | "refusal" | "reasoning_text")
                                )
                            })
                            || item["summary"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .any(|part| part["type"] != "summary_text")
                    }),
                UpstreamFormat::Anthropic => value["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|block| {
                        !matches!(
                            block["type"].as_str(),
                            Some("text" | "tool_use" | "thinking" | "redacted_thinking")
                        )
                    }),
                UpstreamFormat::Gemini => value["candidates"][0]["content"]["parts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|part| {
                        part["thought"] == true
                            || part.get("thoughtSignature").is_some()
                            || (part.get("text").is_none() && part.get("functionCall").is_none())
                    }),
            };
            if unsupported {
                return Err("此上游内容需要使用同协议客户端".into());
            }
        }
        let mut parsed =
            parse_upstream_response(value, self.format).map_err(|_| "上游响应结构无效")?;
        let responses_output_omitted = self.format == UpstreamFormat::OpenAiResponses
            && value
                .get("output")
                .and_then(Value::as_array)
                .is_none_or(|items| items.is_empty())
            && parsed.text.is_empty()
            && parsed.reasoning.is_empty()
            && parsed.tool_calls.is_empty()
            && (!self.response.text.is_empty()
                || !self.response.reasoning.is_empty()
                || !self.response.tool_calls.is_empty());
        if native || responses_output_omitted {
            if parsed.text.is_empty() && !self.response.text.is_empty() {
                parsed.text = std::mem::take(&mut self.response.text);
            }
            if parsed.reasoning.is_empty() && !self.response.reasoning.is_empty() {
                parsed.reasoning = std::mem::take(&mut self.response.reasoning);
            }
            if parsed.tool_calls.is_empty() && !self.response.tool_calls.is_empty() {
                parsed.tool_calls = std::mem::take(&mut self.response.tool_calls);
            }
            if !parsed.usage_known && self.response.usage_known {
                parsed.input_tokens = self.response.input_tokens;
                parsed.output_tokens = self.response.output_tokens;
                parsed.cache_read_tokens = self.response.cache_read_tokens;
                parsed.cache_input_tokens = self.response.cache_input_tokens;
                parsed.usage_known = true;
                parsed.observed_usage = std::mem::take(&mut self.response.observed_usage);
            }
            if parsed.upstream_model.is_empty() && !self.response.upstream_model.is_empty() {
                parsed.upstream_model = std::mem::take(&mut self.response.upstream_model);
            }
            self.response = parsed;
            self.done = true;
            return Ok(Vec::new());
        }
        let mut deltas = Vec::new();
        if let Some(suffix) = parsed.reasoning.strip_prefix(&self.response.reasoning) {
            let suffix = suffix.to_string();
            self.reasoning(&suffix, &mut deltas);
        } else {
            return Err("上游最终思考与增量思考不一致".into());
        }
        if let Some(suffix) = parsed.text.strip_prefix(&self.response.text) {
            let suffix = suffix.to_string();
            self.text(&suffix, &mut deltas);
        } else {
            return Err("上游最终文本与增量文本不一致".into());
        }
        if parsed.tool_calls.len() < self.response.tool_calls.len() {
            return Err("上游最终结果缺少已收到的函数调用".into());
        }
        for (index, call) in parsed.tool_calls.iter().enumerate() {
            if index >= self.response.tool_calls.len() {
                self.tool(
                    index,
                    string(call.get("id")),
                    string(call["function"].get("name")),
                    string(call["function"].get("arguments")),
                    &mut deltas,
                );
            } else {
                let previous = string(self.response.tool_calls[index]["function"].get("arguments"));
                let next = string(call["function"].get("arguments"));
                if let Some(suffix) = next.strip_prefix(previous) {
                    if !suffix.is_empty() {
                        let source = self
                            .calls
                            .iter()
                            .find(|(_, value)| **value == index)
                            .map(|(key, _)| *key)
                            .unwrap_or(index);
                        self.tool(
                            source,
                            string(call.get("id")),
                            string(call["function"].get("name")),
                            suffix,
                            &mut deltas,
                        );
                    }
                } else {
                    return Err("上游最终函数参数与增量参数不一致".into());
                }
            }
        }
        self.response = parsed;
        self.done = true;
        Ok(deltas)
    }

    fn event(&mut self, event: &Value, native: bool) -> Result<Vec<Delta>, String> {
        if event.get("error").is_some_and(|value| !value.is_null()) {
            return Err(upstream_error_message(
                event.get("error").unwrap_or(event),
                "上游返回生成错误，请检查目标账号和上游服务",
            ));
        }
        let mut deltas = Vec::new();
        match self.format {
            UpstreamFormat::OpenAiChat => {
                if let Some(model) = event["model"].as_str() {
                    self.response.upstream_model = model.to_string();
                }
                self.usage(
                    &event["usage"],
                    "prompt_tokens",
                    "completion_tokens",
                    event["usage"]["prompt_tokens_details"]["cached_tokens"]
                        .as_u64()
                        .unwrap_or(0),
                );
                for choice in event["choices"].as_array().into_iter().flatten() {
                    if choice["index"].as_u64().unwrap_or(0) != 0 {
                        return Err("只支持单候选上游响应".into());
                    }
                    let delta = &choice["delta"];
                    if !native && self.unsupported_chat_content(delta) {
                        return Err("此上游内容需要使用同协议客户端".into());
                    }
                    if self.allow_chat_reasoning {
                        self.reasoning(string(delta.get("reasoning_content")), &mut deltas);
                    }
                    self.text(string(delta.get("content")), &mut deltas);
                    for call in delta["tool_calls"].as_array().into_iter().flatten() {
                        self.tool(
                            call["index"].as_u64().unwrap_or(0) as usize,
                            string(call.get("id")),
                            string(call["function"].get("name")),
                            string(call["function"].get("arguments")),
                            &mut deltas,
                        );
                    }
                    if let Some(reason) = choice["finish_reason"].as_str() {
                        self.response.finish_reason = reason.to_string();
                    }
                }
            }
            UpstreamFormat::OpenAiResponses => {
                let kind = string(event.get("type"));
                match kind {
                    "response.created" | "response.in_progress" => {
                        if let Some(model) = event["response"]["model"].as_str() {
                            self.response.upstream_model = model.to_string();
                        }
                    }
                    "response.output_text.delta" => {
                        self.text(string(event.get("delta")), &mut deltas)
                    }
                    "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                        self.reasoning(string(event.get("delta")), &mut deltas)
                    }
                    "response.refusal.delta" => self.text(string(event.get("delta")), &mut deltas),
                    "response.reasoning_summary_part.added"
                    | "response.reasoning_summary_part.done"
                    | "response.reasoning_summary_text.done"
                    | "response.reasoning_text.done"
                    | "response.refusal.done" => {}
                    "response.output_item.added" if event["item"]["type"] == "function_call" => {
                        let item = &event["item"];
                        self.tool(
                            event["output_index"].as_u64().unwrap_or(0) as usize,
                            string(item.get("call_id")),
                            string(item.get("name")),
                            string(item.get("arguments")),
                            &mut deltas,
                        );
                    }
                    "response.output_item.added" if event["item"]["type"] == "reasoning" => {}
                    "response.output_item.added"
                        if !native && event["item"]["type"] != "message" =>
                    {
                        return Err(format!(
                            "暂不支持转换 Responses 输出项：{}",
                            event["item"]["type"]
                        ))
                    }
                    "response.function_call_arguments.delta" => self.tool(
                        event["output_index"].as_u64().unwrap_or(0) as usize,
                        "",
                        "",
                        string(event.get("delta")),
                        &mut deltas,
                    ),
                    "response.completed" | "response.incomplete" => {
                        return self.snapshot(&event["response"], native)
                    }
                    "response.failed" | "error" => {
                        return Err(upstream_error_message(
                            event.get("error").unwrap_or(event),
                            "上游 Responses 生成失败",
                        ))
                    }
                    _ if !native
                        && (kind.contains("refusal")
                            || kind.contains("reasoning")
                            || kind.contains("audio")) =>
                    {
                        return Err(format!("暂不支持转换 Responses 事件：{kind}"))
                    }
                    _ => {}
                }
            }
            UpstreamFormat::Anthropic => match string(event.get("type")) {
                "message_start" => {
                    self.response.upstream_model =
                        string(event["message"].get("model")).to_string();
                    self.usage(
                        &event["message"]["usage"],
                        "input_tokens",
                        "output_tokens",
                        event["message"]["usage"]["cache_read_input_tokens"]
                            .as_u64()
                            .unwrap_or(0),
                    );
                }
                "content_block_start" => {
                    let block = &event["content_block"];
                    match string(block.get("type")) {
                        "text" => self.text(string(block.get("text")), &mut deltas),
                        "thinking" => self.reasoning(string(block.get("thinking")), &mut deltas),
                        "redacted_thinking" => {}
                        "tool_use" => {
                            let args = block
                                .get("input")
                                .filter(|v| v.as_object().is_some_and(|v| !v.is_empty()))
                                .map(Value::to_string)
                                .unwrap_or_default();
                            self.tool(
                                event["index"].as_u64().unwrap_or(0) as usize,
                                string(block.get("id")),
                                string(block.get("name")),
                                &args,
                                &mut deltas,
                            );
                        }
                        _ if !native => return Err("此上游内容需要使用 Anthropic 客户端".into()),
                        _ => {}
                    }
                }
                "content_block_delta" => {
                    let delta = &event["delta"];
                    match string(delta.get("type")) {
                        "text_delta" => self.text(string(delta.get("text")), &mut deltas),
                        "thinking_delta" => {
                            self.reasoning(string(delta.get("thinking")), &mut deltas)
                        }
                        "signature_delta" => {}
                        "input_json_delta" => self.tool(
                            event["index"].as_u64().unwrap_or(0) as usize,
                            "",
                            "",
                            string(delta.get("partial_json")),
                            &mut deltas,
                        ),
                        _ if !native => return Err("此上游内容需要使用 Anthropic 客户端".into()),
                        _ => {}
                    }
                }
                "message_delta" => {
                    self.response.finish_reason =
                        string(event["delta"].get("stop_reason")).to_string();
                    self.usage(
                        &event["usage"],
                        "input_tokens",
                        "output_tokens",
                        event["usage"]["cache_read_input_tokens"]
                            .as_u64()
                            .unwrap_or(0),
                    );
                }
                "message_stop" => self.done = true,
                "error" => {
                    return Err(upstream_error_message(
                        event.get("error").unwrap_or(event),
                        "上游 Anthropic 生成失败",
                    ))
                }
                _ => {}
            },
            UpstreamFormat::Gemini => {
                if let Some(model) = event["modelVersion"].as_str() {
                    self.response.upstream_model = model.to_string();
                }
                self.usage(
                    &event["usageMetadata"],
                    "promptTokenCount",
                    "candidatesTokenCount",
                    event["usageMetadata"]["cachedContentTokenCount"]
                        .as_u64()
                        .unwrap_or(0),
                );
                for candidate in event["candidates"].as_array().into_iter().flatten() {
                    for part in candidate["content"]["parts"]
                        .as_array()
                        .into_iter()
                        .flatten()
                    {
                        if !native
                            && (part["thought"] == true
                                || part.get("inlineData").is_some()
                                || part.get("thoughtSignature").is_some())
                        {
                            return Err("此上游内容需要使用 Gemini 客户端".into());
                        }
                        self.text(string(part.get("text")), &mut deltas);
                        if let Some(call) = part.get("functionCall") {
                            let index = self.response.tool_calls.len();
                            let id = call["id"].as_str().map(str::to_string).unwrap_or_else(|| {
                                format!("call_{}", uuid::Uuid::new_v4().simple())
                            });
                            self.tool(
                                index,
                                &id,
                                string(call.get("name")),
                                &call
                                    .get("args")
                                    .cloned()
                                    .unwrap_or_else(|| json!({}))
                                    .to_string(),
                                &mut deltas,
                            );
                        }
                    }
                    if let Some(reason) = candidate["finishReason"].as_str() {
                        self.response.finish_reason = reason.to_string();
                        self.done = true;
                    }
                }
                if event["promptFeedback"]["blockReason"].is_string() {
                    return Err("Gemini 拒绝了此请求".into());
                }
            }
        }
        Ok(deltas)
    }

    fn unsupported_chat_content(&self, content: &Value) -> bool {
        ["refusal", "audio"]
            .iter()
            .any(|key| content.get(key).is_some_and(|value| !value.is_null() && value != ""))
            || match &content["reasoning_content"] {
                Value::Null => false,
                Value::String(text) => !text.is_empty() && !self.allow_chat_reasoning,
                _ => true,
            }
    }
}

fn string(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or("")
}

pub(super) fn declares_sse(headers: &HeaderMap) -> bool {
    headers
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|media_type| media_type.trim().eq_ignore_ascii_case("text/event-stream"))
}

// 有些上游省略了 Content-Type，SSE 字段名也可能跨网络分块。
fn sniff_sse(bytes: &[u8]) -> Option<bool> {
    const LIMIT: usize = 1024;
    const FIELDS: &[&[u8]] = &[b"event:", b"data:", b"id:", b"retry:", b":"];
    let prefix = bytes[..bytes.len().min(LIMIT)].trim_ascii_start();
    if FIELDS.iter().any(|field| prefix.starts_with(field)) {
        Some(true)
    } else if bytes.len() < LIMIT && FIELDS.iter().any(|field| field.starts_with(prefix)) {
        None
    } else {
        Some(false)
    }
}

// 字节级缓存直到完整帧，避免网络分块拆开中文或 CRLF。
fn boundary(bytes: &[u8]) -> Option<(usize, usize)> {
    bytes
        .windows(2)
        .position(|v| v == b"\n\n")
        .map(|index| (index, 2))
        .into_iter()
        .chain(
            bytes
                .windows(4)
                .position(|v| v == b"\r\n\r\n")
                .map(|index| (index, 4)),
        )
        .min_by_key(|(index, _)| *index)
}

fn frame_data(frame: &[u8]) -> Result<String, String> {
    let frame = std::str::from_utf8(frame).map_err(|_| "上游 SSE 包含无效 UTF-8")?;
    Ok(frame
        .lines()
        .filter_map(|line| {
            line.strip_prefix("data:")
                .map(|value| value.strip_prefix(' ').unwrap_or(value))
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

pub(super) async fn consume(
    upstream: reqwest::Response,
    declared_sse: bool,
    parser: &mut Parser,
    mut output: Option<(
        &mpsc::Sender<Result<Frame<Bytes>, Infallible>>,
        &mut Encoder,
    )>,
    native: bool,
    tracking: &mut Option<KeyRequest>,
) -> Result<(), String> {
    let status = upstream.status().as_u16();
    let mut is_sse = declared_sse.then_some(true);
    let mut pending = Vec::new();
    let mut stream = upstream.bytes_stream();
    let mut total = 0;
    loop {
        let chunk = if let Some((sender, _)) = output.as_ref() {
            futures_util::select! {
                _ = sender.closed().fuse() => return Err("客户端已断开".into()),
                chunk = stream.next().fuse() => chunk,
            }
        } else {
            stream.next().await
        };
        let Some(chunk) = chunk else {
            break;
        };
        let chunk = chunk.map_err(|_| "上游连接中断")?;
        parser.upstream_body.push(&chunk);
        total += chunk.len();
        if total > MAX_BODY_SIZE {
            return Err("上游响应超过 32 MiB".into());
        }
        pending.extend_from_slice(&chunk);
        let observed = if is_sse.is_some() {
            &chunk[..]
        } else {
            let Some(detected) = sniff_sse(&pending) else {
                continue;
            };
            is_sse = Some(detected);
            if let Some(tracking) = tracking {
                tracking.response(status, detected);
            }
            &pending[..]
        };
        if let Some(tracking) = tracking {
            tracking.observe(observed);
        }
        if is_sse != Some(true) {
            continue;
        }
        while let Some((index, size)) = boundary(&pending) {
            let frame: Vec<_> = pending.drain(..index + size).collect();
            relay_frame(&frame, parser, &mut output, native).await?;
        }
        if pending.len() > 4 * 1024 * 1024 {
            return Err("上游单个 SSE 帧过大".into());
        }
    }
    let is_sse = is_sse == Some(true);
    if is_sse {
        if !pending.is_empty() {
            relay_frame(&pending, parser, &mut output, native).await?;
        }
        if !parser.done {
            return Err("上游流提前结束，缺少完成事件".into());
        }
    } else {
        let value: Value =
            serde_json::from_slice(&pending).map_err(|_| "上游返回不是有效 JSON 或 SSE")?;
        if value.get("error").is_some_and(|v| !v.is_null()) {
            return Err(upstream_error_message(
                value.get("error").unwrap_or(&value),
                "上游返回生成错误",
            ));
        }
        if parser.format == UpstreamFormat::OpenAiResponses
            && !matches!(value["status"].as_str(), Some("completed" | "incomplete"))
        {
            return Err("上游 Responses 未完成".into());
        }
        let deltas = parser.snapshot(&value, native)?;
        if let Some((sender, encoder)) = &mut output {
            // 上游忽略 stream 返回 JSON 时仍用完整生命周期输出，无法提前产生内容。
            send(sender, &mut parser.client_body, encoder.begin()).await?;
            for delta in deltas {
                send(sender, &mut parser.client_body, encoder.delta(delta)).await?;
            }
        }
    }
    if let Some((sender, encoder)) = &mut output {
        if !native || !is_sse {
            if !native {
                validate_tool_calls(&parser.response)?;
            }
            send(
                sender,
                &mut parser.client_body,
                encoder.finish(&parser.response),
            )
            .await?;
        }
    }
    Ok(())
}

async fn relay_frame(
    frame: &[u8],
    parser: &mut Parser,
    output: &mut Option<(
        &mpsc::Sender<Result<Frame<Bytes>, Infallible>>,
        &mut Encoder,
    )>,
    native: bool,
) -> Result<(), String> {
    let data = frame_data(frame)?;
    let deltas = if data == "[DONE]" {
        if parser.format != UpstreamFormat::OpenAiChat || parser.response.finish_reason.is_empty() {
            return Err("上游流缺少结束原因".into());
        }
        parser.done = true;
        Vec::new()
    } else if data.is_empty() {
        Vec::new()
    } else {
        let event: Value = serde_json::from_str(&data).map_err(|_| "上游 SSE 不是有效 JSON")?;
        parser.event(&event, native)?
    };
    if let Some((sender, encoder)) = output {
        if native {
            send(
                sender,
                &mut parser.client_body,
                String::from_utf8(frame.to_vec()).map_err(|_| "上游 SSE 编码无效")?,
            )
            .await?;
        } else {
            if !parser.response.upstream_model.is_empty() {
                encoder.model = parser.response.upstream_model.clone();
            }
            send(sender, &mut parser.client_body, encoder.begin()).await?;
            for delta in deltas {
                send(sender, &mut parser.client_body, encoder.delta(delta)).await?;
            }
        }
    }
    Ok(())
}

async fn send(
    sender: &mpsc::Sender<Result<Frame<Bytes>, Infallible>>,
    body: &mut LogBody,
    data: String,
) -> Result<(), String> {
    if !data.is_empty() {
        body.push(data.as_bytes());
        sender
            .send(Ok(Frame::data(Bytes::from(data))))
            .await
            .map_err(|_| "客户端已断开")?;
    }
    Ok(())
}

fn upstream_error_message(value: &Value, fallback: &str) -> String {
    for candidate in [
        value.get("message"),
        value.get("detail").and_then(|detail| detail.get("message")),
        value.get("error").and_then(|error| error.get("message")),
        value
            .get("response")
            .and_then(|response| response.get("error"))
            .and_then(|error| error.get("message")),
        value.get("code"),
    ] {
        if let Some(message) = candidate.and_then(Value::as_str).filter(|v| !v.trim().is_empty()) {
            return message.chars().take(800).collect();
        }
    }
    value
        .as_str()
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.chars().take(800).collect())
        .unwrap_or_else(|| fallback.to_string())
}

pub(super) struct Encoder {
    protocol: Protocol,
    model: String,
    id: String,
    message_id: String,
    started: bool,
    calls: BTreeMap<usize, Value>,
    sequence: u64,
    claude_block_index: usize,
    claude_active_block: Option<(&'static str, usize)>,
}

impl Encoder {
    pub fn set_message_id(&mut self, id: String) {
        self.message_id = id;
    }

    pub fn new(protocol: Protocol, model: &str) -> Self {
        Self {
            protocol,
            model: model.to_string(),
            id: format!("resp_{}", uuid::Uuid::new_v4().simple()),
            message_id: format!("msg_{}", uuid::Uuid::new_v4().simple()),
            started: false,
            calls: BTreeMap::new(),
            sequence: 0,
            claude_block_index: 0,
            claude_active_block: None,
        }
    }

    fn switch_claude_block(&mut self, kind: &'static str) -> String {
        if let Some((active, _)) = self.claude_active_block {
            if active == kind {
                return String::new();
            }
        }
        let mut result = String::new();
        if let Some((_, active_index)) = self.claude_active_block.take() {
            result.push_str(&self.event(json!({"type":"content_block_stop","index":active_index})));
        }
        let index = self.claude_block_index;
        self.claude_block_index += 1;
        let block = if kind == "thinking" {
            json!({"type":"thinking","thinking":""})
        } else {
            json!({"type":"text","text":""})
        };
        result.push_str(&self.event(json!({"type":"content_block_start","index":index,"content_block":block})));
        self.claude_active_block = Some((kind, index));
        result
    }

    fn event(&mut self, mut value: Value) -> String {
        if self.protocol == Protocol::Responses {
            value["sequence_number"] = json!(self.sequence);
            self.sequence += 1;
        }
        if matches!(self.protocol, Protocol::Responses | Protocol::Claude) {
            format!("event: {}\ndata: {value}\n\n", string(value.get("type")))
        } else {
            format!("data: {value}\n\n")
        }
    }

    fn chat(&mut self, delta: Value, finish: Value) -> String {
        self.event(json!({"id":self.id,"object":"chat.completion.chunk","created":chrono::Utc::now().timestamp(),"model":self.model,"choices":[{"index":0,"delta":delta,"finish_reason":finish}]}))
    }

    fn begin(&mut self) -> String {
        if self.started {
            return String::new();
        }
        self.started = true;
        match self.protocol {
            Protocol::Chat => self.chat(json!({"role":"assistant","content":""}), Value::Null),
            Protocol::Responses => {
                let response = json!({"id":self.id,"object":"response","created_at":chrono::Utc::now().timestamp(),"status":"in_progress","model":self.model,"output":[]});
                let mut result = self.event(json!({"type":"response.created","response":response}));
                result.push_str(
                    &self.event(json!({"type":"response.in_progress","response":response})),
                );
                result.push_str(&self.event(json!({"type":"response.output_item.added","output_index":0,"item":{"id":self.message_id,"type":"message","role":"assistant","status":"in_progress","content":[]}})));
                result.push_str(&self.event(json!({"type":"response.content_part.added","item_id":self.message_id,"output_index":0,"content_index":0,"part":{"type":"output_text","text":"","annotations":[]}})));
                result
            }
            Protocol::Claude => self.event(json!({"type":"message_start","message":{"id":self.message_id,"type":"message","role":"assistant","model":self.model,"content":[],"stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":0,"output_tokens":0}}})),
            Protocol::Gemini => String::new(),
        }
    }

    fn delta(&mut self, delta: Delta) -> String {
        match delta {
            Delta::Reasoning(text) => match self.protocol {
                Protocol::Chat => self.chat(json!({"reasoning_content":text}), Value::Null),
                Protocol::Gemini => self.event(json!({"candidates":[{"index":0,"content":{"role":"model","parts":[{"text":text,"thought":true}]}}],"modelVersion":self.model})),
                Protocol::Claude => {
                    let mut result = self.switch_claude_block("thinking");
                    let index = self.claude_active_block.unwrap().1;
                    result.push_str(&self.event(json!({"type":"content_block_delta","index":index,"delta":{"type":"thinking_delta","thinking":text}})));
                    result
                }
                // Responses 需要内容块生命周期，在完成时输出独立的思考块。
                Protocol::Responses => String::new(),
            },
            Delta::Text(text) => match self.protocol {
                Protocol::Chat => self.chat(json!({"content":text}), Value::Null),
                Protocol::Responses => self.event(json!({"type":"response.output_text.delta","item_id":self.message_id,"output_index":0,"content_index":0,"delta":text})),
                Protocol::Claude => {
                    let mut result = self.switch_claude_block("text");
                    let index = self.claude_active_block.unwrap().1;
                    result.push_str(&self.event(json!({"type":"content_block_delta","index":index,"delta":{"type":"text_delta","text":text}})));
                    result
                }
                Protocol::Gemini => self.event(json!({"candidates":[{"index":0,"content":{"role":"model","parts":[{"text":text}]}}],"modelVersion":self.model})),
            },
            Delta::Tool(index, call) => {
                let first = !self.calls.contains_key(&index);
                self.calls.insert(index, call.clone());
                match self.protocol {
                    Protocol::Chat => {
                        let mut delta = json!({"index":index,"type":"function","function":{"arguments":call["function"]["arguments"]}});
                        if first { delta["id"] = call["id"].clone(); delta["function"]["name"] = call["function"]["name"].clone(); }
                        self.chat(json!({"tool_calls":[delta]}), Value::Null)
                    }
                    Protocol::Responses => {
                        let mut result = String::new();
                        if first { result.push_str(&self.event(json!({"type":"response.output_item.added","output_index":index+1,"item":{"id":format!("fc_{}_{}",self.id,index),"type":"function_call","call_id":call["id"],"name":call["function"]["name"],"arguments":"","status":"in_progress"}}))); }
                        if let Some(args) = call["function"]["arguments"].as_str().filter(|v| !v.is_empty()) { result.push_str(&self.event(json!({"type":"response.function_call_arguments.delta","item_id":format!("fc_{}_{}",self.id,index),"output_index":index+1,"delta":args}))); }
                        result
                    }
                    // Anthropic 块需要依次闭合，Gemini 函数参数需要完整 JSON。
                    Protocol::Claude | Protocol::Gemini => String::new(),
                }
            }
        }
    }

    fn finish(&mut self, response: &ModelResponse) -> String {
        match self.protocol {
            Protocol::Chat => {
                let mut result = self.chat(json!({}), json!(finish_reason(response)));
                result.push_str(&self.event(json!({"id":self.id,"object":"chat.completion.chunk","created":chrono::Utc::now().timestamp(),"model":self.model,"choices":[],"usage":openai_usage(response)})));
                result.push_str("data: [DONE]\n\n");
                result
            }
            Protocol::Responses => {
                let mut snapshot = response_value(self.protocol, response, &self.model);
                snapshot["id"] = json!(self.id);
                snapshot["output"][0]["id"] = json!(self.message_id);
                let mut result = self.event(json!({"type":"response.output_text.done","item_id":self.message_id,"output_index":0,"content_index":0,"text":response.text}));
                result.push_str(&self.event(json!({"type":"response.content_part.done","item_id":self.message_id,"output_index":0,"content_index":0,"part":snapshot["output"][0]["content"][0]})));
                result.push_str(&self.event(json!({"type":"response.output_item.done","output_index":0,"item":snapshot["output"][0]})));
                for (index, item) in snapshot["output"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .enumerate()
                    .skip(1)
                {
                    if item["type"] == "reasoning" {
                        result.push_str(&self.event(json!({"type":"response.output_item.added","output_index":index,"item":{"id":item["id"],"type":"reasoning","summary":[]}})));
                        result.push_str(&self.event(json!({"type":"response.reasoning_summary_part.added","item_id":item["id"],"output_index":index,"summary_index":0,"part":{"type":"summary_text","text":""}})));
                        result.push_str(&self.event(json!({"type":"response.reasoning_summary_text.delta","item_id":item["id"],"output_index":index,"summary_index":0,"delta":response.reasoning})));
                        result.push_str(&self.event(json!({"type":"response.reasoning_summary_text.done","item_id":item["id"],"output_index":index,"summary_index":0,"text":response.reasoning})));
                        result.push_str(&self.event(json!({"type":"response.reasoning_summary_part.done","item_id":item["id"],"output_index":index,"summary_index":0,"part":item["summary"][0]})));
                        result.push_str(&self.event(json!({"type":"response.output_item.done","output_index":index,"item":item})));
                        continue;
                    }
                    item["id"] = json!(format!("fc_{}_{}", self.id, index - 1));
                    result.push_str(&self.event(json!({"type":"response.function_call_arguments.done","item_id":item["id"],"output_index":index,"arguments":item["arguments"],"name":item["name"]})));
                    result.push_str(&self.event(json!({"type":"response.output_item.done","output_index":index,"item":item})));
                }
                result.push_str(&self.event(json!({"type":if snapshot["status"] == "incomplete" {"response.incomplete"} else {"response.completed"},"response":snapshot})));
                result
            }
            Protocol::Claude => {
                let snapshot = response_value(self.protocol, response, &self.model);
                let mut result = String::new();
                if let Some((_, active_index)) = self.claude_active_block.take() {
                    result.push_str(&self.event(json!({"type":"content_block_stop","index":active_index})));
                } else if self.claude_block_index == 0 && response.tool_calls.is_empty() {
                    result.push_str(&self.event(json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}})));
                    result.push_str(&self.event(json!({"type":"content_block_stop","index":0})));
                    self.claude_block_index = 1;
                }
                for call in &response.tool_calls {
                    let index = self.claude_block_index;
                    self.claude_block_index += 1;
                    result.push_str(&self.event(json!({"type":"content_block_start","index":index,"content_block":{"type":"tool_use","id":call["id"],"name":call["function"]["name"],"input":{}}})));
                    result.push_str(&self.event(json!({"type":"content_block_delta","index":index,"delta":{"type":"input_json_delta","partial_json":call["function"]["arguments"]}})));
                    result
                        .push_str(&self.event(json!({"type":"content_block_stop","index":index})));
                }
                result.push_str(&self.event(json!({"type":"message_delta","delta":{"stop_reason":snapshot["stop_reason"],"stop_sequence":null},"usage":snapshot["usage"]})));
                result.push_str(&self.event(json!({"type":"message_stop"})));
                result
            }
            Protocol::Gemini => {
                let mut snapshot = response_value(self.protocol, response, &self.model);
                snapshot["candidates"][0]["content"]["parts"]
                    .as_array_mut()
                    .unwrap()
                    .retain(|part| part.get("text").is_none());
                self.event(snapshot)
            }
        }
    }

    pub fn error(&mut self, message: &str) -> String {
        if self.protocol == Protocol::Responses {
            self.event(json!({"type":"response.failed","response":{"id":self.id,"object":"response","status":"failed","error":{"code":"gateway_error","message":message}}}))
        } else {
            self.event(json!({"type":"error","error":{"type":"gateway_error","message":message}}))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashscope_chat_reasoning_is_encoded_as_a_claude_thinking_block() {
        let mut parser = Parser::new(UpstreamFormat::OpenAiChat);
        parser.allow_chat_reasoning = true;
        let mut encoder = Encoder::new(Protocol::Claude, "qwen3.6-flash");
        let mut encoded = encoder.begin();
        for event in [
            json!({"choices":[{"delta":{"reasoning_content":"推理过程"}}]}),
            json!({"choices":[{"delta":{"content":"答复"},"finish_reason":"stop"}]}),
        ] {
            for delta in parser.event(&event, false).unwrap() {
                encoded.push_str(&encoder.delta(delta));
            }
        }
        encoded.push_str(&encoder.finish(&parser.response));
        assert!(encoded.contains(r#""thinking":"推理过程""#));
        assert!(encoded.contains(r#""text":"答复""#));
        assert!(
            encoded.find(r#""thinking":"推理过程""#).unwrap()
                < encoded.find(r#""text":"答复""#).unwrap(),
            "thinking 块必须在正文块之前输出"
        );
        assert!(encoded.contains("event: message_stop"));
    }

    #[test]
    fn empty_reasoning_is_accepted_and_inconsistent_final_output_is_rejected() {
        let mut parser = Parser::new(UpstreamFormat::OpenAiResponses);
        parser.event(&json!({"type":"response.output_item.added","item":{"type":"reasoning","summary":[]}}), false).unwrap();
        parser
            .event(
                &json!({"type":"response.output_text.delta","delta":" 正文 "}),
                false,
            )
            .unwrap();
        parser.event(&json!({"type":"response.completed","response":{"status":"completed","model":"real","output":[{"type":"reasoning","summary":[],"encrypted_content":"opaque"},{"type":"message","content":[{"type":"output_text","text":" 正文 "}]}],"usage":{"input_tokens":2,"output_tokens":1}}}), false).unwrap();
        assert_eq!(parser.response.text, " 正文 ");
        assert!(parser.done);
        let mut parser = Parser::new(UpstreamFormat::OpenAiResponses);
        parser
            .event(
                &json!({"type":"response.output_text.delta","delta":"不能丢失"}),
                false,
            )
            .unwrap();
        assert!(parser
            .event(
                &json!({"type":"response.completed","response":{"status":"completed","output":[]}}),
                false
            )
            .is_err());
        let mut parser = Parser::new(UpstreamFormat::OpenAiResponses);
        assert!(parser
            .event(
                &json!({"type":"response.reasoning_summary_text.delta","delta":"可见思考"}),
                false
            )
            .is_ok());
        assert_eq!(parser.response.reasoning, "可见思考");
        assert!(parser.snapshot(&json!({"status":"completed","output":[{"type":"reasoning","summary":[{"type":"summary_text","text":"不同思考"}]}]}), false).err().unwrap().contains("思考"));
    }

    #[test]
    fn responses_refusal_is_text_and_unsupported_events_keep_their_type() {
        let mut parser = Parser::new(UpstreamFormat::OpenAiResponses);
        parser
            .event(
                &json!({"type":"response.refusal.delta","delta":"无法协助该请求"}),
                false,
            )
            .unwrap();
        parser
            .event(
                &json!({"type":"response.refusal.done","refusal":"无法协助该请求"}),
                false,
            )
            .unwrap();
        parser.event(&json!({"type":"response.completed","response":{"status":"completed","output":[{"type":"message","content":[{"type":"refusal","refusal":"无法协助该请求"}]}],"usage":{"input_tokens":3,"output_tokens":2}}}), false).unwrap();
        assert_eq!(parser.response.text, "无法协助该请求");
        assert_eq!(parser.response.input_tokens, 3);
        assert!(parser.done);
        assert!(parser
            .event(
                &json!({"type":"response.output_audio.delta","delta":"bytes"}),
                false
            )
            .err()
            .unwrap()
            .contains("response.output_audio.delta"));
    }

    #[test]
    fn anthropic_sse_with_thinking_text_and_tools_converts_to_responses_sse() {
        let mut parser = Parser::new(UpstreamFormat::Anthropic);
        let mut encoder = Encoder::new(Protocol::Responses, "claude-sonnet-4-20250514");
        let mut encoded = encoder.begin();
        for event in [
            json!({"type":"message_start","message":{"model":"claude-sonnet-4-20250514","usage":{"input_tokens":10,"output_tokens":0,"cache_read_input_tokens":4}}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"先思考"}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig"}}),
            json!({"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"正在查询"}}),
            json!({"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"call_42","name":"get_weather","input":{}}}),
            json!({"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"city\":\"深圳\"}"}}),
            json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":12}}),
            json!({"type":"message_stop"}),
        ] {
            for delta in parser.event(&event, false).unwrap() {
                encoded.push_str(&encoder.delta(delta));
            }
        }
        validate_tool_calls(&parser.response).unwrap();
        encoded.push_str(&encoder.finish(&parser.response));
        assert!(encoded.contains("response.output_text.delta"));
        assert!(encoded.contains("response.function_call_arguments.delta"));
        assert!(encoded.contains("response.reasoning_summary_text.delta"));
        assert!(encoded.contains("call_42"));
        assert!(encoded.contains("response.completed"));
        assert_eq!(parser.response.cache_read_tokens, 4);
    }
}
