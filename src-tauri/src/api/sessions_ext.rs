use crate::api::workbuddy::detect::default_data_root;
use crate::core::error::ManagerError;
use crate::core::paths::{home_path, AppPaths};
use crate::core::settings::string_value;
use crate::core::workbuddy_store::WorkBuddyDomain;
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_SCAN_FILE_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) fn is_external_readonly_cli(cli: &str) -> bool {
    matches!(cli, "workbuddy" | "workbuddy-ai" | "antigravity")
}

/// 只读采集 WorkBuddy（国内版 / 国际版）与 Antigravity 的本地会话列表。
/// 仅在 cli_targets 中包含对应目标时执行扫描，避免无关调用或隔离测试读取宿主目录。
pub(crate) fn collect_external_sessions(
    _paths: &AppPaths,
    cli_targets: &[Value],
    previous_by_key: &HashMap<String, Value>,
    diagnostics: &mut Vec<Value>,
) -> Vec<Value> {
    let target_ids: HashSet<String> = cli_targets
        .iter()
        .map(|item| string_value(item.get("id")))
        .filter(|id| !id.is_empty())
        .collect();
    let include_wb_domestic = target_ids.contains("workbuddy");
    let include_wb_intl = target_ids.contains("workbuddy-ai");
    let include_antigravity =
        target_ids.contains("antigravity") || target_ids.contains("antigravity-cli");

    let mut sessions = Vec::new();
    if include_wb_domestic || include_wb_intl {
        sessions.extend(collect_workbuddy_sessions(
            include_wb_domestic,
            include_wb_intl,
            previous_by_key,
            diagnostics,
        ));
    }
    if include_antigravity {
        sessions.extend(collect_antigravity_sessions(previous_by_key, diagnostics));
    }
    sessions
}

pub(crate) fn session_cache_key(session: &Value) -> Option<String> {
    let cli = string_value(session.get("cli"));
    let ext_id = string_value(session.get("externalSessionId"));
    if !cli.is_empty() && !ext_id.is_empty() {
        return Some(format!("{cli}:{ext_id}"));
    }
    None
}

pub(crate) fn stable_session_id(cli: &str, external_id: &str) -> String {
    format!("{cli}:{external_id}")
}

/// 只读解析外部会话的完整消息与工具调用列表。
pub(crate) fn load_external_session_messages(
    session: &Value,
) -> Result<(Vec<Value>, Vec<Value>), ManagerError> {
    let cli = string_value(session.get("cli"));
    let raw_path = string_value(session.get("rawPath"));
    if raw_path.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let path = Path::new(&raw_path);
    if !path.is_file() {
        return Ok((Vec::new(), Vec::new()));
    }
    match cli.as_str() {
        "workbuddy" | "workbuddy-ai" => {
            if path.extension().and_then(|v| v.to_str()) == Some("jsonl") {
                let content = read_text_bounded(path)?;
                Ok(parse_workbuddy_jsonl_messages(&content))
            } else {
                Ok((Vec::new(), Vec::new()))
            }
        }
        "antigravity" => {
            if path.extension().and_then(|v| v.to_str()) == Some("jsonl") {
                let content = read_text_bounded(path)?;
                Ok(parse_antigravity_transcript_messages(&content))
            } else {
                Ok((Vec::new(), Vec::new()))
            }
        }
        _ => Ok((Vec::new(), Vec::new())),
    }
}

fn open_readonly_sqlite(db_path: &Path) -> Result<Connection, rusqlite::Error> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    match Connection::open_with_flags(db_path, flags) {
        Ok(conn) => {
            let _ = conn.busy_timeout(Duration::from_millis(1500));
            Ok(conn)
        }
        Err(_) => {
            let encoded = db_path
                .to_string_lossy()
                .replace('\\', "/")
                .replace(' ', "%20");
            let uri = if encoded.starts_with('/') {
                format!("file://{encoded}?mode=ro&immutable=1")
            } else {
                format!("file:///{encoded}?mode=ro&immutable=1")
            };
            Connection::open_with_flags(uri, flags | OpenFlags::SQLITE_OPEN_URI)
        }
    }
}

fn table_exists(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type IN ('table','view') AND name = ?1 LIMIT 1",
        [name],
        |_| Ok(true),
    )
    .unwrap_or(false)
}

fn table_columns(conn: &Connection, table: &str) -> HashSet<String> {
    let mut cols = HashSet::new();
    let sql = format!("PRAGMA table_info(\"{}\")", table.replace('"', "\"\""));
    if let Ok(mut stmt) = conn.prepare(&sql) {
        if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(1)) {
            for col in rows.flatten() {
                cols.insert(col);
            }
        }
    }
    cols
}

fn read_text_bounded(path: &Path) -> Result<String, ManagerError> {
    let meta = fs::metadata(path)?;
    if meta.len() > MAX_SCAN_FILE_BYTES {
        let bytes = fs::read(path)?;
        let start = bytes.len().saturating_sub(MAX_SCAN_FILE_BYTES as usize);
        let mut slice = &bytes[start..];
        if start > 0 {
            if let Some(pos) = slice.iter().position(|&b| b == b'\n') {
                slice = &slice[pos + 1..];
            }
        }
        return Ok(String::from_utf8_lossy(slice).into_owned());
    }
    Ok(fs::read_to_string(path)?)
}

fn file_modified_ms(path: &Path) -> u64 {
    fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(system_time_ms)
        .unwrap_or(0)
}

fn system_time_ms(value: SystemTime) -> Option<u64> {
    value
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as u64)
}

fn normalize_timestamp_ms(raw: i64) -> u64 {
    if raw <= 0 {
        return 0;
    }
    let val = raw as u64;
    if val >= 1_000_000_000_000_000 {
        // 纳秒 -> 毫秒
        val / 1_000_000
    } else if val >= 1_000_000_000_000 {
        // 已是毫秒
        val
    } else if val >= 1_000_000_000 {
        // 秒 -> 毫秒
        val * 1000
    } else {
        val
    }
}

fn parse_rfc3339_ms(value: Option<&Value>) -> u64 {
    let Some(raw) = value else {
        return 0;
    };
    if let Some(num) = raw.as_i64() {
        return normalize_timestamp_ms(num);
    }
    if let Some(text) = raw.as_str() {
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(text.trim()) {
            return dt.timestamp_millis().max(0) as u64;
        }
        if let Ok(num) = text.trim().parse::<i64>() {
            return normalize_timestamp_ms(num);
        }
    }
    0
}

