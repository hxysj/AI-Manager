use crate::core::{error::ManagerError, paths::AppPaths, quick_notes_store};
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use ring::pbkdf2;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use std::{
    num::NonZeroU32,
    time::{Duration, Instant},
};

const PBKDF2_ITERATIONS: u32 = 200_000;
const VERIFIER_PLAINTEXT: &[u8] = b"ai-manager-quick-notes-vault-v1";
const SESSION_IDLE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
pub const ENCRYPTED_TITLE_PLACEHOLDER: &str = "[加密便签]";

pub struct VaultSession {
    key: [u8; 32],
    last_active: Instant,
}

impl VaultSession {
    pub fn new(key: [u8; 32]) -> Self {
        Self {
            key,
            last_active: Instant::now(),
        }
    }

    pub fn is_expired(&self) -> bool {
        self.last_active.elapsed() > SESSION_IDLE_TIMEOUT
    }

    pub fn touch(&mut self) {
        self.last_active = Instant::now();
    }

    pub fn key(&self) -> &[u8; 32] {
        &self.key
    }
}

impl Drop for VaultSession {
    fn drop(&mut self) {
        for byte in &mut self.key {
            unsafe {
                std::ptr::write_volatile(byte, 0);
            }
        }
    }
}

struct VaultConfigRow {
    enabled: bool,
    salt_b64: String,
    verifier_nonce_b64: String,
    verifier_ct_b64: String,
    hint: String,
}

fn ensure_column(c: &Connection, table: &str, column: &str, ddl: &str) -> Result<(), ManagerError> {
    let mut stmt = c.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == column {
            return Ok(());
        }
    }
    c.execute(&format!("ALTER TABLE {table} ADD COLUMN {ddl}"), [])?;
    Ok(())
}

pub fn initialize(c: &mut Connection) -> Result<(), ManagerError> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS quick_note_vault_config (
            id INTEGER PRIMARY KEY CHECK(id = 1),
            enabled INTEGER NOT NULL DEFAULT 0,
            salt_b64 TEXT NOT NULL,
            verifier_nonce_b64 TEXT NOT NULL,
            verifier_ct_b64 TEXT NOT NULL,
            hint TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );",
    )?;
    ensure_column(c, "quick_notes", "encrypted", "encrypted INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(c, "quick_notes", "enc_nonce", "enc_nonce TEXT NOT NULL DEFAULT ''")?;
    ensure_column(
        c,
        "quick_notes",
        "enc_ciphertext",
        "enc_ciphertext TEXT NOT NULL DEFAULT ''",
    )?;
    Ok(())
}

fn random_bytes<const N: usize>() -> Result<[u8; N], ManagerError> {
    let mut buf = [0u8; N];
    getrandom::getrandom(&mut buf)
        .map_err(|err| quick_notes_store::fail(format!("生成随机数失败：{err}")))?;
    Ok(buf)
}

fn derive_key(password: &str, salt: &[u8]) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(PBKDF2_ITERATIONS).unwrap(),
        salt,
        password.as_bytes(),
        &mut key,
    );
    key
}

fn encrypt_bytes(key: &[u8; 32], plaintext: &[u8]) -> Result<(String, String), ManagerError> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|_| quick_notes_store::fail("初始化加密器失败"))?;
    let nonce_bytes = random_bytes::<12>()?;
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|_| quick_notes_store::fail("加密数据失败"))?;
    Ok((STANDARD.encode(nonce_bytes), STANDARD.encode(ciphertext)))
}

fn decrypt_bytes(
    key: &[u8; 32],
    nonce_b64: &str,
    ciphertext_b64: &str,
) -> Result<Vec<u8>, ManagerError> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|_| quick_notes_store::fail("初始化解密器失败"))?;
    let nonce_bytes = STANDARD
        .decode(nonce_b64)
        .map_err(|_| quick_notes_store::fail("密文 Nonce 格式无效"))?;
    if nonce_bytes.len() != 12 {
        return Err(quick_notes_store::fail("密文 Nonce 长度无效"));
    }
    let ciphertext = STANDARD
        .decode(ciphertext_b64)
        .map_err(|_| quick_notes_store::fail("密文格式无效"))?;
    cipher
        .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
        .map_err(|_| quick_notes_store::fail("解密失败，密码可能不正确或数据已损坏"))
}

