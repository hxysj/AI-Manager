use super::auth;
use super::checkin;
use super::error;
use super::identity;
use super::scheduler;
use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use crate::core::workbuddy_store::{self, WorkBuddyAccount, WorkBuddyDomain};
use chrono::Local;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::Duration;

const DOMESTIC_HOST: &str = "https://copilot.tencent.com";
const AI_HOST: &str = "https://www.workbuddy.ai";

const PATH_DOSAGE_NOTIFY: &str = "/v2/billing/meter/get-dosage-notify";
const PATH_PAYMENT_TYPE: &str = "/v2/billing/meter/get-payment-type";
const PATH_ENTERPRISE_USAGE: &str = "/v2/billing/meter/get-enterprise-user-usage";
const PATH_RESOURCE_SUMMARY: &str = "/billing/meter/get-user-resource-summary";
const PATH_RESOURCE_PAID: &str = "/billing/meter/get-user-resource-paid-packages";
const PATH_RESOURCE_FREE: &str = "/billing/meter/get-user-resource-free-packages";
const PATH_ACCOUNTS: &str = "/v2/plugin/accounts";

const PACKAGE_PAGE_SIZE: u64 = 200;
const PACKAGE_MAX_PAGES: u64 = 10;

const PAID_PACKAGE_CODES: &[&str] = &[
    "TCACA_code_002_AkiJS3ZHF5",
    "TCACA_code_005_maRGyrHhw1",
    "TCACA_code_003_FAnt7lcmRT",
    "TCACA_code_023_4xbGhMrE6q",
    "TCACA_code_026_BaESVICNoi",
    "TCACA_code_027_0FCGVA6vSa",
    "TCACA_code_043_6oIkxT7Z0S",
    "TCACA_code_009_0XmEQc2xOf",
    "TCACA_code_038_OhvqZtiPKr",
    "TCACA_code_036_lupO5WgNdG",
];

const FREE_PACKAGE_CODES: &[&str] = &[
    "TCACA_code_001_PqouKr6QWV",
    "TCACA_code_008_cfWoLwvjU4",
    "TCACA_code_035_ArVxJcGDsm",
    "TCACA_code_006_DbXS0lrypC",
    "TCACA_code_039_KRcQj7wUat",
    "TCACA_code_040_mi9rCYg46x",
    "TCACA_code_007_nzdH5h4Nl0",
    "TCACA_code_028_NtpWi0jzXs",
    "TCACA_code_037_WxOD3MpI2o",
    "TCACA_code_029_6wCGEWquYy",
    "TCACA_code_030_BjSt89qTvr",
];

fn paid_packages_body(page: u64) -> Value {
    json!({
        "PageNumber": page,
        "PageSize": PACKAGE_PAGE_SIZE,
        "PackageCodes": PAID_PACKAGE_CODES,
        "Status": [0, 3],
        "NeedRenewInfo": true
    })
}

fn free_packages_body(page: u64, local_date: &str) -> Value {
    json!({
        "PageNumber": page,
        "PageSize": PACKAGE_PAGE_SIZE,
        "PackageCodes": FREE_PACKAGE_CODES,
        "Status": [0, 3],
        "SlicePeriodStartTime": format!("{local_date} 00:00:00"),
        "SlicePeriodEndTime": format!("{local_date} 23:59:59")
    })
}

fn http_client(timeout_secs: u64) -> Result<reqwest::Client, ManagerError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| error::coded(error::WORKBUDDY_NETWORK_ERROR, format!("构建 HTTP 客户端失败：{e}")))
}

fn billing_host(account: &WorkBuddyAccount) -> &'static str {
    match account.parsed_domain() {
        WorkBuddyDomain::Domestic => DOMESTIC_HOST,
        WorkBuddyDomain::International => AI_HOST,
    }
}