fn truncate_text(text: &str, max_chars: usize) -> String {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = normalized.chars();
    let collected = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

fn basename(path: &str) -> String {
    if path.trim().is_empty() {
        return String::new();
    }
    Path::new(path)
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or(path)
        .to_string()
}

// ======================= WorkBuddy =======================

fn collect_workbuddy_roots(domain: WorkBuddyDomain) -> Vec<(String, PathBuf)> {
    let mut roots = Vec::new();
    let mut seen = HashSet::new();
    let default_root = default_data_root(domain);
    if default_root.is_dir() {
        let key = default_root.to_string_lossy().to_ascii_lowercase();
        if seen.insert(key) {
            let label = match domain {
                WorkBuddyDomain::Domestic => "WorkBuddy 默认实例",
                WorkBuddyDomain::International => "WorkBuddy AI 默认实例",
            };
            roots.push((label.to_string(), default_root));
        }
    }
    // 兼容可能存在的自定义后缀实例目录（如 ~/.workbuddy-*）。
    let home = home_path();
    let prefix = match domain {
        WorkBuddyDomain::Domestic => ".workbuddy-",
        WorkBuddyDomain::International => ".workbuddy-ai-",
    };
    if let Ok(entries) = fs::read_dir(&home) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|v| v.to_str()) else {
                continue;
            };
            if name == ".workbuddy-ai" && domain == WorkBuddyDomain::Domestic {
                continue;
            }
            if !name.starts_with(prefix) {
                continue;
            }
            if !path.join("workbuddy.db").is_file() {
                continue;
            }
            let key = path.to_string_lossy().to_ascii_lowercase();
            if seen.insert(key) {
                roots.push((name.to_string(), path));
            }
        }
    }
    roots
}

fn index_workbuddy_jsonl_files(root: &Path) -> HashMap<String, PathBuf> {
    let mut map = HashMap::new();
    let projects_dir = root.join("projects");
    let Ok(project_entries) = fs::read_dir(projects_dir) else {
        return map;
    };
    for proj in project_entries.flatten() {
        let proj_path = proj.path();
        if !proj_path.is_dir() {
            continue;
        }
        let Ok(files) = fs::read_dir(proj_path) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|v| v.to_str()) else {
                continue;
            };
            if !name.ends_with(".jsonl") || name.ends_with(".file-rollback.ndjson") {
                continue;
            }
            if let Some(stem) = name.strip_suffix(".jsonl") {
                map.entry(stem.to_string()).or_insert(path);
            }
        }
    }
    map
}

fn collect_workbuddy_sessions(
    include_domestic: bool,
    include_intl: bool,
    previous_by_key: &HashMap<String, Value>,
    diagnostics: &mut Vec<Value>,
) -> Vec<Value> {
    let mut merged: HashMap<String, Value> = HashMap::new();
    let mut domains = Vec::new();
    if include_domestic {
        domains.push((WorkBuddyDomain::Domestic, "workbuddy", "WorkBuddy"));
    }
    if include_intl {
        domains.push((WorkBuddyDomain::International, "workbuddy-ai", "WorkBuddy AI"));
    }
    for (domain, cli, cli_name) in domains {
        for (instance_label, root) in collect_workbuddy_roots(domain) {
            let db_path = root.join("workbuddy.db");
            if !db_path.is_file() {
                continue;
            }
            let jsonl_map = index_workbuddy_jsonl_files(&root);
            let conn = match open_readonly_sqlite(&db_path) {
                Ok(c) => c,
                Err(error) => {
                    diagnostics.push(json!({
                        "type": "session-scan-error",
                        "message": format!("读取 {instance_label} 数据库失败：{error}"),
                        "sourcePath": db_path.to_string_lossy().to_string(),
                    }));
                    continue;
                }
            };
            if !table_exists(&conn, "sessions") {
                continue;
            }
            let cols = table_columns(&conn, "sessions");
            let pick_col = |name: &str, fallback: &str| {
                if cols.contains(name) {
                    name.to_string()
                } else {
                    format!("{fallback} AS {name}")
                }
            };
            let where_clause = if cols.contains("deleted_at") {
                "WHERE deleted_at IS NULL"
            } else {
                ""
            };
            let sql = format!(
                "SELECT {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {} FROM sessions {}",
                pick_col("id", "''"),
                pick_col("cwd", "''"),
                pick_col("user_id", "''"),
                pick_col("title", "''"),
                pick_col("custom_title", "''"),
                pick_col("status", "''"),
                pick_col("created_at", "0"),
                pick_col("updated_at", "0"),
                pick_col("last_activity_at", "0"),
                pick_col("model", "''"),
                pick_col("transport", "'local'"),
                where_clause
            );
            let Ok(mut stmt) = conn.prepare(&sql) else {
                continue;
            };
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0).unwrap_or_default(),
                    row.get::<_, String>(1).unwrap_or_default(),
                    row.get::<_, String>(2).unwrap_or_default(),
                    row.get::<_, Option<String>>(3).unwrap_or(None).unwrap_or_default(),
                    row.get::<_, Option<String>>(4).unwrap_or(None).unwrap_or_default(),
                    row.get::<_, String>(5).unwrap_or_default(),
                    row.get::<_, i64>(6).unwrap_or(0),
                    row.get::<_, i64>(7).unwrap_or(0),
                    row.get::<_, Option<i64>>(8).unwrap_or(None).unwrap_or(0),
                    row.get::<_, Option<String>>(9).unwrap_or(None).unwrap_or_default(),
                    row.get::<_, Option<String>>(10).unwrap_or(None).unwrap_or_else(|| "local".to_string()),
                ))
            });
            let Ok(iter) = rows else {
                continue;
            };
            for item in iter.flatten() {
                let (ext_id, cwd, user_id, title, custom_title, _status, created_at, updated_at, last_activity_at, model, transport) = item;
                if ext_id.trim().is_empty() {
                    continue;
                }
                let cache_key = format!("{cli}:{ext_id}");
                let jsonl_path = jsonl_map.get(&ext_id);
                let jsonl_mtime = jsonl_path.map(|p| file_modified_ms(p)).unwrap_or(0);
                let effective_updated = [
                    normalize_timestamp_ms(updated_at),
                    normalize_timestamp_ms(last_activity_at),
                    jsonl_mtime,
                ]
                .into_iter()
                .max()
                .unwrap_or(0);
                let effective_created = normalize_timestamp_ms(created_at);

                if let Some(existing) = merged.get_mut(&cache_key) {
                    if let Some(arr) = existing["instances"].as_array_mut() {
                        if !arr.iter().any(|v| v.as_str() == Some(instance_label.as_str())) {
                            arr.push(json!(instance_label));
                        }
                    }
                    if let Some(arr) = existing["sourcePaths"].as_array_mut() {
                        let p = db_path.to_string_lossy().to_string();
                        if !arr.iter().any(|v| v.as_str() == Some(p.as_str())) {
                            arr.push(json!(p));
                        }
                    }
                    continue;
                }

                // 命中未变化缓存时直接复用，避免每次刷新重复解析大 JSONL。
                if let Some(prev) = previous_by_key.get(&cache_key) {
                    if prev.get("updatedAt").and_then(Value::as_u64) == Some(effective_updated)
                        && effective_updated > 0
                    {
                        let mut reused = prev.clone();
                        reused["readOnly"] = json!(true);
                        merged.insert(cache_key, reused);
                        continue;
                    }
                }

                let (msg_count, token_count, summary, ai_title, first_user) = match jsonl_path {
                    Some(path) => summarize_workbuddy_jsonl(path),
                    None => (0, 0, String::new(), String::new(), String::new()),
                };
                let resolved_title = [custom_title, title, ai_title, truncate_text(&first_user, 50)]
                    .into_iter()
                    .find(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("会话 {}", &ext_id.chars().take(8).collect::<String>()));
                let raw_path = jsonl_path
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| db_path.to_string_lossy().to_string());
                let project_name = basename(&cwd);

                merged.insert(
                    cache_key,
                    json!({
                        "id": stable_session_id(cli, &ext_id),
                        "externalSessionId": ext_id,
                        "cli": cli,
                        "cliName": cli_name,
                        "readOnly": true,
                        "title": resolved_title,
                        "summary": summary,
                        "projectPath": cwd,
                        "projectName": project_name,
                        "model": model,
                        "accountUid": user_id,
                        "sessionType": transport,
                        "sourceInstance": instance_label,
                        "instances": [instance_label],
                        "sourcePaths": [db_path.to_string_lossy().to_string()],
                        "dbPath": db_path.to_string_lossy().to_string(),
                        "rawPath": raw_path,
                        "createdAt": effective_created,
                        "updatedAt": effective_updated,
                        "messageCount": msg_count,
                        "tokenCount": token_count,
                        "pinned": false,
                        "archived": false,
                        "deleted": false
                    }),
                );
            }
        }
    }
    merged.into_values().collect()
}

