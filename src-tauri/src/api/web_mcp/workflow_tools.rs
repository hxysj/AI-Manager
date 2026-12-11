use super::{
    tools::{number, Arguments, ToolResult, INVALID},
    ManagerError,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::{path::Path, time::Duration};
use uuid::Uuid;

pub(super) fn ensure_tables(db: &Connection) -> Result<(), ManagerError> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS web_mcp_goals (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL,
            title TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT 'active',
            steps_json TEXT NOT NULL DEFAULT '[]',
            checkpoints_json TEXT NOT NULL DEFAULT '[]',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS web_mcp_memory (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL,
            category TEXT NOT NULL DEFAULT 'note',
            title TEXT NOT NULL,
            content TEXT NOT NULL,
            tags_json TEXT NOT NULL DEFAULT '[]',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );",
    )?;
    Ok(())
}

fn open(path: &Path) -> Result<Connection, (&'static str, &'static str)> {
    let db = Connection::open(path).map_err(|_| ("failed", "无法打开工作区数据库"))?;
    db.busy_timeout(Duration::from_secs(5)).map_err(|_| ("failed", "工作区数据库正忙"))?;
    ensure_tables(&db).map_err(|_| ("failed", "无法初始化工作流数据表"))?;
    Ok(db)
}

fn goal_row_to_json(row: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let steps: Value = serde_json::from_str(&row.get::<_, String>(5)?).unwrap_or_else(|_| json!([]));
    let checkpoints: Value = serde_json::from_str(&row.get::<_, String>(6)?).unwrap_or_else(|_| json!([]));
    Ok(json!({
        "goal_id": row.get::<_, String>(0)?,
        "project": row.get::<_, String>(1)?,
        "title": row.get::<_, String>(2)?,
        "description": row.get::<_, String>(3)?,
        "status": row.get::<_, String>(4)?,
        "steps": steps,
        "checkpoints": checkpoints,
        "created_at": row.get::<_, String>(7)?,
        "updated_at": row.get::<_, String>(8)?
    }))
}

pub(super) fn create_goal(db_path: &Path, args: &Arguments) -> ToolResult {
    let project = args.get("project").and_then(Value::as_str).ok_or(INVALID)?;
    let title = args.get("title").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or(INVALID)?;
    let description = args.get("description").and_then(Value::as_str).unwrap_or("");
    let steps = args.get("steps").cloned().unwrap_or_else(|| json!([]));
    let now = chrono::Utc::now().to_rfc3339();
    let id = Uuid::new_v4().to_string();
    let db = open(db_path)?;
    db.execute(
        "INSERT INTO web_mcp_goals (id, project_id, title, description, status, steps_json, checkpoints_json, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'active', ?5, '[]', ?6, ?6)",
        params![id, project, title.trim(), description, steps.to_string(), now],
    )
    .map_err(|_| ("failed", "创建目标失败"))?;
    get_goal_by_id(&db, project, &id)
}

