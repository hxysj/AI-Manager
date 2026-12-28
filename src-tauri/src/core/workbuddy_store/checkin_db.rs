use crate::core::{database, error::ManagerError, paths::AppPaths};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckinConfig {
    pub platform: String,
    pub enabled: bool,
    pub start_time: String,
    pub end_time: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckinScheduleRow {
    pub platform: String,
    pub account_id: String,
    pub scheduled_date: String,
    pub scheduled_minute: i64,
    pub last_checked_date: Option<String>,
    pub last_status: Option<String>,
    pub retry_count: i64,
    pub next_retry_at: Option<i64>,
    pub updated_at: i64,
}

pub fn initialize(c: &Connection) -> Result<(), ManagerError> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS workbuddy_checkin_config (
            platform TEXT PRIMARY KEY CHECK(platform IN ('workbuddy', 'workbuddy_ai')),
            enabled INTEGER NOT NULL DEFAULT 0,
            start_time TEXT NOT NULL DEFAULT '09:00',
            end_time TEXT NOT NULL DEFAULT '18:00',
            updated_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS workbuddy_checkin_schedules (
            platform TEXT NOT NULL CHECK(platform IN ('workbuddy', 'workbuddy_ai')),
            account_id TEXT NOT NULL,
            scheduled_date TEXT NOT NULL,
            scheduled_minute INTEGER NOT NULL,
            last_checked_date TEXT,
            last_status TEXT,
            retry_count INTEGER NOT NULL DEFAULT 0,
            next_retry_at INTEGER,
            updated_at INTEGER NOT NULL,
            PRIMARY KEY (platform, account_id)
        );
        CREATE TABLE IF NOT EXISTS workbuddy_checkin_logs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            platform TEXT NOT NULL,
            account_id TEXT NOT NULL,
            trigger_type TEXT NOT NULL CHECK(trigger_type IN ('manual', 'auto')),
            status TEXT NOT NULL,
            reward_json TEXT NOT NULL DEFAULT '{}',
            message TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS workbuddy_prompt_usage (
            account_id TEXT NOT NULL,
            turn_id TEXT NOT NULL,
            prompt_id TEXT NOT NULL,
            model_id TEXT NOT NULL,
            request_id TEXT NOT NULL DEFAULT '',
            credits TEXT,
            source TEXT NOT NULL,
            status TEXT NOT NULL,
            partial INTEGER NOT NULL DEFAULT 0,
            finished_at INTEGER NOT NULL,
            PRIMARY KEY (account_id, turn_id, prompt_id)
        );",
    )?;
    Ok(())
}

pub fn open_initialized(paths: &AppPaths) -> Result<Connection, ManagerError> {
    let c = database::open(paths)?;
    initialize(&c)?;
    Ok(c)
}

pub fn get_config(paths: &AppPaths, platform: &str) -> Result<CheckinConfig, ManagerError> {
    let c = open_initialized(paths)?;
    let row = c
        .query_row(
            "SELECT platform, enabled, start_time, end_time, updated_at
             FROM workbuddy_checkin_config WHERE platform=?1",
            [platform],
            |r| {
                Ok(CheckinConfig {
                    platform: r.get(0)?,
                    enabled: r.get::<_, i64>(1)? != 0,
                    start_time: r.get(2)?,
                    end_time: r.get(3)?,
                    updated_at: r.get(4)?,
                })
            },
        )
        .optional()?;
    Ok(row.unwrap_or_else(|| CheckinConfig {
        platform: platform.to_string(),
        enabled: false,
        start_time: "09:00".to_string(),
        end_time: "18:00".to_string(),
        updated_at: 0,
    }))
}

