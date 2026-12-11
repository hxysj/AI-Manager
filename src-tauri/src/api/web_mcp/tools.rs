use super::{apps, file_tools, workspace};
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
    Native(&'static str),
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

const SCOPES_RUNTIME_READ: &[&str] = &["runtime:read"];
const SCOPES_PROJECT_READ: &[&str] = &["project:read"];
const SCOPES_PROJECT_WRITE: &[&str] = &["project:write"];
const SCOPES_PROJECT_WRITE_JOB_RUN: &[&str] = &["project:write", "job:run"];
const SCOPES_JOB_RUN: &[&str] = &["job:run"];
const SCOPES_BROWSER_READ: &[&str] = &["browser:read"];
const SCOPES_BROWSER_CONTROL: &[&str] = &["browser:control"];
const SCOPES_BROWSER_LAUNCH: &[&str] = &["browser:launch"];
const SCOPES_COMPUTER_READ: &[&str] = &["computer:read"];
const SCOPES_COMPUTER_CONTROL: &[&str] = &["computer:control"];
const SCOPES_MEMORY_READ: &[&str] = &["project:read", "memory:read"];
const SCOPES_MEMORY_MANAGE: &[&str] = &["project:write", "memory:manage"];

impl Tool {
    pub(super) fn read_only(&self) -> bool {
        match self.handler {
            Handler::Write(_) | Handler::Gateway => false,
            Handler::Native(name) => !native_is_mutating(name),
            _ => true,
        }
    }

    pub(super) fn required_scopes(&self) -> &'static [&'static str] {
        match self.handler {
            Handler::Status | Handler::Directory | Handler::Manifest | Handler::Gateway | Handler::Runners => SCOPES_RUNTIME_READ,
            Handler::Projects | Handler::Resolve | Handler::Project | Handler::LegacyRead |
            Handler::Files(_) | Handler::TrackedFiles | Handler::GitLog | Handler::GitDiff => SCOPES_PROJECT_READ,
            Handler::Write(_) => SCOPES_PROJECT_WRITE,
            Handler::Native(name) => native_scopes(name),
        }
    }

    pub(super) fn available(&self, scopes: Option<&[String]>) -> bool {
        scopes.is_none_or(|items| self.required_scopes().iter().all(|required| items.iter().any(|scope| scope == required)))
    }

    pub(super) fn requires_project(&self) -> bool {
        match self.handler {
            Handler::Status | Handler::Projects | Handler::Runners | Handler::Resolve |
            Handler::Directory | Handler::Manifest | Handler::Gateway => false,
            Handler::Native(name) => native_requires_project(name),
            _ => true,
        }
    }

    pub fn gateway_allowed(&self) -> bool {
        !matches!(self.handler, Handler::Gateway)
    }

    fn descriptor(&self) -> Value {
        let read_only = self.read_only();
        let destructive = match self.handler {
            Handler::Write(file_tools::WriteOperation::Delete) | Handler::Gateway => true,
            Handler::Native(name) => native_is_destructive(name),
            _ => false,
        };
        let open_world = match self.handler {
            Handler::Gateway => true,
            Handler::Native(name) => native_is_open_world(name),
            _ => false,
        };
        let mut descriptor = json!({
            "name": self.name, "description": self.description,
            "inputSchema": self.input, "outputSchema": self.output,
            "annotations": {
                "readOnlyHint": read_only,
                "destructiveHint": destructive,
                "idempotentHint": read_only, "openWorldHint": open_world
            }
        });
        if let Some(uri) = apps::resource_uri_for_tool(self.name) {
            descriptor["_meta"] = json!({"ui":{"resourceUri":uri}});
        }
        descriptor
    }

    pub fn accepts(&self, arguments: &Value) -> bool {
        validates(&self.input, arguments)
    }
}

fn native_is_mutating(name: &str) -> bool {
    matches!(name,
        "apply_project_edits" | "apply_unified_diff" | "move_project_entry" |
        "project_build" | "project_test" | "project_format" |
        "git_stage" | "git_commit" | "git_checkout" |
        "run_shell" | "run_process" | "run_script" | "start_job" | "cancel_job" |
        "open_shell_session" | "exec_in_shell" | "write_shell_input" | "close_shell_session" |
        "browser_open" | "browser_navigate" | "browser_eval" | "browser_click" | "browser_type" |
        "computer_action" | "lsp_shutdown" |
        "create_goal" | "update_goal" | "checkpoint_goal" | "revise_goal_plan" | "delete_goal" |
        "save_memory" | "delete_memory")
}

