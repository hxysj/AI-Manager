use super::auth;
use super::detect;
use super::identity;
use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use crate::core::workbuddy_store::{WorkBuddyAccount, WorkBuddyDomain};
use serde_json::Value;
use std::path::Path;

#[derive(Clone, Debug)]
struct ParsedLocalAuth {
    access_token: String,
    refresh_token: String,
    token_type: String,
    uid: String,
    email: String,
    auth_domain: String,
    expires_at: i64,
    refresh_expires_at: i64,
}

pub async fn import_local_auth(
    paths: &AppPaths,
    domain: WorkBuddyDomain,
    custom_path: Option<&str>,
) -> Result<WorkBuddyAccount, ManagerError> {
    let target_path = if let Some(raw) = custom_path.filter(|s| !s.trim().is_empty()) {
        std::path::PathBuf::from(raw.trim())
    } else {
        let candidates = detect::auth_file_candidates(domain);
        let picked = detect::resolve_active_auth_candidate(&candidates)
            .filter(|c| c.exists && !c.logged_out)
            .cloned()
            .ok_or_else(|| {
                ManagerError::System(format!(
                    "未检测到可用的本机 {} 登录态文件（可能未登录或已登出）",
                    match domain {
                        WorkBuddyDomain::Domestic => "WorkBuddy 国内版",
                        WorkBuddyDomain::International => "WorkBuddy AI 国际版",
                    }
                ))
            })?;
        picked.path
    };

    if !target_path.is_file() {
        return Err(ManagerError::System(format!(
            "登录态文件不存在：{}",
            target_path.display()
        )));
    }

    let content = std::fs::read_to_string(&target_path)
        .map_err(|e| ManagerError::System(format!("读取本机登录态文件失败：{e}")))?;
    let effective_content = if let Ok(value) = serde_json::from_str::<Value>(content.trim()) {
        if has_wb_encrypted_wrapper(&value) {
            let key_mat = super::wb_crypto::get_official_key(paths, domain)?;
            let (plain, _) = super::wb_crypto::decrypt_auth_document(&key_mat, &value)?;
            serde_json::to_string(&plain)
                .map_err(|e| ManagerError::System(format!("序列化解密后的登录态失败：{e}")))?
        } else {
            content
        }
    } else {
        content
    };
    let parsed = parse_local_auth_text(&effective_content, domain)?;

    auth::finalize_login_account(
        paths,
        domain,
        "",
        &parsed.access_token,
        &parsed.refresh_token,
        &parsed.token_type,
        &parsed.auth_domain,
        parsed.expires_at,
        parsed.refresh_expires_at,
        None,
    )
    .await
}

pub async fn import_manual_token(
    paths: &AppPaths,
    domain: WorkBuddyDomain,
    raw_token: &str,
    refresh_token: Option<&str>,
) -> Result<WorkBuddyAccount, ManagerError> {
    let mut parsed = parse_local_auth_text(raw_token, domain)?;
    if let Some(rt) = refresh_token.filter(|s| !s.trim().is_empty()) {
        parsed.refresh_token = rt.trim().to_string();
    }
    auth::finalize_login_account(
        paths,
        domain,
        "",
        &parsed.access_token,
        &parsed.refresh_token,
        &parsed.token_type,
        &parsed.auth_domain,
        parsed.expires_at,
        parsed.refresh_expires_at,
        None,
    )
    .await
}