fn read_config(c: &Connection) -> Result<Option<VaultConfigRow>, ManagerError> {
    c.query_row(
        "SELECT enabled, salt_b64, verifier_nonce_b64, verifier_ct_b64, hint
         FROM quick_note_vault_config WHERE id = 1",
        [],
        |row| {
            Ok(VaultConfigRow {
                enabled: row.get::<_, i64>(0)? != 0,
                salt_b64: row.get(1)?,
                verifier_nonce_b64: row.get(2)?,
                verifier_ct_b64: row.get(3)?,
                hint: row.get(4)?,
            })
        },
    )
    .optional()
    .map_err(Into::into)
}

pub fn is_enabled(c: &Connection) -> Result<bool, ManagerError> {
    Ok(read_config(c)?.is_some_and(|row| row.enabled))
}

pub fn seal_pending_notes(c: &mut Connection, key: &[u8; 32]) -> Result<usize, ManagerError> {
    let mut pending = Vec::new();
    {
        let mut stmt = c.prepare(
            "SELECT id, payload_json FROM quick_notes WHERE encrypted = 1 AND enc_ciphertext = ''",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            pending.push(row?);
        }
    }
    if pending.is_empty() {
        return Ok(0);
    }
    let ts = quick_notes_store::now();
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for (id, payload_json) in &pending {
        let note: Value = serde_json::from_str(payload_json)?;
        let (nonce_b64, ct_b64, sanitized) = encrypt_note_fields(key, &note)?;
        tx.execute(
            "UPDATE quick_notes
             SET title = ?1, payload_json = ?2, enc_nonce = ?3, enc_ciphertext = ?4, updated_at = ?5
             WHERE id = ?6",
            params![
                ENCRYPTED_TITLE_PLACEHOLDER,
                sanitized.to_string(),
                nonce_b64,
                ct_b64,
                ts,
                id
            ],
        )?;
    }
    tx.commit()?;
    Ok(pending.len())
}

fn count_encrypted_notes(c: &Connection) -> Result<i64, ManagerError> {
    Ok(c.query_row(
        "SELECT COUNT(1) FROM quick_notes WHERE encrypted = 1 AND lifecycle <> 'trash'",
        [],
        |r| r.get(0),
    )?)
}

fn verify_password(cfg: &VaultConfigRow, password: &str) -> Result<[u8; 32], ManagerError> {
    let salt = STANDARD
        .decode(&cfg.salt_b64)
        .map_err(|_| quick_notes_store::fail("加密便签盐值损坏"))?;
    let key = derive_key(password, &salt);
    let plain = decrypt_bytes(&key, &cfg.verifier_nonce_b64, &cfg.verifier_ct_b64)
        .map_err(|_| quick_notes_store::fail("密码错误，请重试"))?;
    if plain.as_slice() != VERIFIER_PLAINTEXT {
        return Err(quick_notes_store::fail("密码错误，请重试"));
    }
    Ok(key)
}

pub fn session_key(
    paths: &AppPaths,
    session: &mut Option<VaultSession>,
) -> Result<Option<[u8; 32]>, ManagerError> {
    if session.as_ref().is_some_and(VaultSession::is_expired) {
        *session = None;
    }
    if session.is_none() {
        return Ok(None);
    }
    let c = quick_notes_store::open(paths)?;
    let enabled = read_config(&c)?.is_some_and(|row| row.enabled);
    if !enabled {
        *session = None;
        return Ok(None);
    }
    if let Some(active) = session.as_mut() {
        active.touch();
        return Ok(Some(*active.key()));
    }
    Ok(None)
}

fn require_key(
    paths: &AppPaths,
    session: &mut Option<VaultSession>,
) -> Result<[u8; 32], ManagerError> {
    let c = quick_notes_store::open(paths)?;
    if !read_config(&c)?.is_some_and(|row| row.enabled) {
        return Err(quick_notes_store::fail("加密便签尚未开启"));
    }
    session_key(paths, session)?
        .ok_or_else(|| quick_notes_store::fail("加密便签已锁定，请先输入密码解锁"))
}

