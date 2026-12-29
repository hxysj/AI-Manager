use crate::core::error::ManagerError;
use regex::Regex;
use std::sync::OnceLock;

pub(crate) const AGY_NOT_FOUND: &str = "AGY_NOT_FOUND";
pub(crate) const AGY_VERSION_UNSUPPORTED: &str = "AGY_VERSION_UNSUPPORTED";
pub(crate) const AGY_LOGIN_REQUIRED: &str = "AGY_LOGIN_REQUIRED";
pub(crate) const AGY_AUTH_EXPIRED: &str = "AGY_AUTH_EXPIRED";
pub(crate) const AGY_SCOPE_REQUIRED: &str = "AGY_SCOPE_REQUIRED";
pub(crate) const AGY_ACCOUNT_MISMATCH: &str = "AGY_ACCOUNT_MISMATCH";
pub(crate) const AGY_CODE_REJECTED: &str = "AGY_CODE_REJECTED";
pub(crate) const AGY_ACCESS_DENIED: &str = "AGY_ACCESS_DENIED";
pub(crate) const AGY_REGION_UNSUPPORTED: &str = "AGY_REGION_UNSUPPORTED";
pub(crate) const AGY_VERIFICATION_REQUIRED: &str = "AGY_VERIFICATION_REQUIRED";
pub(crate) const AGY_LOGIN_TIMEOUT: &str = "AGY_LOGIN_TIMEOUT";
pub(crate) const AGY_LOGIN_CANCELLED: &str = "AGY_LOGIN_CANCELLED";
pub(crate) const AGY_NETWORK_ERROR: &str = "AGY_NETWORK_ERROR";
pub(crate) const AGY_PROFILE_UNAVAILABLE: &str = "AGY_PROFILE_UNAVAILABLE";
pub(crate) const AGY_QUOTA_UNAVAILABLE: &str = "AGY_QUOTA_UNAVAILABLE";
pub(crate) const AGY_CLIENT_RUNNING: &str = "AGY_CLIENT_RUNNING";

pub(crate) fn coded(code: &str, message: impl AsRef<str>) -> ManagerError {
    ManagerError::System(format!("[{code}] {}", message.as_ref()))
}

fn strip_manager_prefix(message: &str) -> &str {
    message
        .strip_prefix("系统调用失败：")
        .or_else(|| message.strip_prefix("系统调用失败: "))
        .unwrap_or(message)
}

pub(crate) fn extract_code(message: &str) -> Option<&str> {
    let rest = strip_manager_prefix(message).strip_prefix('[')?;
    let end = rest.find(']')?;
    let candidate = &rest[..end];
    if candidate.starts_with("AGY_") && candidate.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')
    {
        Some(candidate)
    } else {
        None
    }
}

pub(crate) fn strip_code_prefix(message: &str) -> &str {
    let stripped = strip_manager_prefix(message);
    if let Some(rest) = stripped.strip_prefix('[') {
        if let Some(idx) = rest.find("] ") {
            return &rest[idx + 2..];
        }
    }
    stripped
}

