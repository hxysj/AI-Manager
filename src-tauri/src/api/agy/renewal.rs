use super::{
    cli::configure_background_command,
    error::{
        classify_cli_auth_error, coded, AGY_ACCOUNT_MISMATCH, AGY_AUTH_EXPIRED,
        AGY_LOGIN_REQUIRED, AGY_NETWORK_ERROR,
    },
    identity::decode_id_token,
    profile::{AuthMode, IsolatedProfile},
};
use crate::core::error::ManagerError;
use serde_json::Value;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::process::Command;

const RENEWAL_TIMEOUT: Duration = Duration::from_secs(30);
const TOKEN_POLL_ATTEMPTS: usize = 6;
const TOKEN_POLL_INTERVAL: Duration = Duration::from_millis(200);

pub(crate) async fn renew_with_cli(
    cli_path: &Path,
    proxy_url: &str,
    tokens: &Value,
    expected_email: Option<&str>,
    mode: AuthMode,
) -> Result<Value, ManagerError> {
    let refresh_token = tokens["refresh_token"].as_str().unwrap_or("").trim();
    if refresh_token.is_empty() {
        return Err(coded(
            AGY_LOGIN_REQUIRED,
            "缺少 refresh_token，请通过 Antigravity CLI 重新授权",
        ));
    }
    let profile = IsolatedProfile::create()?;
    let id_token = tokens["id_token"].as_str().filter(|s| !s.is_empty());
    let token_path = profile.seed_refresh_token(mode, refresh_token, id_token)?;
    let seeded_bytes = std::fs::read(&token_path).ok();

    let mut command = Command::new(cli_path);
    command
        .args(["usage", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    profile.apply_env(&mut command, mode, proxy_url);
    configure_background_command(&mut command);

    let output = tokio::time::timeout(RENEWAL_TIMEOUT, command.output())
        .await
        .map_err(|_| coded(AGY_NETWORK_ERROR, "Antigravity CLI 凭据续期超时，请检查网络代理"))?
        .map_err(|error| {
            coded(
                AGY_NETWORK_ERROR,
                format!("无法启动 Antigravity CLI 续期：{error}"),
            )
        })?;

    let mut renewed = None;
    for attempt in 0..TOKEN_POLL_ATTEMPTS {
        if let Ok(Some((found_mode, candidate))) = profile.read_normalized_token(mode) {
            let changed = std::fs::read(profile.token_path(found_mode))
                .ok()
                .zip(seeded_bytes.as_ref())
                .map(|(after, before)| &after != before)
                .unwrap_or(true);
            if changed && !candidate["access_token"].as_str().unwrap_or("").is_empty() {
                renewed = Some((found_mode, candidate));
                break;
            }
        }
        if attempt + 1 < TOKEN_POLL_ATTEMPTS {
            tokio::time::sleep(TOKEN_POLL_INTERVAL).await;
        }
    }

    if let Some((found_mode, candidate)) = renewed {
        return merge_renewal(tokens, &candidate, expected_email, mode, found_mode);
    }

    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if let Some((code, msg)) = classify_cli_auth_error(&combined) {
        return Err(coded(code, msg));
    }
    if !output.status.success() {
        return Err(coded(
            AGY_AUTH_EXPIRED,
            "Antigravity CLI 未能续期凭据，请检查网络代理或重新授权",
        ));
    }
    Err(coded(
        AGY_AUTH_EXPIRED,
        "Antigravity CLI 未写入新的访问凭据，请重新授权",
    ))
}

pub(crate) fn merge_renewal(
    previous: &Value,
    renewed: &Value,
    expected_email: Option<&str>,
    expected_mode: AuthMode,
    found_mode: AuthMode,
) -> Result<Value, ManagerError> {
    if found_mode != expected_mode {
        return Err(coded(
            AGY_AUTH_EXPIRED,
            "续期产生的认证类型与原账号不一致，请重新授权",
        ));
    }
    let access_token = renewed["access_token"].as_str().unwrap_or("").trim();
    if access_token.is_empty() {
        return Err(coded(
            AGY_AUTH_EXPIRED,
            "续期后的 access_token 为空，请重新授权",
        ));
    }
    let now = chrono::Utc::now().timestamp();
    let new_expiry = renewed["expires_at"].as_i64().unwrap_or(0);
    if new_expiry <= now {
        return Err(coded(
            AGY_AUTH_EXPIRED,
            "续期后的凭据已过期，请重新授权",
        ));
    }
    let old_expiry = previous["expires_at"].as_i64().unwrap_or(0);
    if old_expiry > now && new_expiry < old_expiry {
        return Err(coded(
            AGY_AUTH_EXPIRED,
            "续期返回的过期时间早于当前凭据，已拒绝覆盖",
        ));
    }

    let previous_id = previous["id_token"].as_str().map(decode_id_token);
    let renewed_id = renewed["id_token"].as_str().map(decode_id_token);
    let target_email = expected_email
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_ascii_lowercase())
        .or_else(|| {
            previous_id
                .as_ref()
                .and_then(|id| id.email.as_deref())
                .map(|s| s.to_ascii_lowercase())
        });
    if let (Some(target), Some(actual)) = (
        target_email.as_deref(),
        renewed_id
            .as_ref()
            .and_then(|id| id.email.as_deref())
            .map(|s| s.to_ascii_lowercase()),
    ) {
        if target != actual {
            return Err(coded(
                AGY_ACCOUNT_MISMATCH,
                "续期返回的账号邮箱与原账号不一致，已拒绝覆盖",
            ));
        }
    }

    let mut merged = previous.clone();
    merged["access_token"] = serde_json::json!(access_token);
    merged["expires_at"] = serde_json::json!(new_expiry);
    if let Some(refresh) = renewed["refresh_token"].as_str().filter(|s| !s.is_empty()) {
        merged["refresh_token"] = serde_json::json!(refresh);
    }
    if let Some(id_token) = renewed["id_token"].as_str().filter(|s| !s.is_empty()) {
        merged["id_token"] = serde_json::json!(id_token);
    }
    if let Some(scope) = renewed["scope"].as_str().filter(|s| !s.is_empty()) {
        merged["scope"] = serde_json::json!(scope);
    }
    if let Some(token_type) = renewed["token_type"].as_str().filter(|s| !s.is_empty()) {
        merged["token_type"] = serde_json::json!(token_type);
    }
    Ok(merged)
}