fn summarize_workbuddy_jsonl(path: &Path) -> (usize, u64, String, String, String) {
    let Ok(content) = read_text_bounded(path) else {
        return (0, 0, String::new(), String::new(), String::new());
    };
    let mut message_count = 0usize;
    let mut token_count = 0u64;
    let mut first_user = String::new();
    let mut first_assistant = String::new();
    let mut ai_title = String::new();

    for line in content.lines() {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        match record.get("type").and_then(Value::as_str).unwrap_or("") {
            "ai-title" => {
                if ai_title.is_empty() {
                    if let Some(t) = record.get("aiTitle").and_then(Value::as_str) {
                        if !t.trim().is_empty() {
                            ai_title = t.trim().to_string();
                        }
                    }
                }
            }
            "message" => {
                let role = record
                    .get("role")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let text = extract_workbuddy_content_text(record.get("content"));
                if text.trim().is_empty() {
                    continue;
                }
                if role == "user" || role == "assistant" {
                    message_count += 1;
                    if role == "user" && first_user.is_empty() {
                        first_user = text;
                    } else if role == "assistant" && first_assistant.is_empty() {
                        first_assistant = text;
                    }
                }
            }
            "function_call" => {
                if let Some(usage) = record.pointer("/message/usage") {
                    let total = usage
                        .get("total_tokens")
                        .and_then(Value::as_u64)
                        .unwrap_or_else(|| {
                            usage.get("input_tokens").and_then(Value::as_u64).unwrap_or(0)
                                + usage.get("output_tokens").and_then(Value::as_u64).unwrap_or(0)
                        });
                    token_count = token_count.saturating_add(total);
                }
            }
            _ => {}
        }
    }
    let summary = truncate_text(&first_assistant, 120);
    (message_count, token_count, summary, ai_title, first_user)
}

fn extract_workbuddy_content_text(content: Option<&Value>) -> String {
    let Some(content) = content else {
        return String::new();
    };
    if let Some(text) = content.as_str() {
        return text.trim().to_string();
    }
    if let Some(arr) = content.as_array() {
        let mut parts = Vec::new();
        for item in arr {
            if let Some(text) = item.as_str() {
                if !text.trim().is_empty() {
                    parts.push(text.trim().to_string());
                }
            } else if let Some(text) = item.get("text").and_then(Value::as_str) {
                if !text.trim().is_empty() {
                    parts.push(text.trim().to_string());
                }
            }
        }
        return parts.join("\n");
    }
    String::new()
}

