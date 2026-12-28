use crate::core::error::ManagerError;
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub const ENVELOPE_VERSION: u32 = 1;
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncryptedEnvelope {
    pub kind: String,
    pub version: u32,
    pub nonce: String,
    pub ciphertext: String,
    pub encrypted_at: i64,
}

impl EncryptedEnvelope {
    pub fn is_envelope_value(value: &Value) -> bool {
        value.is_object()
            && value.get("ciphertext").and_then(Value::as_str).is_some()
            && value.get("nonce").and_then(Value::as_str).is_some()
            && value.get("version").and_then(Value::as_u64).is_some()
    }
}

pub fn has_existing_account_files(dirs: &[&Path]) -> bool {
    for dir in dirs {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("json") && path.is_file() {
                    return true;
                }
            }
        }
    }
    false
}

/// 加载或安全初始化 WorkBuddy 随机 32B 主密钥。
/// 若已存在账号文件但密钥缺失或无法解密，必须硬报错拒绝重新生成密钥，避免历史账号永久不可解密。
pub fn load_or_create_master_key(
    key_path: &Path,
    account_dirs: &[&Path],
) -> Result<[u8; KEY_LEN], ManagerError> {
    if key_path.exists() {
        return read_master_key(key_path);
    }
    if has_existing_account_files(account_dirs) {
        return Err(ManagerError::System(
            "WORKBUDDY_KEY_MISSING: 检测到已存在 WorkBuddy 账号文件，但加密主密钥缺失，已拒绝自动生成新密钥以防止原账号无法解密。请恢复 workbuddy_key.bin。".into(),
        ));
    }
    let mut key = [0u8; KEY_LEN];
    getrandom::getrandom(&mut key)
        .map_err(|error| ManagerError::System(format!("生成 WorkBuddy 主密钥失败：{error}")))?;
    write_master_key(key_path, &key)?;
    Ok(key)
}

pub fn read_existing_master_key(key_path: &Path) -> Result<[u8; KEY_LEN], ManagerError> {
    if !key_path.exists() {
        return Err(ManagerError::System(
            "WORKBUDDY_KEY_MISSING: WorkBuddy 加密主密钥文件不存在。".into(),
        ));
    }
    read_master_key(key_path)
}

fn read_master_key(key_path: &Path) -> Result<[u8; KEY_LEN], ManagerError> {
    let raw = std::fs::read(key_path).map_err(|error| {
        ManagerError::System(format!("WORKBUDDY_KEY_UNREADABLE: 读取主密钥失败：{error}"))
    })?;
    let plain = unprotect_key_bytes(&raw)?;
    if plain.len() != KEY_LEN {
        return Err(ManagerError::System(
            "WORKBUDDY_KEY_INVALID: 主密钥长度无效，已拒绝覆盖原文件。".into(),
        ));
    }
    let mut key = [0u8; KEY_LEN];
    key.copy_from_slice(&plain);
    Ok(key)
}

fn write_master_key(key_path: &Path, key: &[u8; KEY_LEN]) -> Result<(), ManagerError> {
    if let Some(parent) = key_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let protected = protect_key_bytes(key)?;
    let tmp = key_path.with_extension("bin.tmp");
    std::fs::write(&tmp, &protected)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, key_path)?;
    Ok(())
}

#[cfg(windows)]
fn protect_key_bytes(plain: &[u8]) -> Result<Vec<u8>, ManagerError> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: plain.len() as u32,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pbData.is_null() {
        return Err(ManagerError::System(
            "WORKBUDDY_KEY_PROTECT_FAILED: Windows DPAPI 加密主密钥失败".into(),
        ));
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let mut out = Vec::with_capacity(4 + slice.len());
    out.extend_from_slice(b"DP01");
    out.extend_from_slice(slice);
    unsafe {
        LocalFree(output.pbData as _);
    }
    Ok(out)
}

#[cfg(windows)]
fn unprotect_key_bytes(raw: &[u8]) -> Result<Vec<u8>, ManagerError> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    if raw.len() == KEY_LEN {
        return Ok(raw.to_vec());
    }
    let data = raw.strip_prefix(b"DP01").ok_or_else(|| {
        ManagerError::System("WORKBUDDY_KEY_INVALID: 未知的主密钥封装格式".into())
    })?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pbData.is_null() {
        return Err(ManagerError::System(
            "WORKBUDDY_KEY_DECRYPT_FAILED: Windows DPAPI 解密主密钥失败，请确认使用同一系统账户".into(),
        ));
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let out = slice.to_vec();
    unsafe {
        LocalFree(output.pbData as _);
    }
    Ok(out)
}

#[cfg(not(windows))]
fn protect_key_bytes(plain: &[u8]) -> Result<Vec<u8>, ManagerError> {
    Ok(plain.to_vec())
}

#[cfg(not(windows))]
fn unprotect_key_bytes(raw: &[u8]) -> Result<Vec<u8>, ManagerError> {
    Ok(raw.to_vec())
}

