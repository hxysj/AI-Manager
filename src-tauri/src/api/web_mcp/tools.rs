use super::{file_tools, workspace};
use serde_json::{json, Map, Value};
use std::path::Path;

pub(super) type Arguments = Map<String, Value>;
pub(super) type ToolResult = Result<Value, (&'static str, &'static str)>;
pub(super) const INVALID: (&str, &str) = ("invalid", "工具名称或参数无效");
pub(super) const DENIED: (&str, &str) = ("denied", "当前连接没有该操作的授权");
pub(super) const GATEWAY: &str = "call_runtime_tool";

#[derive(Clone, Copy)]
pub(super) enum Handler {
    Status,
    Projects,
    Runners,
    Resolve,
    Project,
    LegacyRead,
    Directory,
    Manifest,
    Files(file_tools::Operation),
    Write(file_tools::WriteOperation),
    TrackedFiles,
    GitLog,
    GitDiff,
    Gateway,
}

pub(super) struct Tool {
    pub name: &'static str,
    pub handler: Handler,
    category: &'static str,
    description: &'static str,
    input: Value,
    output: Value,
}

impl Tool {
    fn read_only(&self) -> bool {
        !matches!(self.handler, Handler::Write(_))
    }

    pub fn gateway_allowed(&self) -> bool {
        self.read_only() && !matches!(self.handler, Handler::Gateway)
    }

    fn descriptor(&self) -> Value {
        let read_only = self.read_only();
        json!({
            "name": self.name, "description": self.description,
            "inputSchema": self.input, "outputSchema": self.output,
            "annotations": {
                "readOnlyHint": read_only,
                "destructiveHint": matches!(self.handler, Handler::Write(
                    file_tools::WriteOperation::Write | file_tools::WriteOperation::Patch |
                    file_tools::WriteOperation::Delete)),
                "idempotentHint": read_only, "openWorldHint": false
            }
        })
    }

    pub fn accepts(&self, arguments: &Value) -> bool {
        validates(&self.input, arguments)
    }
}

pub(super) struct Target<'a> {
    pub id: &'a str,
    pub root: &'a Path,
    pub project_root: &'a Path,
    pub scope: &'a str,
    pub grant_revision: u64,
    pub generation: uuid::Uuid,
}

pub(super) fn definitions() -> Value {
    json!({"tools": registry().iter().map(Tool::descriptor).collect::<Vec<_>>()})
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false})
}

fn string(maximum: usize) -> Value {
    json!({"type": "string", "minLength": 1, "maxLength": maximum})
}

fn integer(minimum: u64, maximum: u64) -> Value {
    json!({"type": "integer", "minimum": minimum, "maximum": maximum})
}

fn array(items: Value, minimum: usize, maximum: usize) -> Value {
    json!({"type": "array", "items": items, "minItems": minimum, "maxItems": maximum})
}

fn validates(schema: &Value, value: &Value) -> bool {
    if let Some(choices) = schema["enum"].as_array() {
        return choices.contains(value);
    }
    match schema["type"].as_str() {
        Some("object") => value.as_object().is_some_and(|fields| {
            schema["required"].as_array().is_none_or(|required| {
                required
                    .iter()
                    .all(|key| fields.contains_key(key.as_str().unwrap()))
            }) && fields.iter().all(|(key, field)| {
                if let Some(property) = schema["properties"].get(key) {
                    validates(property, field)
                } else {
                    schema["additionalProperties"] != false
                }
            })
        }),
        Some("array") => value.as_array().is_some_and(|items| {
            let len = items.len() as u64;
            len >= schema["minItems"].as_u64().unwrap_or(0)
                && len <= schema["maxItems"].as_u64().unwrap_or(u64::MAX)
                && items.iter().all(|item| validates(&schema["items"], item))
        }),
        Some("string") => value.as_str().is_some_and(|text| {
            let len = text.chars().count() as u64;
            len >= schema["minLength"].as_u64().unwrap_or(0)
                && len <= schema["maxLength"].as_u64().unwrap_or(u64::MAX)
        }),
        Some("integer") => value.as_u64().is_some_and(|number| {
            number >= schema["minimum"].as_u64().unwrap_or(0)
                && number <= schema["maximum"].as_u64().unwrap_or(u64::MAX)
        }),
        Some("boolean") => value.is_boolean(),
        _ => false,
    }
}

