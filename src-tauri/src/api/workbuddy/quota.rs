use super::auth;
use super::error;
use super::identity;
use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use crate::core::workbuddy_store::{self, WorkBuddyAccount, WorkBuddyDomain};
use serde_json::{json, Value};
use std::time::Duration;

const DOMESTIC_ACCOUNTS_URL: &str = "https://copilot.tencent.com/v2/plugin/accounts";
const DOMESTIC_DOSAGE_URL: &str = "https://copilot.tencent.com/v2/billing/meter/get-dosage-notify";
const DOMESTIC_PAYMENT_URL: &str = "https://copilot.tencent.com/v2/billing/meter/get-payment-type";
const DOMESTIC_ENTERPRISE_USAGE_URL: &str =
    "https://copilot.tencent.com/v2/billing/meter/get-enterprise-user-usage";
const DOMESTIC_RESOURCE_URL: &str =
    "https://copilot.tencent.com/v2/billing/meter/get-user-resource-summary";

const AI_CREDIT_USAGE_URL: &str = "https://www.workbuddy.ai/v2/billing/meter/get-user-resource-summary";
const AI_CREDIT_USAGE_FALLBACK_URL: &str =
    "https://www.workbuddy.ai/v2/billing/meter/get-dosage-notify";

fn http_client() -> Result<reqwest::Client, ManagerError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| error::coded(error::WORKBUDDY_NETWORK_ERROR, format!("构建 HTTP 客户端失败：{e}")))
}

pub fn apply_billing_headers(
    req: reqwest::RequestBuilder,
    account: &WorkBuddyAccount,
) -> reqwest::RequestBuilder {
    let domain = if !account.auth_domain.trim().is_empty() {
        account.auth_domain.trim()
    } else if account.parsed_domain() == WorkBuddyDomain::International {
        "www.workbuddy.ai"
    } else {
        "www.workbuddy.cn"
    };
    let mut r = req
        .header("Authorization", format!("Bearer {}", account.access_token))
        .header("X-Domain", domain)
        .header("X-Product", "SaaS")
        .header("X-IDE-Type", "WorkBuddy")
        .header("User-Agent", "WorkBuddy/1.0");
    if !account.uid.trim().is_empty() {
        r = r.header("X-User-Id", account.uid.trim());
    }
    if !account.enterprise_id.trim().is_empty() {
        r = r
            .header("X-Enterprise-Id", account.enterprise_id.trim())
            .header("X-Tenant-Id", account.enterprise_id.trim());
    }
    r
}

pub async fn fetch_account_quota(account: &WorkBuddyAccount) -> Result<Value, ManagerError> {
    match account.parsed_domain() {
        WorkBuddyDomain::Domestic => fetch_domestic_quota(account).await,
        WorkBuddyDomain::International => fetch_international_quota(account).await,
    }
}

async fn post_json_checked(
    client: &reqwest::Client,
    url: &str,
    account: &WorkBuddyAccount,
) -> Result<Value, (Option<u16>, String)> {
    let resp = apply_billing_headers(client.post(url).json(&json!({})), account)
        .send()
        .await
        .map_err(|e| (None, format!("网络请求失败：{e}")))?;
    let status = resp.status().as_u16();
    let text = resp
        .text()
        .await
        .map_err(|e| (Some(status), format!("读取响应失败：{e}")))?;
    if status == 401 {
        return Err((Some(401), "登录态已过期 (401)".into()));
    }
    if !resp_is_ok(status) {
        return Err((Some(status), format!("HTTP {status}: {}", truncate(&text, 180))));
    }
    serde_json::from_str::<Value>(&text)
        .map_err(|e| (Some(status), format!("解析 JSON 失败：{e}")))
}