pub fn encrypt_json_envelope(
    key: &[u8; KEY_LEN],
    kind: &str,
    value: &Value,
) -> Result<EncryptedEnvelope, ManagerError> {
    let plaintext = serde_json::to_vec(value)
        .map_err(|error| ManagerError::System(format!("序列化账号数据失败：{error}")))?;
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|error| ManagerError::System(format!("初始化 AES-256-GCM 失败：{error}")))?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    getrandom::getrandom(&mut nonce_bytes)
        .map_err(|error| ManagerError::System(format!("生成随机 nonce 失败：{error}")))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_slice())
        .map_err(|error| ManagerError::System(format!("加密账号数据失败：{error:?}")))?;
    Ok(EncryptedEnvelope {
        kind: kind.to_string(),
        version: ENVELOPE_VERSION,
        nonce: STANDARD.encode(nonce_bytes),
        ciphertext: STANDARD.encode(ciphertext),
        encrypted_at: chrono::Utc::now().timestamp_millis(),
    })
}

pub fn decrypt_json_envelope(
    key: &[u8; KEY_LEN],
    envelope: &EncryptedEnvelope,
) -> Result<Value, ManagerError> {
    if envelope.version != ENVELOPE_VERSION {
        return Err(ManagerError::System(format!(
            "不支持的账号加密版本：{}",
            envelope.version
        )));
    }
    let nonce_bytes = STANDARD
        .decode(&envelope.nonce)
        .map_err(|error| ManagerError::System(format!("解析 nonce 失败：{error}")))?;
    if nonce_bytes.len() != NONCE_LEN {
        return Err(ManagerError::System("账号密文 nonce 长度无效".into()));
    }
    let ciphertext = STANDARD
        .decode(&envelope.ciphertext)
        .map_err(|error| ManagerError::System(format!("解析账号密文失败：{error}")))?;
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|error| ManagerError::System(format!("初始化 AES-256-GCM 失败：{error}")))?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_slice())
        .map_err(|_| {
            ManagerError::System(
                "WORKBUDDY_DECRYPT_FAILED: 解密账号文件失败，密钥不匹配或文件已损坏".into(),
            )
        })?;
    serde_json::from_slice(&plaintext)
        .map_err(|error| ManagerError::System(format!("解析解密后的账号 JSON 失败：{error}")))
}

/// 读取账号 JSON 文件：支持加密 envelope 和旧版明文 JSON；返回 `(value, was_plaintext)`。
/// 读取或解密失败时绝不覆盖原文件。
pub fn read_account_json(
    key_path: &Path,
    account_path: &Path,
) -> Result<(Value, bool), ManagerError> {
    let text = std::fs::read_to_string(account_path).map_err(|error| {
        ManagerError::System(format!("读取账号文件失败（{}）：{error}", account_path.display()))
    })?;
    let value: Value = serde_json::from_str(&text).map_err(|error| {
        ManagerError::System(format!("解析账号文件失败（{}）：{error}", account_path.display()))
    })?;
    if EncryptedEnvelope::is_envelope_value(&value) {
        let envelope: EncryptedEnvelope = serde_json::from_value(value).map_err(|error| {
            ManagerError::System(format!("解析加密 envelope 失败：{error}"))
        })?;
        let key = read_existing_master_key(key_path)?;
        let decrypted = decrypt_json_envelope(&key, &envelope)?;
        Ok((decrypted, false))
    } else {
        Ok((value, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn envelope_roundtrip_uses_random_nonce() {
        let key = [42u8; KEY_LEN];
        let payload = json!({ "id": "workbuddy_abc", "access_token": "tok-1" });
        let e1 = encrypt_json_envelope(&key, "workbuddy", &payload).unwrap();
        let e2 = encrypt_json_envelope(&key, "workbuddy", &payload).unwrap();
        assert_ne!(e1.nonce, e2.nonce);
        assert_ne!(e1.ciphertext, e2.ciphertext);
        assert_eq!(decrypt_json_envelope(&key, &e1).unwrap(), payload);
        assert_eq!(decrypt_json_envelope(&key, &e2).unwrap(), payload);
    }

    #[test]
    fn missing_key_refuses_regeneration_when_accounts_exist() {
        let dir = std::env::temp_dir().join(format!("wb-crypto-test-{}", uuid::Uuid::new_v4()));
        let accounts = dir.join("workbuddy_accounts");
        std::fs::create_dir_all(&accounts).unwrap();
        std::fs::write(accounts.join("a.json"), r#"{"id":"a"}"#).unwrap();
        let key_path = dir.join("workbuddy_key.bin");
        let err = load_or_create_master_key(&key_path, &[accounts.as_path()]).unwrap_err();
        assert!(err.to_string().contains("WORKBUDDY_KEY_MISSING"));
        assert!(!key_path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plaintext_account_is_detected_and_upgradable() {
        let dir = std::env::temp_dir().join(format!("wb-plain-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let key_path = dir.join("workbuddy_key.bin");
        let acc_path = dir.join("acc.json");
        let key = load_or_create_master_key(&key_path, &[]).unwrap();
        let original = json!({ "id": "workbuddy_1", "email": "u@example.com" });
        std::fs::write(&acc_path, original.to_string()).unwrap();

        let (read, was_plain) = read_account_json(&key_path, &acc_path).unwrap();
        assert!(was_plain);
        assert_eq!(read, original);

        let env = encrypt_json_envelope(&key, "workbuddy", &read).unwrap();
        std::fs::write(&acc_path, serde_json::to_string_pretty(&env).unwrap()).unwrap();
        let (read2, was_plain2) = read_account_json(&key_path, &acc_path).unwrap();
        assert!(!was_plain2);
        assert_eq!(read2, original);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
