use super::{
    cli::configure_background_command,
    error::{
        classify_cli_auth_error, coded, AGY_NETWORK_ERROR, AGY_QUOTA_UNAVAILABLE,
    },
    profile::{format_cli_token_payload, AuthMode, IsolatedProfile},
};
use crate::core::error::ManagerError;
use serde_json::{json, Value};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::process::Command;

const QUOTA_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) struct CliQuotaResult {
    pub(crate) quota_groups: Vec<Value>,
    pub(crate) plan: Option<String>,
    pub(crate) refreshed_tokens: Option<Value>,
}

pub(crate) async fn fetch_quota_with_cli(
    cli_path: &Path,
    proxy_url: &str,
    tokens: &Value,
    mode: AuthMode,
) -> Result<CliQuotaResult, ManagerError> {
    let profile = IsolatedProfile::create()?;
    let payload = format_cli_token_payload(tokens);
    let token_path = profile.write_token_file(mode, &payload)?;
    let initial_bytes = std::fs::read(&token_path).ok();

    let mut command = Command::new(cli_path);
    command
        .args(["usage", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    profile.apply_env(&mut command, mode, proxy_url);
    configure_background_command(&mut command);

    let output = tokio::time::timeout(QUOTA_TIMEOUT, command.output())
        .await
        .map_err(|_| coded(AGY_NETWORK_ERROR, "查询 Antigravity CLI 额度超时，请检查网络代理"))?
        .map_err(|error| {
            coded(
                AGY_QUOTA_UNAVAILABLE,
                format!("无法执行 agy usage --json：{error}"),
            )
        })?;

    let refreshed_tokens = profile
        .read_normalized_token(mode)
        .ok()
        .flatten()
        .and_then(|(found_mode, candidate)| {
            if found_mode != mode {
                return None;
            }
            let changed = std::fs::read(profile.token_path(found_mode))
                .ok()
                .zip(initial_bytes.as_ref())
                .map(|(after, before)| &after != before)
                .unwrap_or(false);
            if changed && !candidate["access_token"].as_str().unwrap_or("").is_empty() {
                Some(candidate)
            } else {
                None
            }
        });

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        let combined = format!("{stdout}\n{stderr}");
        if let Some((code, msg)) = classify_cli_auth_error(&combined) {
            return Err(coded(code, msg));
        }
        return Err(coded(
            AGY_QUOTA_UNAVAILABLE,
            "Antigravity CLI 额度查询失败，请稍后重试",
        ));
    }

    let raw = parse_json_from_output(&stdout)
        .ok_or_else(|| coded(AGY_QUOTA_UNAVAILABLE, "Antigravity CLI 返回的额度数据不是有效 JSON"))?;
    let quota_groups = parse_usage_groups(&raw);
    let plan = raw["plan"]
        .as_str()
        .or_else(|| raw["tier"].as_str())
        .or_else(|| raw["subscription"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    Ok(CliQuotaResult {
        quota_groups,
        plan,
        refreshed_tokens,
    })
}

fn parse_json_from_output(stdout: &str) -> Option<Value> {
    let trimmed = stdout.trim();
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        return Some(value);
    }
    let start = trimmed.find('{').or_else(|| trimmed.find('['))?;
    let end = trimmed.rfind('}').or_else(|| trimmed.rfind(']'))?;
    if end < start {
        return None;
    }
    serde_json::from_str::<Value>(&trimmed[start..=end]).ok()
}

/// 将 agy usage --json 多种常见结构归一化为 Monkey Thief 现有的 quotaGroups 结构。
pub(crate) fn parse_usage_groups(raw: &Value) -> Vec<Value> {
    let groups_source = raw
        .get("groups")
        .and_then(Value::as_array)
        .or_else(|| raw.get("quotaGroups").and_then(Value::as_array))
        .or_else(|| raw.get("data").and_then(|d| d.get("groups")).and_then(Value::as_array))
        .or_else(|| raw.as_array());

    if let Some(groups) = groups_source {
        let mut parsed = Vec::new();
        for (index, group) in groups.iter().enumerate() {
            if let Some(buckets) = group.get("buckets").and_then(Value::as_array) {
                let normalized_buckets: Vec<Value> = buckets
                    .iter()
                    .enumerate()
                    .filter_map(|(b_idx, bucket)| normalize_bucket(bucket, b_idx))
                    .collect();
                if !normalized_buckets.is_empty() {
                    let display_name = group["displayName"]
                        .as_str()
                        .or_else(|| group["name"].as_str())
                        .or_else(|| group["id"].as_str())
                        .unwrap_or("共享额度");
                    parsed.push(json!({
                        "displayName": display_name,
                        "buckets": normalized_buckets,
                    }));
                }
            } else if let Some(bucket) = normalize_bucket(group, index) {
                let display_name = group["displayName"]
                    .as_str()
                    .or_else(|| group["name"].as_str())
                    .or_else(|| group["group"].as_str())
                    .unwrap_or("共享额度");
                parsed.push(json!({
                    "displayName": display_name,
                    "buckets": [bucket],
                }));
            }
        }
        return parsed;
    }

    if let Some(buckets) = raw.get("buckets").and_then(Value::as_array) {
        let normalized_buckets: Vec<Value> = buckets
            .iter()
            .enumerate()
            .filter_map(|(b_idx, bucket)| normalize_bucket(bucket, b_idx))
            .collect();
        if !normalized_buckets.is_empty() {
            return vec![json!({
                "displayName": raw["displayName"].as_str().or_else(|| raw["name"].as_str()).unwrap_or("共享额度"),
                "buckets": normalized_buckets,
            })];
        }
    }

    Vec::new()
}

fn normalize_bucket(bucket: &Value, index: usize) -> Option<Value> {
    let remaining_fraction = bucket["remainingFraction"]
        .as_f64()
        .or_else(|| bucket["remaining_fraction"].as_f64())
        .or_else(|| {
            bucket["remainingPercent"]
                .as_f64()
                .or_else(|| bucket["remaining_percent"].as_f64())
                .or_else(|| bucket["remaining"].as_f64())
                .map(|value| if value > 1.0 { value / 100.0 } else { value })
        })
        .map(|v| v.clamp(0.0, 1.0));

    let reset_time = bucket["resetTime"]
        .as_str()
        .or_else(|| bucket["reset_time"].as_str())
        .or_else(|| bucket["resetAt"].as_str())
        .or_else(|| bucket["reset_at"].as_str())
        .map(|s| json!(s))
        .unwrap_or(Value::Null);

    let window = bucket["window"]
        .as_str()
        .or_else(|| bucket["period"].as_str())
        .unwrap_or("");
    let display_name = bucket["displayName"]
        .as_str()
        .or_else(|| bucket["name"].as_str())
        .or_else(|| bucket["label"].as_str())
        .unwrap_or(if window.is_empty() { "额度" } else { window });
    let bucket_id = bucket["bucketId"]
        .as_str()
        .or_else(|| bucket["bucket_id"].as_str())
        .or_else(|| bucket["id"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("bucket-{index}"));

    if remaining_fraction.is_none() && reset_time.is_null() {
        return None;
    }
    Some(json!({
        "bucketId": bucket_id,
        "displayName": display_name,
        "window": window,
        "remainingFraction": remaining_fraction,
        "resetTime": reset_time,
    }))
}