pub(super) fn list_goals(db_path: &Path, args: &Arguments) -> ToolResult {
    let db = open(db_path)?;
    let project = args.get("project").and_then(Value::as_str).ok_or(INVALID)?;
    let status = args.get("status").and_then(Value::as_str);
    let limit = number(args.get("limit"), 50).min(200) as i64;
    let mut stmt = db
        .prepare(
            "SELECT id, project_id, title, description, status, steps_json, checkpoints_json, created_at, updated_at
             FROM web_mcp_goals
             WHERE project_id = ?1
               AND (?2 IS NULL OR status = ?2)
             ORDER BY updated_at DESC LIMIT ?3",
        )
        .map_err(|_| ("failed", "查询目标列表失败"))?;
    let items: Vec<Value> = stmt
        .query_map(params![project, status, limit], goal_row_to_json)
        .map_err(|_| ("failed", "读取目标列表失败"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| ("failed", "解析目标列表失败"))?;
    Ok(json!({ "goals": items, "count": items.len() }))
}

pub(super) fn get_goal(db_path: &Path, args: &Arguments) -> ToolResult {
    let project = args.get("project").and_then(Value::as_str).ok_or(INVALID)?;
    let id = args.get("goal_id").and_then(Value::as_str).ok_or(INVALID)?;
    let db = open(db_path)?;
    get_goal_by_id(&db, project, id)
}

pub(super) fn get_goal_by_id(db: &Connection, project: &str, id: &str) -> ToolResult {
    db.query_row(
        "SELECT id, project_id, title, description, status, steps_json, checkpoints_json, created_at, updated_at
         FROM web_mcp_goals WHERE id = ?1 AND project_id = ?2",
        params![id, project],
        goal_row_to_json,
    )
    .optional()
    .map_err(|_| ("failed", "读取目标失败"))?
    .ok_or(("invalid", "未找到指定目标"))
}

pub(super) fn update_goal(db_path: &Path, args: &Arguments) -> ToolResult {
    let project = args.get("project").and_then(Value::as_str).ok_or(INVALID)?;
    let id = args.get("goal_id").and_then(Value::as_str).ok_or(INVALID)?;
    let db = open(db_path)?;
    let current = get_goal_by_id(&db, project, id)?;
    let title = args.get("title").and_then(Value::as_str).unwrap_or_else(|| current["title"].as_str().unwrap_or(""));
    let description = args.get("description").and_then(Value::as_str).unwrap_or_else(|| current["description"].as_str().unwrap_or(""));
    let status = args.get("status").and_then(Value::as_str).unwrap_or_else(|| current["status"].as_str().unwrap_or("active"));
    let steps = args.get("steps").unwrap_or(&current["steps"]);
    let now = chrono::Utc::now().to_rfc3339();
    db.execute(
        "UPDATE web_mcp_goals SET title=?1, description=?2, status=?3, steps_json=?4, updated_at=?5 WHERE id=?6 AND project_id=?7",
        params![title, description, status, steps.to_string(), now, id, project],
    )
    .map_err(|_| ("failed", "更新目标失败"))?;
    get_goal_by_id(&db, project, id)
}

pub(super) fn checkpoint_goal(db_path: &Path, args: &Arguments) -> ToolResult {
    let project = args.get("project").and_then(Value::as_str).ok_or(INVALID)?;
    let id = args.get("goal_id").and_then(Value::as_str).ok_or(INVALID)?;
    let summary = args.get("summary").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or(INVALID)?;
    let db = open(db_path)?;
    let current = get_goal_by_id(&db, project, id)?;
    let mut checkpoints = current["checkpoints"].as_array().cloned().unwrap_or_default();
    let now = chrono::Utc::now().to_rfc3339();
    checkpoints.push(json!({
        "at": now,
        "summary": summary.trim(),
        "next_step": args.get("next_step").and_then(Value::as_str)
    }));
    if checkpoints.len() > 100 {
        let drop_n = checkpoints.len() - 100;
        checkpoints.drain(..drop_n);
    }
    db.execute(
        "UPDATE web_mcp_goals SET checkpoints_json=?1, updated_at=?2 WHERE id=?3 AND project_id=?4",
        params![Value::Array(checkpoints).to_string(), now, id, project],
    )
    .map_err(|_| ("failed", "保存目标检查点失败"))?;
    get_goal_by_id(&db, project, id)
}

pub(super) fn revise_goal_plan(db_path: &Path, args: &Arguments) -> ToolResult {
    let project = args.get("project").and_then(Value::as_str).ok_or(INVALID)?;
    let id = args.get("goal_id").and_then(Value::as_str).ok_or(INVALID)?;
    let steps = args.get("steps").filter(|v| v.is_array()).ok_or(INVALID)?;
    let db = open(db_path)?;
    let _ = get_goal_by_id(&db, project, id)?;
    let now = chrono::Utc::now().to_rfc3339();
    db.execute(
        "UPDATE web_mcp_goals SET steps_json=?1, updated_at=?2 WHERE id=?3 AND project_id=?4",
        params![steps.to_string(), now, id, project],
    )
    .map_err(|_| ("failed", "修订目标计划失败"))?;
    get_goal_by_id(&db, project, id)
}

pub(super) fn delete_goal(db_path: &Path, args: &Arguments) -> ToolResult {
    let project = args.get("project").and_then(Value::as_str).ok_or(INVALID)?;
    let id = args.get("goal_id").and_then(Value::as_str).ok_or(INVALID)?;
    let db = open(db_path)?;
    let count = db
        .execute("DELETE FROM web_mcp_goals WHERE id = ?1 AND project_id = ?2", params![id, project])
        .map_err(|_| ("failed", "删除目标失败"))?;
    Ok(json!({ "goal_id": id, "deleted": count > 0 }))
}

fn memory_row_to_json(row: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let tags: Value = serde_json::from_str(&row.get::<_, String>(5)?).unwrap_or_else(|_| json!([]));
    Ok(json!({
        "memory_id": row.get::<_, String>(0)?,
        "project": row.get::<_, String>(1)?,
        "category": row.get::<_, String>(2)?,
        "title": row.get::<_, String>(3)?,
        "content": row.get::<_, String>(4)?,
        "tags": tags,
        "created_at": row.get::<_, String>(6)?,
        "updated_at": row.get::<_, String>(7)?
    }))
}

pub(super) fn save_memory(db_path: &Path, args: &Arguments) -> ToolResult {
    let project = args.get("project").and_then(Value::as_str).ok_or(INVALID)?;
    let title = args.get("title").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or(INVALID)?;
    let content = args.get("content").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or(INVALID)?;
    let category = args.get("category").and_then(Value::as_str).unwrap_or("note");
    let tags = args.get("tags").cloned().unwrap_or_else(|| json!([]));
    let id = args
        .get("memory_id")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let now = chrono::Utc::now().to_rfc3339();
    let db = open(db_path)?;
    let changed = db.execute(
        "INSERT INTO web_mcp_memory (id, project_id, category, title, content, tags_json, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
         ON CONFLICT(id) DO UPDATE SET category=excluded.category, title=excluded.title,
             content=excluded.content, tags_json=excluded.tags_json, updated_at=excluded.updated_at
         WHERE web_mcp_memory.project_id = excluded.project_id",
        params![id, project, category, title.trim(), content, tags.to_string(), now],
    )
    .map_err(|_| ("failed", "保存项目记忆失败"))?;
    if changed == 0 {
        return Err(("denied", "该记忆不属于当前授权项目"));
    }
    db.query_row(
        "SELECT id, project_id, category, title, content, tags_json, created_at, updated_at FROM web_mcp_memory WHERE id=?1 AND project_id=?2",
        params![&id, project],
        memory_row_to_json,
    )
    .map_err(|_| ("failed", "读取已保存记忆失败"))
}

pub(super) fn list_or_search_memory(db_path: &Path, args: &Arguments) -> ToolResult {
    let db = open(db_path)?;
    let project = args.get("project").and_then(Value::as_str).ok_or(INVALID)?;
    let category = args.get("category").and_then(Value::as_str);
    let query = args.get("query").and_then(Value::as_str).map(str::to_lowercase);
    let limit = number(args.get("limit"), 50).min(200) as i64;
    let mut stmt = db
        .prepare(
            "SELECT id, project_id, category, title, content, tags_json, created_at, updated_at
             FROM web_mcp_memory
             WHERE project_id = ?1
               AND (?2 IS NULL OR category = ?2)
               AND (?3 IS NULL OR instr(lower(title), ?3) > 0 OR instr(lower(content), ?3) > 0 OR instr(lower(tags_json), ?3) > 0)
             ORDER BY updated_at DESC LIMIT ?4",
        )
        .map_err(|_| ("failed", "查询项目记忆失败"))?;
    let items: Vec<Value> = stmt
        .query_map(params![project, category, query, limit], memory_row_to_json)
        .map_err(|_| ("failed", "读取项目记忆失败"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| ("failed", "解析项目记忆失败"))?;
    Ok(json!({ "memories": items, "count": items.len() }))
}

pub(super) fn delete_memory(db_path: &Path, args: &Arguments) -> ToolResult {
    let project = args.get("project").and_then(Value::as_str).ok_or(INVALID)?;
    let id = args.get("memory_id").and_then(Value::as_str).ok_or(INVALID)?;
    let db = open(db_path)?;
    let count = db
        .execute("DELETE FROM web_mcp_memory WHERE id = ?1 AND project_id = ?2", params![id, project])
        .map_err(|_| ("failed", "删除项目记忆失败"))?;
    Ok(json!({ "memory_id": id, "deleted": count > 0 }))
}