pub(crate) fn parse_workbuddy_jsonl_messages(content: &str) -> (Vec<Value>, Vec<Value>) {
    let mut messages: Vec<Value> = Vec::new();
    let mut tool_calls_by_id: HashMap<String, (usize, usize)> = HashMap::new();
    let mut all_files: HashSet<String> = HashSet::new();

    for line in content.lines() {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let ts = parse_rfc3339_ms(record.get("timestamp"));
        match record.get("type").and_then(Value::as_str).unwrap_or("") {
            "message" => {
                let role = record
                    .get("role")
                    .and_then(Value::as_str)
                    .unwrap_or("system")
                    .to_ascii_lowercase();
                let text = extract_workbuddy_content_text(record.get("content"));
                if text.trim().is_empty() {
                    continue;
                }
                messages.push(json!({
                    "role": role,
                    "content": text,
                    "timestamp": ts,
                    "toolCalls": [],
                    "files": []
                }));
            }
            "function_call" => {
                let name = record.get("name").and_then(Value::as_str).unwrap_or("tool");
                let call_id = record.get("callId").and_then(Value::as_str).unwrap_or("");
                let args = match record.get("arguments") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                    None => String::new(),
                };
                let mut files = Vec::new();
                if let Ok(parsed) = serde_json::from_str::<Value>(&args) {
                    collect_path_fields(&parsed, &mut files);
                }
                for f in &files {
                    all_files.insert(f.clone());
                }
                let call_obj = json!({
                    "name": name,
                    "arguments": args,
                    "result": ""
                });
                let last_idx = messages.len().saturating_sub(1);
                if let Some(last) = messages.last_mut() {
                    if last["role"] == "assistant" {
                        if let Some(arr) = last["toolCalls"].as_array_mut() {
                            let idx = arr.len();
                            arr.push(call_obj);
                            if !call_id.is_empty() {
                                tool_calls_by_id.insert(call_id.to_string(), (last_idx, idx));
                            }
                        }
                        if let Some(farr) = last["files"].as_array_mut() {
                            for f in files {
                                if !farr.iter().any(|v| v.as_str() == Some(f.as_str())) {
                                    farr.push(json!(f));
                                }
                            }
                        }
                        continue;
                    }
                }
                let msg_idx = messages.len();
                messages.push(json!({
                    "role": "assistant",
                    "content": "",
                    "timestamp": ts,
                    "toolCalls": [call_obj],
                    "files": files
                }));
                if !call_id.is_empty() {
                    tool_calls_by_id.insert(call_id.to_string(), (msg_idx, 0));
                }
            }
            "function_call_result" => {
                let call_id = record.get("callId").and_then(Value::as_str).unwrap_or("");
                let output = match record.get("output") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => serde_json::to_string_pretty(other).unwrap_or_else(|_| other.to_string()),
                    None => String::new(),
                };
                if let Some(&(msg_idx, tool_idx)) = tool_calls_by_id.get(call_id) {
                    if let Some(tool) = messages
                        .get_mut(msg_idx)
                        .and_then(|m| m["toolCalls"].as_array_mut())
                        .and_then(|arr| arr.get_mut(tool_idx))
                    {
                        tool["result"] = json!(truncate_text(&output, 1200));
                    }
                }
            }
            _ => {}
        }
    }
    let files_list = all_files.into_iter().map(|f| json!(f)).collect::<Vec<_>>();
    (messages, files_list)
}

fn collect_path_fields(value: &Value, out: &mut Vec<String>) {
    let Some(obj) = value.as_object() else {
        return;
    };
    for key in ["path", "file_path", "filePath", "Path", "targetPath", "cwd"] {
        if let Some(val) = obj.get(key).and_then(Value::as_str) {
            let trimmed = val.trim();
            if !trimmed.is_empty() && !out.iter().any(|v| v == trimmed) {
                out.push(trimmed.to_string());
            }
        }
    }
}

// ======================= Antigravity =======================

#[derive(Default)]
struct AgyDbSummary {
    title: String,
    workspace: String,
    project: String,
    updated_at: u64,
    step_count: usize,
    archived: bool,
    parent_id: String,
}

fn collect_antigravity_sessions(
    previous_by_key: &HashMap<String, Value>,
    diagnostics: &mut Vec<Value>,
) -> Vec<Value> {
    let home = home_path();
    let roots = [
        ("Antigravity 桌面版", home.join(".gemini").join("antigravity"), false),
        ("Antigravity CLI", home.join(".gemini").join("antigravity-cli"), true),
    ];
    let mut results = Vec::new();
    let mut seen_ids = HashSet::new();

    for (instance_label, root, is_cli_root) in roots {
        if !root.is_dir() {
            continue;
        }
        let mut db_summaries: HashMap<String, AgyDbSummary> = HashMap::new();
        let db_path = root.join("conversation_summaries.db");
        if db_path.is_file() {
            match read_antigravity_db_summaries(&db_path) {
                Ok(map) => db_summaries = map,
                Err(error) => {
                    diagnostics.push(json!({
                        "type": "session-scan-error",
                        "message": format!("读取 {instance_label} 会话索引失败：{error}"),
                        "sourcePath": db_path.to_string_lossy().to_string(),
                    }));
                }
            }
        }

        let annotations = read_antigravity_annotations(&root.join("annotations"));
        let mut conv_ids: HashSet<String> = db_summaries.keys().cloned().collect();
        let brain_dir = root.join("brain");
        if let Ok(entries) = fs::read_dir(&brain_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                if find_antigravity_transcript(&path).is_some() {
                    if let Some(id) = path.file_name().and_then(|v| v.to_str()) {
                        conv_ids.insert(id.to_string());
                    }
                }
            }
        }

        for conv_id in conv_ids {
            if !seen_ids.insert(conv_id.clone()) {
                continue;
            }
            let db_item = db_summaries.get(&conv_id);
            let conv_brain = brain_dir.join(&conv_id);
            let transcript_path = find_antigravity_transcript(&conv_brain);
            let transcript_mtime = transcript_path.as_deref().map(file_modified_ms).unwrap_or(0);
            let updated_at = [
                db_item.map(|d| d.updated_at).unwrap_or(0),
                transcript_mtime,
            ]
            .into_iter()
            .max()
            .unwrap_or(0);
            let cache_key = format!("antigravity:{conv_id}");

            if let Some(prev) = previous_by_key.get(&cache_key) {
                if prev.get("updatedAt").and_then(Value::as_u64) == Some(updated_at)
                    && updated_at > 0
                {
                    let mut reused = prev.clone();
                    reused["readOnly"] = json!(true);
                    results.push(reused);
                    continue;
                }
            }

            let t_summary = transcript_path
                .as_deref()
                .map(summarize_antigravity_transcript)
                .unwrap_or_default();
            let title = [
                db_item.map(|d| d.title.as_str()).unwrap_or(""),
                annotations.get(&conv_id).map(String::as_str).unwrap_or(""),
                t_summary.first_user.as_str(),
            ]
            .into_iter()
            .find(|s| !s.trim().is_empty())
            .map(|s| truncate_text(s, 60))
            .unwrap_or_else(|| format!("会话 {}", conv_id.chars().take(8).collect::<String>()));
            let parent_id = db_item.map(|d| d.parent_id.clone()).unwrap_or_default();
            let session_type = if !parent_id.is_empty() {
                "Subagent"
            } else if is_cli_root {
                "CLI"
            } else if title.to_ascii_lowercase().contains("swarm") {
                "Swarm"
            } else {
                "Main"
            };
            let project_path = db_item
                .map(|d| {
                    if !d.workspace.is_empty() {
                        d.workspace.clone()
                    } else {
                        d.project.clone()
                    }
                })
                .unwrap_or_default();
            let project_name = basename(&project_path);
            let message_count = if t_summary.message_count > 0 {
                t_summary.message_count
            } else {
                db_item.map(|d| d.step_count).unwrap_or(0)
            };
            let raw_path = transcript_path
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| db_path.to_string_lossy().to_string());
            let created_at = t_summary.created_at;

            results.push(json!({
                "id": stable_session_id("antigravity", &conv_id),
                "externalSessionId": conv_id,
                "cli": "antigravity",
                "cliName": "Antigravity",
                "readOnly": true,
                "title": title,
                "summary": t_summary.summary,
                "projectPath": project_path,
                "projectName": project_name,
                "model": t_summary.model,
                "sessionType": session_type,
                "parentSessionId": parent_id,
                "sourceInstance": instance_label,
                "instances": [instance_label],
                "rawPath": raw_path,
                "createdAt": created_at,
                "updatedAt": updated_at,
                "messageCount": message_count,
                "tokenCount": t_summary.token_count,
                "pinned": false,
                "archived": db_item.map(|d| d.archived).unwrap_or(false),
                "deleted": false
            }));
        }
    }
    results
}