pub fn apply_billing_headers(
    req: reqwest::RequestBuilder,
    account: &WorkBuddyAccount,
) -> reqwest::RequestBuilder {
    let is_ai = account.parsed_domain() == WorkBuddyDomain::International;
    let mut r = req
        .header("Authorization", format!("Bearer {}", account.access_token))
        .header("Accept", "application/json")
        .header("Accept-Language", if is_ai { "en" } else { "zh" })
        .header("Content-Type", "application/json")
        .header("X-Product", "SaaS")
        .header("X-IDE-Type", "WorkBuddy")
        .header("X-Client-Platform", "workbuddy")
        .header("User-Agent", "WorkBuddy/1.0");
    // X-Domain 有值时才发送。
    if !account.auth_domain.trim().is_empty() {
        r = r.header("X-Domain", account.auth_domain.trim());
    }
    if !account.uid.trim().is_empty() {
        r = r.header("X-User-Id", account.uid.trim());
    }
    if !account.enterprise_id.trim().is_empty() {
        let ent = account.enterprise_id.trim();
        r = r
            .header("X-Enterprise-Id", ent)
            .header("X-Tenant-Id", ent);
    }
    r
}

fn resp_is_ok(status: u16) -> bool {
    (200..300).contains(&status)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let head: String = s.chars().take(max).collect();
        format!("{head}…")
    }
}

async fn post_json_body(
    client: &reqwest::Client,
    url: &str,
    account: &WorkBuddyAccount,
    body: &Value,
) -> Result<Value, (Option<u16>, String)> {
    let resp = apply_billing_headers(client.post(url).json(body), account)
        .send()
        .await
        .map_err(|e| (None, format!("POST {url} 网络请求失败：{e}")))?;
    let status = resp.status().as_u16();
    let text = resp
        .text()
        .await
        .map_err(|e| (Some(status), format!("POST {url} 读取响应失败：{e}")))?;
    if status == 401 {
        return Err((Some(401), format!("POST {url} 登录态已过期 (401)")));
    }
    if !resp_is_ok(status) {
        return Err((
            Some(status),
            format!("POST {url} HTTP {status}: {}", truncate(&text, 180)),
        ));
    }
    let parsed: Value = serde_json::from_str(&text)
        .map_err(|e| (Some(status), format!("POST {url} 解析 JSON 失败：{e}")))?;
    if let Some(code) = parsed.get("code").and_then(Value::as_i64) {
        if code != 0 {
            let msg = identity::extract_str(&parsed, &["msg", "message"]);
            return Err((
                Some(status),
                format!("POST {url} 业务错误 code={code}: {msg}"),
            ));
        }
    }
    Ok(parsed)
}

async fn get_json_checked(
    client: &reqwest::Client,
    url: &str,
    account: &WorkBuddyAccount,
) -> Result<Value, (Option<u16>, String)> {
    let resp = apply_billing_headers(client.get(url), account)
        .send()
        .await
        .map_err(|e| (None, format!("GET {url} 网络请求失败：{e}")))?;
    let status = resp.status().as_u16();
    let text = resp
        .text()
        .await
        .map_err(|e| (Some(status), format!("GET {url} 读取响应失败：{e}")))?;
    if status == 401 {
        return Err((Some(401), format!("GET {url} 登录态已过期 (401)")));
    }
    if !resp_is_ok(status) {
        return Err((
            Some(status),
            format!("GET {url} HTTP {status}: {}", truncate(&text, 180)),
        ));
    }
    serde_json::from_str::<Value>(&text)
        .map_err(|e| (Some(status), format!("GET {url} 解析 JSON 失败：{e}")))
}

fn extract_resource_items(body: &Value) -> Vec<Value> {
    for ptr in [
        "/data/Resources",
        "/data/resources",
        "/data/Packages",
        "/data/packages",
        "/data/List",
        "/data/list",
        "/data/Accounts",
        "/Resources",
        "/resources",
        "/Packages",
        "/packages",
    ] {
        if let Some(arr) = body.pointer(ptr).and_then(Value::as_array) {
            return arr.clone();
        }
    }
    if let Some(arr) = body.get("data").and_then(Value::as_array) {
        return arr.clone();
    }
    Vec::new()
}

fn extract_total_count(body: &Value) -> Option<u64> {
    for ptr in ["/data/Total", "/data/total", "/data/TotalCount", "/total"] {
        if let Some(n) = body.pointer(ptr).and_then(Value::as_u64) {
            return Some(n);
        }
    }
    None
}

