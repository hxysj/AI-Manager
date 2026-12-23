use crate::core::{error::ManagerError, paths::AppPaths, quick_notes_store};
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::pbkdf2;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use std::{
    num::NonZeroU32,
    time::{Duration, Instant},
};

const PBKDF2_ITERS: u32 = 200_000;
const VERIFIER_PLAINTEXT: &[u8] = b"ai-manager-quick-notes-vault-v1";
const SESSION_IDLE_TIMEOUT: Duration = Duration::from_secs(15 * 60);

#[derive(Clone)]
pub struct VaultSession {
    key: [u8; 32],
    last_active: Instant,
}

impl VaultSession {
    fn new(key: [u8; 32]) -> Self {
        Self {
            key,
            last_active: Instant::now(),
        }
    }

    pub fn is_expired(&self) -> bool {
        self.last_active.elapsed() >= SESSION_IDLE_TIMEOUT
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
        );
        CREATE TABLE IF NOT EXISTS quick_note_vault_items (
            id TEXT PRIMARY KEY,
            pinned INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL,
            revision INTEGER NOT NULL DEFAULT 1,
            nonce_b64 TEXT NOT NULL,
            ciphertext_b64 TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS quick_note_vault_items_order
            ON quick_note_vault_items(pinned DESC, updated_at DESC, id);",
    )?;
    Ok(())
}

fn random_bytes<const N: usize>() -> Result<[u8; N], ManagerError> {
    let mut buf = [0u8; N];
    getrandom::getrandom(&mut buf)
        .map_err(|e| quick_notes_store::fail(format!("生成安全随机数失败：{e}")))?;
    Ok(buf)
}

fn derive_key(password: &str, salt: &[u8]) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(PBKDF2_ITERS).unwrap(),
        salt,
        password.as_bytes(),
        &mut key,
    );
    key
}

fn encrypt_bytes(key: &[u8; 32], plaintext: &[u8]) -> Result<(String, String), ManagerError> {
    let nonce_bytes = random_bytes::<12>()?;
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|_| quick_notes_store::fail("初始化加密器失败"))?;
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext)
        .map_err(|_| quick_notes_store::fail("加密数据失败"))?;
    Ok((STANDARD.encode(nonce_bytes), STANDARD.encode(ct)))
}

fn decrypt_bytes(
    key: &[u8; 32],
    nonce_b64: &str,
    ct_b64: &str,
) -> Result<Vec<u8>, ManagerError> {
    let nonce_bytes = STANDARD
        .decode(nonce_b64)
        .map_err(|_| quick_notes_store::fail("密文参数损坏"))?;
    if nonce_bytes.len() != 12 {
        return Err(quick_notes_store::fail("密文随机数长度无效"));
    }
    let ct = STANDARD
        .decode(ct_b64)
        .map_err(|_| quick_notes_store::fail("密文内容损坏"))?;
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|_| quick_notes_store::fail("初始化解密器失败"))?;
    cipher
        .decrypt(Nonce::from_slice(&nonce_bytes), ct.as_ref())
        .map_err(|_| quick_notes_store::fail("密码错误或密文已损坏"))
}

struct VaultConfigRow {
    enabled: bool,
    salt_b64: String,
    verifier_nonce_b64: String,
    verifier_ct_b64: String,
    hint: String,
}

