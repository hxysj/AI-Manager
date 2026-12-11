use super::{
    apps, device_tools, error, file_tools, git_ops, git_tools, lsp_tools, project_files,
    project_ops, shell_tools,
    tools::{self, Arguments, Handler, Target, ToolResult, DENIED, INVALID},
    workflow_tools, ManagerError, Provider, Runtime,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use uuid::Uuid;

pub(super) const STATUS: &str = "get_runtime_status";
pub(super) const LIST: &str = "list_projects";
pub(super) const PROJECT: &str = "work_on_project";
pub(super) const READ: &str = "read_project_file";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectEdit {
    project_id: Uuid,
    expected_revision: u64,
    provider: Option<Provider>,
    relative_root: Option<String>,
    tunnel_id: Option<String>,
    gemini_identity: Option<String>,
}

fn open(path: &Path) -> Result<Connection, ManagerError> {
    fs::create_dir_all(path.parent().unwrap())?;
    let mut db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch(
        "PRAGMA foreign_keys = ON;
        CREATE TABLE IF NOT EXISTS projects (
            id TEXT PRIMARY KEY, name TEXT NOT NULL, root TEXT NOT NULL UNIQUE,
            revision INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE IF NOT EXISTS project_grants (
            project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            provider TEXT NOT NULL, binding TEXT NOT NULL, relative_root TEXT NOT NULL,
            PRIMARY KEY (project_id, provider)
        );
        CREATE TABLE IF NOT EXISTS activity (
            sequence INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, started_at TEXT NOT NULL,
            duration_ms INTEGER NOT NULL, provider TEXT NOT NULL, generation TEXT NOT NULL,
            client_id TEXT, tool TEXT NOT NULL, project_id TEXT, project_name TEXT,
            outcome TEXT NOT NULL, summary TEXT
        );",
    )?;
    Ok(db)
}


pub(super) fn admin(
    path: &Path,
    action: &str,
    payload: Value,
    tunnel_id: Option<&str>,
    gemini_identity: &str,
) -> Result<Value, ManagerError> {
    let mut db = open(path)?;
    match action {
        "projects" => {
            let mut stmt = db.prepare(
                "SELECT p.id, p.name, p.root, p.revision, c.relative_root, g.relative_root
                 FROM projects p
                 LEFT JOIN project_grants c ON c.project_id=p.id AND c.provider='chatgpt' AND c.binding=?1
                 LEFT JOIN project_grants g ON g.project_id=p.id AND g.provider='gemini' AND g.binding=?2
                 ORDER BY p.name COLLATE NOCASE, p.id",
            )?;
            let rows = stmt.query_map(params![tunnel_id, gemini_identity], |row| Ok(json!({
                "id":row.get::<_, String>(0)?, "name":row.get::<_, String>(1)?,
                "root":row.get::<_, String>(2)?, "revision":row.get::<_, u64>(3)?,
                "chatgpt":row.get::<_, Option<String>>(4)?, "gemini":row.get::<_, Option<String>>(5)?
            })))?.collect::<Result<Vec<_>, _>>()?;
            Ok(json!(rows))
        }
        "register-project" => {
            let selected = payload["path"]
                .as_str()
                .map(Path::new)
                .filter(|path| path.is_absolute())
                .ok_or_else(|| error("请选择本地项目目录"))?;
            let root = project_files::directory(selected)?;
            let name = root
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| error("项目名称无法读取"))?;
            let root = root.to_str().ok_or_else(|| error("项目路径无法保存"))?;
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let new_id = Uuid::new_v4().to_string();
            let inserted = tx.execute(
                "INSERT INTO projects (id,name,root) VALUES (?1,?2,?3) ON CONFLICT(root) DO NOTHING",
                params![new_id, name, root],
            )?;
            let id = if inserted == 1 {
                // 仅在首次注册时授予项目根目录的读写权限，重复注册保留已有授权。
                tx.execute(
                    "INSERT INTO project_grants (project_id,provider,binding,relative_root)
                     SELECT ?1,'gemini',?2,''
                     UNION ALL
                     SELECT ?1,'chatgpt',?3,'' WHERE ?3 IS NOT NULL",
                    params![new_id, gemini_identity, tunnel_id],
                )?;
                new_id
            } else {
                tx.query_row("SELECT id FROM projects WHERE root=?1", [root], |row| {
                    row.get(0)
                })?
            };
            tx.commit()?;
            Ok(json!({"id":id}))
        }
        "open-project-terminal" => {
            let input: ProjectEdit = serde_json::from_value(payload)?;
            let root: String = db
                .query_row(
                    "SELECT root FROM projects WHERE id=?1 AND revision=?2",
                    params![input.project_id.to_string(), input.expected_revision],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or_else(|| error("项目已变更，请刷新后重试"))?;
            let path = Path::new(&root);
            if project_files::directory(path)? != path {
                return Err(error("项目目录已变更，请重新注册"));
            }
            open_project_terminal(path)?;
            Ok(Value::Null)
        }
        "set-project-grant" | "unregister-project" => {
            if action == "set-project-grant" && payload.get("relativeRoot").is_none() {
                return Err(error("请明确授权目录或撤销授权"));
            }
            let input: ProjectEdit = serde_json::from_value(payload)?;
            let id = input.project_id.to_string();
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let root: String = tx
                .query_row(
                    "SELECT root FROM projects WHERE id=?1 AND revision=?2",
                    params![id, input.expected_revision],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or_else(|| error("项目已变更，请刷新后重试"))?;
            if action == "unregister-project" {
                tx.execute("DELETE FROM projects WHERE id=?1", [&id])?;
            } else {
                let provider = input.provider.ok_or_else(|| error("请选择连接"))?;
                let binding = match provider {
                    Provider::Chatgpt => tunnel_id
                        .filter(|id| Some(*id) == input.tunnel_id.as_deref())
                        .ok_or_else(|| error("请先保存当前 ChatGPT Tunnel ID 并刷新"))?,
                    Provider::Gemini => {
                        if input.gemini_identity.as_deref().unwrap_or("") != gemini_identity {
                            return Err(error("Gemini 入口已变更，请刷新后重试"));
                        }
                        gemini_identity
                    }
                };
                if let Some(scope) = input.relative_root {
                    let scope = scope.trim().replace('\\', "/");
                    let root = Path::new(&root);
                    let directory = if scope.is_empty() {
                        root.to_path_buf()
                    } else {
                        root.join(project_files::relative(&scope)?)
                    };
                    if project_files::directory(&directory)? != directory {
                        return Err(error("授权目录必须位于项目内，并使用实际目录路径"));
                    }
                    tx.execute(
                        "INSERT INTO project_grants (project_id,provider,binding,relative_root)
                         VALUES (?1,?2,?3,?4)
                         ON CONFLICT(project_id, provider) DO UPDATE
                         SET binding=excluded.binding, relative_root=excluded.relative_root",
                        params![id, provider.name(), binding, scope],
                    )?;
                } else {
                    tx.execute(
                        "DELETE FROM project_grants WHERE project_id=?1 AND provider=?2 AND binding=?3",
                        params![id, provider.name(), binding],
                    )?;
                }
                tx.execute("UPDATE projects SET revision=revision+1 WHERE id=?1", [&id])?;
            }
            tx.commit()?;
            Ok(Value::Null)
        }
        "activity" => {
            let before = payload["before"].as_u64();
            let mut stmt = db.prepare(
                "SELECT sequence,id,started_at,duration_ms,provider,generation,client_id,tool,
                        project_id,project_name,outcome,summary
                 FROM activity WHERE (?1 IS NULL OR sequence < ?1)
                 ORDER BY sequence DESC LIMIT 51",
            )?;
            let mut entries = stmt.query_map([before], |row| Ok(json!({
                "sequence":row.get::<_, u64>(0)?, "id":row.get::<_, String>(1)?,
                "startedAt":row.get::<_, String>(2)?, "durationMs":row.get::<_, u64>(3)?,
                "provider":row.get::<_, String>(4)?, "generation":row.get::<_, String>(5)?,
                "clientId":row.get::<_, Option<String>>(6)?, "tool":row.get::<_, String>(7)?,
                "projectId":row.get::<_, Option<String>>(8)?, "projectName":row.get::<_, Option<String>>(9)?,
                "outcome":row.get::<_, String>(10)?, "summary":row.get::<_, Option<String>>(11)?
            })))?.collect::<Result<Vec<_>, _>>()?;
            let more = entries.len() > 50;
            entries.truncate(50);
            let next = more.then(|| entries[49]["sequence"].as_u64().unwrap());
            Ok(json!({"items":entries,"next":next}))
        }
        _ => unreachable!(),
    }
}

#[cfg(windows)]
fn open_project_terminal(path: &Path) -> Result<(), ManagerError> {
    use std::os::windows::process::CommandExt;

    let system =
        std::env::var_os("SystemRoot").ok_or_else(|| error("无法找到 Windows 系统目录"))?;
    let executable = PathBuf::from(system).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    std::process::Command::new(executable)
        .args(["-NoLogo", "-NoProfile"])
        .current_dir(project_files::program_path(path))
        .creation_flags(0x10) // CREATE_NEW_CONSOLE
        .spawn()
        .map_err(|cause| error(format!("无法打开本机终端（{cause}）")))?;
    Ok(())
}

#[cfg(not(windows))]
fn open_project_terminal(_: &Path) -> Result<(), ManagerError> {
    Err(error("此入口目前支持 Windows，请从系统终端打开项目目录"))
}

pub(super) struct GrantedProject {
    pub id: String,
    pub name: String,
    pub root: String,
    pub relative_root: String,
}

pub(super) fn granted_projects(
    path: &Path,
    provider: Provider,
    binding: &str,
) -> Result<Vec<GrantedProject>, ManagerError> {
    let db = open(path)?;
    let mut stmt = db.prepare(
        "SELECT p.id, p.name, p.root, g.relative_root
         FROM projects p
         JOIN project_grants g ON g.project_id = p.id
         WHERE g.provider = ?1 AND g.binding = ?2
         ORDER BY p.name COLLATE NOCASE, p.id",
    )?;
    let rows = stmt
        .query_map(params![provider.name(), binding], |row| {
            Ok(GrantedProject {
                id: row.get(0)?,
                name: row.get(1)?,
                root: row.get(2)?,
                relative_root: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub(super) fn record_proxy_activity(
    runtime: &Runtime,
    client_id: Option<&str>,
    tool: &str,
    duration_ms: u64,
    outcome: &str,
    summary: Option<&str>,
) {
    let (provider, _) = runtime.binding();
    let started_at = chrono::Utc::now().to_rfc3339();
    let saved = (|| -> Result<(), ManagerError> {
        let mut db = open(&runtime.workspace)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO activity (id,started_at,duration_ms,provider,generation,client_id,tool,project_id,project_name,outcome,summary)
             VALUES (?1,?2,?3,?4,?5,?6,?7,NULL,NULL,?8,?9)",
            params![
                Uuid::new_v4().to_string(),
                started_at,
                duration_ms,
                provider.name(),
                runtime.generation.to_string(),
                client_id,
                tool,
                outcome,
                summary
            ],
        )?;
        tx.execute(
            "DELETE FROM activity WHERE sequence <= (SELECT max(sequence)-2000 FROM activity)",
            [],
        )?;
        tx.commit()?;
        Ok(())
    })();
    let mut state = runtime.state.lock().unwrap();
    if saved.is_err() {
        state.activity_error = true;
    }
    if matches!(provider, Provider::Gemini) {
        let detail = (outcome != "success").then_some(match outcome {
            "denied" => "denied",
            "invalid" => "invalid",
            _ => "failed",
        });
        state.record("tool", Some(200), detail);
    }
    if outcome == "success" {
        state.last_tool_call = Some(chrono::Utc::now().to_rfc3339());
    }
}

pub(super) fn definitions(scopes: Option<&[String]>) -> Value {
    tools::definitions(scopes)
}

fn list_projects(
    db: &Connection,
    provider: Provider,
    binding: &str,
    args: &Arguments,
) -> Result<Value, ManagerError> {
    let limit = tools::number(args.get("limit"), 100);
    let offset = tools::number(args.get("offset"), 0);
    let mut stmt = db.prepare(
        "SELECT p.id,p.name,g.relative_root FROM projects p JOIN project_grants g ON g.project_id=p.id
         WHERE g.provider=?1 AND g.binding=?2
           AND (?3 IS NULL OR p.id=?3)
           AND (?4 IS NULL OR instr(lower(p.name), lower(?4)) > 0)
           AND (?5 IS NULL OR g.relative_root=?5)
         ORDER BY p.name COLLATE NOCASE, p.id LIMIT ?6 OFFSET ?7",
    )?;
    let mut items = stmt
        .query_map(
            params![
                provider.name(),
                binding,
                args.get("project").and_then(Value::as_str),
                args.get("query").and_then(Value::as_str),
                args.get("relativeRoot").and_then(Value::as_str),
                limit + 1,
                offset
            ],
            |row| {
                Ok(json!({
                    "projectId":row.get::<_, String>(0)?,"name":row.get::<_, String>(1)?,
                    "relativeRoot":row.get::<_, String>(2)?,"permissions":"full"
                }))
            },
        )?
        .collect::<Result<Vec<_>, _>>()?;
    let next = (items.len() > limit).then_some(offset + limit);
    items.truncate(limit);
    Ok(json!({
        "projects":items,"count":items.len(),"offset":offset,"limit":limit,
        "next_offset":next,"truncated":next.is_some()
    }))
}

fn list_runners(
    db: &Connection,
    provider: Provider,
    binding: &str,
    args: &Arguments,
) -> Result<Value, ManagerError> {
    let ids_match = args
        .get("client_ids")
        .and_then(Value::as_array)
        .is_none_or(|ids| ids.iter().any(|id| id == "local"));
    let query_matches = args
        .get("query")
        .and_then(Value::as_str)
        .is_none_or(|query| {
            "local".contains(&query.to_lowercase()) || "本机工作区".contains(query)
        });
    let online = !matches!(
        args.get("status").and_then(Value::as_str),
        Some("offline" | "stale")
    );
    let include = ids_match && query_matches && online;
    let offset = tools::number(args.get("offset"), 0);
    let mut runners = Vec::new();
    if include && offset == 0 {
        let mut runner = json!({
            "client_id":"local","name":"本机工作区","status":"online",
            "kind":"in_process","capabilities":["project_read","project_write","job_run","git","lsp","browser","computer","mcp_apps"]
        });
        if args.get("include_projects") == Some(&Value::Bool(true)) {
            let mut filters = Arguments::new();
            if let Some(offset) = args.get("projects_offset") {
                filters.insert("offset".into(), offset.clone());
            }
            let page = list_projects(db, provider, binding, &filters)?;
            runner["projects"] = page["projects"].clone();
            runner["projects_next_offset"] = page["next_offset"].clone();
        }
        runners.push(runner);
    }
    Ok(json!({
        "runners":runners,"count":runners.len(),"matched_count":usize::from(include),
        "offset":offset,"limit":tools::number(args.get("limit"), 100),
        "has_more":false,"truncated":false
    }))
}

fn resolve_workspace(
    db: &Connection,
    provider: Provider,
    binding: &str,
    args: &Arguments,
) -> Result<ToolResult, ManagerError> {
    let mut filters = args.clone();
    if let Some(path) = filters.remove("path") {
        let path = path.as_str().unwrap();
        if project_files::relative(path).is_err() {
            return Ok(Err(DENIED));
        }
        filters.insert("relativeRoot".into(), json!(path.replace('\\', "/")));
    }
    let page = list_projects(db, provider, binding, &filters)?;
    let candidates = &page["projects"];
    let count = candidates.as_array().unwrap().len();
    let truncated = page["truncated"] == true;
    let resolution = match (count, truncated) {
        (0, _) => "not_found",
        (1, false) => "resolved",
        _ => "ambiguous",
    };
    Ok(Ok(json!({
        "resolution":resolution,"source":"project_grants","client_id":"local","connected":true,
        "matched_count":count,"truncated":truncated,"candidates":candidates,
        "workspace": if resolution == "resolved" { &candidates[0] } else { &Value::Null }
    })))
}

fn project_call(
    db: &Connection,
    runtime: &Runtime,
    handler: Handler,
    args: &Arguments,
    project: &mut Option<(String, String)>,
) -> Result<ToolResult, ManagerError> {
    let selector = match (args.get("projectId"), args.get("project")) {
        (Some(id), None) | (None, Some(id)) => id,
        _ => return Ok(Err(INVALID)),
    };
    let Some(id) = selector.as_str().and_then(|id| Uuid::parse_str(id).ok()) else {
        return Ok(Err(INVALID));
    };
    let id = id.to_string();
    let (provider, binding) = runtime.binding();
    let grant = db
        .query_row(
            "SELECT p.name,p.root,g.relative_root,p.revision
             FROM project_grants g JOIN projects p ON p.id=g.project_id
             WHERE g.project_id=?1 AND g.provider=?2 AND g.binding=?3",
            params![id, provider.name(), binding],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, u64>(3)?,
                ))
            },
        )
        .optional()?;
    let Some((name, root, scope, grant_revision)) = grant else {
        return Ok(Err(("denied", "当前连接没有该项目的授权")));
    };
    *project = Some((id.clone(), name.clone()));
    if matches!(handler, Handler::Project) {
        return Ok(Ok(
            json!({"projectId":id,"name":name,"relativeRoot":scope,"permissions":"full"}),
        ));
    }
    let project_root = fs::canonicalize(PathBuf::from(root))
        .map_err(|_| ManagerError::Path("项目根目录不可用".into()))?;
    let candidate = if scope.is_empty() {
        project_root.clone()
    } else {
        project_root.join(project_files::relative(&scope)?)
    };
    let directory = fs::canonicalize(&candidate)
        .map_err(|_| ManagerError::Path("授权目录不存在或不可用".into()))?;
    if !directory.starts_with(&project_root) || !directory.is_dir() {
        return Ok(Err(("denied", "项目授权目录不能指向授权范围之外")));
    }
    let target = Target {
        id: &id,
        root: &directory,
        project_root: &project_root,
        scope: &scope,
        grant_revision,
        generation: runtime.generation,
    };
    let result = match handler {
        Handler::LegacyRead => {
            let path = args["path"].as_str().unwrap();
            if project_files::relative(path).is_err() {
                Err(DENIED)
            } else {
                project_files::read(target.root, path)
                    .map(|text| json!({"projectId":id,"text":text}))
                    .map_err(|_| ("failed", "无法读取文件，请检查授权目录、文件类型和大小"))
            }
        }
        Handler::Files(operation) => file_tools::execute(operation, &target, args),
        Handler::Write(operation) => {
            file_tools::write(
                operation,
                &target,
                args,
                runtime.workspace.parent().unwrap(),
            )
        }
        Handler::TrackedFiles => git_tools::list_tracked(&target, args),
        Handler::GitLog => git_tools::log(&target, args),
        Handler::GitDiff => git_tools::diff(&target, args),
        Handler::Native(name) => native_project_call(runtime, &target, name, args),
        _ => unreachable!(),
    };
    Ok(result)
}

fn native_project_call(runtime: &Runtime, target: &Target<'_>, name: &str, args: &Arguments) -> ToolResult {
    match name {
        "git_status" => git_ops::git_status(target, args),
        "git_branches" => git_ops::git_branches(target, args),
        "git_show" => git_ops::git_show(target, args),
        "read_workspace_changes" => git_ops::read_workspace_changes(target, args),
        "read_git_diff_hunks" => git_ops::read_git_diff_hunks(target, args),
        "git_stage" => git_ops::git_stage(target, args),
        "git_commit" => git_ops::git_commit(target, args),
        "git_checkout" => git_ops::git_checkout(target, args),
        "apply_project_edits" => project_ops::apply_edits(target, args),
        "apply_unified_diff" => project_ops::apply_unified_diff(target, args),
        "move_project_entry" => project_ops::move_entry(target, args),
        "list_project_tree" => project_ops::list_tree(target, args),
        "project_build" => project_ops::project_build(target, args),
        "project_test" => project_ops::project_test(target, args),
        "project_format" => project_ops::project_format(target, args),
        "run_shell" => shell_tools::run_shell(target, args),
        "run_process" => shell_tools::run_process(target, args),
        "run_script" => shell_tools::run_script(target, args),
        "start_job" => shell_tools::start_job(&runtime.shell, target, args),
        "list_jobs" => shell_tools::list_jobs(&runtime.shell, target, args),
        "get_job_status" => shell_tools::get_job_status(&runtime.shell, target, args),
        "read_job_output" => shell_tools::read_job_output(&runtime.shell, target, args),
        "wait_for_job" => shell_tools::wait_for_job(&runtime.shell, target, args),
        "cancel_job" => shell_tools::cancel_job(&runtime.shell, target, args),
        "open_shell_session" => shell_tools::open_shell_session(&runtime.shell, target, args),
        "list_shell_sessions" => shell_tools::list_shell_sessions(&runtime.shell, target, args),
        "exec_in_shell" => shell_tools::exec_in_shell(&runtime.shell, target, args),
        "write_shell_input" => shell_tools::write_shell_input(&runtime.shell, target, args),
        "read_shell_output" => shell_tools::read_shell_output(&runtime.shell, target, args),
        "close_shell_session" => shell_tools::close_shell_session(&runtime.shell, target, args),
        "lsp_status" => Ok(runtime.lsp.status(Some(target.id))),
        "lsp_query" => lsp_tools::lsp_query(&runtime.lsp, target, args["method"].as_str().unwrap_or(""), args),
        "lsp_shutdown" => lsp_tools::lsp_shutdown(&runtime.lsp, args),
        "create_goal" => workflow_tools::create_goal(&runtime.workspace, args),
        "list_goals" => workflow_tools::list_goals(&runtime.workspace, args),
        "get_goal" => workflow_tools::get_goal(&runtime.workspace, args),
        "update_goal" => workflow_tools::update_goal(&runtime.workspace, args),
        "checkpoint_goal" => workflow_tools::checkpoint_goal(&runtime.workspace, args),
        "revise_goal_plan" => workflow_tools::revise_goal_plan(&runtime.workspace, args),
        "delete_goal" => workflow_tools::delete_goal(&runtime.workspace, args),
        "save_memory" => workflow_tools::save_memory(&runtime.workspace, args),
        "list_or_search_memory" => workflow_tools::list_or_search_memory(&runtime.workspace, args),
        "delete_memory" => workflow_tools::delete_memory(&runtime.workspace, args),
        "present_goal_plan" => apps::present_goal_plan(&runtime.workspace, args),
        "present_pdf" => apps::present_pdf(target, args),
        "present_docx" => apps::present_docx(target, args),
        "present_spreadsheet" => apps::present_spreadsheet(target, args),
        "present_work_result" => apps::present_work_result(args),
        _ => Err(INVALID),
    }
}

fn native_global_call(runtime: &Runtime, name: &str, args: &Arguments) -> ToolResult {
    match name {
        "open_workbench" => Ok(json!({"ready":true,"resource_uri":apps::URI_WORKBENCH})),
        "browser_open" => device_tools::browser_open(&runtime.browser, args),
        "browser_list_tabs" => device_tools::browser_list_tabs(&runtime.browser, args),
        "browser_navigate" => device_tools::browser_navigate(&runtime.browser, args),
        "browser_eval" => device_tools::browser_eval(&runtime.browser, args),
        "browser_screenshot" => device_tools::browser_screenshot(&runtime.browser, args),
        "browser_click" => device_tools::browser_click(&runtime.browser, args),
        "browser_type" => device_tools::browser_type(&runtime.browser, args),
        "browser_fetch_text" => device_tools::browser_fetch_text(&runtime.browser, args),
        "observe_computer" | "present_computer" => device_tools::observe_computer(args),
        "computer_action" => device_tools::computer_action(args),
        _ => Err(INVALID),
    }
}

fn audit_outcome(tool: &str, result: &ToolResult) -> (&'static str, Option<&'static str>) {
    match result {
        Err((outcome @ ("denied" | "invalid"), message)) => (outcome, Some(message)),
        Err((_, message)) => ("failed", Some(message)),
        Ok(value) if tool == "read_files" => {
            let statuses = value["items"].as_array().unwrap();
            if statuses.iter().all(|item| item["status"] == "denied") {
                ("denied", Some("文件路径必须位于授权目录内"))
            } else if statuses.iter().any(|item| item["status"] != "ok") {
                ("failed", Some("至少一项文件读取失败或版本已变化"))
            } else {
                ("success", None)
            }
        }
        Ok(_) => ("success", None),
    }
}

pub(super) fn call(
    runtime: &Runtime,
    auth: Option<&super::oauth::TokenGrant>,
    name: Option<&str>,
    arguments: Option<&Value>,
) -> Value {
    let started = Instant::now();
    let started_at = chrono::Utc::now().to_rfc3339();
    let (provider, binding) = runtime.binding();
    let client_id = auth.map(|grant| grant.client_id.as_str());
    let scopes = auth.map(|grant| grant.scopes.as_slice());
    let mut result = Err(INVALID);
    let mut definition = tools::registry()
        .iter()
        .find(|tool| Some(tool.name) == name);
    if definition.is_some_and(|tool| !tool.available(scopes)) {
        definition = None;
        result = Err(DENIED);
    }
    let empty = json!({});
    let mut input = arguments.unwrap_or(&empty);
    let mut tool = definition.map_or(name.unwrap_or("unknown"), |tool| tool.name);
    let mut project = None;
    if tool == tools::GATEWAY && definition.is_some_and(|tool| tool.accepts(input)) {
        let target_name = input["tool"].as_str();
        input = &input["arguments"];
        definition = tools::registry()
            .iter()
            .find(|tool| Some(tool.name) == target_name && tool.gateway_allowed());
        if let Some(target) = definition {
            tool = target.name;
            if !target.available(scopes) {
                definition = None;
                result = Err(DENIED);
            }
        } else {
            result = Err(DENIED);
        }
    }
    let handler = definition
        .filter(|tool| tool.accepts(input))
        .map(|tool| tool.handler);
    let requires_project = definition.is_some_and(|tool| tool.requires_project());
    let mutating = definition.is_some_and(|tool| !tool.read_only());
    let saved = (|| -> Result<(), ManagerError> {
        let mut db = open(&runtime.workspace)?;
        // 工具执行期间不持有 SQLite 写事务；仅在完成后短暂写入审计记录。
        if let Some(handler) = handler {
            let args = input.as_object().unwrap();
            match handler {
                Handler::Status => result = Ok(json!({"status":"ready"})),
                Handler::Gateway => {}
                Handler::Projects => result = Ok(list_projects(&db, provider, binding, args)?),
                Handler::Runners => result = Ok(list_runners(&db, provider, binding, args)?),
                Handler::Resolve => result = resolve_workspace(&db, provider, binding, args)?,
                Handler::Directory => result = tools::directory(args, false, scopes),
                Handler::Manifest => result = tools::directory(args, true, scopes),
                Handler::Project
                | Handler::LegacyRead
                | Handler::Files(_)
                | Handler::Write(_)
                | Handler::TrackedFiles
                | Handler::GitLog
                | Handler::GitDiff => {
                    result = project_call(&db, runtime, handler, args, &mut project)?;
                }
                Handler::Native(_) if requires_project => {
                    result = project_call(&db, runtime, handler, args, &mut project)?;
                }
                Handler::Native(name) => result = native_global_call(runtime, name, args),
            }
        }
        let (outcome, summary) = audit_outcome(tool, &result);
        let summary = match (&result, mutating) {
            (Ok(value), true) => value["path"].as_str().or_else(|| value["job_id"].as_str()),
            _ => summary,
        };
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO activity (id,started_at,duration_ms,provider,generation,client_id,tool,project_id,project_name,outcome,summary)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![Uuid::new_v4().to_string(), started_at, started.elapsed().as_millis() as u64,
                provider.name(), runtime.generation.to_string(), client_id, tool,
                project.as_ref().map(|p| &p.0), project.as_ref().map(|p| &p.1), outcome, summary],
        )?;
        tx.execute(
            "DELETE FROM activity WHERE sequence <= (SELECT max(sequence)-2000 FROM activity)",
            [],
        )?;
        tx.commit()?;
        Ok(())
    })();
    let mut state = runtime.state.lock().unwrap();
    if saved.is_err() {
        state.activity_error = true;
        if matches!(handler, Some(Handler::Status)) {
            result = Ok(json!({"status":"ready"}));
        } else if mutating && result.is_ok() {
            result = Err((
                "failed",
                "活动记录保存失败，文件操作可能已生效，请重新读取确认",
            ));
        } else {
            result = Err(("failed", "项目权限或活动记录暂时不可用"));
        }
    }
    if matches!(provider, Provider::Gemini) {
        let (outcome, _) = audit_outcome(tool, &result);
        let detail = (outcome != "success").then_some(outcome);
        state.record("tool", Some(200), detail);
    }
    match result {
        Ok(value) => {
            state.last_tool_call = Some(chrono::Utc::now().to_rfc3339());
            let mut text_value = value.clone();
            if let Some(fields) = text_value.as_object_mut() {
                for key in ["image_base64", "pdf_base64", "document_base64", "data_base64", "file_base64", "base64"] {
                    fields.remove(key);
                }
            }
            let text = if tool == STATUS {
                "AI Manager MCP 服务已就绪".to_owned()
            } else if tool == READ {
                value["text"].as_str().unwrap_or_default().to_owned()
            } else {
                text_value.to_string()
            };
            let mut content = vec![json!({"type":"text","text":text})];
            if let Some(image) = value["image_base64"].as_str() {
                content.push(json!({"type":"image","data":image,"mimeType":value["mimeType"].as_str().unwrap_or("image/png")}));
            }
            json!({"content":content,"structuredContent":value,"isError":false})
        }
        Err((_, message)) => json!({"content":[{"type":"text","text":message}],"isError":true}),
    }
}