async fn fetch_paginated_packages(
    client: &reqwest::Client,
    url: &str,
    account: &WorkBuddyAccount,
    is_paid: bool,
) -> Result<Vec<Value>, (Option<u16>, String)> {
    let local_date = Local::now().format("%Y-%m-%d").to_string();

    let mut all_items = Vec::new();
    for page in 1..=PACKAGE_MAX_PAGES {
        let body = if is_paid {
            paid_packages_body(page)
        } else {
            free_packages_body(page, &local_date)
        };

        let resp = post_json_body(client, url, account, &body).await?;
        let items = extract_resource_items(&resp);
        let batch_len = items.len() as u64;
        all_items.extend(items);

        let total = extract_total_count(&resp);
        if batch_len < PACKAGE_PAGE_SIZE {
            break;
        }
        if let Some(t) = total {
            if all_items.len() as u64 >= t {
                break;
            }
        }
    }
    Ok(all_items)
}

/// 合并付费包与免费包明细，按 ResourceId 去重（无 ResourceId 的条目直接保留）。
pub fn merge_dedup_resources(paid: Vec<Value>, free: Vec<Value>) -> Vec<Value> {
    let mut seen = HashSet::new();
    let mut merged = Vec::new();
    for item in paid.into_iter().chain(free.into_iter()) {
        let rid = identity::extract_str(&item, &["ResourceId", "resourceId", "id"]);
        if !rid.is_empty() && !seen.insert(rid) {
            continue;
        }
        merged.push(item);
    }
    merged
}

pub async fn fetch_account_quota(account: &WorkBuddyAccount) -> Result<Value, ManagerError> {
    if account.is_enterprise() {
        fetch_enterprise_quota(account).await
    } else {
        fetch_personal_quota(account).await
    }
}

async fn fetch_enterprise_quota(account: &WorkBuddyAccount) -> Result<Value, ManagerError> {
    let client = http_client(30)?;
    let host = billing_host(account);
    let ent_url = format!("{host}{PATH_ENTERPRISE_USAGE}");
    let dosage_url = format!("{host}{PATH_DOSAGE_NOTIFY}");
    let payment_url = format!("{host}{PATH_PAYMENT_TYPE}");

    let empty = json!({});
    let (ent_res, dosage_res, payment_res) = tokio::join!(
        post_json_body(&client, &ent_url, account, &empty),
        post_json_body(&client, &dosage_url, account, &empty),
        post_json_body(&client, &payment_url, account, &empty),
    );

    let enterprise_usage = match ent_res {
        Ok(v) => v,
        Err((Some(401), msg)) => return Err(error::coded(error::WORKBUDDY_AUTH_EXPIRED, msg)),
        Err((_, msg)) => return Err(ManagerError::System(format!("企业额度查询失败：{msg}"))),
    };

    let mut partial_errors = Vec::new();
    let dosage = dosage_res.unwrap_or_else(|(_, e)| {
        partial_errors.push(format!("dosage: {e}"));
        Value::Null
    });
    let payment = payment_res.unwrap_or_else(|(_, e)| {
        partial_errors.push(format!("payment: {e}"));
        Value::Null
    });

    Ok(json!({
        "profile": Value::Null,
        "dosage": dosage,
        "payment": payment,
        "userResource": Value::Null,
        "enterpriseUsage": enterprise_usage,
        "fetchedAt": workbuddy_store::now_ms(),
        "partialErrors": partial_errors,
    }))
}

