use super::{error, AppPaths, ManagerError};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use std::path::{Path, PathBuf};

pub(super) struct Profile {
    pub revision: u64,
    pub tunnel_id: String,
    pub encrypted_key: Vec<u8>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Configuration {
    expected_revision: u64,
    tunnel_id: String,
    api_key: Option<String>,
}

pub(super) fn directory(paths: &AppPaths) -> PathBuf {
    Path::new(&paths.storage_dir).join("web-mcp")
}

pub(super) fn read(paths: &AppPaths) -> Result<Option<Profile>, ManagerError> {
    let file = directory(paths).join("connections.sqlite");
    if !file.try_exists()? {
        return Ok(None);
    }
    query(&Connection::open(file)?)
}

fn query(connection: &Connection) -> Result<Option<Profile>, ManagerError> {
    Ok(connection
        .query_row(
            "SELECT revision, tunnel_id, api_key FROM chatgpt WHERE id = 1",
            [],
            |row| {
                Ok(Profile {
                    revision: row.get(0)?,
                    tunnel_id: row.get(1)?,
                    encrypted_key: row.get(2)?,
                })
            },
        )
        .optional()?)
}

pub(super) fn save(paths: &AppPaths, input: Configuration) -> Result<(), ManagerError> {
    let id = input.tunnel_id.trim();
    let valid = |part: &str, size| {
        part.len() == size
            && part
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    };
    let suffix = id
        .strip_prefix("tunnel_")
        .ok_or_else(|| error("Tunnel ID 格式无效"))?;
    if !valid(suffix, 32)
        && !suffix
            .split_once('_')
            .is_some_and(|(namespace, tail)| valid(namespace, 4) && valid(tail, 32))
    {
        return Err(error("Tunnel ID 格式无效"));
    }
    let dir = directory(paths);
    std::fs::create_dir_all(&dir)?;
    let mut connection = Connection::open(dir.join("connections.sqlite"))?;
    connection.execute_batch("CREATE TABLE IF NOT EXISTS chatgpt (
        id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, tunnel_id TEXT NOT NULL, api_key BLOB NOT NULL
    );")?;
    let tx = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let saved = query(&tx)?;
    if saved.as_ref().map_or(0, |item| item.revision) != input.expected_revision {
        return Err(error("ChatGPT 配置已更新，请刷新后重新保存"));
    }
    let encrypted_key = match input
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
    {
        Some(key) if key.len() <= 512 && key.bytes().all(|byte| byte.is_ascii_graphic()) => {
            protect(key.as_bytes(), true)?
        }
        Some(_) => return Err(error("Runtime API Key 格式无效")),
        None => {
            saved
                .filter(|item| item.tunnel_id == id)
                .ok_or_else(|| error("请为该 Tunnel ID 输入 Runtime API Key"))?
                .encrypted_key
        }
    };
    tx.execute("INSERT INTO chatgpt (id, revision, tunnel_id, api_key) VALUES (1, ?1, ?2, ?3)
        ON CONFLICT(id) DO UPDATE SET revision=excluded.revision, tunnel_id=excluded.tunnel_id, api_key=excluded.api_key",
        params![input.expected_revision + 1, id, encrypted_key])?;
    tx.commit()?;
    Ok(())
}

#[cfg(windows)]
pub(super) fn protect(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>, ManagerError> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };

    // 凭据跟随当前 Windows 用户，数据库复制到别的账号后无法直接使用。
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let result = unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if result == 0 {
        return Err(error("Windows 凭据加解密失败，请在当前系统账号下重新保存"));
    }
    let slice = unsafe { std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize) };
    let result = slice.to_vec();
    slice.fill(0);
    unsafe { LocalFree(output.pbData.cast()) };
    Ok(result)
}

#[cfg(not(windows))]
pub(super) fn protect(_bytes: &[u8], _encrypt: bool) -> Result<Vec<u8>, ManagerError> {
    Err(error("ChatGPT 凭据持久化目前支持 Windows"))
}
