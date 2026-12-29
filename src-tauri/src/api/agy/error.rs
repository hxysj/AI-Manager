use crate::core::error::ManagerError;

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

pub(crate) fn extract_code(message: &str) -> Option<&str> {
    let rest = message.strip_prefix('[')?;
    let end = rest.find(']')?;
    let candidate = &rest[..end];
    if candidate.starts_with("AGY_") && candidate.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')
    {
        Some(candidate)
    } else {
        None
    }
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
