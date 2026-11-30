use super::{error, project_files, ManagerError, Provider, Runtime};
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
}

fn open(path: &Path) -> Result<Connection, ManagerError> {
    fs::create_dir_all(path.parent().unwrap())?;
    let db = Connection::open(path)?;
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
            db.execute(
                "INSERT INTO projects (id,name,root) VALUES (?1,?2,?3) ON CONFLICT(root) DO NOTHING",
                params![Uuid::new_v4().to_string(), name, root],
            )?;
            let id: String =
                db.query_row("SELECT id FROM projects WHERE root=?1", [root], |row| {
                    row.get(0)
                })?;
            Ok(json!({"id":id}))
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
                        "INSERT INTO project_grants VALUES (?1,?2,?3,?4)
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

pub(super) fn definitions() -> Value {
    let read_only = json!({"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false});
    let project = json!({"type":"string","description":"从 list_projects 返回的项目 ID"});
    json!({"tools":[
        {"name":STATUS,"description":"读取 AI Manager MCP 服务的当前状态",
         "inputSchema":{"type":"object","properties":{},"additionalProperties":false},
         "outputSchema":{"type":"object","properties":{"status":{"type":"string"}},"required":["status"]},
         "annotations":read_only},
        {"name":LIST,"description":"列出当前连接获准访问的项目",
         "inputSchema":{"type":"object","properties":{},"additionalProperties":false},
         "annotations":read_only},
        {"name":PROJECT,"description":"获取已授权项目的名称和可访问子目录",
         "inputSchema":{"type":"object","properties":{"projectId":project},"required":["projectId"],"additionalProperties":false},
         "annotations":read_only},
        {"name":READ,"description":"读取已授权目录内不超过 64 KiB 的 UTF-8 文件",
         "inputSchema":{"type":"object","properties":{"projectId":project,"path":{"type":"string","description":"相对于授权目录的文件路径"}}, "required":["projectId","path"],"additionalProperties":false},
         "annotations":read_only}
    ]})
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
    let tool = match name {
        Some(STATUS) => STATUS,
        Some(LIST) => LIST,
        Some(PROJECT) => PROJECT,
        Some(READ) => READ,
        _ => "unknown",
    };
    let empty = serde_json::Map::new();
    let args = arguments.map_or(Some(&empty), Value::as_object);
    let mut project = None;
    let mut result = if tool == STATUS && args.is_some_and(|args| args.is_empty()) {
        Ok(json!({"status":"ready"}))
    } else {
        Err(("invalid", "工具名称或参数无效"))
    };
    let saved = (|| -> Result<(), ManagerError> {
        let mut db = open(&runtime.workspace)?;
        // 读取期间保留事务，撤销与读取按数据库事务顺序生效。
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(args) = args {
            if tool == LIST && args.is_empty() {
                let mut stmt = tx.prepare(
                    "SELECT p.id,p.name,g.relative_root FROM projects p JOIN project_grants g ON g.project_id=p.id
                     WHERE g.provider=?1 AND g.binding=?2 ORDER BY p.name COLLATE NOCASE, p.id",
                )?;
                let items = stmt
                    .query_map(params![provider.name(), binding], |row| {
                        Ok(json!({
                            "projectId":row.get::<_, String>(0)?,"name":row.get::<_, String>(1)?,
                            "relativeRoot":row.get::<_, String>(2)?
                        }))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                result = Ok(json!({"projects":items}));
            } else if matches!(tool, PROJECT | READ)
                && args.len() == if tool == READ { 2 } else { 1 }
            {
                let id = args
                    .get("projectId")
                    .and_then(Value::as_str)
                    .and_then(|id| Uuid::parse_str(id).ok());
                let relative_path = args.get("path").and_then(Value::as_str);
                if let Some(id) = id.filter(|_| tool == PROJECT || relative_path.is_some()) {
                    let id = id.to_string();
                    let grant = tx.query_row(
                        "SELECT p.name,p.root,g.relative_root FROM project_grants g JOIN projects p ON p.id=g.project_id
                         WHERE g.project_id=?1 AND g.provider=?2 AND g.binding=?3",
                        params![id, provider.name(), binding],
                        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)),
                    ).optional()?;
                    result = Err(("denied", "当前连接没有该项目的授权"));
                    if let Some((name, root, scope)) = grant {
                        project = Some((id.clone(), name.clone()));
                        result = if let Some(path) = relative_path {
                            let mut directory = PathBuf::from(root);
                            if !scope.is_empty() {
                                directory.push(project_files::relative(&scope)?);
                            }
                            if project_files::relative(path).is_err() {
                                Err(("denied", "文件路径必须位于授权目录内"))
                            } else {
                                project_files::read(&directory, path)
                                    .map(|text| json!({"projectId":id,"text":text}))
                                    .map_err(|_| {
                                        ("failed", "无法读取文件，请检查授权目录、文件类型和大小")
                                    })
                            }
                        } else {
                            Ok(json!({"projectId":id,"name":name,"relativeRoot":scope}))
                        };
                    }
                }
            }
        }
        let (outcome, summary) = match &result {
            Ok(_) => ("success", None),
            Err((outcome, message)) => (*outcome, Some(*message)),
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
        if tool != STATUS {
            result = Err(("failed", "项目权限或活动记录暂时不可用"));
        }
    }
    if matches!(provider, Provider::Gemini) {
        let detail = result.as_ref().err().map(|(outcome, _)| *outcome);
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