pub fn save_config(
    paths: &AppPaths,
    platform: &str,
    enabled: bool,
    start_time: &str,
    end_time: &str,
) -> Result<CheckinConfig, ManagerError> {
    let c = open_initialized(paths)?;
    let now = chrono::Utc::now().timestamp_millis();
    c.execute(
        "INSERT INTO workbuddy_checkin_config (platform, enabled, start_time, end_time, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(platform) DO UPDATE SET
           enabled=excluded.enabled,
           start_time=excluded.start_time,
           end_time=excluded.end_time,
           updated_at=excluded.updated_at",
        params![platform, if enabled { 1 } else { 0 }, start_time, end_time, now],
    )?;
    Ok(CheckinConfig {
        platform: platform.to_string(),
        enabled,
        start_time: start_time.to_string(),
        end_time: end_time.to_string(),
        updated_at: now,
    })
}

pub fn get_schedule(
    paths: &AppPaths,
    platform: &str,
    account_id: &str,
) -> Result<Option<CheckinScheduleRow>, ManagerError> {
    let c = open_initialized(paths)?;
    Ok(c.query_row(
        "SELECT platform, account_id, scheduled_date, scheduled_minute,
                last_checked_date, last_status, retry_count, next_retry_at, updated_at
         FROM workbuddy_checkin_schedules WHERE platform=?1 AND account_id=?2",
        params![platform, account_id],
        |r| {
            Ok(CheckinScheduleRow {
                platform: r.get(0)?,
                account_id: r.get(1)?,
                scheduled_date: r.get(2)?,
                scheduled_minute: r.get(3)?,
                last_checked_date: r.get(4)?,
                last_status: r.get(5)?,
                retry_count: r.get(6)?,
                next_retry_at: r.get(7)?,
                updated_at: r.get(8)?,
            })
        },
    )
    .optional()?)
}