pub(crate) fn sanitize_cli_error_detail(text: &str) -> Option<String> {
    static SECRET_KV_RE: OnceLock<Regex> = OnceLock::new();
    static PROXY_CRED_RE: OnceLock<Regex> = OnceLock::new();
    static OAUTH_URL_RE: OnceLock<Regex> = OnceLock::new();
    static GOOGLE_TOKEN_RE: OnceLock<Regex> = OnceLock::new();

    let secret_kv = SECRET_KV_RE.get_or_init(|| {
        Regex::new(
            r"(?i)(access_token|refresh_token|id_token|client_secret|authorization_code|code|state|token)=[^\s&'\x22)]+",
        )
        .unwrap()
    });
    let proxy_cred = PROXY_CRED_RE
        .get_or_init(|| Regex::new(r"(?i)(https?|socks5h?)://[^@\s/:]+:[^@\s]+@").unwrap());
    let oauth_url =
        OAUTH_URL_RE.get_or_init(|| Regex::new(r#"https://accounts\.google\.com/[^\s"'<>]+"#).unwrap());
    let google_token = GOOGLE_TOKEN_RE
        .get_or_init(|| Regex::new(r"\b(ya29\.[A-Za-z0-9._\-]+|1//[A-Za-z0-9._\-]+|4/[A-Za-z0-9._\-]+)").unwrap());

    let mut meaningful = Vec::new();
    let mut fallback = Vec::new();
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("open this url")
            || lower.contains("visit the following")
            || lower.contains("paste the authorization code")
            || lower.contains("enter the authorization code")
            || lower == "https://accounts.google.com/o/oauth2/auth"
        {
            continue;
        }
        if lower.starts_with("https://accounts.google.com/") && !lower.contains("error") {
            continue;
        }
        let redacted = oauth_url.replace_all(trimmed, "[oauth-url]");
        let redacted = proxy_cred.replace_all(&redacted, "$1://***@");
        let redacted = secret_kv.replace_all(&redacted, "$1=***");
        let redacted = google_token.replace_all(&redacted, "***");
        let cleaned = redacted.trim().to_string();
        if cleaned.is_empty() {
            continue;
        }
        let is_err_line = [
            "error",
            "fail",
            "denied",
            "invalid",
            "expired",
            "timeout",
            "timed out",
            "deadline",
            "dial tcp",
            "proxy",
            "eof",
            "refused",
            "reset",
            "no such host",
            "status",
            "verification",
            "verify your",
            "country",
            "region",
            "appeal",
            "unauth",
            "forbidden",
        ]
        .iter()
        .any(|kw| lower.contains(kw));
        if is_err_line {
            meaningful.push(cleaned);
        } else {
            fallback.push(cleaned);
        }
    }

    let picked = if !meaningful.is_empty() {
        let start = meaningful.len().saturating_sub(2);
        meaningful[start..].join(" | ")
    } else if !fallback.is_empty() {
        let start = fallback.len().saturating_sub(2);
        fallback[start..].join(" | ")
    } else {
        return None;
    };

    let max_bytes = 280;
    if picked.len() <= max_bytes {
        Some(picked)
    } else {
        let mut end = max_bytes;
        while end > 0 && !picked.is_char_boundary(end) {
            end -= 1;
        }
        Some(format!("{}…", &picked[..end]))
    }
}

pub(crate) fn redact_proxy_url(proxy: &str) -> String {
    let trimmed = proxy.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(mut parsed) = url::Url::parse(trimmed) {
        if !parsed.username().is_empty() || parsed.password().is_some() {
            let _ = parsed.set_username("***");
            let _ = parsed.set_password(None);
        }
        return parsed.to_string().trim_end_matches('/').to_string();
    }
    trimmed.to_string()
}

pub(crate) fn is_reauth_code(code: &str) -> bool {
    matches!(
        code,
        AGY_LOGIN_REQUIRED | AGY_AUTH_EXPIRED | AGY_SCOPE_REQUIRED
    )
}

pub(crate) fn classify_cli_auth_error(text: &str) -> Option<(&'static str, &'static str)> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("invalid authorization code")
        || lower.contains("invalid auth code")
        || lower.contains("malformed auth code")
        || lower.contains("authorization code expired")
        || lower.contains("code is invalid")
        || lower.contains("code has expired")
        || lower.contains("bad verification code")
        || lower.contains("invalid_code")
    {
        return Some((AGY_CODE_REJECTED, "授权码无效或已过期，请重新完成浏览器授权"));
    }
    if lower.contains("access_denied")
        || lower.contains("user denied")
        || lower.contains("denied access")
        || lower.contains("permission denied by user")
        || lower.contains("cancelled by user")
    {
        return Some((AGY_ACCESS_DENIED, "你已拒绝 Google 授权，请重新发起登录"));
    }
    if lower.contains("not available in your country")
        || lower.contains("not available in your region")
        || lower.contains("not available in your location")
        || lower.contains("not currently available in your location")
        || lower.contains("location is not supported")
        || lower.contains("unsupported location")
        || lower.contains("unsupported region")
        || lower.contains("unsupported country")
        || lower.contains("country is not supported")
        || lower.contains("region is not supported")
    {
        return Some((
            AGY_REGION_UNSUPPORTED,
            "当前 Google 账号所在地区不支持 Antigravity，请切换网络或账号后重试",
        ));
    }
    if lower.contains("verification required")
        || lower.contains("verify your account")
        || lower.contains("account has been suspended")
        || lower.contains("account is disabled")
        || lower.contains("appeal")
    {
        return Some((
            AGY_VERIFICATION_REQUIRED,
            "Google 账号需要额外验证或申诉，请先在浏览器完成验证后再重试",
        ));
    }
    if lower.contains("invalid_grant")
        || lower.contains("token_expired")
        || lower.contains("token has expired")
        || lower.contains("refresh_token_expired")
        || lower.contains("refresh_token_reused")
        || lower.contains("refresh_token_invalidated")
        || lower.contains("invalid_token")
        || lower.contains("unauthorized")
        || lower.contains("401")
    {
        return Some((AGY_AUTH_EXPIRED, "Google 授权已失效，请重新授权"));
    }
    if lower.contains("insufficient_scope") || lower.contains("insufficient authentication scopes")
    {
        return Some((AGY_SCOPE_REQUIRED, "授权范围不足，请重新授权"));
    }
    if lower.contains("not signed in")
        || lower.contains("not logged in")
        || lower.contains("login required")
        || lower.contains("sign in required")
        || lower.contains("please run `agy login`")
        || lower.contains("agy login")
        || lower.contains("unauthenticated")
    {
        return Some((AGY_LOGIN_REQUIRED, "请先通过 Antigravity CLI 完成登录"));
    }
    if lower.contains("dial tcp")
        || lower.contains("context deadline exceeded")
        || lower.contains("connection refused")
        || lower.contains("connection reset")
        || lower.contains("no such host")
        || lower.contains("failed to resolve")
        || lower.contains("i/o timeout")
        || lower.contains("tls handshake timeout")
        || lower.contains("proxyconnect")
        || lower.contains("network is unreachable")
        || lower.contains("unexpected eof")
        || lower.contains("timed out")
    {
        return Some((
            AGY_NETWORK_ERROR,
            "连接 Google 认证服务失败，请检查网络或代理设置后重试",
        ));
    }
    None
}