async fn fetch_personal_quota(account: &WorkBuddyAccount) -> Result<Value, ManagerError> {
    let client = http_client(30)?;
    let host = billing_host(account);
    let summary_url = format!("{host}{PATH_RESOURCE_SUMMARY}");
    let paid_url = format!("{host}{PATH_RESOURCE_PAID}");
    let free_url = format!("{host}{PATH_RESOURCE_FREE}");
    let dosage_url = format!("{host}{PATH_DOSAGE_NOTIFY}");
    let payment_url = format!("{host}{PATH_PAYMENT_TYPE}");
    let accounts_url = format!("{host}{PATH_ACCOUNTS}");

    let empty = json!({});
    // 个人账号核心三项请求并行发出，总超时 30 秒。
    let core_future = async {
        tokio::join!(
            post_json_body(&client, &summary_url, account, &empty),
            fetch_paginated_packages(&client, &paid_url, account, true),
            fetch_paginated_packages(&client, &free_url, account, false),
        )
    };

    let (summary_res, paid_res, free_res) =
        tokio::time::timeout(Duration::from_secs(30), core_future)
            .await
            .map_err(|_| {
                error::coded(
                    error::WORKBUDDY_NETWORK_ERROR,
                    "个人资源查询超时（30 秒），已保留上次成功余额",
                )
            })?;

    let mut partial_errors = Vec::new();
    let mut unauthorized = false;

    let summary = match summary_res {
        Ok(v) => Some(v),
        Err((Some(401), msg)) => {
            unauthorized = true;
            partial_errors.push(format!("summary: {msg}"));
            None
        }
        Err((_, msg)) => {
            partial_errors.push(format!("summary: {msg}"));
            None
        }
    };

    let paid_items = match paid_res {
        Ok(v) => v,
        Err((Some(401), msg)) => {
            unauthorized = true;
            partial_errors.push(format!("paidPackages: {msg}"));
            Vec::new()
        }
        Err((_, msg)) => {
            partial_errors.push(format!("paidPackages: {msg}"));
            Vec::new()
        }
    };

    let free_items = match free_res {
        Ok(v) => v,
        Err((Some(401), msg)) => {
            unauthorized = true;
            partial_errors.push(format!("freePackages: {msg}"));
            Vec::new()
        }
        Err((_, msg)) => {
            partial_errors.push(format!("freePackages: {msg}"));
            Vec::new()
        }
    };

    if unauthorized && summary.is_none() && paid_items.is_empty() && free_items.is_empty() {
        return Err(error::coded(error::WORKBUDDY_AUTH_EXPIRED, "登录态已过期 (401)"));
    }
    if summary.is_none() && paid_items.is_empty() && free_items.is_empty() {
        return Err(ManagerError::System(format!(
            "积分余额查询失败：{}",
            partial_errors.join("; ")
        )));
    }

    let summary_data = summary
        .as_ref()
        .map(|s| s.get("data").cloned().unwrap_or_else(|| s.clone()))
        .unwrap_or(Value::Null);
    let merged_resources = merge_dedup_resources(paid_items, free_items);

    let user_resource = json!({
        "code": 0,
        "data": {
            "resourceSummary": summary_data,
            "resources": merged_resources,
        }
    });

    // 附加状态接口（失败不影响余额）。
    let (dosage_res, payment_res, profile_res) = tokio::join!(
        post_json_body(&client, &dosage_url, account, &empty),
        post_json_body(&client, &payment_url, account, &empty),
        get_json_checked(&client, &accounts_url, account),
    );
    let dosage = dosage_res.unwrap_or(Value::Null);
    let payment = payment_res.unwrap_or(Value::Null);
    let profile = profile_res.unwrap_or(Value::Null);

    Ok(json!({
        "profile": profile,
        "dosage": dosage,
        "payment": payment,
        "userResource": user_resource,
        "enterpriseUsage": Value::Null,
        "fetchedAt": workbuddy_store::now_ms(),
        "partialErrors": partial_errors,
    }))
}

