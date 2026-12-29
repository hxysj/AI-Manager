pub mod atomic;
pub mod checkin_db;
pub mod crypto;

use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use md5::{Digest as Md5Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tokio::sync::Mutex;

static ACCOUNT_REFRESH_GUARDS: OnceLock<std::sync::Mutex<HashMap<String, Arc<Mutex<()>>>>> =
    OnceLock::new();
static INDEX_LOCK: OnceLock<Arc<Mutex<()>>> = OnceLock::new();
static AI_EMAIL_CACHE: OnceLock<std::sync::Mutex<HashMap<String, Vec<String>>>> = OnceLock::new();

pub fn refresh_guard(account_id: &str) -> Arc<Mutex<()>> {
    let mut map = ACCOUNT_REFRESH_GUARDS
        .get_or_init(|| std::sync::Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    map.entry(account_id.to_string())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

fn index_lock() -> &'static Mutex<()> {
    INDEX_LOCK
        .get_or_init(|| Arc::new(Mutex::new(())))
        .as_ref()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkBuddyDomain {
    #[serde(rename = "workbuddy")]
    Domestic,
    #[serde(rename = "workbuddy_ai")]
    International,
}

impl WorkBuddyDomain {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Domestic => "workbuddy",
            Self::International => "workbuddy_ai",
        }
    }

    pub fn parse(value: &str) -> Result<Self, ManagerError> {
        match value.trim().to_ascii_lowercase().as_str() {
            "workbuddy" | "domestic" | "cn" => Ok(Self::Domestic),
            "workbuddy_ai" | "workbuddy-ai" | "international" | "ai" | "intl" => {
                Ok(Self::International)
            }
            other => Err(ManagerError::System(format!(
                "无效的 WorkBuddy 账号域：{other}"
            ))),
        }
    }

    pub fn accounts_dir(self, paths: &AppPaths) -> PathBuf {
        match self {
            Self::Domestic => PathBuf::from(&paths.storage_files.workbuddy_accounts_dir),
            Self::International => PathBuf::from(&paths.storage_files.workbuddy_ai_accounts_dir),
        }
    }

    pub fn acp_model_prefix(self) -> &'static str {
        match self {
            Self::Domestic => "workbuddy/",
            Self::International => "workbuddy-ai/",
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkBuddyConfig {
    #[serde(default)]
    pub domestic_client_path: String,
    #[serde(default)]
    pub domestic_cli_path: String,
    #[serde(default)]
    pub ai_client_path: String,
    #[serde(default)]
    pub ai_cli_path: String,
    #[serde(default)]
    pub node_path: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WorkBuddyAccount {
    pub id: String,
    #[serde(default)]
    pub domain: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub uid: String,
    #[serde(default)]
    pub nickname: String,
    #[serde(default)]
    pub enterprise_id: String,
    #[serde(default)]
    pub enterprise_name: String,
    #[serde(default)]
    pub auth_domain: String,

    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub expires_at: i64,
    #[serde(default)]
    pub refresh_expires_at: i64,
    #[serde(default)]
    pub last_refresh_time: i64,
    #[serde(default)]
    pub token_generation: u64,

    #[serde(default)]
    pub plan_type: String,
    #[serde(default)]
    pub payment_type: String,

    #[serde(default)]
    pub quota_raw: Value,
    #[serde(default)]
    pub usage_raw: Value,
    #[serde(default)]
    pub profile_raw: Value,
    #[serde(default)]
    pub auth_raw: Value,

    #[serde(default)]
    pub dosage_notify_code: String,
    #[serde(default)]
    pub dosage_notify_zh: String,
    #[serde(default)]
    pub dosage_notify_en: String,

    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub status_reason: String,
    #[serde(default)]
    pub quota_query_last_error: String,
    #[serde(default)]
    pub quota_query_last_error_at: i64,

    #[serde(default)]
    pub last_checkin_time: i64,
    #[serde(default)]
    pub checkin_streak: i64,
    #[serde(default)]
    pub checkin_rewards: Value,
    #[serde(default)]
    pub auto_checkin_enabled: bool,
    #[serde(default = "default_checkin_start")]
    pub auto_checkin_start: String,
    #[serde(default = "default_checkin_end")]
    pub auto_checkin_end: String,

    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub last_used: i64,
    #[serde(default)]
    pub last_switched_at: i64,
}

impl WorkBuddyAccount {
    pub fn parsed_domain(&self) -> WorkBuddyDomain {
        if self.domain == "workbuddy_ai" || self.id.starts_with("workbuddy_ai_") {
            WorkBuddyDomain::International
        } else {
            WorkBuddyDomain::Domestic
        }
    }

    pub fn is_enterprise(&self) -> bool {
        !self.enterprise_id.trim().is_empty()
    }

    /// 生成面向前端的脱敏账号 DTO，绝不暴露 access_token / refresh_token / auth_raw。
    pub fn to_public_json(&self) -> Value {
        json!({
            "id": self.id,
            "domain": self.parsed_domain().as_str(),
            "email": self.email,
            "uid": self.uid,
            "nickname": self.nickname,
            "enterpriseId": self.enterprise_id,
            "enterpriseName": self.enterprise_name,
            "authDomain": self.auth_domain,
            "tokenType": self.token_type,
            "expiresAt": self.expires_at,
            "refreshExpiresAt": self.refresh_expires_at,
            "lastRefreshTime": self.last_refresh_time,
            "tokenGeneration": self.token_generation,
            "hasAccessToken": !self.access_token.is_empty(),
            "hasRefreshToken": !self.refresh_token.is_empty(),
            "planType": self.plan_type,
            "paymentType": self.payment_type,
            "quotaRaw": self.quota_raw,
            "usageRaw": self.usage_raw,
            "profileRaw": self.profile_raw,
            "dosageNotifyCode": self.dosage_notify_code,
            "dosageNotifyZh": self.dosage_notify_zh,
            "dosageNotifyEn": self.dosage_notify_en,
            "status": if self.status.is_empty() { "active" } else { self.status.as_str() },
            "statusReason": self.status_reason,
            "quotaQueryLastError": self.quota_query_last_error,
            "quotaQueryLastErrorAt": self.quota_query_last_error_at,
            "lastCheckinTime": self.last_checkin_time,
            "checkinStreak": self.checkin_streak,
            "checkinRewards": self.checkin_rewards,
            "autoCheckinEnabled": self.auto_checkin_enabled,
            "autoCheckinStart": if self.auto_checkin_start.is_empty() { "09:00" } else { self.auto_checkin_start.as_str() },
            "autoCheckinEnd": if self.auto_checkin_end.is_empty() { "18:00" } else { self.auto_checkin_end.as_str() },
            "tags": self.tags,
            "createdAt": self.created_at,
            "lastUsed": self.last_used,
            "lastSwitchedAt": self.last_switched_at,
            "isEnterprise": self.is_enterprise(),
            "codexAcpEligible": !self.is_enterprise(),
            "acpGatewayEligible": !self.is_enterprise(),
            "acpModelPrefix": self.parsed_domain().acp_model_prefix(),
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkBuddyIndexEntry {
    pub id: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub plan_type: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub last_used: i64,
}

pub fn domestic_account_id(uid: &str, email: &str) -> Result<String, ManagerError> {
    let seed = if !uid.trim().is_empty() {
        uid.trim().to_string()
    } else if !email.trim().is_empty() {
        email.trim().to_lowercase()
    } else {
        return Err(ManagerError::System(
            "无法生成国内版账号 ID：uid 与 email 均为空".into(),
        ));
    };
    let mut hasher = Md5::new();
    hasher.update(seed.as_bytes());
    let digest = hasher.finalize();
    Ok(format!("workbuddy_{}", atomic::hex_lower(&digest)))
}

pub fn international_account_id(uid: &str, enterprise_id: &str) -> Result<String, ManagerError> {
    let uid_trimmed = uid.trim();
    if uid_trimmed.is_empty() {
        return Err(ManagerError::System(
            "无法生成国际版账号 ID：uid 为空".into(),
        ));
    }
    let seed = format!("{uid_trimmed}{}", enterprise_id.trim());
    let mut hasher = Sha256::new();
    hasher.update(seed.as_bytes());
    let digest = hasher.finalize();
    Ok(format!("workbuddy_ai_{}", atomic::hex_lower(&digest)))
}

pub fn validate_international_session(
    expected_id: &str,
    session: &Value,
) -> Result<(), ManagerError> {
    let uid = session["account"]["uid"].as_str().unwrap_or("").trim();
    if uid.is_empty() {
        return Err(ManagerError::System(
            "国际版 session 校验失败：缺少 account.uid".into(),
        ));
    }
    let access_token = session["auth"]["accessToken"]
        .as_str()
        .unwrap_or("")
        .trim();
    if access_token.is_empty() {
        return Err(ManagerError::System(
            "国际版 session 校验失败：缺少 auth.accessToken".into(),
        ));
    }
    if !session["accounts"].is_array() {
        return Err(ManagerError::System(
            "国际版 session 校验失败：accounts 必须为数组".into(),
        ));
    }
    if !session["allAccounts"].is_array() {
        return Err(ManagerError::System(
            "国际版 session 校验失败：allAccounts 必须为数组".into(),
        ));
    }
    let enterprise_id = session["account"]["enterpriseId"].as_str().unwrap_or("");
    let computed = international_account_id(uid, enterprise_id)?;
    if computed != expected_id {
        return Err(ManagerError::System(format!(
            "国际版 session 校验失败：账号 ID({expected_id}) 与计算结果({computed}) 不一致"
        )));
    }
    Ok(())
}

pub fn resolve_domain_from_id(account_id: &str) -> WorkBuddyDomain {
    if account_id.starts_with("workbuddy_ai_") {
        WorkBuddyDomain::International
    } else {
        WorkBuddyDomain::Domestic
    }
}

fn account_file_path(paths: &AppPaths, domain: WorkBuddyDomain, account_id: &str) -> PathBuf {
    let safe_id: String = account_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    domain.accounts_dir(paths).join(format!("{safe_id}.json"))
}

fn both_account_dirs(paths: &AppPaths) -> [PathBuf; 2] {
    [
        PathBuf::from(&paths.storage_files.workbuddy_accounts_dir),
        PathBuf::from(&paths.storage_files.workbuddy_ai_accounts_dir),
    ]
}

pub fn read_config(paths: &AppPaths) -> WorkBuddyConfig {
    let path = Path::new(&paths.storage_files.workbuddy_config);
    if !path.exists() {
        return WorkBuddyConfig::default();
    }
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub async fn save_config(
    paths: &AppPaths,
    config: &WorkBuddyConfig,
) -> Result<WorkBuddyConfig, ManagerError> {
    let path = Path::new(&paths.storage_files.workbuddy_config);
    let lock = atomic::file_lock(path);
    let _guard = lock.lock().await;
    let bytes = serde_json::to_vec_pretty(config)?;
    atomic::atomic_write_verified(path, &bytes, None)?;
    Ok(config.clone())
}

pub async fn save_account(
    paths: &AppPaths,
    account: &WorkBuddyAccount,
) -> Result<(), ManagerError> {
    let domain = account.parsed_domain();
    let file_path = account_file_path(paths, domain, &account.id);
    let lock = atomic::file_lock(&file_path);
    let _guard = lock.lock().await;

    let dirs = both_account_dirs(paths);
    let key_path = Path::new(&paths.storage_files.workbuddy_key);
    let key = crypto::load_or_create_master_key(key_path, &[dirs[0].as_path(), dirs[1].as_path()])?;

    let mut normalized = account.clone();
    normalized.domain = domain.as_str().to_string();
    let value = serde_json::to_value(&normalized)
        .map_err(|e| ManagerError::System(format!("序列化 WorkBuddy 账号失败：{e}")))?;
    let envelope = crypto::encrypt_json_envelope(&key, domain.as_str(), &value)?;
    let bytes = serde_json::to_vec_pretty(&envelope)?;
    atomic::atomic_write_verified(&file_path, &bytes, None)?;

    drop(_guard);

    if domain == WorkBuddyDomain::Domestic {
        rebuild_domestic_index_entry(paths, &normalized).await?;
    } else {
        refresh_ai_email_cache(paths)?;
    }
    Ok(())
}

/// CAS 安全写回：刷新完成后核对当前落盘账号身份与 token_generation，避免旧刷新结果覆盖新账号。
pub async fn save_account_cas(
    paths: &AppPaths,
    account: &WorkBuddyAccount,
    expected_uid: &str,
    expected_enterprise_id: &str,
    expected_generation: u64,
    expected_access_token: &str,
    expected_refresh_token: &str,
) -> Result<bool, ManagerError> {
    let domain = account.parsed_domain();
    let file_path = account_file_path(paths, domain, &account.id);
    let lock = atomic::file_lock(&file_path);
    let _guard = lock.lock().await;

    let key_path = Path::new(&paths.storage_files.workbuddy_key);
    let old_hash = atomic::read_file_hash(&file_path)?;
    if file_path.exists() {
        let (val, _) = crypto::read_account_json(key_path, &file_path)?;
        let current: WorkBuddyAccount = serde_json::from_value(val)
            .map_err(|e| ManagerError::System(format!("解析现有账号失败：{e}")))?;
        if current.uid != expected_uid
            || current.enterprise_id != expected_enterprise_id
            || current.token_generation != expected_generation
            || current.access_token != expected_access_token
            || current.refresh_token != expected_refresh_token
        {
            return Ok(false);
        }
    }

    let dirs = both_account_dirs(paths);
    let key = crypto::load_or_create_master_key(key_path, &[dirs[0].as_path(), dirs[1].as_path()])?;
    let mut normalized = account.clone();
    normalized.domain = domain.as_str().to_string();
    let value = serde_json::to_value(&normalized)?;
    let envelope = crypto::encrypt_json_envelope(&key, domain.as_str(), &value)?;
    let bytes = serde_json::to_vec_pretty(&envelope)?;
    atomic::atomic_write_verified(&file_path, &bytes, Some(old_hash.as_deref()))?;
    drop(_guard);

    if domain == WorkBuddyDomain::Domestic {
        rebuild_domestic_index_entry(paths, &normalized).await?;
    } else {
        refresh_ai_email_cache(paths)?;
    }
    Ok(true)
}

pub fn load_account(paths: &AppPaths, account_id: &str) -> Result<WorkBuddyAccount, ManagerError> {
    let domain = resolve_domain_from_id(account_id);
    let file_path = account_file_path(paths, domain, account_id);
    if !file_path.exists() {
        return Err(ManagerError::System(format!(
            "WorkBuddy 账号不存在：{account_id}"
        )));
    }
    let key_path = Path::new(&paths.storage_files.workbuddy_key);
    let (val, was_plain) = crypto::read_account_json(key_path, &file_path)?;
    let mut account: WorkBuddyAccount = serde_json::from_value(val)
        .map_err(|e| ManagerError::System(format!("反序列化 WorkBuddy 账号失败：{e}")))?;
    if account.id.is_empty() {
        account.id = account_id.to_string();
    }
    if account.domain.is_empty() {
        account.domain = domain.as_str().to_string();
    }
    // 旧版明文账号在读取时标记，下次保存自动加密；这里不主动覆盖原文件。
    let _ = was_plain;
    Ok(account)
}

pub fn list_accounts(
    paths: &AppPaths,
    domain: Option<WorkBuddyDomain>,
) -> Result<(Vec<WorkBuddyAccount>, Vec<String>), ManagerError> {
    let domains = match domain {
        Some(d) => vec![d],
        None => vec![WorkBuddyDomain::Domestic, WorkBuddyDomain::International],
    };
    let mut accounts = Vec::new();
    let mut warnings = Vec::new();
    let key_path = Path::new(&paths.storage_files.workbuddy_key);

    for d in domains {
        let dir = d.accounts_dir(paths);
        if !dir.is_dir() {
            continue;
        }
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(err) => {
                warnings.push(format!("读取目录失败（{}）：{err}", dir.display()));
                continue;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let file_stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            match crypto::read_account_json(key_path, &path) {
                Ok((val, _)) => match serde_json::from_value::<WorkBuddyAccount>(val) {
                    Ok(mut acc) => {
                        if acc.id.is_empty() {
                            acc.id = file_stem;
                        }
                        if acc.domain.is_empty() {
                            acc.domain = d.as_str().to_string();
                        }
                        accounts.push(acc);
                    }
                    Err(err) => warnings.push(format!("账号格式无效（{file_stem}）：{err}")),
                },
                Err(err) => warnings.push(format!("读取账号失败（{file_stem}）：{err}")),
            }
        }
    }

    accounts.sort_by(|a, b| {
        b.last_used
            .cmp(&a.last_used)
            .then_with(|| b.created_at.cmp(&a.created_at))
            .then_with(|| a.email.cmp(&b.email))
    });
    Ok((accounts, warnings))
}

pub fn refresh_ai_email_cache(paths: &AppPaths) -> Result<HashMap<String, Vec<String>>, ManagerError> {
    let (accounts, _) = list_accounts(paths, Some(WorkBuddyDomain::International))?;
    let mut cache: HashMap<String, Vec<String>> = HashMap::new();
    for acc in accounts {
        let email_key = acc.email.trim().to_lowercase();
        if !email_key.is_empty() {
            cache.entry(email_key).or_default().push(acc.id);
        }
    }
    let mut guard = AI_EMAIL_CACHE
        .get_or_init(|| std::sync::Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    *guard = cache.clone();
    Ok(cache)
}

pub async fn delete_account(paths: &AppPaths, account_id: &str) -> Result<bool, ManagerError> {
    let domain = resolve_domain_from_id(account_id);
    let file_path = account_file_path(paths, domain, account_id);
    let lock = atomic::file_lock(&file_path);
    let _guard = lock.lock().await;
    let removed = if file_path.exists() {
        std::fs::remove_file(&file_path)?;
        true
    } else {
        false
    };
    drop(_guard);

    if domain == WorkBuddyDomain::Domestic {
        let _idx_guard = index_lock().lock().await;
        let mut entries = read_domestic_index(paths);
        entries.retain(|e| e.id != account_id);
        write_domestic_index(paths, &entries)?;
    } else {
        let _ = refresh_ai_email_cache(paths);
    }
    Ok(removed)
}

pub fn read_domestic_index(paths: &AppPaths) -> Vec<WorkBuddyIndexEntry> {
    let index_path = Path::new(&paths.storage_files.workbuddy_accounts_index);
    if !index_path.exists() {
        return Vec::new();
    }
    std::fs::read_to_string(index_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_domestic_index(
    paths: &AppPaths,
    entries: &[WorkBuddyIndexEntry],
) -> Result<(), ManagerError> {
    let index_path = Path::new(&paths.storage_files.workbuddy_accounts_index);
    let bytes = serde_json::to_vec_pretty(entries)?;
    atomic::atomic_write_verified(index_path, &bytes, None)?;
    Ok(())
}

async fn rebuild_domestic_index_entry(
    paths: &AppPaths,
    account: &WorkBuddyAccount,
) -> Result<(), ManagerError> {
    let _guard = index_lock().lock().await;
    let mut entries = read_domestic_index(paths);
    let entry = WorkBuddyIndexEntry {
        id: account.id.clone(),
        email: account.email.clone(),
        plan_type: account.plan_type.clone(),
        tags: account.tags.clone(),
        created_at: account.created_at,
        last_used: account.last_used,
    };
    if let Some(existing) = entries.iter_mut().find(|e| e.id == account.id) {
        *existing = entry;
    } else {
        entries.push(entry);
    }
    write_domestic_index(paths, &entries)
}

/// 合并判定：
/// - 同 UID（国际版需同时匹配 enterprise_id）-> 同一账号
/// - 同邮箱且 UID 无冲突 -> 同一账号
/// - 同邮箱但 UID 不同 -> 不自动合并（返回 None，按独立账号或报错处理）
pub fn find_merge_target<'a>(
    existing: &'a [WorkBuddyAccount],
    domain: WorkBuddyDomain,
    uid: &str,
    email: &str,
    enterprise_id: &str,
) -> Option<&'a WorkBuddyAccount> {
    let uid_t = uid.trim();
    let email_l = email.trim().to_lowercase();
    let ent_t = enterprise_id.trim();

    if !uid_t.is_empty() {
        if let Some(hit) = existing.iter().find(|acc| {
            acc.parsed_domain() == domain
                && acc.uid.trim() == uid_t
                && (domain == WorkBuddyDomain::Domestic || acc.enterprise_id.trim() == ent_t)
        }) {
            return Some(hit);
        }
    }
    if !email_l.is_empty() {
        return existing.iter().find(|acc| {
            if acc.parsed_domain() != domain || acc.email.trim().to_lowercase() != email_l {
                return false;
            }
            let existing_uid = acc.uid.trim();
            existing_uid.is_empty() || uid_t.is_empty() || existing_uid == uid_t
        });
    }
    None
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn default_checkin_start() -> String {
    "09:00".to_string()
}

fn default_checkin_end() -> String {
    "18:00".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_deterministic_domain_ids() {
        let cn1 = domestic_account_id("uid-123", "a@example.com").unwrap();
        let cn2 = domestic_account_id("uid-123", "b@example.com").unwrap();
        assert_eq!(cn1, cn2);
        assert!(cn1.starts_with("workbuddy_"));
        assert_eq!(cn1.len(), "workbuddy_".len() + 32);

        let ai1 = international_account_id("uid-123", "ent-a").unwrap();
        let ai2 = international_account_id("uid-123", "ent-b").unwrap();
        assert_ne!(ai1, ai2);
        assert!(ai1.starts_with("workbuddy_ai_"));
        assert_eq!(ai1.len(), "workbuddy_ai_".len() + 64);
    }

    #[test]
    fn merge_target_refuses_conflicting_uid_same_email() {
        let existing = vec![WorkBuddyAccount {
            id: "workbuddy_1".into(),
            domain: "workbuddy".into(),
            email: "dup@example.com".into(),
            uid: "uid-A".into(),
            ..Default::default()
        }];
        assert!(
            find_merge_target(&existing, WorkBuddyDomain::Domestic, "uid-B", "dup@example.com", "")
                .is_none()
        );
        assert!(
            find_merge_target(&existing, WorkBuddyDomain::Domestic, "uid-A", "other@example.com", "")
                .is_some()
        );
    }

    #[test]
    fn international_session_validation_checks_id_and_arrays() {
        let id = international_account_id("u1", "e1").unwrap();
        let good = json!({
            "auth": { "accessToken": "tok" },
            "account": { "uid": "u1", "enterpriseId": "e1" },
            "accounts": [],
            "allAccounts": []
        });
        assert!(validate_international_session(&id, &good).is_ok());

        let bad = json!({
            "auth": { "accessToken": "tok" },
            "account": { "uid": "u1", "enterpriseId": "e2" },
            "accounts": [],
            "allAccounts": []
        });
        assert!(validate_international_session(&id, &bad).is_err());
    }
}
