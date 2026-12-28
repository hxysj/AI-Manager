use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde_json::{json, Value};

#[derive(Clone, Debug, Default)]
pub struct AccountIdentity {
    pub uid: String,
    pub email: String,
    pub nickname: String,
    pub enterprise_id: String,
    pub enterprise_name: String,
    pub raw_account: Value,
    pub raw_accounts: Vec<Value>,
    pub raw_all_accounts: Vec<Value>,
}

/// 从 JWT 中安全提取 payload（不验证签名，仅用于识别 sub / email / exp）。
pub fn decode_jwt_payload(token: &str) -> Option<Value> {
    let parts: Vec<&str> = token.trim().split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let decoded = URL_SAFE_NO_PAD.decode(parts[1]).ok()?;
    serde_json::from_slice(&decoded).ok()
}

pub fn extract_str(value: &Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(s) = value.get(*key).and_then(Value::as_str) {
            let t = s.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    String::new()
}

/// 从 /v2/plugin/accounts 响应提取账号列表，并优先选择 lastLogin == true 的条目。
pub fn parse_accounts_response(payload: &Value) -> AccountIdentity {
    let list_val = payload
        .pointer("/data/accounts")
        .or_else(|| payload.pointer("/data/allAccounts"))
        .or_else(|| payload.get("data").filter(|v| v.is_array()))
        .or_else(|| payload.get("accounts").filter(|v| v.is_array()))
        .or_else(|| payload.is_array().then_some(payload));

    let all_accounts: Vec<Value> = list_val
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let enabled_accounts: Vec<Value> = all_accounts
        .iter()
        .filter(|item| item.get("enabled").and_then(Value::as_bool).unwrap_or(true))
        .cloned()
        .collect();

    let chosen = all_accounts
        .iter()
        .find(|item| item.get("lastLogin").and_then(Value::as_bool) == Some(true))
        .or_else(|| all_accounts.first())
        .or_else(|| payload.pointer("/data/account"))
        .or_else(|| payload.get("data").filter(|v| v.is_object()))
        .cloned()
        .unwrap_or_else(|| json!({}));

    AccountIdentity {
        uid: extract_str(&chosen, &["uid", "userId", "user_id", "id", "sub"]),
        email: extract_str(&chosen, &["email", "userEmail", "mail"]),
        nickname: extract_str(&chosen, &["nickname", "nickName", "name", "displayName", "username"]),
        enterprise_id: extract_str(&chosen, &["enterpriseId", "enterprise_id", "tenantId", "orgId"]),
        enterprise_name: extract_str(
            &chosen,
            &["enterpriseName", "enterprise_name", "tenantName", "orgName"],
        ),
        raw_account: chosen,
        raw_accounts: if enabled_accounts.is_empty() {
            all_accounts.clone()
        } else {
            enabled_accounts
        },
        raw_all_accounts: all_accounts,
    }
}

pub fn build_auth_session(
    access_token: &str,
    refresh_token: &str,
    token_type: &str,
    domain: &str,
    expires_at: i64,
    refresh_expires_at: i64,
    identity: &AccountIdentity,
) -> Value {
    let mut account_obj = if identity.raw_account.is_object() {
        identity.raw_account.clone()
    } else {
        json!({})
    };
    if let Some(map) = account_obj.as_object_mut() {
        if !identity.uid.is_empty() {
            map.insert("uid".into(), json!(identity.uid));
        }
        if !identity.email.is_empty() {
            map.insert("email".into(), json!(identity.email));
        }
        if !identity.nickname.is_empty() {
            map.insert("nickname".into(), json!(identity.nickname));
        }
        if !identity.enterprise_id.is_empty() {
            map.insert("enterpriseId".into(), json!(identity.enterprise_id));
        }
        if !identity.enterprise_name.is_empty() {
            map.insert("enterpriseName".into(), json!(identity.enterprise_name));
        }
    }

    let accounts = if identity.raw_accounts.is_empty() && !identity.uid.is_empty() {
        vec![account_obj.clone()]
    } else {
        identity.raw_accounts.clone()
    };
    let all_accounts = if identity.raw_all_accounts.is_empty() {
        accounts.clone()
    } else {
        identity.raw_all_accounts.clone()
    };

    json!({
        "auth": {
            "accessToken": access_token,
            "refreshToken": refresh_token,
            "tokenType": if token_type.is_empty() { "Bearer" } else { token_type },
            "domain": domain,
            "expiresAt": expires_at,
            "refreshExpiresAt": refresh_expires_at,
        },
        "account": account_obj,
        "accounts": accounts,
        "allAccounts": all_accounts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_last_login_account() {
        let resp = json!({
            "code": 0,
            "data": {
                "accounts": [
                    { "uid": "u1", "email": "first@example.com", "lastLogin": false },
                    { "uid": "u2", "email": "second@example.com", "enterpriseId": "e9", "lastLogin": true }
                ]
            }
        });
        let id = parse_accounts_response(&resp);
        assert_eq!(id.uid, "u2");
        assert_eq!(id.email, "second@example.com");
        assert_eq!(id.enterprise_id, "e9");
        assert_eq!(id.raw_all_accounts.len(), 2);
    }

    #[test]
    fn decodes_jwt_payload_sub() {
        let payload = URL_SAFE_NO_PAD.encode(r#"{"sub":"jwt-user-42","email":"j@example.com"}"#);
        let token = format!("aaa.{payload}.ccc");
        let parsed = decode_jwt_payload(&token).unwrap();
        assert_eq!(parsed["sub"], "jwt-user-42");
        assert_eq!(parsed["email"], "j@example.com");
    }
}
