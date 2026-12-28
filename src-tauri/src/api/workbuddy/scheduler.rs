use super::checkin;
use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use crate::core::workbuddy_store::{
    self,
    checkin_db::{self, CheckinScheduleRow},
    WorkBuddyDomain,
};
use chrono::{Local, Timelike};
use serde_json::{json, Value};
use std::sync::{Arc, OnceLock};
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;

static SCHEDULER_LOCK: OnceLock<Arc<Mutex<()>>> = OnceLock::new();

fn scheduler_lock() -> Arc<Mutex<()>> {
    SCHEDULER_LOCK
        .get_or_init(|| Arc::new(Mutex::new(())))
        .clone()
}

pub fn parse_hhmm(value: &str) -> Option<i64> {
    let (h_str, m_str) = value.trim().split_once(':')?;
    let h: i64 = h_str.parse().ok()?;
    let m: i64 = m_str.parse().ok()?;
    if (0..=23).contains(&h) && (0..=59).contains(&m) {
        Some(h * 60 + m)
    } else {
        None
    }
}

pub fn format_hhmm(minute_of_day: i64) -> String {
    let clamped = minute_of_day.clamp(0, 1439);
    format!("{:02}:{:02}", clamped / 60, clamped % 60)
}

/// 指数退避：5m → 10m → 20m → 40m → 最大 60m。
pub fn retry_backoff_ms(retry_count: i64) -> i64 {
    let exp = retry_count.saturating_sub(1).clamp(0, 10) as u32;
    let minutes = (5i64.saturating_mul(1i64 << exp)).min(60);
    minutes * 60 * 1000
}

fn random_minute_in_window(start_min: i64, end_min: i64) -> i64 {
    let lo = start_min.clamp(0, 1439);
    let hi = end_min.clamp(0, 1439);
    if hi <= lo {
        return lo;
    }
    let span = (hi - lo + 1) as u64;
    let mut buf = [0u8; 8];
    let _ = getrandom::getrandom(&mut buf);
    let r = u64::from_le_bytes(buf) % span;
    lo + r as i64
}

pub fn ensure_daily_schedule(
    paths: &AppPaths,
    platform: &str,
    account_id: &str,
    today: &str,
    start_min: i64,
    end_min: i64,
) -> Result<CheckinScheduleRow, ManagerError> {
    if let Some(existing) = checkin_db::get_schedule(paths, platform, account_id)? {
        if existing.scheduled_date == today {
            return Ok(existing);
        }
        let row = CheckinScheduleRow {
            platform: platform.to_string(),
            account_id: account_id.to_string(),
            scheduled_date: today.to_string(),
            scheduled_minute: random_minute_in_window(start_min, end_min),
            last_checked_date: existing.last_checked_date,
            last_status: None,
            retry_count: 0,
            next_retry_at: None,
            updated_at: workbuddy_store::now_ms(),
        };
        checkin_db::upsert_schedule(paths, &row)?;
        return Ok(row);
    }
    let row = CheckinScheduleRow {
        platform: platform.to_string(),
        account_id: account_id.to_string(),
        scheduled_date: today.to_string(),
        scheduled_minute: random_minute_in_window(start_min, end_min),
        last_checked_date: None,
        last_status: None,
        retry_count: 0,
        next_retry_at: None,
        updated_at: workbuddy_store::now_ms(),
    };
    checkin_db::upsert_schedule(paths, &row)?;
    Ok(row)
}

pub async fn tick(app: &AppHandle, paths: &AppPaths) -> Result<(), ManagerError> {
    let lock = scheduler_lock();
    let Ok(_guard) = lock.try_lock() else {
        // 已有一轮调度正在执行，不重复启动。
        return Ok(());
    };

    let now_local = Local::now();
    let today = now_local.format("%Y-%m-%d").to_string();
    let current_minute = (now_local.hour() as i64) * 60 + (now_local.minute() as i64);
    let now_ms = workbuddy_store::now_ms();

    for domain in [WorkBuddyDomain::Domestic, WorkBuddyDomain::International] {
        let platform = domain.as_str();
        let (accounts, _) = workbuddy_store::list_accounts(paths, Some(domain))?;
        for account in accounts {
            if !account.auto_checkin_enabled {
                continue;
            }
            if account.status == super::error::WORKBUDDY_REAUTH_REQUIRED {
                continue;
            }
            let start_str = if account.auto_checkin_start.is_empty() {
                "09:00"
            } else {
                account.auto_checkin_start.as_str()
            };
            let end_str = if account.auto_checkin_end.is_empty() {
                "18:00"
            } else {
                account.auto_checkin_end.as_str()
            };
            let start_min = parse_hhmm(start_str).unwrap_or(9 * 60);
            let end_min = parse_hhmm(end_str).unwrap_or(18 * 60);
            let mut row = ensure_daily_schedule(
                paths,
                platform,
                &account.id,
                &today,
                start_min,
                end_min,
            )?;

            if row.last_checked_date.as_deref() == Some(today.as_str()) {
                continue;
            }
            if row.last_status.as_deref() == Some("reauth_required") {
                continue;
            }
            if current_minute < row.scheduled_minute {
                continue;
            }
            if let Some(next_retry) = row.next_retry_at {
                if now_ms < next_retry {
                    continue;
                }
            }

            let res = checkin::perform_checkin(Some(app), paths, &account.id, "auto").await;
            let status = match &res {
                Ok(val) => val["status"].as_str().unwrap_or("failed").to_string(),
                Err(_) => "failed".to_string(),
            };

            row.last_status = Some(status.clone());
            row.updated_at = workbuddy_store::now_ms();
            match status.as_str() {
                "success" | "already_checked" => {
                    row.last_checked_date = Some(today.clone());
                    row.retry_count = 0;
                    row.next_retry_at = None;
                }
                "inactive" => {
                    // 不消费当天计划，稍后重试（15 分钟）。
                    row.next_retry_at = Some(row.updated_at + 15 * 60 * 1000);
                }
                "reauth_required" => {
                    // 终止态，等待用户重新授权。
                    row.next_retry_at = None;
                }
                _ => {
                    row.retry_count += 1;
                    row.next_retry_at = Some(row.updated_at + retry_backoff_ms(row.retry_count));
                }
            }
            let _ = checkin_db::upsert_schedule(paths, &row);
        }
    }

    let _ = app.emit("workbuddy:checkin-schedule-updated", json!({ "checkedAt": now_ms }));
    Ok(())
}