async fn get_json_checked(
    client: &reqwest::Client,
    url: &str,
    account: &WorkBuddyAccount,
) -> Result<Value, (Option<u16>, String)> {
    let resp = apply_billing_headers(client.get(url), account)
        .send()
        .await
        .map_err(|e| (None, format!("网络请求失败：{e}")))?;
    let status = resp.status().as_u16();
    let text = resp
        .text()
        .await
        .map_err(|e| (Some(status), format!("读取响应失败：{e}")))?;
    if status == 401 {
        return Err((Some(401), "登录态已过期 (401)".into()));
    }
    if !resp_is_ok(status) {
        return Err((Some(status), format!("HTTP {status}: {}", truncate(&text, 180))));
    }
    serde_json::from_str::<Value>(&text)
        .map_err(|e| (Some(status), format!("解析 JSON 失败：{e}")))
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

async fn fetch_domestic_quota(account: &WorkBuddyAccount) -> Result<Value, ManagerError> {
    let client = http_client()?;
    let mut errors = Vec::new();
    let mut unauthorized = false;

    let profile = match get_json_checked(&client, DOMESTIC_ACCOUNTS_URL, account).await {
        Ok(v) => v,
        Err((code, msg)) => {
            if code == Some(401) {
                unauthorized = true;
            }
            errors.push(format!("profile: {msg}"));
            Value::Null
        }
    };
    let dosage = match post_json_checked(&client, DOMESTIC_DOSAGE_URL, account).await {
        Ok(v) => v,
        Err((code, msg)) => {
            if code == Some(401) {
                unauthorized = true;
            }
            errors.push(format!("dosage: {msg}"));
            Value::Null
        }
    };
    let payment = match post_json_checked(&client, DOMESTIC_PAYMENT_URL, account).await {
        Ok(v) => v,
        Err((code, msg)) => {
            if code == Some(401) {
                unauthorized = true;
            }
            errors.push(format!("payment: {msg}"));
            Value::Null
        }
    };
    let user_resource = match post_json_checked(&client, DOMESTIC_RESOURCE_URL, account).await {
        Ok(v) => v,
        Err((code, msg)) => {
            if code == Some(401) {
                unauthorized = true;
            }
            errors.push(format!("userResource: {msg}"));
            Value::Null
        }
    };
    let enterprise_usage = if account.is_enterprise() {
        match post_json_checked(&client, DOMESTIC_ENTERPRISE_USAGE_URL, account).await {
            Ok(v) => v,
            Err((code, msg)) => {
                if code == Some(401) {
                    unauthorized = true;
                }
                errors.push(format!("enterpriseUsage: {msg}"));
                Value::Null
            }
        }
    } else {
        Value::Null
    };

    if unauthorized && dosage.is_null() && user_resource.is_null() {
        return Err(error::coded(error::WORKBUDDY_AUTH_EXPIRED, "登录态已过期 (401)"));
    }

    if dosage.is_null() && payment.is_null() && user_resource.is_null() && enterprise_usage.is_null() {
        return Err(ManagerError::System(format!(
            "国内版额度查询失败：{}",
            errors.join("; ")
        )));
    }

    Ok(json!({
        "profile": profile,
        "dosage": dosage,
        "payment": payment,
        "userResource": user_resource,
        "enterpriseUsage": enterprise_usage,
        "fetchedAt": workbuddy_store::now_ms(),
        "partialErrors": errors,
    }))
}

async fn fetch_international_quota(account: &WorkBuddyAccount) -> Result<Value, ManagerError> {
    let client = http_client()?;
    let mut errors = Vec::new();
    let mut unauthorized = false;

    let user_resource = match post_json_checked(&client, AI_CREDIT_USAGE_URL, account).await {
        Ok(v) => v,
        Err((code, msg)) => {
            if code == Some(401) {
                unauthorized = true;
            }
            errors.push(format!("creditUsage: {msg}"));
            Value::Null
        }
    };

    let dosage = match post_json_checked(&client, AI_CREDIT_USAGE_FALLBACK_URL, account).await {
        Ok(v) => v,
        Err((code, msg)) => {
            if code == Some(401) {
                unauthorized = true;
            }
            errors.push(format!("dosage: {msg}"));
            Value::Null
        }
    };

    if unauthorized && user_resource.is_null() && dosage.is_null() {
        return Err(error::coded(error::WORKBUDDY_AUTH_EXPIRED, "国际版登录态已过期 (401)"));
    }
    if user_resource.is_null() && dosage.is_null() {
        return Err(ManagerError::System(format!(
            "国际版额度查询失败：{}",
            errors.join("; ")
        )));
    }

    Ok(json!({
        "userResource": user_resource,
        "dosage": dosage,
        "fetchedAt": workbuddy_store::now_ms(),
        "partialErrors": errors,
    }))
}

pub fn apply_quota_snapshot(account: &mut WorkBuddyAccount, snapshot: &Value) {
    let dosage = &snapshot["dosage"];
    let payment = &snapshot["payment"];
    let resource = &snapshot["userResource"];
    let ent_usage = &snapshot["enterpriseUsage"];
    let profile = &snapshot["profile"];

    account.quota_raw = json!({
        "dosage": dosage,
        "payment": payment,
        "userResource": resource,
        "fetchedAt": snapshot["fetchedAt"],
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

/// 刷新单个账号额度：
/// - 若 token 过期或返回 401，尝试通过 RefreshGuard 续期一次再重试；
/// - 若失败，保留上一次成功额度，仅记录 quota_query_last_error 与时间戳。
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
            Err(_) => {
                // 即使预刷新失败也尝试用现有 token 请求一次额度。
            }
        }
    }

    let snap_res = match fetch_account_quota(&account).await {
        Ok(snap) => Ok(snap),
        Err(err) if err.to_string().contains(error::WORKBUDDY_AUTH_EXPIRED) && !account.refresh_token.is_empty() => {
            let refreshed = auth::refresh_account_token(paths, account_id).await?;
            account = refreshed;
            fetch_account_quota(&account).await
        }
        Err(err) => Err(err),
    };

    match snap_res {
        Ok(snapshot) => {
            // 重新读取再应用，避免覆盖并发更新的签到/标签字段。
            let mut latest = workbuddy_store::load_account(paths, account_id).unwrap_or(account);
            apply_quota_snapshot(&mut latest, &snapshot);
            if latest.status == error::WORKBUDDY_REAUTH_REQUIRED {
                latest.status = "active".into();
                latest.status_reason.clear();
            }
            workbuddy_store::save_account(paths, &latest).await?;
            Ok(latest.to_public_json())
        }
        Err(err) => {
            // 保留旧额度，只记录错误信息和时间。
            if let Ok(mut latest) = workbuddy_store::load_account(paths, account_id) {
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