fn parse_local_auth_text(text: &str, domain: WorkBuddyDomain) -> Result<ParsedLocalAuth, ManagerError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(ManagerError::System("登录态内容为空".into()));
    }

    let default_domain = match domain {
        WorkBuddyDomain::Domestic => "www.workbuddy.cn",
        WorkBuddyDomain::International => "www.workbuddy.ai",
    };

    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        if value.get("ciphertext").is_some() {
            return Err(ManagerError::System(
                "检测到加密格式的本机登录态文件，当前暂不支持直接解密该官方 wrapper 格式，请使用浏览器 OAuth 登录或手动输入 token。".into(),
            ));
        }
        let auth_node = value.get("auth").unwrap_or(&value);
        let account_node = value.get("account").unwrap_or(&value);
        if is_wb_encrypted_field(auth_node.get("accessToken"))
            || is_wb_encrypted_field(auth_node.get("refreshToken"))
            || is_wb_encrypted_field(value.get("accessToken"))
        {
            return Err(ManagerError::System(
                "检测到本机登录态使用新版 WorkBuddy 字段级加密（$wbEncrypted），暂无法直接解密读取 Token，请改用「浏览器 OAuth」或「手动 Token」添加账号。".into(),
            ));
        }
        let access_token = identity::extract_str(auth_node, &["accessToken", "access_token", "token"]);
        if access_token.is_empty() {
            return Err(ManagerError::System("JSON 登录态缺少 accessToken".into()));
        }
        let refresh_token = identity::extract_str(auth_node, &["refreshToken", "refresh_token"]);
        let token_type = identity::extract_str(auth_node, &["tokenType", "token_type"]);
        let mut uid = identity::extract_str(account_node, &["uid", "userId", "user_id", "sub"]);
        let mut email = identity::extract_str(account_node, &["email"]);
        let auth_domain = identity::extract_str(auth_node, &["domain"]);
        let expires_at = auth_node
            .get("expiresAt")
            .and_then(Value::as_i64)
            .map(auth::normalize_epoch_ms)
            .unwrap_or(0);
        let refresh_expires_at = auth_node
            .get("refreshExpiresAt")
            .and_then(Value::as_i64)
            .map(auth::normalize_epoch_ms)
            .unwrap_or(0);

        if let Some(jwt) = identity::decode_jwt_payload(&access_token) {
            if uid.is_empty() {
                uid = identity::extract_str(&jwt, &["sub", "uid", "userId"]);
            }
            if email.is_empty() {
                email = identity::extract_str(&jwt, &["email"]);
            }
        }

        return Ok(ParsedLocalAuth {
            access_token,
            refresh_token,
            token_type: if token_type.is_empty() {
                "Bearer".into()
            } else {
                token_type
            },
            uid,
            email,
            auth_domain: if auth_domain.is_empty() {
                default_domain.into()
            } else {
                auth_domain
            },
            expires_at,
            refresh_expires_at,
        });
    }

    // 支持 uid+token 或纯 token / JWT。
    let (uid, access_token) = if let Some((left, right)) = trimmed.split_once('+') {
        if !left.trim().is_empty() && !right.trim().is_empty() && !left.contains('.') {
            (left.trim().to_string(), right.trim().to_string())
        } else {
            (String::new(), trimmed.to_string())
        }
    } else {
        (String::new(), trimmed.to_string())
    };

    let mut final_uid = uid;
    let mut email = String::new();
    let mut expires_at = 0;
    if let Some(jwt) = identity::decode_jwt_payload(&access_token) {
        if final_uid.is_empty() {
            final_uid = identity::extract_str(&jwt, &["sub", "uid", "userId"]);
        }
        email = identity::extract_str(&jwt, &["email"]);
        if let Some(exp) = jwt.get("exp").and_then(Value::as_i64) {
            expires_at = auth::normalize_epoch_ms(exp);
        }
    }

    Ok(ParsedLocalAuth {
        access_token,
        refresh_token: String::new(),
        token_type: "Bearer".into(),
        uid: final_uid,
        email,
        auth_domain: default_domain.into(),
        expires_at,
        refresh_expires_at: 0,
    })
}

fn has_wb_encrypted_wrapper(value: &Value) -> bool {
    if super::wb_crypto::is_standard_wb_wrapper(value)
        || super::wb_crypto::is_asymmetric_wb_wrapper(value)
    {
        return true;
    }
    match value {
        Value::Object(map) => map.values().any(has_wb_encrypted_wrapper),
        Value::Array(arr) => arr.iter().any(has_wb_encrypted_wrapper),
        _ => false,
    }
}

fn is_wb_encrypted_field(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_object)
        .is_some_and(|obj| obj.contains_key("$wbEncrypted") && obj.contains_key("envelope"))
}

pub fn _assert_path_exists(p: &Path) -> bool {
    p.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};

    #[test]
    fn parses_uid_plus_token_and_jwt_sub() {
        let p1 = parse_local_auth_text("u1001+abc.def", WorkBuddyDomain::Domestic).unwrap();
        assert_eq!(p1.uid, "u1001");
        assert_eq!(p1.access_token, "abc.def");

        let payload = URL_SAFE_NO_PAD.encode(r#"{"sub":"u2002","email":"test@x.com","exp":1800000000}"#);
        let jwt = format!("h.{payload}.s");
        let p2 = parse_local_auth_text(&jwt, WorkBuddyDomain::Domestic).unwrap();
        assert_eq!(p2.uid, "u2002");
        assert_eq!(p2.email, "test@x.com");
        assert_eq!(p2.expires_at, 1_800_000_000_000);
    }

    #[test]
    fn rejects_unknown_encrypted_wrapper_safely() {
        let err = parse_local_auth_text(
            r#"{"version":1,"ciphertext":"abc","nonce":"xyz"}"#,
            WorkBuddyDomain::Domestic,
        )
        .unwrap_err();
        assert!(err.to_string().contains("加密格式"));
    }

    #[test]
    fn detects_wb_encrypted_field_format_clearly() {
        let sample = r#"{
            "auth": {
                "accessToken": { "$wbEncrypted": 1, "envelope": "eyJzdWl0ZSI6MX0=" },
                "refreshToken": { "$wbEncrypted": 1, "envelope": "eyJzdWl0ZSI6MX0=" }
            },
            "account": { "uid": "u1" }
        }"#;
        let err = parse_local_auth_text(sample, WorkBuddyDomain::Domestic).unwrap_err();
        assert!(err.to_string().contains("$wbEncrypted"));
    }
}