#[allow(dead_code)]
pub fn list_schedules(
    paths: &AppPaths,
    platform: &str,
) -> Result<Vec<CheckinScheduleRow>, ManagerError> {
    let c = open_initialized(paths)?;
    let mut stmt = c.prepare(
        "SELECT platform, account_id, scheduled_date, scheduled_minute,
                last_checked_date, last_status, retry_count, next_retry_at, updated_at
         FROM workbuddy_checkin_schedules WHERE platform=?1 ORDER BY scheduled_minute ASC",
    )?;
    let rows = stmt
        .query_map([platform], |r| {
            Ok(CheckinScheduleRow {
                platform: r.get(0)?,
                account_id: r.get(1)?,
                scheduled_date: r.get(2)?,
                scheduled_minute: r.get(3)?,
                last_checked_date: r.get(4)?,
                last_status: r.get(5)?,
                retry_count: r.get(6)?,
                next_retry_at: r.get(7)?,
                updated_at: r.get(8)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn upsert_schedule(paths: &AppPaths, row: &CheckinScheduleRow) -> Result<(), ManagerError> {
    let c = open_initialized(paths)?;
    c.execute(
        "INSERT INTO workbuddy_checkin_schedules (
            platform, account_id, scheduled_date, scheduled_minute,
            last_checked_date, last_status, retry_count, next_retry_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(platform, account_id) DO UPDATE SET
            scheduled_date=excluded.scheduled_date,
            scheduled_minute=excluded.scheduled_minute,
            last_checked_date=excluded.last_checked_date,
            last_status=excluded.last_status,
            retry_count=excluded.retry_count,
            next_retry_at=excluded.next_retry_at,
            updated_at=excluded.updated_at",
        params![
            row.platform,
            row.account_id,
            row.scheduled_date,
            row.scheduled_minute,
            row.last_checked_date,
            row.last_status,
            row.retry_count,
            row.next_retry_at,
            row.updated_at,
        ],
    )?;
    Ok(())
}

pub fn insert_log(
    paths: &AppPaths,
    platform: &str,
    account_id: &str,
    trigger_type: &str,
    status: &str,
    reward: &Value,
    message: &str,
) -> Result<(), ManagerError> {
    let c = open_initialized(paths)?;
    let now = chrono::Utc::now().timestamp_millis();
    c.execute(
        "INSERT INTO workbuddy_checkin_logs (
            platform, account_id, trigger_type, status, reward_json, message, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            platform,
            account_id,
            trigger_type,
            status,
            reward.to_string(),
            message,
            now
        ],
    )?;
    // 保留最近 500 条日志避免无限膨胀。
    c.execute(
        "DELETE FROM workbuddy_checkin_logs WHERE id NOT IN (
            SELECT id FROM workbuddy_checkin_logs ORDER BY id DESC LIMIT 500
        )",
        [],
    )?;
    Ok(())
}

pub fn list_account_logs(
    paths: &AppPaths,
    account_id: &str,
    limit: i64,
) -> Result<Vec<Value>, ManagerError> {
    let c = open_initialized(paths)?;
    let clamped = limit.clamp(1, 200);
    let mut stmt = c.prepare(
        "SELECT id, platform, account_id, trigger_type, status, reward_json, message, created_at
         FROM workbuddy_checkin_logs WHERE account_id=?1 ORDER BY id DESC LIMIT ?2",
    )?;
    let iter = stmt.query_map(params![account_id, clamped], |r| {
        let reward_str: String = r.get(5)?;
        Ok(json!({
            "id": r.get::<_, i64>(0)?,
            "platform": r.get::<_, String>(1)?,
            "accountId": r.get::<_, String>(2)?,
            "triggerType": r.get::<_, String>(3)?,
            "status": r.get::<_, String>(4)?,
            "reward": serde_json::from_str::<Value>(&reward_str).unwrap_or(json!({})),
            "message": r.get::<_, String>(6)?,
            "createdAt": r.get::<_, i64>(7)?,
        }))
    })?;
    let mut out = Vec::new();
    for item in iter {
        out.push(item?);
    }
    Ok(out)
}

pub fn list_logs(
    paths: &AppPaths,
    platform: Option<&str>,
    limit: i64,
) -> Result<Vec<Value>, ManagerError> {
    let c = open_initialized(paths)?;
    let clamped = limit.clamp(1, 200);
    let mut rows_out = Vec::new();
    if let Some(p) = platform.filter(|s| !s.is_empty()) {
        let mut stmt = c.prepare(
            "SELECT id, platform, account_id, trigger_type, status, reward_json, message, created_at
             FROM workbuddy_checkin_logs WHERE platform=?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let iter = stmt.query_map(params![p, clamped], |r| {
            let reward_str: String = r.get(5)?;
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "platform": r.get::<_, String>(1)?,
                "accountId": r.get::<_, String>(2)?,
                "triggerType": r.get::<_, String>(3)?,
                "status": r.get::<_, String>(4)?,
                "reward": serde_json::from_str::<Value>(&reward_str).unwrap_or(json!({})),
                "message": r.get::<_, String>(6)?,
                "createdAt": r.get::<_, i64>(7)?,
            }))
        })?;
        for item in iter {
            rows_out.push(item?);
        }
    } else {
        let mut stmt = c.prepare(
            "SELECT id, platform, account_id, trigger_type, status, reward_json, message, created_at
             FROM workbuddy_checkin_logs ORDER BY id DESC LIMIT ?1",
        )?;
        let iter = stmt.query_map(params![clamped], |r| {
            let reward_str: String = r.get(5)?;
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "platform": r.get::<_, String>(1)?,
                "accountId": r.get::<_, String>(2)?,
                "triggerType": r.get::<_, String>(3)?,
                "status": r.get::<_, String>(4)?,
                "reward": serde_json::from_str::<Value>(&reward_str).unwrap_or(json!({})),
                "message": r.get::<_, String>(6)?,
                "createdAt": r.get::<_, i64>(7)?,
            }))
        })?;
        for item in iter {
            rows_out.push(item?);
        }
    }
    Ok(rows_out)
}