pub fn get_account_overview(paths: &AppPaths, account_id: &str) -> Result<Value, ManagerError> {
    let account = workbuddy_store::load_account(paths, account_id)?;
    let platform = account.parsed_domain().as_str();
    let today = Local::now().format("%Y-%m-%d").to_string();
    let start_str = if account.auto_checkin_start.is_empty() {
        "09:00"
    } else {
        account.auto_checkin_start.as_str()
    };
    let end_str = if account.auto_checkin_end.is_empty() {
        "18:00"
    } else {
        account.auto_checkin_end.as_str()
    };
    let start_min = parse_hhmm(start_str).unwrap_or(9 * 60);
    let end_min = parse_hhmm(end_str).unwrap_or(18 * 60);

    let row = ensure_daily_schedule(paths, platform, &account.id, &today, start_min, end_min)?;
    let logs = checkin_db::list_account_logs(paths, &account.id, 50)?;
    Ok(json!({
        "accountId": account.id,
        "platform": platform,
        "enabled": account.auto_checkin_enabled,
        "startTime": start_str,
        "endTime": end_str,
        "today": today,
        "schedule": {
            "scheduledDate": row.scheduled_date,
            "scheduledMinute": row.scheduled_minute,
            "scheduledTime": format_hhmm(row.scheduled_minute),
            "lastCheckedDate": row.last_checked_date,
            "lastStatus": row.last_status,
            "retryCount": row.retry_count,
            "nextRetryAt": row.next_retry_at,
            "doneToday": row.last_checked_date.as_deref() == Some(today.as_str()),
        },
        "logs": logs,
    }))
}

pub fn get_platform_overview(paths: &AppPaths, platform: &str) -> Result<Value, ManagerError> {
    let domain = WorkBuddyDomain::parse(platform)?;
    let config = checkin_db::get_config(paths, domain.as_str())?;
    let today = Local::now().format("%Y-%m-%d").to_string();
    let start_min = parse_hhmm(&config.start_time).unwrap_or(9 * 60);
    let end_min = parse_hhmm(&config.end_time).unwrap_or(18 * 60);

    let (accounts, _) = workbuddy_store::list_accounts(paths, Some(domain))?;
    let mut schedules = Vec::new();
    for acc in accounts {
        if let Ok(row) =
            ensure_daily_schedule(paths, domain.as_str(), &acc.id, &today, start_min, end_min)
        {
            schedules.push(json!({
                "accountId": row.account_id,
                "email": acc.email,
                "nickname": acc.nickname,
                "scheduledDate": row.scheduled_date,
                "scheduledMinute": row.scheduled_minute,
                "scheduledTime": format_hhmm(row.scheduled_minute),
                "lastCheckedDate": row.last_checked_date,
                "lastStatus": row.last_status,
                "retryCount": row.retry_count,
                "nextRetryAt": row.next_retry_at,
                "doneToday": row.last_checked_date.as_deref() == Some(today.as_str()),
            }));
        }
    }
    let logs = checkin_db::list_logs(paths, Some(domain.as_str()), 100)?;
    Ok(json!({
        "config": config,
        "today": today,
        "schedules": schedules,
        "logs": logs,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_follows_exponential_schedule_capped_at_60m() {
        assert_eq!(retry_backoff_ms(1), 5 * 60 * 1000);
        assert_eq!(retry_backoff_ms(2), 10 * 60 * 1000);
        assert_eq!(retry_backoff_ms(3), 20 * 60 * 1000);
        assert_eq!(retry_backoff_ms(4), 40 * 60 * 1000);
        assert_eq!(retry_backoff_ms(5), 60 * 60 * 1000);
        assert_eq!(retry_backoff_ms(9), 60 * 60 * 1000);
    }

    #[test]
    fn random_minute_stays_inside_window() {
        for _ in 0..50 {
            let m = random_minute_in_window(540, 1080);
            assert!((540..=1080).contains(&m));
        }
        assert_eq!(random_minute_in_window(600, 500), 600);
    }
}