pub fn list(
    paths: &AppPaths,
    session: &mut Option<VaultSession>,
) -> Result<Value, ManagerError> {
    let key = require_key(paths, session)?;
    let result = quick_notes_store::list_with_vault(
        paths,
        &json!({ "encryptedOnly": true }),
        Some(key),
    )?;
    let items = result["notes"].clone();
    Ok(json!({ "items": items, "notes": items }))
}

pub fn save(
    paths: &AppPaths,
    input: &Value,
    session: &mut Option<VaultSession>,
) -> Result<Value, ManagerError> {
    let key = require_key(paths, session)?;
    let mut payload = input.clone();
    payload["encrypted"] = json!(true);
    quick_notes_store::save_with_vault(paths, &payload, "user", Some(key))
}

pub fn delete(
    paths: &AppPaths,
    input: &Value,
    session: &mut Option<VaultSession>,
) -> Result<Value, ManagerError> {
    let key = require_key(paths, session)?;
    let id = quick_notes_store::text(input, "id").trim();
    if id.is_empty() {
        return Err(quick_notes_store::fail("缺少加密便签 ID"));
    }
    quick_notes_store::delete_with_vault(paths, id, Some(key))
}

pub fn encrypt_note_fields(
    key: &[u8; 32],
    note: &Value,
) -> Result<(String, String, Value), ManagerError> {
    let secret = json!({
        "title": note["title"],
        "content": note["content"],
        "tags": note["tags"],
        "worklog": note["worklog"],
        "tasks": note["tasks"],
    });
    let (nonce_b64, ct_b64) = encrypt_bytes(key, serde_json::to_vec(&secret)?.as_slice())?;
    let mut sanitized = note.clone();
    sanitized["title"] = json!("");
    sanitized["content"] = json!("");
    sanitized["tags"] = json!([]);
    sanitized["worklog"] = json!({});
    sanitized["tasks"] = json!([]);
    sanitized["encrypted"] = json!(true);
    Ok((nonce_b64, ct_b64, sanitized))
}

pub fn decrypt_note_fields(
    key: &[u8; 32],
    nonce_b64: &str,
    ct_b64: &str,
    note: &mut Value,
) -> Result<(), ManagerError> {
    let plain = decrypt_bytes(key, nonce_b64, ct_b64)?;
    let secret: Value = serde_json::from_slice(&plain)?;
    for field in ["title", "content", "tags", "worklog", "tasks"] {
        if let Some(val) = secret.get(field) {
            note[field] = val.clone();
        }
    }
    note["encrypted"] = json!(true);
    Ok(())
}

pub fn status(
    paths: &AppPaths,
    session: &mut Option<VaultSession>,
) -> Result<Value, ManagerError> {
    let c = quick_notes_store::open(paths)?;
    let cfg = read_config(&c)?;
    let item_count = count_encrypted_notes(&c)?;
    if session.as_ref().is_some_and(VaultSession::is_expired) {
        *session = None;
    }
    let configured = cfg.is_some();
    let enabled = cfg.as_ref().is_some_and(|row| row.enabled);
    if !enabled {
        *session = None;
    }
    Ok(json!({
        "configured": configured,
        "enabled": enabled,
        "unlocked": enabled && session.is_some(),
        "hint": cfg.map(|row| row.hint).unwrap_or_default(),
        "itemCount": item_count
    }))
}

