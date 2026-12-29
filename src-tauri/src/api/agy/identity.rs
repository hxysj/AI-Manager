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
    let email_verified = value["email_verified"].as_bool().unwrap_or(false)
        || value["email_verified"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("true"));
    JwtIdentity {
        subject: non_empty("sub"),
        email: if email_verified {
            non_empty("email")
        } else {
            None
        },
        name: non_empty("name"),
        picture: non_empty("picture"),
    }
}

pub(crate) fn parse_login_status_email(output: &str) -> Option<String> {
    static SIGNED_IN_LINE_RE: OnceLock<Regex> = OnceLock::new();
    let re = SIGNED_IN_LINE_RE.get_or_init(|| {
        Regex::new(r"(?i)^\s*signed\s+in\s+as\s+([^\s()]+@[^\s()]*[^\s().])(?:\s*\([^)]*\))?\.?\s*$")
            .unwrap()
    });
    let mut matched: Option<String> = None;
    for line in output.lines() {
        let Some(caps) = re.captures(line) else {
            continue;
        };
        let Some(raw_email) = caps.get(1).map(|m| m.as_str().trim().to_ascii_lowercase()) else {
            continue;
        };
        if !is_valid_email_shape(&raw_email) {
            return None;
        }
        // 必须存在唯一的 "Signed in as <email>" 行，避免多账号或伪造输出误判。
        if matched.is_some() {
            return None;
        }
        matched = Some(raw_email);
    }
    matched
}

fn is_valid_email_shape(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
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