fn native_is_destructive(name: &str) -> bool {
    matches!(name,
        "apply_unified_diff" | "move_project_entry" | "git_checkout" | "cancel_job" |
        "close_shell_session" | "computer_action" | "delete_goal" | "delete_memory" |
        "run_process" | "run_shell" | "run_script" | "start_job" | "open_shell_session" |
        "exec_in_shell" | "write_shell_input" | "project_format")
}

fn native_is_open_world(name: &str) -> bool {
    matches!(name,
        "run_process" | "run_shell" | "run_script" | "start_job" |
        "open_shell_session" | "exec_in_shell" | "write_shell_input" | "project_format")
}

fn native_requires_project(name: &str) -> bool {
    !matches!(name,
        "open_workbench" | "browser_open" | "browser_list_tabs" | "browser_navigate" |
        "browser_eval" | "browser_screenshot" | "browser_click" | "browser_type" | "browser_fetch_text" |
        "observe_computer" | "computer_action" | "present_computer")
}

fn native_scopes(name: &str) -> &'static [&'static str] {
    match name {
        "list_jobs" | "get_job_status" | "read_job_output" | "wait_for_job" |
        "list_shell_sessions" | "read_shell_output" => SCOPES_RUNTIME_READ,
        "run_shell" | "run_process" | "run_script" | "start_job" | "cancel_job" |
        "open_shell_session" | "exec_in_shell" | "write_shell_input" | "close_shell_session" |
        "project_build" | "project_test" | "lsp_shutdown" => SCOPES_JOB_RUN,
        "project_format" | "git_commit" => SCOPES_PROJECT_WRITE_JOB_RUN,
        "browser_open" => SCOPES_BROWSER_LAUNCH,
        "browser_navigate" | "browser_eval" | "browser_click" | "browser_type" => SCOPES_BROWSER_CONTROL,
        "browser_list_tabs" | "browser_screenshot" | "browser_fetch_text" => SCOPES_BROWSER_READ,
        "observe_computer" | "present_computer" => SCOPES_COMPUTER_READ,
        "computer_action" => SCOPES_COMPUTER_CONTROL,
        "list_or_search_memory" => SCOPES_MEMORY_READ,
        "save_memory" | "delete_memory" => SCOPES_MEMORY_MANAGE,
        "git_stage" | "git_checkout" | "apply_project_edits" |
        "apply_unified_diff" | "move_project_entry" | "create_goal" | "update_goal" |
        "checkpoint_goal" | "revise_goal_plan" | "delete_goal" => SCOPES_PROJECT_WRITE,
        "open_workbench" => SCOPES_RUNTIME_READ,
        _ => SCOPES_PROJECT_READ,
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

pub(super) fn definitions(scopes: Option<&[String]>) -> Value {
    json!({"tools": registry().iter().filter(|tool| tool.available(scopes)).map(Tool::descriptor).collect::<Vec<_>>()})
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

fn signed_integer(minimum: i64, maximum: i64) -> Value {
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
        Some("integer") => value.as_i64().is_some_and(|number| {
            let minimum = schema["minimum"].as_i64().or_else(|| schema["minimum"].as_u64().and_then(|n| i64::try_from(n).ok())).unwrap_or(i64::MIN);
            let maximum = schema["maximum"].as_i64().or_else(|| schema["maximum"].as_u64().and_then(|n| i64::try_from(n).ok())).unwrap_or(i64::MAX);
            number >= minimum && number <= maximum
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
        "读取已授权项目的名称、授权子目录和完整操作权限",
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
        "在已授权项目目录内创建 UTF-8 文件。覆盖时必须传入 overwrite=true 和 read_files 返回的 read_revision。",
        json!({"project":project,"path":path,"content":text,"overwrite":flag,"expected_read_revision":revision}),
        &["project", "path", "content"],
        Value::Null,
    );
    add(
        "apply_project_patch",
        Handler::Write(WriteOperation::Patch),
        "files",
        "按已读取版本对单个 UTF-8 文件做精确文本替换。old_text 必须在文件中唯一匹配。",
        json!({"project":project,"path":path,"old_text":string(WRITE_LIMIT),"new_text":text,
               "expected_read_revision":revision}),
        &["project", "path", "old_text", "new_text", "expected_read_revision"],
        Value::Null,
    );
    add(
        "create_directory",
        Handler::Write(WriteOperation::Directory),
        "files",
        "在授权目录内创建一级目录，上级目录必须已存在。",
        json!({"project":project,"path":path}),
        &["project", "path"],
        Value::Null,
    );
    add(
        "delete_project_file",
        Handler::Write(WriteOperation::Delete),
        "files",
        "删除授权目录内单个 UTF-8 文件，并传入 read_files 返回的最新 read_revision。",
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
    let mut add_native = |name: &'static str, category: &'static str, description: &'static str, properties: Value, required: &[&str]| {
        add(name, Handler::Native(name), category, description, properties, required, Value::Null);
    };
    let command = string(16_384);
    let program = string(1024);
    let args_list = array(string(4096), 0, 128);
    let env = json!({"type":"object"});
    let timeout = integer(1, 600);
    let job_id = string(64);
    let session_id = string(64);
    let paths = array(path.clone(), 1, 200);
    let steps = array(json!({"type":"object"}), 0, 100);
    let tags = array(string(128), 0, 64);
    let edit_text = json!({"type":"string","maxLength":65536});
    let edits = array(object(json!({"old_text":string(65536),"new_text":edit_text,"replace_all":flag}), &["old_text","new_text"]), 1, 128);

    add_native("git_status", "git", "读取授权目录范围内的 Git 分支和变更状态", json!({"project":project}), &["project"]);
    add_native("git_branches", "git", "列出 Git 分支及当前分支", json!({"project":project,"all":flag}), &["project"]);
    add_native("git_show", "git", "读取指定提交或路径的 Git 变更", json!({"project":project,"rev":string(256),"path":path,"stat_only":flag}), &["project"]);
    add_native("read_workspace_changes", "git", "读取工作区暂存与未暂存变更摘要", json!({"project":project}), &["project"]);
    add_native("read_git_diff_hunks", "git", "读取有界的 Git diff hunks", json!({"project":project,"path":path,"staged":flag,"max_hunks":integer(1,200)}), &["project"]);
    add_native("git_stage", "git", "暂存或取消暂存授权目录内的 Git 路径", json!({"project":project,"paths":paths,"all":flag,"unstage":flag}), &["project"]);
    add_native("git_commit", "git", "提交当前已暂存且位于授权目录范围内的变更", json!({"project":project,"message":string(2000),"stage_all":flag}), &["project","message"]);
    add_native("git_checkout", "git", "切换或创建 Git 分支，也可还原指定授权路径", json!({"project":project,"branch":string(256),"create":flag,"paths":paths}), &["project"]);

    add_native("apply_project_edits", "files", "按唯一匹配的旧文本编辑授权目录内的 UTF-8 文件", json!({"project":project,"path":path,"edits":edits}), &["project","path","edits"]);
    add_native("apply_unified_diff", "files", "将 unified diff 应用到授权目录", json!({"project":project,"diff":string(262144)}), &["project","diff"]);
    add_native("move_project_entry", "files", "在授权目录内移动或重命名文件与目录", json!({"project":project,"from":path,"to":path}), &["project","from","to"]);
    add_native("list_project_tree", "files", "按深度和数量限制列出授权目录树", json!({"project":project,"path":path,"max_depth":integer(1,10),"limit":integer(1,1000)}), &["project"]);
    for (name, description) in [("project_build", "自动识别项目类型并执行构建"), ("project_test", "自动识别项目类型并执行测试"), ("project_format", "自动识别项目类型并执行格式化")] {
        add_native(name, "execution", description, json!({"project":project,"cwd":path,"command":command,"args":args_list,"timeout_secs":timeout}), &["project"]);
    }

    add_native("run_shell", "execution", "在授权项目工作目录运行受限时长的 Shell 命令", json!({"project":project,"command":command,"cwd":path,"shell":{"enum":["powershell","cmd","bash","sh","zsh"]},"timeout_secs":timeout,"stdin":string(65536),"env":env}), &["project","command"]);
    add_native("run_process", "execution", "以字面参数启动单个进程并收集输出", json!({"project":project,"program":program,"args":args_list,"cwd":path,"timeout_secs":timeout,"stdin":string(65536),"env":env}), &["project","program"]);
    add_native("run_script", "execution", "运行授权目录中的脚本或项目脚本", json!({"project":project,"script":path,"args":args_list,"cwd":path,"timeout_secs":timeout,"env":env}), &["project","script"]);
    add_native("start_job", "execution", "启动后台进程并返回 Job ID", json!({"project":project,"program":program,"args":args_list,"command":command,"shell":string(32),"cwd":path,"env":env}), &["project"]);
    add_native("list_jobs", "execution", "列出当前授权项目的后台作业", json!({"project":project,"status":{"enum":["running","succeeded","failed","cancelled"]}}), &["project"]);
    add_native("get_job_status", "execution", "读取授权项目中指定后台作业的状态", json!({"project":project,"job_id":job_id}), &["project","job_id"]);
    add_native("read_job_output", "execution", "分页读取授权项目中后台作业的输出", json!({"project":project,"job_id":job_id,"stream":{"enum":["stdout","stderr","both"]},"offset":integer(0,100000000),"limit":integer(1,262144)}), &["project","job_id"]);
    add_native("wait_for_job", "execution", "等待授权项目中的后台作业完成或超时", json!({"project":project,"job_id":job_id,"timeout_secs":integer(1,120)}), &["project","job_id"]);
    add_native("cancel_job", "execution", "终止授权项目中的后台作业", json!({"project":project,"job_id":job_id}), &["project","job_id"]);
    add_native("open_shell_session", "execution", "打开授权项目目录中的持久终端会话", json!({"project":project,"cwd":path,"shell":string(32),"env":env}), &["project"]);
    add_native("list_shell_sessions", "execution", "列出当前授权项目的持久终端会话", json!({"project":project}), &["project"]);
    add_native("exec_in_shell", "execution", "在授权项目的持久终端会话执行命令", json!({"project":project,"session_id":session_id,"command":command,"timeout_secs":integer(1,300)}), &["project","session_id","command"]);
    add_native("write_shell_input", "execution", "向授权项目的持久终端写入输入", json!({"project":project,"session_id":session_id,"input":string(65536)}), &["project","session_id","input"]);
    add_native("read_shell_output", "execution", "分页读取授权项目的持久终端输出", json!({"project":project,"session_id":session_id,"offset":integer(0,100000000),"limit":integer(1,262144)}), &["project","session_id"]);
    add_native("close_shell_session", "execution", "关闭授权项目的持久终端会话", json!({"project":project,"session_id":session_id}), &["project","session_id"]);

    add_native("lsp_status", "lsp", "读取授权项目的语言服务器状态", json!({"project":project}), &["project"]);
    add_native("lsp_query", "lsp", "查询授权项目的诊断、符号、定义、引用或悬停信息", json!({"project":project,"method":{"enum":["diagnostics","symbols","definition","references","hover"]},"path":path,"line":integer(1,1000000),"character":integer(1,1000000)}), &["project","method","path"]);
    add_native("lsp_shutdown", "lsp", "关闭授权项目的语言服务器进程", json!({"project":project}), &["project"]);

    add_native("browser_open", "browser", "启动或连接本机 Chromium 并打开网页", json!({"url":string(4096),"port":integer(1,65535),"headless":flag,"tab_id":string(256)}), &[]);
    add_native("browser_list_tabs", "browser", "列出本机浏览器标签页", json!({"port":integer(1,65535)}), &[]);
    add_native("browser_navigate", "browser", "在指定浏览器标签页导航到 URL", json!({"url":string(4096),"port":integer(1,65535),"tab_id":string(256)}), &["url"]);
    add_native("browser_eval", "browser", "在浏览器标签页执行 JavaScript 表达式", json!({"expression":string(65536),"port":integer(1,65535),"tab_id":string(256)}), &["expression"]);
    add_native("browser_screenshot", "browser", "截取浏览器标签页画面", json!({"port":integer(1,65535),"tab_id":string(256)}), &[]);
    add_native("browser_click", "browser", "点击浏览器页面中的 CSS 选择器元素", json!({"selector":string(2048),"port":integer(1,65535),"tab_id":string(256)}), &["selector"]);
    add_native("browser_type", "browser", "向浏览器页面中的 CSS 选择器输入文本", json!({"selector":string(2048),"text":string(65536),"port":integer(1,65535),"tab_id":string(256)}), &["selector","text"]);
    add_native("browser_fetch_text", "browser", "读取浏览器页面标题、URL 和可见文本", json!({"max_chars":integer(500,100000),"port":integer(1,65535),"tab_id":string(256)}), &[]);
    add_native("observe_computer", "computer", "读取本机桌面截图、窗口和鼠标状态", json!({"include_image":flag,"max_width":integer(320,3840)}), &[]);
    add_native("computer_action", "computer", "执行本机桌面鼠标、键盘或窗口操作", json!({"action":{"enum":["move","click","double_click","right_click","scroll","type_text","press_key","focus_window"]},"x":signed_integer(-100000,100000),"y":signed_integer(-100000,100000),"delta":signed_integer(-100000,100000),"text":string(65536),"key":string(128),"hwnd":integer(0,9007199254740991)}), &["action"]);

    add_native("open_workbench", "apps", "打开 AI Manager Web MCP 工作台卡片", json!({}), &[]);
    add_native("present_work_result", "apps", "呈现任务摘要和变更文件结果卡片", json!({"project":project,"title":string(200),"summary":string(4000),"changed_files":array(string(1024),0,200)}), &["project"]);
    add_native("present_goal_plan", "apps", "呈现已授权项目的目标计划卡片", json!({"project":project,"goal_id":string(64)}), &["project","goal_id"]);
    add_native("present_pdf", "apps", "在 MCP App 中只读预览授权目录内 PDF", json!({"project":project,"path":path}), &["project","path"]);
    add_native("present_docx", "apps", "在 MCP App 中只读预览授权目录内 DOCX", json!({"project":project,"path":path,"max_paragraphs":integer(1,1000)}), &["project","path"]);
    add_native("present_spreadsheet", "apps", "在 MCP App 中预览授权目录内 CSV、TSV 或 XLSX", json!({"project":project,"path":path,"max_rows":integer(1,500)}), &["project","path"]);
    add_native("present_computer", "apps", "呈现本机桌面画面卡片", json!({}), &[]);

    add_native("create_goal", "workflow", "为授权项目创建持久化目标和步骤", json!({"project":project,"title":string(200),"description":string(4000),"steps":steps}), &["project","title"]);
    add_native("list_goals", "workflow", "列出授权项目的目标", json!({"project":project,"status":{"enum":["active","completed","paused","cancelled"]},"limit":integer(1,200)}), &["project"]);
    add_native("get_goal", "workflow", "读取授权项目中的目标详情", json!({"project":project,"goal_id":string(64)}), &["project","goal_id"]);
    add_native("update_goal", "workflow", "更新授权项目中的目标标题、说明、状态或步骤", json!({"project":project,"goal_id":string(64),"title":string(200),"description":string(4000),"status":string(32),"steps":steps}), &["project","goal_id"]);
    add_native("checkpoint_goal", "workflow", "为授权项目目标追加检查点", json!({"project":project,"goal_id":string(64),"summary":string(2000),"next_step":string(1000)}), &["project","goal_id","summary"]);
    add_native("revise_goal_plan", "workflow", "修订授权项目目标步骤计划", json!({"project":project,"goal_id":string(64),"steps":steps}), &["project","goal_id","steps"]);
    add_native("delete_goal", "workflow", "删除授权项目目标", json!({"project":project,"goal_id":string(64)}), &["project","goal_id"]);
    add_native("save_memory", "memory", "保存授权项目的长期记忆", json!({"project":project,"title":string(200),"content":string(16000),"category":string(64),"tags":tags,"memory_id":string(64)}), &["project","title","content"]);
    add_native("list_or_search_memory", "memory", "列出或搜索授权项目的长期记忆", json!({"project":project,"category":string(64),"query":string(200),"limit":integer(1,200)}), &["project"]);
    add_native("delete_memory", "memory", "删除授权项目的长期记忆", json!({"project":project,"memory_id":string(64)}), &["project","memory_id"]);

    tools
}

pub(super) fn directory(args: &Arguments, manifest: bool, scopes: Option<&[String]>) -> ToolResult {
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
    let matching = registry().iter().filter(|tool| {
        tool.available(scopes)
            && exact.is_none_or(|name| tool.name == name)
            && category.is_none_or(|category| tool.category == category)
            && features.is_none_or(|feature| (feature == "read_only") == tool.read_only())
            && query
                .iter()
                .all(|text| tool.name.contains(text) || tool.description.contains(text))
    }).collect::<Vec<_>>();
    let total_count = matching.len();
    let selected = matching.iter().skip(offset).take(limit).copied().collect::<Vec<_>>();
    let next_offset = (offset + selected.len() < total_count).then_some(offset + selected.len());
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
        "total_count":total_count,"offset":offset,"next_offset":next_offset,
        "truncated":next_offset.is_some()
    });
    if manifest && exact.is_some() {
        result["tool"] = tools[0].clone();
        result["route"] = json!("direct");
    }
    if args.get("include_risk_summary") == Some(&Value::Bool(true)) {
        result["risk_summary"] = json!({
            "read_only": selected.iter().all(|tool| tool.read_only()),
            "project_grant_required_for_files": true,
            "project_write_scope_required": true,
            "provider_write_toggle_required": false,
            "required_scopes": if exact.is_some() { json!(selected[0].required_scopes()) } else { json!(selected.iter().map(|tool| tool.required_scopes()).collect::<Vec<_>>()) }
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