pub fn apply_quota_snapshot(account: &mut WorkBuddyAccount, snapshot: &Value) {
    let dosage = &snapshot["dosage"];
    let payment = &snapshot["payment"];
    let resource = &snapshot["userResource"];
    let ent_usage = &snapshot["enterpriseUsage"];
    let profile = &snapshot["profile"];
    // 若本次快照未带 checkinStatus，保留账号上已有的服务端签到状态。
    let checkin_status = snapshot
        .get("checkinStatus")
        .filter(|v| !v.is_null())
        .cloned()
        .or_else(|| account.quota_raw.get("checkinStatus").cloned())
        .unwrap_or(Value::Null);

    account.quota_raw = json!({
        "dosage": dosage,
        "payment": payment,
        "checkinStatus": checkin_status,
        "userResource": resource,
        "enterpriseUsage": ent_usage,
        "fetchedAt": snapshot["fetchedAt"],
        "partialErrors": snapshot["partialErrors"],
    });
    if !ent_usage.is_null() {
        account.usage_raw = ent_usage.clone();
    } else if !resource.is_null() {
        account.usage_raw = resource.clone();
    }
    if !profile.is_null() {
        account.profile_raw = profile.clone();
    }

    let dosage_data = dosage.get("data").unwrap_or(dosage);
    let notify_code = identity::extract_str(dosage_data, &["dosageNotifyCode", "notifyCode", "code"]);
    if !notify_code.is_empty() {
        account.dosage_notify_code = notify_code;
    }
    let notify_zh = identity::extract_str(dosage_data, &["dosageNotifyZh", "notifyZh", "messageZh"]);
    if !notify_zh.is_empty() {
        account.dosage_notify_zh = notify_zh;
    }
    let notify_en = identity::extract_str(dosage_data, &["dosageNotifyEn", "notifyEn", "messageEn"]);
    if !notify_en.is_empty() {
        account.dosage_notify_en = notify_en;
    }

    let payment_data = payment.get("data").unwrap_or(payment);
    let payment_type = identity::extract_str(payment_data, &["paymentType", "type", "planType"]);
    if !payment_type.is_empty() {
        account.payment_type = payment_type.clone();
        if account.plan_type.is_empty() {
            account.plan_type = payment_type;
        }
    }

    account.quota_query_last_error.clear();
    account.quota_query_last_error_at = 0;
}

/// 将独立查询到的服务端签到状态合并写入账号（不依赖积分额度是否成功）。
pub(crate) fn apply_checkin_status(
    paths: &AppPaths,
    account: &mut WorkBuddyAccount,
    status_res: &Result<checkin::CheckinStatusResp, (Option<u16>, String)>,
) {
    let now = workbuddy_store::now_ms();
    let status_json = match status_res {
        Ok(s) => s.to_json(now),
        Err((_, err)) => checkin::unknown_status_json(now, err),
    };
    if let Some(obj) = account.quota_raw.as_object_mut() {
        obj.insert("checkinStatus".into(), status_json);
    } else {
        account.quota_raw = json!({ "checkinStatus": status_json });
    }
    if let Ok(s) = status_res {
        if s.streak > 0 {
            account.checkin_streak = s.streak;
        }
        if s.is_confirmed_checked_in() {
            let today = scheduler::today_local_date();
            if !scheduler::is_timestamp_today(account.last_checkin_time, &today) {
                account.last_checkin_time = now;
            }
            let platform = account.parsed_domain().as_str();
            let already_marked =
                workbuddy_store::checkin_db::get_schedule(paths, platform, &account.id)
                    .ok()
                    .flatten()
                    .and_then(|row| row.last_checked_date)
                    .as_deref()
                    == Some(today.as_str());
            if !already_marked {
                let _ = scheduler::mark_checked_in_today(paths, account, "already_checked");
            }
        }
    }
}