fn read_config(c: &Connection) -> Result<Option<VaultConfigRow>, ManagerError> {
    c.query_row(
        "SELECT enabled, salt_b64, verifier_nonce_b64, verifier_ct_b64, hint FROM quick_note_vault_config WHERE id = 1",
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

fn count_items(c: &Connection) -> Result<i64, ManagerError> {
    Ok(c.query_row("SELECT COUNT(1) FROM quick_note_vault_items", [], |r| r.get(0))?)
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

pub fn status(
    paths: &AppPaths,
    session: &mut Option<VaultSession>,
) -> Result<Value, ManagerError> {
    let c = quick_notes_store::open(paths)?;
    let cfg = read_config(&c)?;
    let item_count = count_items(&c)?;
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
    let existing = read_config(&c)?;
    if let Some(cfg) = existing {
        if cfg.enabled {
            return Err(quick_notes_store::fail("加密便签已开启"));
        }
        // 已配置过但被关闭：校验原密码后重新开启，不覆盖原有密文数据。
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
    let c = quick_notes_store::open(paths)?;
    let cfg = read_config(&c)?
        .filter(|row| row.enabled)
        .ok_or_else(|| quick_notes_store::fail("加密便签尚未开启"))?;
    let key = verify_password(&cfg, password)?;
    *session = Some(VaultSession::new(key));
    let items = list_with_key(&c, &key)?;
    Ok(json!({
        "configured": true,
        "enabled": true,
        "unlocked": true,
        "hint": cfg.hint,
        "itemCount": items.len(),
        "items": items
    }))
}

pub fn lock(session: &mut Option<VaultSession>) -> Value {
    *session = None;
    json!({ "unlocked": false })
}

fn require_key<'a>(
    c: &Connection,
    session: &'a mut Option<VaultSession>,
) -> Result<[u8; 32], ManagerError> {
    let cfg = read_config(c)?
        .filter(|row| row.enabled)
        .ok_or_else(|| quick_notes_store::fail("加密便签尚未开启"))?;
    let _ = cfg;
    if session.as_ref().is_some_and(VaultSession::is_expired) {
        *session = None;
    }
    let active = session
        .as_mut()
        .ok_or_else(|| quick_notes_store::fail("加密便签已锁定，请先输入密码解锁"))?;
    active.touch();
    Ok(*active.key())
}

fn list_with_key(c: &Connection, key: &[u8; 32]) -> Result<Vec<Value>, ManagerError> {
    let mut stmt = c.prepare(
        "SELECT id, pinned, created_at, updated_at, revision, nonce_b64, ciphertext_b64
         FROM quick_note_vault_items
         ORDER BY pinned DESC, updated_at DESC, id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)? != 0,
            row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, i64>(4)?,
            row.get::<_, String>(5)?,
            row.get::<_, String>(6)?,
        ))
    })?;
    let mut items = Vec::new();
    for row in rows {
        let (id, pinned, created_at, updated_at, revision, nonce_b64, ct_b64) = row?;
        let plain = decrypt_bytes(key, &nonce_b64, &ct_b64)?;
        let mut payload: Value = serde_json::from_slice(&plain)?;
        payload["id"] = json!(id);
        payload["pinned"] = json!(pinned);
        payload["createdAt"] = json!(created_at);
        payload["updatedAt"] = json!(updated_at);
        payload["revision"] = json!(revision);
        items.push(payload);
    }
    Ok(items)
}

pub fn list(
    paths: &AppPaths,
    session: &mut Option<VaultSession>,
) -> Result<Value, ManagerError> {
    let c = quick_notes_store::open(paths)?;
    let key = require_key(&c, session)?;
    let items = list_with_key(&c, &key)?;
    Ok(json!({ "items": items }))
}

pub fn save(
    paths: &AppPaths,
    input: &Value,
    session: &mut Option<VaultSession>,
) -> Result<Value, ManagerError> {
    let mut c = quick_notes_store::open(paths)?;
    let key = require_key(&c, session)?;
    let raw_id = quick_notes_store::text(input, "id").trim();
    let id = if raw_id.is_empty() {
        uuid::Uuid::new_v4().to_string()
    } else {
        raw_id.to_owned()
    };
    let title = quick_notes_store::text(input, "title").trim().to_owned();
    let content = quick_notes_store::text(input, "content").to_owned();
    let site = quick_notes_store::text(input, "site").trim().to_owned();
    let username = quick_notes_store::text(input, "username").trim().to_owned();
    let password = quick_notes_store::text(input, "password").to_owned();
    let pinned = input["pinned"].as_bool().unwrap_or(false);
    let tags: Vec<String> = input["tags"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();

    if title.is_empty() && content.trim().is_empty() && username.is_empty() && password.is_empty() {
        return Err(quick_notes_store::fail("加密便签不能完全为空"));
    }

    let ts = quick_notes_store::now();
    let existing: Option<(i64, i64)> = c
        .query_row(
            "SELECT created_at, revision FROM quick_note_vault_items WHERE id = ?1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (created_at, revision) = match existing {
        Some((created, rev)) => (created, rev + 1),
        None => (ts, 1),
    };

    let payload = json!({
        "title": if title.is_empty() { "未命名加密便签".to_owned() } else { title },
        "content": content,
        "tags": tags,
        "site": site,
        "username": username,
        "password": password
    });
    let (nonce_b64, ct_b64) = encrypt_bytes(&key, serde_json::to_vec(&payload)?.as_slice())?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO quick_note_vault_items(id, pinned, created_at, updated_at, revision, nonce_b64, ciphertext_b64)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET
           pinned = excluded.pinned,
           updated_at = excluded.updated_at,
           revision = excluded.revision,
           nonce_b64 = excluded.nonce_b64,
           ciphertext_b64 = excluded.ciphertext_b64",
        params![id, i64::from(pinned), created_at, ts, revision, nonce_b64, ct_b64],
    )?;
    tx.commit()?;

    let mut out = payload;
    out["id"] = json!(id);
    out["pinned"] = json!(pinned);
    out["createdAt"] = json!(created_at);
    out["updatedAt"] = json!(ts);
    out["revision"] = json!(revision);
    Ok(out)
}