pub(super) fn registry() -> &'static [Tool] {
    static REGISTRY: std::sync::OnceLock<Vec<Tool>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(build_registry)
}

fn build_registry() -> Vec<Tool> {
    use file_tools::{Operation, WriteOperation, WRITE_LIMIT};
    let mut tools = Vec::new();
    let mut add =
        |name, handler, category, description, properties, required: &[&str], output: Value| {
            tools.push(Tool {
                name,
                handler,
                category,
                description,
                input: object(properties, required),
                output: if output.is_null() {
                    json!({"type": "object"})
                } else {
                    output
                },
            });
        };
    let project = json!({"type":"string","minLength":1,"maxLength":64,"description":"从 list_projects 返回的项目 ID"});
    let path = json!({"type":"string","minLength":1,"maxLength":1024,"description":"相对于当前连接授权目录的路径"});
    let flag = json!({"type":"boolean"});
    let limit = integer(1, 200);
    let offset = integer(0, 10_000);
    let search_query = object(
        json!({
            "pattern": string(256), "pattern_mode": {"enum":["regex","literal"]},
            "path": path, "limit": integer(1, 100), "context_before": integer(0, 40),
            "context_after": integer(0, 40), "result_mode": {"enum":["matches","files_with_matches","count"]},
            "timeout_secs": integer(1, 5)
        }),
        &["pattern"],
    );

    add(
        workspace::STATUS,
        Handler::Status,
        "runtime",
        "读取 AI Manager MCP 服务状态",
        json!({"compact":flag,"summary_only":flag,"client_id":{"enum":["local"]}}),
        &[],
        object(json!({"status":{"type":"string"}}), &["status"]),
    );
    add(
        workspace::LIST,
        Handler::Projects,
        "projects",
        "分页列出当前连接获准访问的项目",
        json!({"project":project,"query":string(200),"offset":offset,"limit":limit,
               "summary_only":flag,"client_id":{"enum":["local"]}}),
        &[],
        Value::Null,
    );
    add(
        "list_runners",
        Handler::Runners,
        "runtime",
        "列出 AI Manager 提供的本机工作区",
        json!({"client_id":{"enum":["local"]},"client_ids":array(string(128),1,8),
               "include_projects":flag,"projects_offset":offset,"query":string(200),
               "status":{"enum":["any","online","offline","stale"]},
               "limit":limit,"offset":offset,"summary_only":flag}),
        &[],
        Value::Null,
    );
    add(
        "resolve_workspace",
        Handler::Resolve,
        "projects",
        "按项目名称或授权子目录，从当前连接已授权的项目中定位本机工作区",
        json!({"client_id":{"enum":["local"]},"path":path,"query":string(200),"limit":limit}),
        &["client_id"],
        Value::Null,
    );
    add(
        workspace::PROJECT,
        Handler::Project,
        "projects",
        "读取已授权项目的名称、授权子目录和文件写入权限",
        json!({"projectId":project,"project":project}),
        &[],
        Value::Null,
    );
    add(
        workspace::READ,
        Handler::LegacyRead,
        "files",
        "读取授权目录内不超过 64 KiB 的 UTF-8 文件",
        json!({"projectId":project,"path":path}),
        &["projectId", "path"],
        Value::Null,
    );
    add(
        "list_tools",
        Handler::Directory,
        "runtime",
        "列出当前 MCP 连接实际可调用的工具",
        json!({"category":string(64),"features":{"enum":["read_only","write"]},"summary_only":flag,"limit":limit,"offset":offset}),
        &[],
        Value::Null,
    );
    add(
        "read_tool_manifest",
        Handler::Manifest,
        "runtime",
        "查询工具的参数、结果及调用方式",
        json!({"tool_name":string(128),"query":string(200),"category":string(64),"intent":string(200),
               "limit":limit,"offset":offset,"include_recommended_flows":flag,"include_risk_summary":flag}),
        &[],
        Value::Null,
    );
    add(
        GATEWAY,
        Handler::Gateway,
        "runtime",
        "按工具名称调用同一连接已开放的只读工具",
        json!({"tool":string(128),"arguments":{"type":"object"}}),
        &["tool", "arguments"],
        Value::Null,
    );
    add(
        "read_files",
        Handler::Files(Operation::Read),
        "files",
        "按行批量读取 UTF-8 文件，支持校验版本续读",
        json!({"project":project,
               "items": array(object(json!({"path":path,"start_line":integer(1,1_000_000),
                   "limit":integer(1,100_000),"expected_read_revision":integer(1,9_007_199_254_740_991)}), &["path"]),1,8),
               "with_line_numbers":flag,"max_result_bytes":integer(0,512*1024)}),
        &["project", "items"],
        json!({
            "type":"object", "required":["project","items","truncated"], "properties":{
                "project":{"type":"string"},"truncated":{"type":"boolean"},
                "items":{"type":"array","items":{"type":"object","required":["path","status"],"properties":{
                    "path":{"type":"string"},"status":{"enum":["ok","denied","unavailable","stale"]},
                    "text":{"type":"string"},"start_line":{"type":"integer"},"next_line":{"type":["integer","null"]},
                    "read_revision":{"type":"integer"},"truncated":{"type":"boolean"}
                }}}
            }
        }),
    );
    add(
        "list_project_files",
        Handler::Files(Operation::List),
        "files",
        "分页列出授权目录的文件与子目录",
        json!({"project":project,"path":path,"limit":limit,"offset":offset}),
        &["project"],
        Value::Null,
    );
    add(
        "list_project_tracked_files",
        Handler::TrackedFiles,
        "git",
        "分页列出授权目录内在本地 Git 索引登记的路径",
        json!({"project":project,"path":path,"query":string(200),"depth":integer(1,32),
               "limit":limit,"offset":offset}),
        &["project"],
        Value::Null,
    );
    add(
        "git_log",
        Handler::GitLog,
        "git",
        "分页读取当前分支中涉及授权目录的提交摘要，可指定授权目录内的路径",
        json!({"project":project,"path":path,"limit":integer(1,50),"offset":offset}),
        &["project"],
        Value::Null,
    );
    add(
        "git_diff",
        Handler::GitDiff,
        "git",
        "读取授权路径的 Git 差异。staged=true 返回暂存区补丁；默认比较单个已跟踪 UTF-8 文件与暂存版本",
        json!({"project":project,"path":path,"staged":flag}),
        &["project", "path"],
        Value::Null,
    );
    add(
        "read_project_overview",
        Handler::Files(Operation::Overview),
        "files",
        "查看授权目录结构和可见的项目配置文件",
        json!({"project":project,"path":path,"max_depth":integer(1,8),"limit":limit}),
        &["project"],
        Value::Null,
    );
    add(
        "search_project_texts",
        Handler::Files(Operation::Search),
        "files",
        "在授权目录内搜索有界的文本内容",
        json!({"project":project,"queries":array(search_query.clone(),1,8),"max_result_bytes":integer(0,512*1024)}),
        &["project", "queries"],
        Value::Null,
    );
    add(
        "search_file_context",
        Handler::Files(Operation::Context),
        "files",
        "定位指定文件中的文本及上下文",
        json!({"project":project,"query":search_query,"queries":array(search_query,1,8),"read_before":integer(0,40),
               "read_after":integer(0,40),"max_reads":integer(1,8),"with_line_numbers":flag}),
        &["project"],
        Value::Null,
    );
    add(
        "read_project_artifact_metadata",
        Handler::Files(Operation::Metadata),
        "artifacts",
        "读取产物大小、类型和 SHA-256",
        json!({"project":project,"path":path,"allow_missing":flag}),
        &["project", "path"],
        Value::Null,
    );
    add(
        "read_project_artifact_chunk",
        Handler::Files(Operation::Chunk),
        "artifacts",
        "按偏移和可选 SHA-256 读取产物的 Base64 分段",
        json!({"project":project,"path":path,"offset":integer(0,8*1024*1024),"length":integer(1,65536),
               "encoding":{"enum":["base64"]},"expected_sha256":string(64)}),
        &["project", "path"],
        Value::Null,
    );
    add(
        "inspect_project_artifact",
        Handler::Files(Operation::Inspect),
        "artifacts",
        "检查产物元数据或读取有界分段",
        json!({"project":project,"path":path,"action":{"enum":["metadata","inspect"]},"allow_missing":flag,
               "offset":integer(0,8*1024*1024),"length":integer(1,65536),"expected_sha256":string(64)}),
        &["project", "path", "action"],
        Value::Null,
    );
    let text = json!({"type":"string","maxLength":WRITE_LIMIT});
    let revision = integer(1, 9_007_199_254_740_991);
    add(
        "write_project_file",
        Handler::Write(WriteOperation::Write),
        "files",
        "创建 UTF-8 文件。覆盖时必须传入 overwrite=true 和 read_files 返回的 read_revision。需要为当前连接开启此项目的文件写入权限",
        json!({"project":project,"path":path,"content":text,"overwrite":flag,"expected_read_revision":revision}),
        &["project", "path", "content"],
        Value::Null,
    );
    add(
        "apply_project_patch",
        Handler::Write(WriteOperation::Patch),
        "files",
        "按已读取版本对单个 UTF-8 文件做精确文本替换。old_text 必须在文件中唯一匹配。需要为当前连接开启此项目的文件写入权限",
        json!({"project":project,"path":path,"old_text":string(WRITE_LIMIT),"new_text":text,
               "expected_read_revision":revision}),
        &["project", "path", "old_text", "new_text", "expected_read_revision"],
        Value::Null,
    );
    add(
        "create_directory",
        Handler::Write(WriteOperation::Directory),
        "files",
        "在授权目录内创建一级目录，上级目录必须已存在。需要为当前连接开启此项目的文件写入权限",
        json!({"project":project,"path":path}),
        &["project", "path"],
        Value::Null,
    );
    add(
        "delete_project_file",
        Handler::Write(WriteOperation::Delete),
        "files",
        "删除授权目录内单个 UTF-8 文件。需要开启文件写入权限，并传入 read_files 返回的最新 read_revision",
        json!({"project":project,"path":path,"expected_read_revision":revision}),
        &["project", "path", "expected_read_revision"],
        Value::Null,
    );
    add(
        "project_validate",
        Handler::Files(Operation::Validate),
        "files",
        "检查授权目录内单个 JSON 或 TOML 文件的语法，不运行项目脚本",
        json!({"project":project,"path":path}),
        &["project", "path"],
        Value::Null,
    );
    tools
}

