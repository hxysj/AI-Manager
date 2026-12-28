use super::auth;
use super::error;
use super::identity;
use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use crate::core::workbuddy_store::{self, WorkBuddyAccount, WorkBuddyDomain};
use chrono::{Duration as ChronoDuration, Local};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const DOMESTIC_MODELS_BASE: &str = "https://www.workbuddy.cn/console/enterprises";
const DOMESTIC_RATE_LIMIT_URL: &str = "https://copilot.tencent.com/v2/chat/rate-limit/progress";
const DOMESTIC_REQUEST_USAGE_URL: &str =
    "https://copilot.tencent.com/billing/meter/get-user-request-usage";

#[derive(Clone, Debug)]
struct CachedModels {
    identity_key: String,
    models: Vec<Value>,
    fetched_at: i64,
}

static MODEL_CACHE: OnceLock<Mutex<HashMap<String, CachedModels>>> = OnceLock::new();

fn cache_map() -> &'static Mutex<HashMap<String, CachedModels>> {
    MODEL_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn identity_key(account: &WorkBuddyAccount) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        account.parsed_domain().as_str(),
        account.id,
        account.uid,
        account.enterprise_id,
        account.auth_domain
    )
}

fn http_client(timeout_secs: u64) -> Result<reqwest::Client, ManagerError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| error::coded(error::WORKBUDDY_NETWORK_ERROR, format!("构建 HTTP 客户端失败：{e}")))
}

fn url_encode_segment(raw: &str) -> String {
    url::form_urlencoded::byte_serialize(raw.as_bytes()).collect()
}

/// 按规范整理云端模型目录：
/// - 去掉空 ID，重复 ID 保留第一条；
/// - 只认第一个 isDefault=true 的模型并移至首位；
/// - credits 保留原始字符串，缺失返回 null（不视为免费）。
pub fn normalize_cloud_models(body: &Value) -> Result<Vec<Value>, ManagerError> {
    let raw_models = body
        .get("models")
        .and_then(Value::as_array)
        .or_else(|| body.pointer("/data/models").and_then(Value::as_array))
        .ok_or_else(|| ManagerError::System("模型目录响应缺少 models 数组".into()))?;

    let mut seen = HashSet::new();
    let mut normalized = Vec::new();
    let mut default_idx: Option<usize> = None;

    for item in raw_models {
        if !item.is_object() {
            continue;
        }
        let id = identity::extract_str(item, &["id", "modelId", "model"]);
        if id.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        let is_default = item.get("isDefault").and_then(Value::as_bool) == Some(true);
        if is_default && default_idx.is_none() {
            default_idx = Some(normalized.len());
        }
        let credits = item
            .get("credits")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| json!(s))
            .unwrap_or(Value::Null);
        let name = identity::extract_str(item, &["name", "displayName"]);
        let desc_zh = identity::extract_str(item, &["descriptionZh", "description"]);
        let supports_images = item
            .get("supportsImages")
            .or_else(|| item.get("supportImages"))
            .and_then(Value::as_bool)
            .unwrap_or(false);

        normalized.push(json!({
            "id": id,
            "name": if name.is_empty() { id } else { name },
            "credits": credits,
            "descriptionZh": desc_zh,
            "supportsImages": supports_images,
            "isDefault": is_default && default_idx == Some(normalized.len()),
        }));
    }

    if let Some(idx) = default_idx {
        if idx > 0 {
            let def = normalized.remove(idx);
            normalized.insert(0, def);
        }
    }

    Ok(normalized)
}