/// 刷新单个账号额度与服务端签到状态：
/// - 积分余额与签到状态并行独立请求，即使积分接口返回 400 也不影响保存与展示签到状态；
/// - 若任一侧返回 401 且存在 refresh_token，先续期一次后分别重试；
/// - 若积分查询失败，保留上一次成功额度，仅记录 quota_query_last_error 与时间戳。
pub async fn refresh_account_quota(
    paths: &AppPaths,
    account_id: &str,
) -> Result<Value, ManagerError> {
    let mut account = workbuddy_store::load_account(paths, account_id)?;
    let now = workbuddy_store::now_ms();
    if account.expires_at > 0 && account.expires_at <= now + 30_000 && !account.refresh_token.is_empty() {
        match auth::refresh_account_token(paths, account_id).await {
            Ok(updated) => account = updated,
            Err(err) if error::is_reauth_error(&err) => {
                return Err(err);
            }
            Err(_) => {}
        }
    }

    let checkin_client = http_client(20)?;
    let (mut snap_res, mut checkin_res) = tokio::join!(
        fetch_account_quota(&account),
        checkin::fetch_remote_checkin_status(&checkin_client, &account),
    );

    let quota_needs_refresh = snap_res
        .as_ref()
        .err()
        .is_some_and(|err| err.to_string().contains(error::WORKBUDDY_AUTH_EXPIRED));
    let checkin_needs_refresh = matches!(checkin_res, Err((Some(401), _)));

    if (quota_needs_refresh || checkin_needs_refresh) && !account.refresh_token.is_empty() {
        match auth::refresh_account_token(paths, account_id).await {
            Ok(refreshed) => {
                account = refreshed;
                if quota_needs_refresh && checkin_needs_refresh {
                    let (q, c) = tokio::join!(
                        fetch_account_quota(&account),
                        checkin::fetch_remote_checkin_status(&checkin_client, &account),
                    );
                    snap_res = q;
                    checkin_res = c;
                } else if quota_needs_refresh {
                    snap_res = fetch_account_quota(&account).await;
                } else if checkin_needs_refresh {
                    checkin_res =
                        checkin::fetch_remote_checkin_status(&checkin_client, &account).await;
                }
            }
            Err(err) if quota_needs_refresh => {
                snap_res = Err(err);
            }
            Err(_) => {}
        }
    }

    match snap_res {
        Ok(snapshot) => {
            let mut latest = workbuddy_store::load_account(paths, account_id).unwrap_or(account);
            apply_quota_snapshot(&mut latest, &snapshot);
            apply_checkin_status(paths, &mut latest, &checkin_res);
            if latest.status == error::WORKBUDDY_REAUTH_REQUIRED {
                latest.status = "active".into();
                latest.status_reason.clear();
            }
            workbuddy_store::save_account(paths, &latest).await?;
            Ok(latest.to_public_json())
        }
        Err(err) => {
            if let Ok(mut latest) = workbuddy_store::load_account(paths, account_id) {
                // 即使积分接口失败（如 400），独立查询到的签到状态仍照常落盘。
                apply_checkin_status(paths, &mut latest, &checkin_res);
                latest.quota_query_last_error = err.to_string();
                latest.quota_query_last_error_at = workbuddy_store::now_ms();
                if error::is_reauth_error(&err) {
                    latest.status = error::WORKBUDDY_REAUTH_REQUIRED.into();
                    latest.status_reason = err.to_string();
                }
                let _ = workbuddy_store::save_account(paths, &latest).await;
            }
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_and_dedups_resources_by_resource_id() {
        let paid = vec![
            json!({ "ResourceId": "r1", "PackageCode": "paid-1" }),
            json!({ "ResourceId": "r2", "PackageCode": "paid-2" }),
        ];
        let free = vec![
            json!({ "ResourceId": "r2", "PackageCode": "free-dup" }),
            json!({ "ResourceId": "r3", "PackageCode": "free-3" }),
        ];
        let merged = merge_dedup_resources(paid, free);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0]["ResourceId"], "r1");
        assert_eq!(merged[1]["PackageCode"], "paid-2");
        assert_eq!(merged[2]["ResourceId"], "r3");
    }

    #[test]
    fn package_request_bodies_include_exact_package_codes() {
        let paid = paid_packages_body(1);
        assert_eq!(paid["PackageCodes"].as_array().unwrap().len(), 10);
        assert_eq!(paid["NeedRenewInfo"], true);
        assert_eq!(paid["PageSize"], 200);
        assert_eq!(paid["Status"], json!([0, 3]));

        let free = free_packages_body(1, "2026-12-28");
        assert_eq!(free["PackageCodes"].as_array().unwrap().len(), 11);
        assert_eq!(free["SlicePeriodStartTime"], "2026-12-28 00:00:00");
        assert_eq!(free["SlicePeriodEndTime"], "2026-12-28 23:59:59");
    }
}