fn read_antigravity_db_summaries(db_path: &Path) -> Result<HashMap<String, AgyDbSummary>, rusqlite::Error> {
    let conn = open_readonly_sqlite(db_path)?;
    let mut map: HashMap<String, AgyDbSummary> = HashMap::new();
    if table_exists(&conn, "conversations_fts") {
        let mut stmt = conn.prepare(
            "SELECT conversation_id, last_modified_time, step_count, archived, title, workspace, project \
             FROM conversations_fts WHERE chunk_index = -1",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0).unwrap_or_default(),
                row.get::<_, i64>(1).unwrap_or(0),
                row.get::<_, i64>(2).unwrap_or(0),
                row.get::<_, i64>(3).unwrap_or(0),
                row.get::<_, Option<String>>(4).unwrap_or(None).unwrap_or_default(),
                row.get::<_, Option<String>>(5).unwrap_or(None).unwrap_or_default(),
                row.get::<_, Option<String>>(6).unwrap_or(None).unwrap_or_default(),
            ))
        })?;
        for item in rows.flatten() {
            let (id, mtime, steps, archived, title, workspace, project) = item;
            if id.trim().is_empty() {
                continue;
            }
            map.insert(
                id,
                AgyDbSummary {
                    title,
                    workspace,
                    project,
                    updated_at: normalize_timestamp_ms(mtime),
                    step_count: steps.max(0) as usize,
                    archived: archived != 0,
                    parent_id: String::new(),
                },
            );
        }
    }
    if table_exists(&conn, "conversation_parents") {
        if let Ok(mut stmt) =
            conn.prepare("SELECT conversation_id, parent_id FROM conversation_parents")
        {
            if let Ok(rows) = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0).unwrap_or_default(),
                    row.get::<_, String>(1).unwrap_or_default(),
                ))
            }) {
                for (cid, pid) in rows.flatten() {
                    if cid.is_empty() || pid.is_empty() {
                        continue;
                    }
                    map.entry(cid).or_default().parent_id = pid;
                }
            }
        }
    }
    Ok(map)
}

fn read_antigravity_annotations(dir: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return map;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|v| v.to_str()) != Some("pbtxt") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|v| v.to_str()) else {
            continue;
        };
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for line in text.lines() {
            if let Some(rest) = line.trim().strip_prefix("title:") {
                let raw = rest.trim().trim_matches('"').trim();
                if !raw.is_empty() {
                    map.insert(stem.to_string(), raw.to_string());
                    break;
                }
            }
        }
    }
    map
}

fn find_antigravity_transcript(conv_brain: &Path) -> Option<PathBuf> {
    let logs = conv_brain.join(".system_generated").join("logs");
    let compact = logs.join("transcript.jsonl");
    if compact.is_file() {
        return Some(compact);
    }
    let full = logs.join("transcript_full.jsonl");
    if full.is_file() {
        return Some(full);
    }
    None
}

#[derive(Default)]
struct TranscriptSummary {
    first_user: String,
    summary: String,
    model: String,
    message_count: usize,
    token_count: u64,
    created_at: u64,
}

fn summarize_antigravity_transcript(path: &Path) -> TranscriptSummary {
    let Ok(content) = read_text_bounded(path) else {
        return TranscriptSummary::default();
    };
    let mut out = TranscriptSummary::default();
    let mut first_assistant = String::new();
    for line in content.lines() {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let ts = parse_rfc3339_ms(record.get("created_at"));
        if out.created_at == 0 && ts > 0 {
            out.created_at = ts;
        }
        let step_type = record.get("type").and_then(Value::as_str).unwrap_or("");
        match step_type {
            "USER_INPUT" => {
                let text = record.get("content").and_then(Value::as_str).unwrap_or("").trim();
                if !text.is_empty() {
                    out.message_count += 1;
                    if out.first_user.is_empty() {
                        out.first_user = text.to_string();
                    }
                }
            }
            "PLANNER_RESPONSE" => {
                if let Some(m) = record.get("model").and_then(Value::as_str) {
                    if !m.trim().is_empty() {
                        out.model = m.trim().to_string();
                    }
                }
                let input_t = record.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
                let output_t = record.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
                out.token_count = out.token_count.saturating_add(input_t + output_t);
                let text = record.get("content").and_then(Value::as_str).unwrap_or("").trim();
                if !text.is_empty() {
                    out.message_count += 1;
                    if first_assistant.is_empty() {
                        first_assistant = text.to_string();
                    }
                }
            }
            _ => {}
        }
    }
    out.summary = truncate_text(&first_assistant, 120);
    out
}