pub fn enable(
    paths: &AppPaths,
    input: &Value,
    session: &mut Option<VaultSession>,
) -> Result<Value, ManagerError> {
    let password = quick_notes_store::text(input, "password");
    let confirm = quick_notes_store::text(input, "confirmPassword");
    let hint = quick_notes_store::text(input, "hint").trim();
    if password.chars().count() < 4 {
        return Err(quick_notes_store::fail("加密便签密码至少需要 4 位字符"));
    }
    let mut c = quick_notes_store::open(paths)?;
    if let Some(cfg) = read_config(&c)? {
        if cfg.enabled {
            return Err(quick_notes_store::fail("加密便签已开启"));
        }
        let key = verify_password(&cfg, password)?;
        let ts = quick_notes_store::now();
        c.execute(
            "UPDATE quick_note_vault_config SET enabled = 1, updated_at = ?1 WHERE id = 1",
            params![ts],
        )?;
        *session = Some(VaultSession::new(key));
        return status(paths, session);
    }
    if !confirm.is_empty() && password != confirm {
        return Err(quick_notes_store::fail("两次输入的密码不一致"));
    }
    let salt = random_bytes::<16>()?;
    let key = derive_key(password, &salt);
    let (v_nonce, v_ct) = encrypt_bytes(&key, VERIFIER_PLAINTEXT)?;
    let ts = quick_notes_store::now();
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO quick_note_vault_config(id, enabled, salt_b64, verifier_nonce_b64, verifier_ct_b64, hint, created_at, updated_at)
         VALUES(1, 1, ?1, ?2, ?3, ?4, ?5, ?5)",
        params![STANDARD.encode(salt), v_nonce, v_ct, hint, ts],
    )?;
    tx.commit()?;
    *session = Some(VaultSession::new(key));
    status(paths, session)
}

pub fn unlock(
    paths: &AppPaths,
    input: &Value,
    session: &mut Option<VaultSession>,
) -> Result<Value, ManagerError> {
    let password = quick_notes_store::text(input, "password");
    if password.is_empty() {
        return Err(quick_notes_store::fail("请输入加密便签密码"));
    }
    let mut c = quick_notes_store::open(paths)?;
    let cfg = read_config(&c)?
        .filter(|row| row.enabled)
        .ok_or_else(|| quick_notes_store::fail("加密便签尚未开启"))?;
    let key = verify_password(&cfg, password)?;
    let _ = seal_pending_notes(&mut c, &key)?;
    *session = Some(VaultSession::new(key));
    status(paths, session)
}

pub fn lock(session: &mut Option<VaultSession>) -> Value {
    *session = None;
    json!({ "unlocked": false })
}

pub fn change_password(
    paths: &AppPaths,
    input: &Value,
    session: &mut Option<VaultSession>,
) -> Result<Value, ManagerError> {
    let current_password = quick_notes_store::text(input, "currentPassword");
    let new_password = quick_notes_store::text(input, "newPassword");
    let confirm_password = quick_notes_store::text(input, "confirmPassword");
    let hint = input.get("hint").and_then(Value::as_str).map(str::trim);
    if new_password.chars().count() < 4 {
        return Err(quick_notes_store::fail("新密码至少需要 4 位字符"));
    }
    if !confirm_password.is_empty() && new_password != confirm_password {
        return Err(quick_notes_store::fail("两次输入的新密码不一致"));
    }
    let mut c = quick_notes_store::open(paths)?;
    let cfg = read_config(&c)?
        .filter(|row| row.enabled)
        .ok_or_else(|| quick_notes_store::fail("加密便签尚未开启"))?;
    let old_key = verify_password(&cfg, current_password)?;
    let _ = seal_pending_notes(&mut c, &old_key)?;

    let mut rows_to_reencrypt = Vec::new();
    {
        let mut stmt = c.prepare(
            "SELECT id, enc_nonce, enc_ciphertext FROM quick_notes WHERE encrypted = 1",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (id, nonce_b64, ct_b64) = row?;
            let plain = decrypt_bytes(&old_key, &nonce_b64, &ct_b64)?;
            rows_to_reencrypt.push((id, plain));
        }
    }

    let new_salt = random_bytes::<16>()?;
    let new_key = derive_key(new_password, &new_salt);
    let (v_nonce, v_ct) = encrypt_bytes(&new_key, VERIFIER_PLAINTEXT)?;
    let ts = quick_notes_store::now();
    let new_hint = hint.unwrap_or(&cfg.hint);

    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "UPDATE quick_note_vault_config
         SET salt_b64 = ?1, verifier_nonce_b64 = ?2, verifier_ct_b64 = ?3, hint = ?4, updated_at = ?5
         WHERE id = 1",
        params![STANDARD.encode(new_salt), v_nonce, v_ct, new_hint, ts],
    )?;
    for (id, plain) in &rows_to_reencrypt {
        let (nonce_b64, ct_b64) = encrypt_bytes(&new_key, plain)?;
        tx.execute(
            "UPDATE quick_notes SET enc_nonce = ?1, enc_ciphertext = ?2, updated_at = ?3 WHERE id = ?4",
            params![nonce_b64, ct_b64, ts, id],
        )?;
    }
    tx.commit()?;
    *session = Some(VaultSession::new(new_key));
    Ok(json!({
        "ok": true,
        "hint": new_hint,
        "reencryptedCount": rows_to_reencrypt.len()
    }))
}