pub fn delete(
    paths: &AppPaths,
    input: &Value,
    session: &mut Option<VaultSession>,
) -> Result<Value, ManagerError> {
    let c = quick_notes_store::open(paths)?;
    let _ = require_key(&c, session)?;
    let id = quick_notes_store::text(input, "id").trim();
    if id.is_empty() {
        return Err(quick_notes_store::fail("缺少加密便签 ID"));
    }
    c.execute("DELETE FROM quick_note_vault_items WHERE id = ?1", [id])?;
    Ok(json!({ "id": id, "deleted": true }))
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
    let items = list_with_key(&c, &old_key)?;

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
    for item in &items {
        let id = quick_notes_store::text(item, "id");
        let payload = json!({
            "title": item["title"],
            "content": item["content"],
            "tags": item["tags"],
            "site": item["site"],
            "username": item["username"],
            "password": item["password"]
        });
        let (nonce_b64, ct_b64) = encrypt_bytes(&new_key, serde_json::to_vec(&payload)?.as_slice())?;
        tx.execute(
            "UPDATE quick_note_vault_items SET nonce_b64 = ?1, ciphertext_b64 = ?2, updated_at = ?3 WHERE id = ?4",
            params![nonce_b64, ct_b64, ts, id],
        )?;
    }
    tx.commit()?;
    *session = Some(VaultSession::new(new_key));
    Ok(json!({ "ok": true, "reencryptedCount": items.len() }))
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
        .ok_or_else(|| quick_notes_store::fail("加密便签尚未配置"))?;
    let _ = verify_password(&cfg, password)?;
    let ts = quick_notes_store::now();
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if clear_data {
        tx.execute("DELETE FROM quick_note_vault_items", [])?;
        tx.execute("DELETE FROM quick_note_vault_config", [])?;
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
    use crate::core::paths::resolve_app_paths;

    #[test]
    fn vault_enable_unlock_encrypt_reencrypt_and_disable_flow() {
        let root = std::env::temp_dir().join(format!("ai-manager-vault-{}", uuid::Uuid::new_v4()));
        let paths = resolve_app_paths(&root);
        let mut session = None;

        let initial = status(&paths, &mut session).unwrap();
        assert_eq!(initial["configured"], false);
        assert_eq!(initial["enabled"], false);
        assert_eq!(initial["unlocked"], false);

        // 未开启时不能读取列表
        assert!(list(&paths, &mut session).is_err());

        // 开启并设置密码
        let enabled = enable(
            &paths,
            &json!({"password": "my-secret-pass", "confirmPassword": "my-secret-pass", "hint": "常用口令"}),
            &mut session,
        )
        .unwrap();
        assert_eq!(enabled["enabled"], true);
        assert_eq!(enabled["unlocked"], true);
        assert_eq!(enabled["hint"], "常用口令");

        // 保存一条带账号密码的加密便签
        let saved = save(
            &paths,
            &json!({
                "title": "GitHub 个人账号",
                "content": "日常备用恢复码记录",
                "tags": ["账号", "开发"],
                "site": "https://github.com",
                "username": "alice@example.com",
                "password": "P@ssw0rd!2026",
                "pinned": true
            }),
            &mut session,
        )
        .unwrap();
        let note_id = saved["id"].as_str().unwrap().to_owned();

        // 确认数据库里不存明文
        let c = quick_notes_store::open(&paths).unwrap();
        let raw_ct: String = c
            .query_row(
                "SELECT ciphertext_b64 FROM quick_note_vault_items WHERE id = ?1",
                [&note_id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!raw_ct.contains("P@ssw0rd!2026"));
        assert!(!raw_ct.contains("alice@example.com"));

        // 锁定后拒绝访问，错误密码拒绝解锁
        lock(&mut session);
        assert!(list(&paths, &mut session).is_err());
        assert!(unlock(&paths, &json!({"password": "wrong"}), &mut session).is_err());

        // 正确密码解锁并读回明文
        let unlocked = unlock(&paths, &json!({"password": "my-secret-pass"}), &mut session).unwrap();
        assert_eq!(unlocked["items"].as_array().unwrap().len(), 1);
        assert_eq!(unlocked["items"][0]["password"], "P@ssw0rd!2026");

        // 修改密码并验证旧密码失效、新密码可用
        change_password(
            &paths,
            &json!({"currentPassword": "my-secret-pass", "newPassword": "new-password-888", "confirmPassword": "new-password-888"}),
            &mut session,
        )
        .unwrap();
        lock(&mut session);
        assert!(unlock(&paths, &json!({"password": "my-secret-pass"}), &mut session).is_err());
        let unlocked2 = unlock(&paths, &json!({"password": "new-password-888"}), &mut session).unwrap();
        assert_eq!(unlocked2["items"][0]["title"], "GitHub 个人账号");

        // 删除并关闭
        delete(&paths, &json!({"id": note_id}), &mut session).unwrap();
        assert_eq!(list(&paths, &mut session).unwrap()["items"].as_array().unwrap().len(), 0);
        let disabled = disable(
            &paths,
            &json!({"password": "new-password-888", "clearData": true}),
            &mut session,
        )
        .unwrap();
        assert_eq!(disabled["enabled"], false);
        assert_eq!(disabled["configured"], false);

        let _ = std::fs::remove_dir_all(&root);
    }
}