pub(crate) fn parse_antigravity_transcript_messages(content: &str) -> (Vec<Value>, Vec<Value>) {
    let mut messages = Vec::new();
    let mut all_files: HashSet<String> = HashSet::new();

    for line in content.lines() {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let ts = parse_rfc3339_ms(record.get("created_at"));
        let step_type = record.get("type").and_then(Value::as_str).unwrap_or("");
        match step_type {
            "USER_INPUT" => {
                let text = record.get("content").and_then(Value::as_str).unwrap_or("").trim();
                if !text.is_empty() {
                    messages.push(json!({
                        "role": "user",
                        "content": text,
                        "timestamp": ts,
                        "toolCalls": [],
                        "files": []
                    }));
                }
            }
            "PLANNER_RESPONSE" => {
                let text = record.get("content").and_then(Value::as_str).unwrap_or("").trim();
                let mut tool_calls = Vec::new();
                let mut files = Vec::new();
                if let Some(calls) = record.get("tool_calls").and_then(Value::as_array) {
                    for call in calls {
                        let name = call.get("name").and_then(Value::as_str).unwrap_or("tool");
                        let args_val = call.get("args");
                        if let Some(av) = args_val {
                            collect_path_fields(av, &mut files);
                        }
                        let args_str = args_val
                            .map(|v| {
                                if let Some(s) = v.as_str() {
                                    s.to_string()
                                } else {
                                    v.to_string()
                                }
                            })
                            .unwrap_or_default();
                        tool_calls.push(json!({
                            "name": name,
                            "arguments": args_str,
                            "result": ""
                        }));
                    }
                }
                for f in &files {
                    all_files.insert(f.clone());
                }
                if text.is_empty() && tool_calls.is_empty() {
                    continue;
                }
                messages.push(json!({
                    "role": "assistant",
                    "content": text,
                    "timestamp": ts,
                    "model": record.get("model").and_then(Value::as_str).unwrap_or(""),
                    "toolCalls": tool_calls,
                    "files": files
                }));
            }
            "SYSTEM_MESSAGE" => {
                let text = record.get("content").and_then(Value::as_str).unwrap_or("").trim();
                if !text.is_empty() {
                    messages.push(json!({
                        "role": "system",
                        "content": truncate_text(text, 800),
                        "timestamp": ts,
                        "toolCalls": [],
                        "files": []
                    }));
                }
            }
            _ => {}
        }
    }
    let files_list = all_files.into_iter().map(|f| json!(f)).collect::<Vec<_>>();
    (messages, files_list)
}

// ======================= Skill 使用分析采集 =======================

#[derive(Clone, Debug)]
pub(crate) struct ExternalSkillCall {
    pub(crate) skill_name: String,
    pub(crate) cli: String,
    pub(crate) raw_path: String,
    pub(crate) created_at: u64,
    pub(crate) request_id: String,
    pub(crate) model: String,
    pub(crate) provider_name: String,
    pub(crate) input_tokens: u64,
    pub(crate) output_tokens: u64,
    pub(crate) cache_read_tokens: u64,
    pub(crate) actual_tokens: u64,
}

/// 从 WorkBuddy（国内版 / 国际版）与 Antigravity 本地会话日志中只读提取 Skill 调用记录。
pub(crate) fn collect_external_skill_calls(
    cli_targets: &[Value],
    alias_map: &HashMap<String, String>,
) -> Vec<ExternalSkillCall> {
    if alias_map.is_empty() {
        return Vec::new();
    }
    let target_ids: HashSet<String> = cli_targets
        .iter()
        .map(|item| string_value(item.get("id")))
        .filter(|id| !id.is_empty())
        .collect();
    let include_wb_domestic = target_ids.contains("workbuddy");
    let include_wb_intl = target_ids.contains("workbuddy-ai");
    let include_antigravity =
        target_ids.contains("antigravity") || target_ids.contains("antigravity-cli");

    let mut calls = Vec::new();
    if include_wb_domestic {
        calls.extend(collect_workbuddy_skill_calls(
            WorkBuddyDomain::Domestic,
            "workbuddy",
            "WorkBuddy",
            alias_map,
        ));
    }
    if include_wb_intl {
        calls.extend(collect_workbuddy_skill_calls(
            WorkBuddyDomain::International,
            "workbuddy-ai",
            "WorkBuddy AI",
            alias_map,
        ));
    }
    if include_antigravity {
        calls.extend(collect_antigravity_skill_calls(alias_map));
    }
    calls
}