pub async fn fetch_cloud_models(
    paths: &AppPaths,
    account_id: &str,
) -> Result<Value, ManagerError> {
    let mut account = workbuddy_store::load_account(paths, account_id)?;
    if account.parsed_domain() != WorkBuddyDomain::Domestic {
        return Err(ManagerError::System(
            "当前仅国内版 WorkBuddy 支持云端模型目录接口".into(),
        ));
    }

    let key = identity_key(&account);
    let client = http_client(15)?;
    let mut refreshed_once = false;

    let result = loop {
        let scope = if account.enterprise_id.trim().is_empty() {
            "personal".to_string()
        } else {
            url_encode_segment(account.enterprise_id.trim())
        };
        let url = format!("{DOMESTIC_MODELS_BASE}/{scope}/models");
        let domain = if account.auth_domain.trim().is_empty() {
            "www.workbuddy.cn"
        } else {
            account.auth_domain.trim()
        };

        let mut req = client
            .get(&url)
            .header("Authorization", format!("Bearer {}", account.access_token))
            .header("Accept", "application/json")
            .header("Accept-Language", "zh")
            .header("X-Domain", domain);
        if !account.uid.trim().is_empty() {
            req = req.header("X-User-Id", account.uid.trim());
        }
        if !account.enterprise_id.trim().is_empty() {
            let ent = account.enterprise_id.trim();
            req = req
                .header("X-Enterprise-Id", ent)
                .header("X-Tenant-Id", ent);
        }

        let resp = match req.send().await {
            Ok(r) => r,
            Err(e) => break Err(ManagerError::System(format!("拉取模型目录失败：{e}"))),
        };
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        if status == 401 && !refreshed_once && !account.refresh_token.is_empty() {
            refreshed_once = true;
            account = auth::refresh_account_token(paths, account_id).await?;
            continue;
        }
        if !(200..300).contains(&status) {
            break Err(ManagerError::System(format!(
                "GET {url} 模型目录请求失败（HTTP {status}）：{}",
                text.chars().take(180).collect::<String>()
            )));
        }
        let body: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => break Err(ManagerError::System(format!("解析模型目录 JSON 失败：{e}"))),
        };
        if let Some(code) = body.get("code").and_then(Value::as_i64) {
            if code != 0 {
                let msg = identity::extract_str(&body, &["msg", "message"]);
                break Err(ManagerError::System(format!(
                    "模型目录返回错误码 {code}：{msg}"
                )));
            }
        }
        match normalize_cloud_models(&body) {
            Ok(list) if !list.is_empty() => break Ok(list),
            Ok(_) => break Err(ManagerError::System("模型目录返回空列表".into())),
            Err(e) => break Err(e),
        }
    };

    match result {
        Ok(models) => {
            let fetched_at = workbuddy_store::now_ms();
            let mut guard = cache_map().lock().unwrap_or_else(|p| p.into_inner());
            guard.insert(
                account.id.clone(),
                CachedModels {
                    identity_key: key,
                    models: models.clone(),
                    fetched_at,
                },
            );
            Ok(json!({
                "accountId": account.id,
                "models": models,
                "fetchedAt": fetched_at,
                "stale": false,
                "error": null,
            }))
        }
        Err(err) => {
            let cached = {
                let guard = cache_map().lock().unwrap_or_else(|p| p.into_inner());
                guard
                    .get(&account.id)
                    .filter(|c| c.identity_key == key)
                    .cloned()
            };
            if let Some(c) = cached {
                Ok(json!({
                    "accountId": account.id,
                    "models": c.models,
                    "fetchedAt": c.fetched_at,
                    "stale": true,
                    "error": err.to_string(),
                }))
            } else {
                Err(err)
            }
        }
    }
}

pub fn parse_rate_limit_response(body: &Value, requested_models: &[String]) -> Vec<Value> {
    let items = body
        .pointer("/data/models")
        .or_else(|| body.get("models"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    requested_models
        .iter()
        .map(|model_id| {
            let matched = items
                .iter()
                .find(|it| it.get("model").and_then(Value::as_str) == Some(model_id.as_str()))
                .or_else(|| {
                    items.iter().find(|it| {
                        it.get("shared_models")
                            .and_then(Value::as_array)
                            .is_some_and(|arr| {
                                arr.iter()
                                    .any(|m| m.as_str() == Some(model_id.as_str()))
                            })
                    })
                });
            if let Some(hit) = matched {
                let used_pct = hit
                    .get("percent")
                    .and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()));
                let remaining_pct = used_pct.map(|p| (100.0 - p).clamp(0.0, 100.0));
                json!({
                    "model": model_id,
                    "usedPercent": used_pct,
                    "remainingPercent": remaining_pct,
                    "resetAt": hit.get("reset_at").cloned().unwrap_or(Value::Null),
                })
            } else {
                json!({
                    "model": model_id,
                    "usedPercent": Value::Null,
                    "remainingPercent": Value::Null,
                    "resetAt": Value::Null,
                })
            }
        })
        .collect()
}

pub async fn fetch_model_rate_limits(
    paths: &AppPaths,
    account_id: &str,
    models: Vec<String>,
) -> Result<Value, ManagerError> {
    let account = workbuddy_store::load_account(paths, account_id)?;
    if account.parsed_domain() != WorkBuddyDomain::Domestic {
        return Err(ManagerError::System("当前仅国内版支持模型免费额度查询".into()));
    }
    if models.is_empty() {
        return Ok(json!({ "accountId": account.id, "limits": [] }));
    }

    let client = http_client(15)?;
    let domain = if account.auth_domain.trim().is_empty() {
        "www.workbuddy.cn"
    } else {
        account.auth_domain.trim()
    };
    // 上游接口限制单次最多查询 20 个模型，按每批 20 个分片请求并合并结果。
    let mut all_limits = Vec::new();
    for chunk in models.chunks(20) {
        let mut req = client
            .post(DOMESTIC_RATE_LIMIT_URL)
            .header("Authorization", format!("Bearer {}", account.access_token))
            .header("Content-Type", "application/json")
            .header("X-Domain", domain);
        if !account.uid.trim().is_empty() {
            req = req.header("X-User-Id", account.uid.trim());
        }
        if !account.enterprise_id.trim().is_empty() {
            let ent = account.enterprise_id.trim();
            req = req
                .header("X-Enterprise-Id", ent)
                .header("X-Tenant-Id", ent);
        }

        let resp = req
            .json(&json!({ "models": chunk }))
            .send()
            .await
            .map_err(|e| ManagerError::System(format!("查询模型限额失败：{e}")))?;
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(ManagerError::System(format!(
                "POST {DOMESTIC_RATE_LIMIT_URL} 查询模型限额失败（HTTP {status}）：{}",
                text.chars().take(180).collect::<String>()
            )));
        }
        let body: Value = serde_json::from_str(&text)
            .map_err(|e| ManagerError::System(format!("解析模型限额响应失败：{e}")))?;
        all_limits.extend(parse_rate_limit_response(&body, chunk));
    }

    Ok(json!({
        "accountId": account.id,
        "limits": all_limits,
    }))
}