pub(super) fn directory(args: &Arguments, manifest: bool) -> ToolResult {
    let exact = args.get("tool_name").and_then(Value::as_str);
    let category = args.get("category").and_then(Value::as_str);
    let features = args.get("features").and_then(Value::as_str);
    let query = ["query", "intent"]
        .iter()
        .filter_map(|key| args.get(*key).and_then(Value::as_str))
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    let limit = number(args.get("limit"), 50);
    let offset = number(args.get("offset"), 0);
    let summary = args.get("summary_only") == Some(&Value::Bool(true));
    let mut matching = registry().iter().filter(|tool| {
        exact.is_none_or(|name| tool.name == name)
            && category.is_none_or(|category| tool.category == category)
            && features.is_none_or(|feature| (feature == "read_only") == tool.read_only())
            && query
                .iter()
                .all(|text| tool.name.contains(text) || tool.description.contains(text))
    });
    let selected = matching
        .by_ref()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    let next_offset = matching.next().map(|_| offset + selected.len());
    if exact.is_some() && selected.is_empty() {
        return Err(("unavailable", "当前连接未开放此工具"));
    }
    let tools = selected
        .iter()
        .map(|tool| {
            if summary {
                json!({"name":tool.name,"description":tool.description,"category":tool.category})
            } else {
                let mut descriptor = tool.descriptor();
                descriptor["category"] = json!(tool.category);
                descriptor["route"] = json!("direct");
                descriptor
            }
        })
        .collect::<Vec<_>>();
    let mut result = json!({
        "tools":tools,"count":selected.len(),"returned_count":selected.len(),
        "total_count":registry().len(),"offset":offset,"next_offset":next_offset,
        "truncated":next_offset.is_some()
    });
    if manifest && exact.is_some() {
        result["tool"] = tools[0].clone();
        result["route"] = json!("direct");
    }
    if args.get("include_risk_summary") == Some(&Value::Bool(true)) {
        result["risk_summary"] = json!({
            "read_only": if exact.is_some() { selected[0].read_only() } else { registry().iter().all(Tool::read_only) },
            "project_grant_required_for_files": true,
            "explicit_write_grant_required": true
        });
    }
    if args.get("include_recommended_flows") == Some(&Value::Bool(true)) {
        result["recommended_flows"] =
            json!([["list_projects", "list_project_files", "read_files"]]);
    }
    Ok(result)
}

pub(super) fn number(value: Option<&Value>, default: usize) -> usize {
    value
        .and_then(Value::as_u64)
        .map_or(default, |value| value as usize)
}