fn collect_workbuddy_skill_calls(
    domain: WorkBuddyDomain,
    cli: &str,
    provider_name: &str,
    alias_map: &HashMap<String, String>,
) -> Vec<ExternalSkillCall> {
    let mut calls = Vec::new();
    let mut seen_files = HashSet::new();

    for (_label, root) in collect_workbuddy_roots(domain) {
        let mut session_models: HashMap<String, String> = HashMap::new();
        let db_path = root.join("workbuddy.db");
        if db_path.is_file() {
            if let Ok(conn) = open_readonly_sqlite(&db_path) {
                if table_exists(&conn, "sessions") {
                    let cols = table_columns(&conn, "sessions");
                    if cols.contains("id") && cols.contains("model") {
                        if let Ok(mut stmt) = conn.prepare("SELECT id, model FROM sessions") {
                            if let Ok(rows) = stmt.query_map([], |row| {
                                Ok((
                                    row.get::<_, String>(0).unwrap_or_default(),
                                    row.get::<_, Option<String>>(1)
                                        .unwrap_or(None)
                                        .unwrap_or_default(),
                                ))
                            }) {
                                for (id, model) in rows.flatten() {
                                    if !id.is_empty() && !model.trim().is_empty() {
                                        session_models.insert(id, model.trim().to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        for (session_id, path) in index_workbuddy_jsonl_files(&root) {
            let key = path.to_string_lossy().to_ascii_lowercase();
            if !seen_files.insert(key) {
                continue;
            }
            let Ok(content) = read_text_bounded(&path) else {
                continue;
            };
            let fallback_model = session_models
                .get(&session_id)
                .cloned()
                .unwrap_or_default();
            let raw_path = path.to_string_lossy().to_string();
            calls.extend(extract_workbuddy_skill_calls_from_jsonl(
                &content,
                cli,
                provider_name,
                &session_id,
                &raw_path,
                &fallback_model,
                alias_map,
            ));
        }
    }
    calls
}

pub(crate) fn extract_workbuddy_skill_calls_from_jsonl(
    content: &str,
    cli: &str,
    provider_name: &str,
    session_id: &str,
    raw_path: &str,
    default_model: &str,
    alias_map: &HashMap<String, String>,
) -> Vec<ExternalSkillCall> {
    let mut calls = Vec::new();
    let mut seen_in_session: HashSet<(usize, String)> = HashSet::new();

    for (line_idx, line) in content.lines().enumerate() {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let ts = parse_rfc3339_ms(record.get("timestamp"));
        let record_type = record.get("type").and_then(Value::as_str).unwrap_or("");
        match record_type {
            "function_call" => {
                let args_text = match record.get("arguments") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                    None => continue,
                };
                let matched = find_skill_md_matches(&args_text, alias_map);
                if matched.is_empty() {
                    continue;
                }
                let usage = record.pointer("/message/usage");
                let input_tokens = usage
                    .and_then(|u| u.get("input_tokens"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let output_tokens = usage
                    .and_then(|u| u.get("output_tokens"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let cache_read_tokens = usage
                    .and_then(|u| u.get("cache_read_input_tokens"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let actual_tokens = usage
                    .and_then(|u| u.get("total_tokens"))
                    .and_then(Value::as_u64)
                    .unwrap_or_else(|| input_tokens + output_tokens);
                for skill_name in matched {
                    if !seen_in_session.insert((line_idx, skill_name.clone())) {
                        continue;
                    }
                    calls.push(ExternalSkillCall {
                        skill_name,
                        cli: cli.to_string(),
                        raw_path: raw_path.to_string(),
                        created_at: ts,
                        request_id: format!("ext:{cli}:{session_id}:{line_idx}"),
                        model: default_model.to_string(),
                        provider_name: provider_name.to_string(),
                        input_tokens,
                        output_tokens,
                        cache_read_tokens,
                        actual_tokens,
                    });
                }
            }
            "message" => {
                let role = record
                    .get("role")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if role != "user" {
                    continue;
                }
                let text = extract_workbuddy_content_text(record.get("content"));
                for skill_name in find_explicit_skill_mentions(&text, alias_map) {
                    if !seen_in_session.insert((line_idx, skill_name.clone())) {
                        continue;
                    }
                    calls.push(ExternalSkillCall {
                        skill_name,
                        cli: cli.to_string(),
                        raw_path: raw_path.to_string(),
                        created_at: ts,
                        request_id: format!("ext:{cli}:{session_id}:{line_idx}"),
                        model: default_model.to_string(),
                        provider_name: provider_name.to_string(),
                        input_tokens: 0,
                        output_tokens: 0,
                        cache_read_tokens: 0,
                        actual_tokens: 0,
                    });
                }
            }
            _ => {}
        }
    }
    calls
}

fn collect_antigravity_skill_calls(
    alias_map: &HashMap<String, String>,
) -> Vec<ExternalSkillCall> {
    let home = home_path();
    let roots = [
        ("Antigravity", home.join(".gemini").join("antigravity")),
        (
            "Antigravity CLI",
            home.join(".gemini").join("antigravity-cli"),
        ),
    ];
    let mut calls = Vec::new();
    let mut seen_sessions = HashSet::new();

    for (provider_name, root) in roots {
        let brain_dir = root.join("brain");
        let Ok(entries) = fs::read_dir(&brain_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let conv_dir = entry.path();
            if !conv_dir.is_dir() {
                continue;
            }
            let Some(session_id) = conv_dir.file_name().and_then(|v| v.to_str()) else {
                continue;
            };
            if !seen_sessions.insert(session_id.to_string()) {
                continue;
            }
            let Some(transcript) = find_antigravity_transcript(&conv_dir) else {
                continue;
            };
            let Ok(content) = read_text_bounded(&transcript) else {
                continue;
            };
            let raw_path = transcript.to_string_lossy().to_string();
            calls.extend(extract_antigravity_skill_calls_from_transcript(
                &content,
                provider_name,
                session_id,
                &raw_path,
                alias_map,
            ));
        }
    }
    calls
}

pub(crate) fn extract_antigravity_skill_calls_from_transcript(
    content: &str,
    provider_name: &str,
    session_id: &str,
    raw_path: &str,
    alias_map: &HashMap<String, String>,
) -> Vec<ExternalSkillCall> {
    let mut calls = Vec::new();
    let mut seen: HashSet<(usize, String)> = HashSet::new();
    let mut last_model = String::new();

    for (line_idx, line) in content.lines().enumerate() {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let ts = parse_rfc3339_ms(record.get("created_at"));
        match record.get("type").and_then(Value::as_str).unwrap_or("") {
            "PLANNER_RESPONSE" => {
                let model = record
                    .get("model")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| last_model.clone());
                if !model.is_empty() {
                    last_model = model.clone();
                }
                let Some(tool_calls) = record.get("tool_calls").and_then(Value::as_array) else {
                    continue;
                };
                let input_tokens = record
                    .get("input_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let output_tokens = record
                    .get("output_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let cache_read_tokens = record
                    .get("cache_read_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let actual_tokens = input_tokens + output_tokens;

                for tool in tool_calls {
                    let args_text = tool
                        .get("args")
                        .map(|v| {
                            if let Some(s) = v.as_str() {
                                s.to_string()
                            } else {
                                v.to_string()
                            }
                        })
                        .unwrap_or_default();
                    for skill_name in find_skill_md_matches(&args_text, alias_map) {
                        if !seen.insert((line_idx, skill_name.clone())) {
                            continue;
                        }
                        calls.push(ExternalSkillCall {
                            skill_name,
                            cli: "antigravity".to_string(),
                            raw_path: raw_path.to_string(),
                            created_at: ts,
                            request_id: format!("ext:antigravity:{session_id}:{line_idx}"),
                            model: model.clone(),
                            provider_name: provider_name.to_string(),
                            input_tokens,
                            output_tokens,
                            cache_read_tokens,
                            actual_tokens,
                        });
                    }
                }
            }
            "USER_INPUT" => {
                let text = record.get("content").and_then(Value::as_str).unwrap_or("");
                for skill_name in find_explicit_skill_mentions(text, alias_map) {
                    if !seen.insert((line_idx, skill_name.clone())) {
                        continue;
                    }
                    calls.push(ExternalSkillCall {
                        skill_name,
                        cli: "antigravity".to_string(),
                        raw_path: raw_path.to_string(),
                        created_at: ts,
                        request_id: format!("ext:antigravity:{session_id}:{line_idx}"),
                        model: last_model.clone(),
                        provider_name: provider_name.to_string(),
                        input_tokens: 0,
                        output_tokens: 0,
                        cache_read_tokens: 0,
                        actual_tokens: 0,
                    });
                }
            }
            _ => {}
        }
    }
    calls
}

/// 匹配路径中的 `<skill>/SKILL.md`（兼容正反斜杠与 JSON 双重转义）。
fn find_skill_md_matches(text: &str, alias_map: &HashMap<String, String>) -> Vec<String> {
    if !text.to_ascii_lowercase().contains("skill.md") {
        return Vec::new();
    }
    let normalized = text.replace("\\\\", "/").replace('\\', "/");
    static SKILL_MD_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = SKILL_MD_RE.get_or_init(|| {
        regex::Regex::new(r"(?i)([a-z0-9._\-]+)/skill\.md\b").unwrap()
    });
    let mut matched = Vec::new();
    for caps in re.captures_iter(&normalized) {
        let Some(dir_name) = caps.get(1).map(|m| m.as_str().to_ascii_lowercase()) else {
            continue;
        };
        if let Some(skill_name) = alias_map.get(&dir_name) {
            if !matched.iter().any(|existing| existing == skill_name) {
                matched.push(skill_name.clone());
            }
        }
    }
    matched
}

/// 匹配用户输入中的显式 `/skill-name` 或 `$skill-name` 调用（仅命中 alias_map）。
fn find_explicit_skill_mentions(text: &str, alias_map: &HashMap<String, String>) -> Vec<String> {
    if !text.contains('/') && !text.contains('$') {
        return Vec::new();
    }
    static MENTION_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = MENTION_RE.get_or_init(|| {
        regex::Regex::new(r"(?:^|[\s(\[])[/$]([a-zA-Z0-9][a-zA-Z0-9._\-]{1,80})(?:$|[\s)\],.;:!？。，])")
            .unwrap()
    });
    let mut matched = Vec::new();
    for caps in re.captures_iter(text) {
        let Some(raw) = caps.get(1).map(|m| m.as_str().to_ascii_lowercase()) else {
            continue;
        };
        if let Some(skill_name) = alias_map.get(&raw) {
            if !matched.iter().any(|existing| existing == skill_name) {
                matched.push(skill_name.clone());
            }
        }
    }
    matched
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_timestamps_across_seconds_millis_and_nanos() {
        assert_eq!(normalize_timestamp_ms(1_798_273_996), 1_798_273_996_000);
        assert_eq!(normalize_timestamp_ms(1_798_273_996_527), 1_798_273_996_527);
        assert_eq!(normalize_timestamp_ms(1_798_273_996_527_171_100), 1_798_273_996_527);
        assert_eq!(normalize_timestamp_ms(0), 0);
    }

    #[test]
    fn parses_workbuddy_jsonl_messages_and_tool_results() {
        let content = [
            r#"{"type":"ai-title","aiTitle":"测试标题"}"#,
            r#"{"type":"message","role":"user","content":[{"type":"text","text":"你好"}],"timestamp":1797036019094}"#,
            r#"{"type":"message","role":"assistant","content":[{"type":"text","text":"我来读取文件"}],"timestamp":1797036020000}"#,
            r#"{"type":"function_call","callId":"c1","name":"read_file","arguments":"{\"path\":\"D:\\\\demo\\\\a.rs\"}","message":{"usage":{"total_tokens":120}}}"#,
            r#"{"type":"function_call_result","callId":"c1","name":"read_file","output":{"ok":true}}"#,
        ]
        .join("\n");
        let (messages, files) = parse_workbuddy_jsonl_messages(&content);
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["role"], "user");
        assert_eq!(messages[1]["role"], "assistant");
        assert_eq!(messages[1]["toolCalls"][0]["name"], "read_file");
        assert!(messages[1]["toolCalls"][0]["result"].as_str().unwrap().contains("true"));
        assert_eq!(files.len(), 1);
    }

    #[test]
    fn parses_antigravity_transcript_messages() {
        let content = [
            r#"{"type":"USER_INPUT","content":"分析当前仓库","created_at":"2026-12-29T07:00:00Z"}"#,
            r#"{"type":"PLANNER_RESPONSE","content":"好的，开始检查","model":"gemini-4-hydrogen-tiered-high","input_tokens":100,"output_tokens":20,"tool_calls":[{"name":"read_file","args":{"Path":"d:/repo/src/lib.rs"}}],"created_at":"2026-12-29T07:00:05Z"}"#,
        ]
        .join("\n");
        let (messages, files) = parse_antigravity_transcript_messages(&content);
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["role"], "user");
        assert_eq!(messages[1]["role"], "assistant");
        assert_eq!(messages[1]["model"], "gemini-4-hydrogen-tiered-high");
        assert_eq!(messages[1]["toolCalls"][0]["name"], "read_file");
        assert_eq!(files[0], "d:/repo/src/lib.rs");
    }

    #[test]
    fn extracts_skill_calls_from_workbuddy_and_antigravity() {
        let mut alias_map = HashMap::new();
        alias_map.insert("browser-skill".to_string(), "browser-skill".to_string());
        alias_map.insert("using-persona-system".to_string(), "using-persona-system".to_string());

        let wb_jsonl = [
            r#"{"type":"message","role":"user","content":[{"type":"text","text":"请使用 /browser-skill 帮我查一下"}],"timestamp":1797036019094}"#,
            r#"{"type":"function_call","callId":"c1","name":"read_file","arguments":"{\"path\":\"C:\\\\Users\\\\a\\\\.workbuddy\\\\skills\\\\using-persona-system\\\\SKILL.md\"}","timestamp":1797036020000,"message":{"usage":{"input_tokens":100,"output_tokens":20,"total_tokens":120}}}"#,
        ]
        .join("\n");
        let wb_calls = extract_workbuddy_skill_calls_from_jsonl(
            &wb_jsonl,
            "workbuddy",
            "WorkBuddy",
            "sess-1",
            "C:\\wb\\sess-1.jsonl",
            "fast-model",
            &alias_map,
        );
        assert_eq!(wb_calls.len(), 2);
        assert_eq!(wb_calls[0].skill_name, "browser-skill");
        assert_eq!(wb_calls[1].skill_name, "using-persona-system");
        assert_eq!(wb_calls[1].actual_tokens, 120);
        assert_eq!(wb_calls[1].model, "fast-model");

        let agy_transcript = [
            r#"{"type":"USER_INPUT","content":"运行 $browser-skill","created_at":"2026-12-29T07:00:00Z"}"#,
            r#"{"type":"PLANNER_RESPONSE","model":"gemini-4-helium-high","input_tokens":300,"output_tokens":50,"tool_calls":[{"name":"read_file","args":{"Path":"C:\\Users\\a\\.gemini\\config\\skills\\using-persona-system\\SKILL.md"}}],"created_at":"2026-12-29T07:00:05Z"}"#,
        ]
        .join("\n");
        let agy_calls = extract_antigravity_skill_calls_from_transcript(
            &agy_transcript,
            "Antigravity",
            "conv-1",
            "C:\\agy\\transcript.jsonl",
            &alias_map,
        );
        assert_eq!(agy_calls.len(), 2);
        assert_eq!(agy_calls[0].skill_name, "browser-skill");
        assert_eq!(agy_calls[1].skill_name, "using-persona-system");
        assert_eq!(agy_calls[1].actual_tokens, 350);
        assert_eq!(agy_calls[1].model, "gemini-4-helium-high");
    }
}
