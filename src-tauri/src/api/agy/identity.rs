use super::{
    cli::configure_background_command,
    error::{classify_cli_auth_error, coded, AGY_ACCOUNT_MISMATCH, AGY_LOGIN_REQUIRED},
    profile::{AuthMode, IsolatedProfile},
};
use crate::core::error::ManagerError;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use regex::Regex;
use serde_json::Value;
use std::{path::Path, process::Stdio, sync::OnceLock, time::Duration};
use tokio::process::Command;

const STATUS_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Clone, Debug, Default)]
pub(crate) struct JwtIdentity {
    pub(crate) subject: Option<String>,
    pub(crate) email: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) picture: Option<String>,
}

pub(crate) fn decode_id_token(id_token: &str) -> JwtIdentity {
    let mut parts = id_token.split('.');
    let _header = parts.next();
    let Some(payload) = parts.next() else {
        return JwtIdentity::default();
    };
    let Ok(bytes) = URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')) else {
        return JwtIdentity::default();
    };
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return JwtIdentity::default();
    };
    let non_empty = |key: &str| {
        value[key]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    JwtIdentity {
        subject: non_empty("sub"),
        email: non_empty("email"),
        name: non_empty("name"),
        picture: non_empty("picture"),
    }
}

pub(crate) fn parse_login_status_email(output: &str) -> Option<String> {
    static SIGNED_IN_RE: OnceLock<Regex> = OnceLock::new();
    let re = SIGNED_IN_RE
        .get_or_init(|| Regex::new(r"(?i)signed\s+in\s+as\s+([^\s()]+@[^\s()]+)").unwrap());
    if let Some(caps) = re.captures(output) {
        return caps.get(1).map(|m| m.as_str().trim().to_ascii_lowercase());
    }
    static EMAIL_RE: OnceLock<Regex> = OnceLock::new();
    let email_re =
        EMAIL_RE.get_or_init(|| Regex::new(r"(?i)([a-z0-9._%+\-]+@[a-z0-9.\-]+\.[a-z]{2,})").unwrap());
    if output.to_ascii_lowercase().contains("signed in")
        || output.to_ascii_lowercase().contains("logged in")
    {
        return email_re
            .captures(output)
            .and_then(|caps| caps.get(1))
            .map(|m| m.as_str().trim().to_ascii_lowercase());
    }
    None
}

pub(crate) async fn check_login_status(
    cli_path: &Path,
    profile: &IsolatedProfile,
    mode: AuthMode,
    proxy_url: &str,
) -> Result<String, ManagerError> {
    let mut command = Command::new(cli_path);
    command
        .args(["login", "--status"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    profile.apply_env(&mut command, mode, proxy_url);
    configure_background_command(&mut command);

    let output = tokio::time::timeout(STATUS_TIMEOUT, command.output())
        .await
        .map_err(|_| coded(AGY_LOGIN_REQUIRED, "检查 Antigravity CLI 登录状态超时"))?
        .map_err(|error| coded(AGY_LOGIN_REQUIRED, format!("无法执行 agy login --status：{error}")))?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if !output.status.success() {
        if let Some((code, msg)) = classify_cli_auth_error(&combined) {
            return Err(coded(code, msg));
        }
        return Err(coded(AGY_LOGIN_REQUIRED, "Antigravity CLI 当前未登录"));
    }
    parse_login_status_email(&combined)
        .ok_or_else(|| coded(AGY_LOGIN_REQUIRED, "无法从 agy login --status 确认当前登录账号"))
}

pub(crate) fn verify_identity_match(
    status_email: Option<&str>,
    jwt_email: Option<&str>,
    expected_email: Option<&str>,
) -> Result<(), ManagerError> {
    let norm = |s: Option<&str>| {
        s.map(|v| v.trim().to_ascii_lowercase())
            .filter(|v| !v.is_empty())
    };
    let status = norm(status_email);
    let jwt = norm(jwt_email);
    let expected = norm(expected_email);

    if let (Some(status), Some(jwt)) = (&status, &jwt) {
        if status != jwt {
            return Err(coded(
                AGY_ACCOUNT_MISMATCH,
                "CLI 登录状态中的邮箱与凭据身份不一致，已中止操作",
            ));
        }
    }
    let actual = jwt.or(status);
    if let (Some(expected), Some(actual)) = (&expected, &actual) {
        if expected != actual {
            return Err(coded(
                AGY_ACCOUNT_MISMATCH,
                "登录账号与目标 Google 账号不一致，已拒绝覆盖原有账号",
            ));
        }
    }
    Ok(())
}