/// 查询国内版 WorkBuddy 近期实际扣费记录（注意路径无 /v2 前缀）。
pub async fn fetch_request_usage(
    paths: &AppPaths,
    account_id: &str,
    start_time: Option<&str>,
    end_time: Option<&str>,
    page_num: u64,
    page_size: u64,
) -> Result<Value, ManagerError> {
    let mut account = workbuddy_store::load_account(paths, account_id)?;
    if account.parsed_domain() != WorkBuddyDomain::Domestic {
        return Err(ManagerError::System("当前仅国内版支持近期账单查询".into()));
    }

    let now = Local::now();
    let start = start_time
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            (now - ChronoDuration::days(30))
                .format("%Y-%m-%d 00:00:00")
                .to_string()
        });
    let end = end_time
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| now.format("%Y-%m-%d 23:59:59").to_string());

    let client = http_client(15)?;
    let payload = json!({
        "startTime": start,
        "endTime": end,
        "pageNum": page_num.max(1),
        "pageSize": page_size.clamp(1, 50),
    });

    let mut refreshed_once = false;
    loop {
        let resp = client
            .post(DOMESTIC_REQUEST_USAGE_URL)
            .header("Authorization", format!("Bearer {}", account.access_token))
            .header("X-Client-Platform", "workbuddy")
            .header("Content-Type", "application/json")
            .json(&payload)
            .send()
            .await
            .map_err(|e| ManagerError::System(format!("查询近期用量失败：{e}")))?;
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        if status == 401 && !refreshed_once && !account.refresh_token.is_empty() {
            refreshed_once = true;
            account = auth::refresh_account_token(paths, account_id).await?;
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(ManagerError::System(format!(
                "POST {DOMESTIC_REQUEST_USAGE_URL} 查询近期用量失败（HTTP {status}）：{}",
                text.chars().take(180).collect::<String>()
            )));
        }
        let body: Value = serde_json::from_str(&text)
            .map_err(|e| ManagerError::System(format!("解析近期用量响应失败：{e}")))?;
        return Ok(json!({
            "accountId": account.id,
            "startTime": start,
            "endTime": end,
            "pageNum": page_num.max(1),
            "pageSize": page_size.clamp(1, 50),
            "raw": body,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_models_dedups_and_moves_first_default_to_front() {
        let body = json!({
            "data": {
                "models": [
                    { "id": "", "name": "empty" },
                    { "id": "m-a", "name": "A", "credits": "x0.5" },
                    { "id": "m-b", "name": "B", "isDefault": true, "supportsImages": true },
                    { "id": "m-a", "name": "A-dup", "credits": "x9" },
                    { "id": "m-c", "name": "C", "isDefault": true, "credits": "x0.15" }
                ]
            }
        });
        let list = normalize_cloud_models(&body).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0]["id"], "m-b");
        assert_eq!(list[0]["isDefault"], true);
        assert!(list[0]["credits"].is_null());
        assert_eq!(list[1]["id"], "m-a");
        assert_eq!(list[1]["credits"], "x0.5");
        assert_eq!(list[2]["id"], "m-c");
        assert_eq!(list[2]["isDefault"], false);
    }

    #[test]
    fn rate_limit_remaining_is_100_minus_used_and_unmatched_is_null() {
        let body = json!({
            "data": {
                "models": [
                    { "model": "m-1", "percent": 38, "reset_at": "2026-12-29 00:00:00" },
                    { "model": "group", "shared_models": ["m-2"], "percent": 20, "reset_at": "r2" }
                ]
            }
        });
        let limits = parse_rate_limit_response(&body, &["m-1".into(), "m-2".into(), "m-3".into()]);
        assert_eq!(limits[0]["remainingPercent"], 62.0);
        assert_eq!(limits[1]["remainingPercent"], 80.0);
        assert!(limits[2]["remainingPercent"].is_null());
    }
}
