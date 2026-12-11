use super::{
    error, file_tools, git_tools, project_files,
    tools::{self, Arguments, Handler, Target, ToolResult, DENIED, INVALID},
    ManagerError, Provider, Runtime,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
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
    #[serde(default)]
    allow_write: bool,
}

fn open(path: &Path) -> Result<Connection, ManagerError> {
    fs::create_dir_all(path.parent().unwrap())?;
    let mut db = Connection::open(path)?;
    db.execute_batch(
        "PRAGMA foreign_keys = ON;
        CREATE TABLE IF NOT EXISTS projects (
            id TEXT PRIMARY KEY, name TEXT NOT NULL, root TEXT NOT NULL UNIQUE,
            revision INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE IF NOT EXISTS project_grants (
            project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            provider TEXT NOT NULL, binding TEXT NOT NULL, relative_root TEXT NOT NULL,
            allow_write INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (project_id, provider)
        );
        CREATE TABLE IF NOT EXISTS activity (
            sequence INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, started_at TEXT NOT NULL,
            duration_ms INTEGER NOT NULL, provider TEXT NOT NULL, generation TEXT NOT NULL,
            client_id TEXT, tool TEXT NOT NULL, project_id TEXT, project_name TEXT,
            outcome TEXT NOT NULL, summary TEXT
        );",
    )?;
    if !supports_write_grants(&db)? {
        // 同一个旧库可能被两个连接同时打开，迁移前先取得写锁。
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !supports_write_grants(&tx)? {
            tx.execute(
                "ALTER TABLE project_grants ADD COLUMN allow_write INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        tx.commit()?;
    }
    Ok(db)
}

fn supports_write_grants(db: &Connection) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('project_grants') WHERE name='allow_write')",
        [],
        |row| row.get(0),
    )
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
                "SELECT p.id, p.name, p.root, p.revision, c.relative_root, g.relative_root,
                        coalesce(c.allow_write, 0), coalesce(g.allow_write, 0)
                 FROM projects p
                 LEFT JOIN project_grants c ON c.project_id=p.id AND c.provider='chatgpt' AND c.binding=?1
                 LEFT JOIN project_grants g ON g.project_id=p.id AND g.provider='gemini' AND g.binding=?2
                 ORDER BY p.name COLLATE NOCASE, p.id",
            )?;
            let rows = stmt.query_map(params![tunnel_id, gemini_identity], |row| Ok(json!({
                "id":row.get::<_, String>(0)?, "name":row.get::<_, String>(1)?,
                "root":row.get::<_, String>(2)?, "revision":row.get::<_, u64>(3)?,
                "chatgpt":row.get::<_, Option<String>>(4)?, "gemini":row.get::<_, Option<String>>(5)?,
                "allowWrite":{"chatgpt":row.get::<_, bool>(6)?, "gemini":row.get::<_, bool>(7)?}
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
                    "INSERT INTO project_grants (project_id,provider,binding,relative_root,allow_write)
                     SELECT ?1,'gemini',?2,'',1
                     UNION ALL
                     SELECT ?1,'chatgpt',?3,'',1 WHERE ?3 IS NOT NULL",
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
                        "INSERT INTO project_grants (project_id,provider,binding,relative_root,allow_write)
                         VALUES (?1,?2,?3,?4,?5)
                         ON CONFLICT(project_id, provider) DO UPDATE
                         SET binding=excluded.binding, relative_root=excluded.relative_root,
                             allow_write=excluded.allow_write",
                        params![id, provider.name(), binding, scope, input.allow_write],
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
    pub allow_write: bool,
}

pub(super) fn granted_projects(
    path: &Path,
    provider: Provider,
    binding: &str,
) -> Result<Vec<GrantedProject>, ManagerError> {
    let db = open(path)?;
    let mut stmt = db.prepare(
        "SELECT p.id, p.name, p.root, g.relative_root, g.allow_write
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
                allow_write: row.get(4)?,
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

pub(super) fn definitions() -> Value {
    tools::definitions()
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
        "SELECT p.id,p.name,g.relative_root,g.allow_write FROM projects p JOIN project_grants g ON g.project_id=p.id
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
                    "relativeRoot":row.get::<_, String>(2)?,"allowWrite":row.get::<_, bool>(3)?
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
            "kind":"in_process","capabilities":["project_read","file_read"]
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
            "SELECT p.name,p.root,g.relative_root,p.revision,g.allow_write
             FROM project_grants g JOIN projects p ON p.id=g.project_id
             WHERE g.project_id=?1 AND g.provider=?2 AND g.binding=?3",
            params![id, provider.name(), binding],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, u64>(3)?,
                    row.get::<_, bool>(4)?,
                ))
            },
        )
        .optional()?;
    let Some((name, root, scope, grant_revision, allow_write)) = grant else {
        return Ok(Err(("denied", "当前连接没有该项目的授权")));
    };
    *project = Some((id.clone(), name.clone()));
    if matches!(handler, Handler::Project) {
        return Ok(Ok(
            json!({"projectId":id,"name":name,"relativeRoot":scope,"allowWrite":allow_write}),
        ));
    }
    let project_root = PathBuf::from(root);
    let mut directory = project_root.clone();
    if !scope.is_empty() {
        directory.push(project_files::relative(&scope)?);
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
            if !allow_write {
                return Ok(Err((
                    "denied",
                    "请在 AI Manager 为此项目和连接启用文件写入",
                )));
            }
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
        _ => unreachable!(),
    };
    Ok(result)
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
    client_id: Option<&str>,
    name: Option<&str>,
    arguments: Option<&Value>,
) -> Value {
    let started = Instant::now();
    let started_at = chrono::Utc::now().to_rfc3339();
    let (provider, binding) = runtime.binding();
    let mut definition = tools::registry()
        .iter()
        .find(|tool| Some(tool.name) == name);
    let empty = json!({});
    let mut input = arguments.unwrap_or(&empty);
    let mut tool = definition.map_or("unknown", |tool| tool.name);
    let mut project = None;
    let mut result = Err(INVALID);
    if tool == tools::GATEWAY && definition.is_some_and(|tool| tool.accepts(input)) {
        let target = input["tool"].as_str();
        input = &input["arguments"];
        definition = tools::registry()
            .iter()
            .find(|tool| Some(tool.name) == target && tool.gateway_allowed());
        if let Some(target) = definition {
            tool = target.name;
        } else {
            result = Err(DENIED);
        }
    }
    let handler = definition
        .filter(|tool| tool.accepts(input))
        .map(|tool| tool.handler);
    let saved = (|| -> Result<(), ManagerError> {
        let mut db = open(&runtime.workspace)?;
        // 调用期间保留事务，撤销与文件操作按数据库事务顺序生效。
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(handler) = handler {
            let args = input.as_object().unwrap();
            match handler {
                Handler::Status => result = Ok(json!({"status":"ready"})),
                Handler::Gateway => {}
                Handler::Projects => result = Ok(list_projects(&tx, provider, binding, args)?),
                Handler::Runners => result = Ok(list_runners(&tx, provider, binding, args)?),
                Handler::Resolve => result = resolve_workspace(&tx, provider, binding, args)?,
                Handler::Directory => result = tools::directory(args, false),
                Handler::Manifest => result = tools::directory(args, true),
                Handler::Project
                | Handler::LegacyRead
                | Handler::Files(_)
                | Handler::Write(_)
                | Handler::TrackedFiles
                | Handler::GitLog
                | Handler::GitDiff => {
                    result = project_call(&tx, runtime, handler, args, &mut project)?;
                }
            }
        }
        let (outcome, summary) = audit_outcome(tool, &result);
        let summary = match (&result, handler) {
            (Ok(value), Some(Handler::Write(_))) => value["path"].as_str(),
            _ => summary,
        };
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
        } else if matches!(handler, Some(Handler::Write(_))) && result.is_ok() {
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
            let text = if tool == STATUS {
                "AI Manager MCP 服务已就绪".to_owned()
            } else if tool == READ {
                value["text"].as_str().unwrap_or_default().to_owned()
            } else {
                value.to_string()
            };
            json!({"content":[{"type":"text","text":text}],"structuredContent":value,"isError":false})
        }
        Err((_, message)) => json!({"content":[{"type":"text","text":message}],"isError":true}),
    }
}
