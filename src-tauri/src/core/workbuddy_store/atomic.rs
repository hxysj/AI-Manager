use crate::core::error::ManagerError;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use tokio::sync::Mutex;

static FILE_LOCKS: OnceLock<std::sync::Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();

pub fn file_lock(path: &Path) -> Arc<Mutex<()>> {
    let key = path.to_string_lossy().to_lowercase();
    let mut map = FILE_LOCKS
        .get_or_init(|| std::sync::Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    map.entry(key)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex_lower(&digest)
}

#[allow(dead_code)]
pub fn sha256_text(text: &str) -> String {
    sha256_bytes(text.as_bytes())
}

pub fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn read_file_hash(path: &Path) -> Result<Option<String>, ManagerError> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = std::fs::read(path)?;
    Ok(Some(sha256_bytes(&bytes)))
}

/// 原子写入：可选校验旧文件 hash → 写入同目录临时文件 → flush/sync_all → 原子替换 → 回读校验。
pub fn atomic_write_verified(
    path: &Path,
    bytes: &[u8],
    expected_old_hash: Option<Option<&str>>,
) -> Result<String, ManagerError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if let Some(expected) = expected_old_hash {
        let actual = read_file_hash(path)?;
        if actual.as_deref() != expected {
            return Err(ManagerError::System(format!(
                "WORKBUDDY_CONFLICT: 文件已被其他进程修改（{}），已中止覆盖以保护最新状态",
                path.display()
            )));
        }
    }

    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let tmp_path = path.with_file_name(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));

    let write_res = (|| -> Result<(), ManagerError> {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600));
        }
        replace_file(&tmp_path, path)?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }

    let expected_new = sha256_bytes(bytes);
    let actual_new = read_file_hash(path)?;
    if actual_new.as_deref() != Some(expected_new.as_str()) {
        return Err(ManagerError::System(format!(
            "WORKBUDDY_VERIFY_FAILED: 写入后回读校验不一致（{}）",
            path.display()
        )));
    }
    Ok(expected_new)
}

#[cfg(windows)]
fn replace_file(tmp: &Path, target: &Path) -> Result<(), ManagerError> {
    if target.exists() {
        let _ = std::fs::rename(tmp, target).or_else(|_| {
            // Windows 上若 target 存在，rename 可能报错；先做备份再替换并在失败时恢复。
            let bak = target.with_file_name(format!(
                ".{}.bak",
                target.file_name().and_then(|s| s.to_str()).unwrap_or("f")
            ));
            let _ = std::fs::remove_file(&bak);
            std::fs::rename(target, &bak)?;
            match std::fs::rename(tmp, target) {
                Ok(()) => {
                    let _ = std::fs::remove_file(&bak);
                    Ok(())
                }
                Err(err) => {
                    let _ = std::fs::rename(&bak, target);
                    Err(err)
                }
            }
        })?;
        return Ok(());
    }
    std::fs::rename(tmp, target)?;
    Ok(())
}

#[cfg(not(windows))]
fn replace_file(tmp: &Path, target: &Path) -> Result<(), ManagerError> {
    std::fs::rename(tmp, target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_detects_hash_conflict() {
        let dir = std::env::temp_dir().join(format!("wb-atomic-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("state.json");
        let h1 = atomic_write_verified(&file, br#"{"v":1}"#, Some(None)).unwrap();
        let h2 = atomic_write_verified(&file, br#"{"v":2}"#, Some(Some(&h1))).unwrap();
        assert_ne!(h1, h2);
        let err = atomic_write_verified(&file, br#"{"v":3}"#, Some(Some(&h1))).unwrap_err();
        assert!(err.to_string().contains("WORKBUDDY_CONFLICT"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), r#"{"v":2}"#);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