pub fn disable(
    paths: &AppPaths,
    input: &Value,
    session: &mut Option<VaultSession>,
) -> Result<Value, ManagerError> {
    let password = quick_notes_store::text(input, "password");
    let clear_data = input["clearData"].as_bool().unwrap_or(false);
    let mut c = quick_notes_store::open(paths)?;
    let cfg = read_config(&c)?
        .filter(|row| row.enabled)
        .ok_or_else(|| quick_notes_store::fail("加密便签尚未开启"))?;
    let _ = verify_password(&cfg, password)?;

    let ts = quick_notes_store::now();
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if clear_data {
        tx.execute("DELETE FROM quick_notes WHERE encrypted = 1", [])?;
        tx.execute("DELETE FROM quick_note_vault_config WHERE id = 1", [])?;
    } else {
        tx.execute(
            "UPDATE quick_note_vault_config SET enabled = 0, updated_at = ?1 WHERE id = 1",
            params![ts],
        )?;
    }
    tx.commit()?;
    *session = None;
    status(paths, session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_paths(name: &str) -> AppPaths {
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "ai-manager-vault-unified-{name}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        AppPaths::from_data_dir(dir)
    }

    #[test]
    fn unified_note_encrypt_decrypt_reencrypt_and_isolation() {
        let paths = temp_paths("flow");
        let mut session: Option<VaultSession> = None;

        // 1. 默认未开启
        let st = status(&paths, &mut session).unwrap();
        assert_eq!(st["enabled"], json!(false));

        // 2. 开启加密便签并设置密码
        let st = enable(
            &paths,
            &json!({ "password": "pass-1234", "confirmPassword": "pass-1234", "hint": "测试" }),
            &mut session,
        )
        .unwrap();
        assert_eq!(st["enabled"], json!(true));
        assert_eq!(st["unlocked"], json!(true));

        let key = session_key(&paths, &mut session).unwrap().unwrap();

        // 3. 通过原有便签保存流程创建加密便签
        let saved = quick_notes_store::save_with_vault(
            &paths,
            &json!({
                "title": "私密账号记录",
                "content": "银行卡备用密码 889900",
                "tags": ["私密", "账号"],
                "encrypted": true
            }),
            "user",
            Some(key),
        )
        .unwrap();
        assert_eq!(saved["encrypted"], json!(true));
        assert_eq!(saved["title"], json!("私密账号记录"));
        let note_id = saved["id"].as_str().unwrap().to_string();

        // 4. 数据库明文列不得包含敏感内容
        let c = quick_notes_store::open(&paths).unwrap();
        let (raw_title, raw_payload, enc_flag): (String, String, i64) = c
            .query_row(
                "SELECT title, payload_json, encrypted FROM quick_notes WHERE id = ?1",
                [&note_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(enc_flag, 1);
        assert_eq!(raw_title, ENCRYPTED_TITLE_PLACEHOLDER);
        assert!(!raw_payload.contains("889900"));
        assert!(!raw_payload.contains("私密账号记录"));

        // 5. 普通列表不包含加密便签
        let normal_list = quick_notes_store::list_with_vault(&paths, &json!({}), Some(key)).unwrap();
        assert_eq!(normal_list["notes"].as_array().unwrap().len(), 0);

        // 6. 加密列表在解锁时返回解密后的内容
        let enc_list = quick_notes_store::list_with_vault(
            &paths,
            &json!({ "encryptedOnly": true, "search": "889900" }),
            Some(key),
        )
        .unwrap();
        assert_eq!(enc_list["notes"].as_array().unwrap().len(), 1);
        assert_eq!(enc_list["notes"][0]["title"], json!("私密账号记录"));

        // 7. 锁定后无法读取加密列表或详情
        lock(&mut session);
        assert!(quick_notes_store::list_with_vault(&paths, &json!({ "encryptedOnly": true }), None).is_err());
        assert!(quick_notes_store::detail_with_vault(&paths, &note_id, None).is_err());

        // 8. 修改密码并重新加密
        let changed = change_password(
            &paths,
            &json!({ "currentPassword": "pass-1234", "newPassword": "new-5678", "confirmPassword": "new-5678" }),
            &mut session,
        )
        .unwrap();
        assert_eq!(changed["reencryptedCount"], json!(1));
        let new_key = session_key(&paths, &mut session).unwrap().unwrap();
        let detail = quick_notes_store::detail_with_vault(&paths, &note_id, Some(new_key)).unwrap();
        assert_eq!(detail["content"], json!("银行卡备用密码 889900"));

        // 9. 解密还原为普通便签
        let decrypted = quick_notes_store::save_with_vault(
            &paths,
            &json!({
                "id": note_id,
                "revision": detail["revision"],
                "title": "已解密便签",
                "content": "现在是普通便签",
                "encrypted": false
            }),
            "user",
            Some(new_key),
        )
        .unwrap();
        assert_eq!(decrypted["encrypted"], json!(false));
        let normal_after = quick_notes_store::list_with_vault(&paths, &json!({}), None).unwrap();
        assert_eq!(normal_after["notes"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn dispatch_with_vault_handles_encrypted_note_lifecycle() {
        let paths = temp_paths("dispatch");
        let mut session: Option<VaultSession> = None;
        enable(
            &paths,
            &json!({ "password": "pass-1234", "confirmPassword": "pass-1234" }),
            &mut session,
        )
        .unwrap();
        let key = session_key(&paths, &mut session).unwrap();

        // 锁定状态下不能通过 dispatch 读取或写入加密便签
        lock(&mut session);
        assert!(quick_notes_store::dispatch_with_vault(
            &paths,
            "save",
            &json!({ "title": "私密", "content": "口令 123456", "encrypted": true }),
            None,
        )
        .is_err());

        let saved = quick_notes_store::dispatch_with_vault(
            &paths,
            "save",
            &json!({ "title": "私密", "content": "口令 123456", "encrypted": true }),
            key,
        )
        .unwrap();
        let note_id = saved["id"].as_str().unwrap().to_string();
        assert_eq!(saved["encrypted"], json!(true));

        let normal = quick_notes_store::dispatch_with_vault(&paths, "list", &json!({}), key).unwrap();
        assert_eq!(normal["notes"].as_array().unwrap().len(), 0);
        let encrypted = quick_notes_store::dispatch_with_vault(
            &paths,
            "list",
            &json!({ "encryptedOnly": true, "search": "123456" }),
            key,
        )
        .unwrap();
        assert_eq!(encrypted["notes"].as_array().unwrap().len(), 1);

        let detail = quick_notes_store::dispatch_with_vault(
            &paths,
            "detail",
            &json!({ "id": note_id }),
            key,
        )
        .unwrap();
        assert_eq!(detail["content"], json!("口令 123456"));
        assert!(quick_notes_store::dispatch_with_vault(
            &paths,
            "detail",
            &json!({ "id": note_id }),
            None,
        )
        .is_err());

        quick_notes_store::dispatch_with_vault(
            &paths,
            "trash",
            &json!({ "id": note_id, "revision": detail["revision"] }),
            key,
        )
        .unwrap();
        quick_notes_store::dispatch_with_vault(
            &paths,
            "purge",
            &json!({ "id": note_id }),
            key,
        )
        .unwrap();
        assert!(quick_notes_store::dispatch_with_vault(
            &paths,
            "detail",
            &json!({ "id": note_id }),
            key,
        )
        .is_err());
    }
}
