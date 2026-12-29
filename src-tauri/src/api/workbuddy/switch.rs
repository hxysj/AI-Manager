use super::{detect, error, wb_crypto};
use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use crate::core::workbuddy_store::{self, atomic, WorkBuddyAccount, WorkBuddyDomain};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkBuddyInstance {
    pub id: String,
    pub domain: String,
    pub name: String,
    #[serde(default)]
    pub user_data_dir: String,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub bound_account_id: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkBuddySwitchState {
    #[serde(default)]
    pub current_account_by_domain: HashMap<String, String>,
    #[serde(default)]
    pub instances: Vec<WorkBuddyInstance>,
    #[serde(default)]
    pub last_switch_at: i64,
    #[serde(default)]
    pub pending_journal_id: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchOptions {
    pub domain: String,
    pub account_id: String,
    #[serde(default)]
    pub instance_id: String,
    #[serde(default)]
    pub share_sessions: bool,
    #[serde(default = "default_true")]
    pub launch: bool,
    #[serde(default)]
    pub allow_plaintext_fallback: bool,
    #[serde(default)]
    pub expected_uid: Option<String>,
    #[serde(default)]
    pub expected_enterprise_id: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct JournalBackupFile {
    original_path: String,
    backup_path: String,
    existed: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SwitchJournal {
    tx_id: String,
    domain: String,
    instance_id: String,
    auth_path: String,
    old_uid: String,
    new_uid: String,
    state: String,
    created_at: i64,
    updated_at: i64,
    backup_dir: String,
    backup_files: Vec<JournalBackupFile>,
    copied_session_files: Vec<String>,
    db_path: String,
    db_backup_path: String,
    db_migrated: bool,
    error: String,
}

#[derive(Clone, Debug)]
struct ProcessInfo {
    pid: u32,
    name: String,
}

#[derive(Clone, Debug)]
struct AuthFileRead {
    bytes: Vec<u8>,
    sha256: String,
    encryption_kind: String,
    uid: String,
}

#[derive(Clone, Debug, Default)]
struct SessionTransferPlan {
    db_path: Option<PathBuf>,
    old_uid: String,
    new_uid: String,
    source_data_dir: Option<PathBuf>,
    target_data_dir: Option<PathBuf>,
}

static SWITCH_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn switch_state_path(paths: &AppPaths) -> PathBuf {
    PathBuf::from(&paths.storage_dir).join("workbuddy-switch-state.json")
}

fn switch_backups_dir(paths: &AppPaths) -> PathBuf {
    PathBuf::from(&paths.storage_dir).join("workbuddy-switch-backups")
}

fn instances_root_dir(paths: &AppPaths) -> PathBuf {
    PathBuf::from(&paths.storage_dir).join("workbuddy-instances")
}

pub(crate) fn read_switch_state(paths: &AppPaths) -> WorkBuddySwitchState {
    let path = switch_state_path(paths);
    if !path.is_file() {
        return WorkBuddySwitchState::default();
    }
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub(crate) async fn write_switch_state(
    paths: &AppPaths,
    state: &WorkBuddySwitchState,
) -> Result<(), ManagerError> {
    let path = switch_state_path(paths);
    let lock = atomic::file_lock(&path);
    let _guard = lock.lock().await;
    let bytes = serde_json::to_vec_pretty(state)?;
    atomic::atomic_write_verified(&path, &bytes, None)?;
    Ok(())
}

fn default_instance(domain: WorkBuddyDomain, state: &WorkBuddySwitchState) -> WorkBuddyInstance {
    let id = match domain {
        WorkBuddyDomain::Domestic => "domestic-default",
        WorkBuddyDomain::International => "ai-default",
    };
    let name = match domain {
        WorkBuddyDomain::Domestic => "WorkBuddy 国内版（默认实例）",
        WorkBuddyDomain::International => "WorkBuddy AI 国际版（默认实例）",
    };
    WorkBuddyInstance {
        id: id.to_string(),
        domain: domain.as_str().to_string(),
        name: name.to_string(),
        user_data_dir: String::new(),
        is_default: true,
        bound_account_id: state
            .current_account_by_domain
            .get(domain.as_str())
            .cloned()
            .unwrap_or_default(),
        created_at: 0,
        updated_at: 0,
    }
}

pub(crate) fn list_instances(paths: &AppPaths) -> Value {
    let state = read_switch_state(paths);
    let mut instances = vec![
        default_instance(WorkBuddyDomain::Domestic, &state),
        default_instance(WorkBuddyDomain::International, &state),
    ];
    instances.extend(state.instances.clone());
    json!({
        "instances": instances,
        "currentAccountByDomain": state.current_account_by_domain,
        "lastSwitchAt": state.last_switch_at,
        "pendingJournalId": state.pending_journal_id,
    })
}

pub(crate) async fn save_instance(
    paths: &AppPaths,
    name: &str,
    domain: WorkBuddyDomain,
    custom_dir: Option<&str>,
    bound_account_id: Option<&str>,
) -> Result<WorkBuddyInstance, ManagerError> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err(ManagerError::System("实例名称不能为空".into()));
    }
    let now = workbuddy_store::now_ms();
    let id = format!("wb-inst-{}", uuid::Uuid::new_v4().simple());
    let dir = match custom_dir.map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => PathBuf::from(p),
        None => instances_root_dir(paths).join(&id),
    };
    for sub in ["auth", "user-data", "Data"] {
        std::fs::create_dir_all(dir.join(sub))
            .map_err(|e| ManagerError::System(format!("创建实例目录失败：{e}")))?;
    }
    let inst = WorkBuddyInstance {
        id,
        domain: domain.as_str().to_string(),
        name: trimmed_name.to_string(),
        user_data_dir: dir.to_string_lossy().to_string(),
        is_default: false,
        bound_account_id: bound_account_id.unwrap_or("").trim().to_string(),
        created_at: now,
        updated_at: now,
    };
    let mut state = read_switch_state(paths);
    state.instances.push(inst.clone());
    write_switch_state(paths, &state).await?;
    Ok(inst)
}

pub(crate) async fn delete_instance(paths: &AppPaths, instance_id: &str) -> Result<bool, ManagerError> {
    if instance_id == "domestic-default" || instance_id == "ai-default" {
        return Err(ManagerError::System("默认实例不可删除".into()));
    }
    let mut state = read_switch_state(paths);
    let before = state.instances.len();
    state.instances.retain(|item| item.id != instance_id);
    let removed = state.instances.len() != before;
    if removed {
        write_switch_state(paths, &state).await?;
    }
    Ok(removed)
}

pub(crate) fn switch_status(paths: &AppPaths) -> Value {
    let state = read_switch_state(paths);
    let pending_journal = if !state.pending_journal_id.is_empty() {
        let jpath = switch_backups_dir(paths)
            .join(&state.pending_journal_id)
            .join("journal.json");
        std::fs::read_to_string(&jpath)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
    } else {
        None
    };
    json!({
        "currentAccountByDomain": state.current_account_by_domain,
        "lastSwitchAt": state.last_switch_at,
        "pendingJournalId": state.pending_journal_id,
        "pendingJournal": pending_journal,
    })
}

fn resolve_instance(
    paths: &AppPaths,
    domain: WorkBuddyDomain,
    instance_id: &str,
) -> Result<WorkBuddyInstance, ManagerError> {
    let state = read_switch_state(paths);
    let trimmed = instance_id.trim();
    if trimmed.is_empty()
        || (domain == WorkBuddyDomain::Domestic && trimmed == "domestic-default")
        || (domain == WorkBuddyDomain::International && trimmed == "ai-default")
    {
        return Ok(default_instance(domain, &state));
    }
    state
        .instances
        .into_iter()
        .find(|item| item.id == trimmed && item.domain == domain.as_str())
        .ok_or_else(|| {
            error::coded(
                error::WORKBUDDY_INSTANCE_NOT_FOUND,
                format!("未找到 WorkBuddy 实例：{trimmed}"),
            )
        })
}

/// 根据实例独立性规则确定要写入的 auth 文件路径（绝不错误回退到共享目录）。
pub(crate) fn resolve_target_auth_path(
    domain: WorkBuddyDomain,
    instance: &WorkBuddyInstance,
) -> PathBuf {
    let custom_dir = (!instance.is_default && !instance.user_data_dir.trim().is_empty())
        .then(|| Path::new(instance.user_data_dir.trim()));

    if let Some(dir) = custom_dir {
        return dir.join("auth").join(detect::auth_file_name(domain));
    }

    let candidates = detect::auth_file_candidates_for_instance(domain, None);
    if let Some(active) = detect::resolve_active_auth_candidate(&candidates) {
        return active.path.clone();
    }
    // 没有任何现存标记时，默认写入默认实例 auth 目录。
    detect::default_data_root(domain)
        .join("auth")
        .join(detect::auth_file_name(domain))
}

fn instance_data_root(domain: WorkBuddyDomain, instance: &WorkBuddyInstance) -> PathBuf {
    if !instance.is_default && !instance.user_data_dir.trim().is_empty() {
        PathBuf::from(instance.user_data_dir.trim())
    } else {
        detect::default_data_root(domain)
    }
}

/// 严格校验目标账号（后端重新从账号库读取，不信任前端传入对象）。
pub(crate) fn validate_target_account(
    target: &WorkBuddyAccount,
    expected_domain: WorkBuddyDomain,
    expected_uid: Option<&str>,
    expected_enterprise_id: Option<&str>,
) -> Result<(), ManagerError> {
    if target.id.trim().is_empty() {
        return Err(error::coded(
            error::WORKBUDDY_ACCOUNT_NOT_FOUND,
            "目标账号 ID 为空",
        ));
    }
    if target.parsed_domain() != expected_domain {
        return Err(error::coded(
            error::WORKBUDDY_TARGET_MISMATCH,
            format!(
                "目标账号域（{}）与目标客户端（{}）不匹配",
                target.parsed_domain().as_str(),
                expected_domain.as_str()
            ),
        ));
    }
    if target.uid.trim().is_empty() {
        return Err(error::coded(
            error::WORKBUDDY_TARGET_MISMATCH,
            "目标账号缺少 UID，请先重新授权或刷新账号信息",
        ));
    }
    if let Some(uid) = expected_uid.map(str::trim).filter(|s| !s.is_empty()) {
        if target.uid.trim() != uid {
            return Err(error::coded(
                error::WORKBUDDY_TARGET_MISMATCH,
                "REAUTH_ACCOUNT_MISMATCH: 目标账号 UID 与预期不一致",
            ));
        }
    }
    if let Some(ent) = expected_enterprise_id.map(str::trim) {
        if !ent.is_empty() && target.enterprise_id.trim() != ent {
            return Err(error::coded(
                error::WORKBUDDY_TARGET_MISMATCH,
                "REAUTH_ACCOUNT_MISMATCH: 目标账号企业 ID 与预期不一致",
            ));
        }
    }
    if target.access_token.trim().is_empty() {
        return Err(error::coded(
            error::WORKBUDDY_REAUTH_REQUIRED,
            "目标账号 access_token 为空，请重新授权",
        ));
    }
    if target.status == error::WORKBUDDY_REAUTH_REQUIRED
        || target.status.eq_ignore_ascii_case("reauth_required")
        || target.status.eq_ignore_ascii_case("expired")
    {
        return Err(error::coded(
            error::WORKBUDDY_REAUTH_REQUIRED,
            if target.status_reason.trim().is_empty() {
                "目标账号已失效或需要重新授权"
            } else {
                target.status_reason.as_str()
            },
        ));
    }
    Ok(())
}

fn is_wb_encrypted_value(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_object)
        .is_some_and(|obj| obj.contains_key("$wbEncrypted") && obj.contains_key("envelope"))
}

fn detect_encryption_kind(raw_bytes: &[u8]) -> String {
    let Ok(text) = std::str::from_utf8(raw_bytes) else {
        return String::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(text.trim()) else {
        return String::new();
    };
    if is_wb_encrypted_value(value.pointer("/auth/accessToken"))
        || is_wb_encrypted_value(value.pointer("/auth/refreshToken"))
        || is_wb_encrypted_value(value.get("accessToken"))
        || is_wb_encrypted_value(value.pointer("/account/nickname"))
        || is_wb_encrypted_value(value.pointer("/account/email"))
    {
        return "wb-encrypted".to_string();
    }
    if value.get("ciphertext").is_some() || value.get("encrypted").is_some() {
        return "ciphertext-wrapper".to_string();
    }
    String::new()
}

fn read_auth_file_snapshot(path: &Path) -> Result<Option<AuthFileRead>, ManagerError> {
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = std::fs::read(path)
        .map_err(|e| ManagerError::System(format!("读取 auth 文件失败（{}）：{e}", path.display())))?;
    let sha256 = atomic::sha256_bytes(&bytes);
    let encryption_kind = detect_encryption_kind(&bytes);
    let uid = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(t.trim()).ok())
        .and_then(|v| {
            v.pointer("/account/uid")
                .or_else(|| v.get("uid"))
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
        })
        .unwrap_or_default();
    Ok(Some(AuthFileRead {
        bytes,
        sha256,
        encryption_kind,
        uid,
    }))
}

fn account_matches_target(item: &Value, target: &WorkBuddyAccount, domain: WorkBuddyDomain) -> bool {
    let uid = item
        .get("uid")
        .or_else(|| item.get("userId"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if uid.is_empty() || uid != target.uid.trim() {
        return false;
    }
    if domain == WorkBuddyDomain::International {
        let ent = item
            .get("enterpriseId")
            .or_else(|| item.get("enterprise_id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        return ent == target.enterprise_id.trim();
    }
    true
}

/// 构造目标账号的完整官方 auth session JSON：
/// - 完整替换 auth / account / accounts / allAccounts，绝不保留旧文件的 accounts/allAccounts
/// - 目标账号 lastLogin = true，其他条目 lastLogin = false
pub(crate) fn build_target_session(target: &WorkBuddyAccount) -> Result<Value, ManagerError> {
    let domain = target.parsed_domain();
    let default_domain = match domain {
        WorkBuddyDomain::Domestic => "www.workbuddy.cn",
        WorkBuddyDomain::International => "www.workbuddy.ai",
    };
    let auth_domain = if target.auth_domain.trim().is_empty() {
        default_domain
    } else {
        target.auth_domain.trim()
    };
    let token_type = if target.token_type.trim().is_empty() {
        "Bearer"
    } else {
        target.token_type.trim()
    };

    // 以目标账号自身保存的 auth_raw 为底板（国际版可保留全部扩展字段），绝不使用旧 auth 文件。
    let mut session = if target.auth_raw.is_object() {
        target.auth_raw.clone()
    } else {
        json!({})
    };
    let session_map = session
        .as_object_mut()
        .ok_or_else(|| ManagerError::System("构造目标 session 失败：根节点非对象".into()))?;

    let mut auth_obj = session_map
        .get("auth")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    auth_obj.insert("accessToken".into(), json!(target.access_token));
    auth_obj.insert("refreshToken".into(), json!(target.refresh_token));
    auth_obj.insert("tokenType".into(), json!(token_type));
    auth_obj.insert("expiresAt".into(), json!(target.expires_at));
    if target.refresh_expires_at > 0 {
        auth_obj.insert("refreshExpiresAt".into(), json!(target.refresh_expires_at));
    }
    auth_obj.insert("domain".into(), json!(auth_domain));
    if target.last_refresh_time > 0 {
        auth_obj.insert("lastRefreshTime".into(), json!(target.last_refresh_time));
    } else {
        auth_obj.insert("lastRefreshTime".into(), json!(workbuddy_store::now_ms()));
    }
    session_map.insert("auth".into(), Value::Object(auth_obj));

    let mut account_obj = session_map
        .get("account")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    account_obj.insert("uid".into(), json!(target.uid.trim()));
    account_obj.insert("email".into(), json!(target.email.trim()));
    account_obj.insert("nickname".into(), json!(target.nickname.trim()));
    account_obj.insert("enterpriseId".into(), json!(target.enterprise_id.trim()));
    account_obj.insert("enterpriseName".into(), json!(target.enterprise_name.trim()));
    account_obj.insert("lastLogin".into(), json!(true));
    let account_val = Value::Object(account_obj);
    session_map.insert("account".into(), account_val.clone());

    let normalize_list = |key: &str| -> Vec<Value> {
        let mut list: Vec<Value> = session_map
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut matched_any = false;
        for item in &mut list {
            let is_target = account_matches_target(item, target, domain);
            if let Some(obj) = item.as_object_mut() {
                obj.insert("lastLogin".into(), json!(is_target));
                if is_target {
                    matched_any = true;
                    obj.insert("uid".into(), json!(target.uid.trim()));
                    if !target.email.trim().is_empty() {
                        obj.insert("email".into(), json!(target.email.trim()));
                    }
                    if !target.nickname.trim().is_empty() {
                        obj.insert("nickname".into(), json!(target.nickname.trim()));
                    }
                    obj.insert("enterpriseId".into(), json!(target.enterprise_id.trim()));
                    obj.insert("enterpriseName".into(), json!(target.enterprise_name.trim()));
                }
            }
        }
        if !matched_any {
            list.push(account_val.clone());
        }
        list
    };

    let accounts = normalize_list("accounts");
    let all_accounts = normalize_list("allAccounts");
    session_map.insert("accounts".into(), json!(accounts));
    session_map.insert("allAccounts".into(), json!(all_accounts));

    Ok(session)
}

pub(crate) fn verify_session_value(session: &Value, target: &WorkBuddyAccount) -> Result<(), ManagerError> {
    let fail = |msg: String| error::coded(error::WORKBUDDY_VERIFY_FAILED, msg);
    let auth = session
        .get("auth")
        .and_then(Value::as_object)
        .ok_or_else(|| fail("缺少 auth 对象".into()))?;
    let account = session
        .get("account")
        .and_then(Value::as_object)
        .ok_or_else(|| fail("缺少 account 对象".into()))?;
    let accounts = session
        .get("accounts")
        .and_then(Value::as_array)
        .ok_or_else(|| fail("缺少 accounts 数组".into()))?;
    let all_accounts = session
        .get("allAccounts")
        .and_then(Value::as_array)
        .ok_or_else(|| fail("缺少 allAccounts 数组".into()))?;

    let got_at = auth.get("accessToken").and_then(Value::as_str).unwrap_or("");
    if got_at != target.access_token {
        return Err(fail("auth.accessToken 与目标账号不一致".into()));
    }
    let got_rt = auth.get("refreshToken").and_then(Value::as_str).unwrap_or("");
    if got_rt != target.refresh_token {
        return Err(fail("auth.refreshToken 与目标账号不一致".into()));
    }
    let got_uid = account.get("uid").and_then(Value::as_str).unwrap_or("");
    if got_uid != target.uid.trim() {
        return Err(fail("account.uid 与目标账号不一致".into()));
    }
    let got_ent = account
        .get("enterpriseId")
        .and_then(Value::as_str)
        .unwrap_or("");
    if got_ent != target.enterprise_id.trim() {
        return Err(fail("account.enterpriseId 与目标账号不一致".into()));
    }
    if account.get("lastLogin").and_then(Value::as_bool) != Some(true) {
        return Err(fail("account.lastLogin 必须为 true".into()));
    }
    if accounts.is_empty() || all_accounts.is_empty() {
        return Err(fail("accounts / allAccounts 不能为空".into()));
    }
    let target_login_count = all_accounts
        .iter()
        .filter(|item| item.get("lastLogin").and_then(Value::as_bool) == Some(true))
        .count();
    if target_login_count != 1 {
        return Err(fail(format!(
            "allAccounts 中 lastLogin=true 的条目数量应为 1，实际为 {target_login_count}"
        )));
    }
    Ok(())
}

fn logged_out_marker_paths(auth_path: &Path) -> Vec<PathBuf> {
    let mut markers = vec![PathBuf::from(format!("{}.logged-out", auth_path.display()))];
    if let Some(parent) = auth_path.parent() {
        markers.push(parent.join(".logged-out"));
    }
    markers
}

pub(crate) fn verify_auth_after_write(
    auth_path: &Path,
    target: &WorkBuddyAccount,
    official_key: Option<&wb_crypto::OfficialKeyMaterial>,
) -> Result<(), ManagerError> {
    for marker in logged_out_marker_paths(auth_path) {
        if marker.exists() {
            return Err(error::coded(
                error::WORKBUDDY_VERIFY_FAILED,
                format!("logged-out 标记仍存在：{}", marker.display()),
            ));
        }
    }
    let text = std::fs::read_to_string(auth_path).map_err(|e| {
        error::coded(
            error::WORKBUDDY_VERIFY_FAILED,
            format!("写入后重读 auth 文件失败：{e}"),
        )
    })?;
    let parsed: Value = serde_json::from_str(text.trim()).map_err(|e| {
        error::coded(
            error::WORKBUDDY_VERIFY_FAILED,
            format!("写入后 auth 文件无法解析为 JSON：{e}"),
        )
    })?;
    let plain = if let Some(key_mat) = official_key {
        // 加密写入必须通过官方密钥完整解密并通过 GCM 认证标签校验。
        let (dec, _) = wb_crypto::decrypt_auth_document(key_mat, &parsed).map_err(|e| {
            error::coded(
                error::WORKBUDDY_VERIFY_FAILED,
                format!("写入后官方解密校验失败：{e}"),
            )
        })?;
        // 确认敏感 token 字段确实以官方加密 wrapper 形式落盘（未降级为明文）。
        let whole_enc = wb_crypto::is_standard_wb_wrapper(&parsed);
        if !whole_enc {
            if !wb_crypto::is_standard_wb_wrapper(
                parsed.pointer("/auth/accessToken").unwrap_or(&Value::Null),
            ) {
                return Err(error::coded(
                    error::WORKBUDDY_VERIFY_FAILED,
                    "写入后 auth.accessToken 未保持官方 $wbEncrypted 加密格式",
                ));
            }
        }
        dec
    } else {
        parsed
    };
    verify_session_value(&plain, target)
}

/// 区分桌面主进程与 ACP 子进程 / CLI helper / Electron helper，防止误杀。
pub(crate) fn is_desktop_main_process(
    name: &str,
    command_line: &str,
    domain: WorkBuddyDomain,
    user_data_dir_filter: Option<&str>,
) -> bool {
    let name_l = name.trim().to_ascii_lowercase();
    let targets: &[&str] = match domain {
        WorkBuddyDomain::Domestic => &["workbuddy.exe", "workbuddy-app.exe", "codebuddy.exe"],
        WorkBuddyDomain::International => {
            &["workbuddyai.exe", "workbuddyai-app.exe", "workbuddy ai.exe"]
        }
    };
    let name_ok = targets.iter().any(|t| *t == name_l);
    #[cfg(not(windows))]
    let name_ok = name_ok
        || match domain {
            WorkBuddyDomain::Domestic => name_l == "workbuddy" || name_l == "codebuddy",
            WorkBuddyDomain::International => name_l == "workbuddy-ai" || name_l == "workbuddy ai",
        };
    if !name_ok {
        return false;
    }

    let cmd_l = command_line.to_ascii_lowercase();
    // 过滤 ACP 启动器、CLI 子进程、Electron helper（gpu/renderer/utility）。
    for needle in [
        "monkey-thief-wb-acp-",
        "launcher.cjs",
        "codebuddy-lite-wb.mjs",
        "--acp",
        "--acp-transport",
        "--serve",
        "--type=",
        "electron_run_as_node",
        "--headless",
    ] {
        if cmd_l.contains(needle) {
            return false;
        }
    }

    if let Some(dir) = user_data_dir_filter.map(str::trim).filter(|s| !s.is_empty()) {
        let dir_norm = dir.to_ascii_lowercase().replace('/', "\\");
        let cmd_norm = cmd_l.replace('/', "\\");
        return cmd_norm.contains(&dir_norm);
    }

    true
}

#[cfg(windows)]
fn list_desktop_main_processes(
    domain: WorkBuddyDomain,
    user_data_dir_filter: Option<&str>,
) -> Vec<ProcessInfo> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let filter = match domain {
        WorkBuddyDomain::Domestic => {
            "Name='WorkBuddy.exe' OR Name='WorkBuddy-app.exe' OR Name='CodeBuddy.exe'"
        }
        WorkBuddyDomain::International => {
            "Name='WorkBuddyAI.exe' OR Name='WorkBuddyAI-app.exe' OR Name='WorkBuddy AI.exe'"
        }
    };
    let script = format!(
        "Get-CimInstance Win32_Process -Filter \"{filter}\" | Select-Object ProcessId,Name,CommandLine | ConvertTo-Json -Compress"
    );
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let Ok(out) = output else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        return Vec::new();
    }
    let parsed: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let rows: Vec<Value> = match parsed {
        Value::Array(arr) => arr,
        Value::Object(_) => vec![parsed],
        _ => Vec::new(),
    };
    rows.into_iter()
        .filter_map(|row| {
            let pid = row.get("ProcessId").and_then(Value::as_u64)? as u32;
            let name = row.get("Name").and_then(Value::as_str).unwrap_or("").to_string();
            let cmd = row
                .get("CommandLine")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if is_desktop_main_process(&name, &cmd, domain, user_data_dir_filter) {
                Some(ProcessInfo { pid, name })
            } else {
                None
            }
        })
        .collect()
}

#[cfg(not(windows))]
fn list_desktop_main_processes(
    _domain: WorkBuddyDomain,
    _user_data_dir_filter: Option<&str>,
) -> Vec<ProcessInfo> {
    Vec::new()
}

#[cfg(windows)]
fn terminate_process_tree_or_pid(pid: u32, force: bool) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new("taskkill.exe");
    cmd.arg("/PID").arg(pid.to_string()).arg("/T");
    if force {
        cmd.arg("/F");
    }
    let _ = cmd.creation_flags(CREATE_NO_WINDOW).output();
}

#[cfg(not(windows))]
fn terminate_process_tree_or_pid(_pid: u32, _force: bool) {}

fn stop_desktop_processes(
    domain: WorkBuddyDomain,
    instance: &WorkBuddyInstance,
) -> Result<usize, ManagerError> {
    let dir_filter = (!instance.is_default && !instance.user_data_dir.trim().is_empty())
        .then_some(instance.user_data_dir.as_str());
    let procs = list_desktop_main_processes(domain, dir_filter);
    if procs.is_empty() {
        return Ok(0);
    }
    let count = procs.len();
    for proc_info in &procs {
        terminate_process_tree_or_pid(proc_info.pid, false);
    }
    for _ in 0..10 {
        std::thread::sleep(std::time::Duration::from_millis(300));
        if list_desktop_main_processes(domain, dir_filter).is_empty() {
            return Ok(count);
        }
    }
    let remaining = list_desktop_main_processes(domain, dir_filter);
    for proc_info in &remaining {
        terminate_process_tree_or_pid(proc_info.pid, true);
    }
    for _ in 0..10 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if list_desktop_main_processes(domain, dir_filter).is_empty() {
            return Ok(count);
        }
    }
    let still_running = list_desktop_main_processes(domain, dir_filter);
    if !still_running.is_empty() {
        let pids: Vec<String> = still_running
            .iter()
            .map(|p| format!("{}({})", p.name, p.pid))
            .collect();
        return Err(error::coded(
            error::WORKBUDDY_SWITCH_FAILED,
            format!("未能退出 WorkBuddy 主进程：{}", pids.join(", ")),
        ));
    }
    Ok(count)
}

pub(crate) fn launch_desktop_client(
    paths: &AppPaths,
    domain: WorkBuddyDomain,
    instance: &WorkBuddyInstance,
) -> Result<PathBuf, ManagerError> {
    let cfg = workbuddy_store::read_config(paths);
    let custom_client = match domain {
        WorkBuddyDomain::Domestic => &cfg.domestic_client_path,
        WorkBuddyDomain::International => &cfg.ai_client_path,
    };
    let client_path = detect::find_client_executable(domain, custom_client).ok_or_else(|| {
        error::coded(
            error::WORKBUDDY_CLIENT_NOT_FOUND,
            format!(
                "未检测到 {} 客户端可执行文件",
                match domain {
                    WorkBuddyDomain::Domestic => "WorkBuddy 国内版",
                    WorkBuddyDomain::International => "WorkBuddy AI 国际版",
                }
            ),
        )
    })?;

    let mut cmd = Command::new(&client_path);
    if !instance.is_default && !instance.user_data_dir.trim().is_empty() {
        let ud = PathBuf::from(instance.user_data_dir.trim()).join("user-data");
        let _ = std::fs::create_dir_all(&ud);
        cmd.arg(format!("--user-data-dir={}", ud.display()));
    }
    if let Some(parent) = client_path.parent() {
        cmd.current_dir(parent);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn()
        .map_err(|e| ManagerError::System(format!("启动 WorkBuddy 客户端失败：{e}")))?;
    Ok(client_path)
}

fn prepare_session_transfer(
    domain: WorkBuddyDomain,
    instance: &WorkBuddyInstance,
    old_uid: &str,
    new_uid: &str,
) -> SessionTransferPlan {
    let old_t = old_uid.trim();
    let new_t = new_uid.trim();
    if old_t.is_empty() || new_t.is_empty() || old_t == new_t {
        return SessionTransferPlan::default();
    }
    let root = instance_data_root(domain, instance);
    let db_path = root.join("workbuddy.db");
    let data_base = root.join("Data");
    let alt_base = root.clone();

    let (source_data_dir, target_data_dir) = if data_base.join(old_t).is_dir() {
        (Some(data_base.join(old_t)), Some(data_base.join(new_t)))
    } else if alt_base.join(old_t).is_dir() {
        (Some(alt_base.join(old_t)), Some(alt_base.join(new_t)))
    } else {
        (None, None)
    };

    SessionTransferPlan {
        db_path: db_path.is_file().then_some(db_path),
        old_uid: old_t.to_string(),
        new_uid: new_t.to_string(),
        source_data_dir,
        target_data_dir,
    }
}

fn copy_dir_merge_non_destructive(
    src: &Path,
    dst: &Path,
    copied_files: &mut Vec<String>,
) -> Result<(), ManagerError> {
    if !src.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_merge_non_destructive(&src_path, &dst_path, copied_files)?;
        } else if !dst_path.exists() {
            // 按会话 ID / 文件名非破坏性合并，避免覆盖目标账号已有会话。
            if let Some(parent) = dst_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&src_path, &dst_path)?;
            copied_files.push(dst_path.to_string_lossy().to_string());
        }
    }
    Ok(())
}

fn table_has_column(conn: &Connection, table: &str, column: &str) -> Result<bool, ManagerError> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info(\"{table}\")"))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let col_name: String = row.get(1)?;
        if col_name == column {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 仅将属于 old_uid 的行迁移到 new_uid，绝不影响第三方账号 B 的记录。
pub(crate) fn migrate_workbuddy_db_user_id(
    db_path: &Path,
    old_uid: &str,
    new_uid: &str,
) -> Result<usize, ManagerError> {
    let mut conn = Connection::open(db_path)
        .map_err(|e| ManagerError::System(format!("打开 workbuddy.db 失败：{e}")))?;
    let tx = conn.transaction()?;
    let mut updated = 0usize;

    for (table, col) in [
        ("sessions", "user_id"),
        ("spaces", "user_id"),
        ("automations", "owner_user_id"),
        ("session_model_switch_events", "user_id"),
    ] {
        if table_has_column(&tx, table, col)? {
            let sql = format!("UPDATE \"{table}\" SET \"{col}\" = ?2 WHERE \"{col}\" = ?1");
            updated += tx.execute(&sql, params![old_uid, new_uid])?;
        }
    }
    tx.commit()?;
    Ok(updated)
}

fn save_journal(journal: &SwitchJournal) -> Result<(), ManagerError> {
    let path = Path::new(&journal.backup_dir).join("journal.json");
    let bytes = serde_json::to_vec_pretty(journal)?;
    atomic::atomic_write_verified(&path, &bytes, None)?;
    Ok(())
}

fn begin_journal(
    paths: &AppPaths,
    domain: WorkBuddyDomain,
    instance_id: &str,
    auth_path: &Path,
    old_uid: &str,
    new_uid: &str,
    transfer: &SessionTransferPlan,
) -> Result<SwitchJournal, ManagerError> {
    let tx_id = format!("wb-sw-{}-{}", workbuddy_store::now_ms(), &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let backup_dir = switch_backups_dir(paths).join(&tx_id);
    std::fs::create_dir_all(&backup_dir)?;

    let mut backup_files = Vec::new();
    let mut tracked_paths = vec![auth_path.to_path_buf()];
    tracked_paths.extend(logged_out_marker_paths(auth_path));

    for (idx, p) in tracked_paths.into_iter().enumerate() {
        let existed = p.exists();
        let bak_path = backup_dir.join(format!("file-{idx}.bak"));
        if existed {
            std::fs::copy(&p, &bak_path)?;
        }
        backup_files.push(JournalBackupFile {
            original_path: p.to_string_lossy().to_string(),
            backup_path: bak_path.to_string_lossy().to_string(),
            existed,
        });
    }

    let (db_path_str, db_backup_str) = if let Some(ref db_path) = transfer.db_path {
        let bak = backup_dir.join("workbuddy.db.bak");
        std::fs::copy(db_path, &bak)?;
        (
            db_path.to_string_lossy().to_string(),
            bak.to_string_lossy().to_string(),
        )
    } else {
        (String::new(), String::new())
    };

    let now = workbuddy_store::now_ms();
    let journal = SwitchJournal {
        tx_id,
        domain: domain.as_str().to_string(),
        instance_id: instance_id.to_string(),
        auth_path: auth_path.to_string_lossy().to_string(),
        old_uid: old_uid.to_string(),
        new_uid: new_uid.to_string(),
        state: "prepared".into(),
        created_at: now,
        updated_at: now,
        backup_dir: backup_dir.to_string_lossy().to_string(),
        backup_files,
        copied_session_files: Vec::new(),
        db_path: db_path_str,
        db_backup_path: db_backup_str,
        db_migrated: false,
        error: String::new(),
    };
    save_journal(&journal)?;
    Ok(journal)
}

fn rollback_journal(journal: &mut SwitchJournal, reason: &str) {
    journal.error = reason.to_string();
    journal.state = "rolling_back".into();
    journal.updated_at = workbuddy_store::now_ms();
    let _ = save_journal(journal);

    // 恢复 auth 与 .logged-out 标记
    for item in &journal.backup_files {
        let orig = Path::new(&item.original_path);
        let bak = Path::new(&item.backup_path);
        if item.existed {
            if bak.is_file() {
                if let Some(parent) = orig.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::copy(bak, orig);
            }
        } else if orig.exists() {
            let _ = std::fs::remove_file(orig);
        }
    }

    // 恢复数据库
    if journal.db_migrated && !journal.db_path.is_empty() && !journal.db_backup_path.is_empty() {
        let bak = Path::new(&journal.db_backup_path);
        if bak.is_file() {
            let _ = std::fs::copy(bak, Path::new(&journal.db_path));
        }
    }

    // 移除本次合并新增的会话文件
    for copied in journal.copied_session_files.iter().rev() {
        let p = Path::new(copied);
        if p.is_file() {
            let _ = std::fs::remove_file(p);
        }
    }

    journal.state = "rolled_back".into();
    journal.updated_at = workbuddy_store::now_ms();
    let _ = save_journal(journal);
}

pub(crate) async fn switch_account(
    paths: &AppPaths,
    options: SwitchOptions,
) -> Result<Value, ManagerError> {
    let _guard = SWITCH_LOCK.lock().await;
    let domain = WorkBuddyDomain::parse(&options.domain)?;

    // 1. 后端重新加载并严格校验目标账号（不使用前端对象）
    let mut target = workbuddy_store::load_account(paths, &options.account_id).map_err(|_| {
        error::coded(
            error::WORKBUDDY_ACCOUNT_NOT_FOUND,
            format!("目标账号不存在：{}", options.account_id),
        )
    })?;
    validate_target_account(
        &target,
        domain,
        options.expected_uid.as_deref(),
        options.expected_enterprise_id.as_deref(),
    )?;

    // 2. 解析实例与目标 auth 文件路径
    let instance = resolve_instance(paths, domain, &options.instance_id)?;
    let auth_path = resolve_target_auth_path(domain, &instance);

    // 3. 停止目标实例的 WorkBuddy 桌面主进程（过滤 ACP 子进程）
    let stopped_count = stop_desktop_processes(domain, &instance)?;

    // 4. 锁定 auth 文件并读取当前状态与 hash
    let lock = atomic::file_lock(&auth_path);
    let _file_guard = lock.lock().await;
    let old_snapshot = read_auth_file_snapshot(&auth_path)?;
    let old_hash_opt = old_snapshot.as_ref().map(|s| s.sha256.as_str());
    let mut old_uid = old_snapshot
        .as_ref()
        .map(|s| s.uid.clone())
        .unwrap_or_default();

    // 5. 若现有文件为 WorkBuddy 官方 wb-encrypted 格式，优先使用官方 Electron 密钥解密并在修改后重新加密。
    let mut official_key_opt: Option<wb_crypto::OfficialKeyMaterial> = None;
    let mut encryption_plan: Option<wb_crypto::FieldEncryptionPlan> = None;
    let mut used_plaintext_fallback = false;
    if let Some(ref snap) = old_snapshot {
        if snap.encryption_kind == "wb-encrypted" {
            let parsed_old: Value = std::str::from_utf8(&snap.bytes)
                .ok()
                .and_then(|t| serde_json::from_str(t.trim()).ok())
                .unwrap_or(Value::Null);
            match wb_crypto::get_official_key(paths, domain) {
                Ok(key_mat) => match wb_crypto::decrypt_auth_document(&key_mat, &parsed_old) {
                    Ok((dec_old, plan)) => {
                        if old_uid.is_empty() {
                            old_uid = dec_old
                                .pointer("/account/uid")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .trim()
                                .to_string();
                        }
                        official_key_opt = Some(key_mat);
                        encryption_plan = Some(plan);
                    }
                    Err(err) if !options.allow_plaintext_fallback => {
                        return Err(error::coded(
                            error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
                            format!("无法使用当前客户端官方密钥解密现有登录文件：{err}"),
                        ));
                    }
                    Err(_) => {
                        used_plaintext_fallback = true;
                    }
                },
                Err(err) if !options.allow_plaintext_fallback => {
                    return Err(err);
                }
                Err(_) => {
                    used_plaintext_fallback = true;
                }
            }
        } else if !snap.encryption_kind.is_empty() {
            if !options.allow_plaintext_fallback {
                return Err(error::coded(
                    error::WORKBUDDY_ENCRYPTED_AUTH_UNSUPPORTED,
                    format!(
                        "检测到当前客户端登录态使用未知加密格式（{}），默认不会直接覆盖。",
                        snap.encryption_kind
                    ),
                ));
            }
            used_plaintext_fallback = true;
        }
    }

    // 6. 构造并写前校验目标完整明文 session
    let prepared_session = build_target_session(&target)?;
    verify_session_value(&prepared_session, &target)?;

    // 若原文件为官方 wb-encrypted 格式且密钥可用，使用新随机 nonce + 官方 AAD 重新加密
    let final_doc = match (official_key_opt.as_ref(), encryption_plan.as_ref()) {
        (Some(key_mat), Some(plan)) => wb_crypto::encrypt_auth_document(key_mat, &prepared_session, plan)?,
        _ => prepared_session.clone(),
    };
    let used_official_encryption = official_key_opt.is_some();
    let session_bytes = serde_json::to_vec_pretty(&final_doc)?;

    // 7. 可选准备本地会话迁移计划
    let transfer = if options.share_sessions {
        prepare_session_transfer(domain, &instance, &old_uid, &target.uid)
    } else {
        SessionTransferPlan::default()
    };

    // 8. 开启 switch journal 并创建备份
    let mut journal = begin_journal(
        paths,
        domain,
        &instance.id,
        &auth_path,
        &old_uid,
        &target.uid,
        &transfer,
    )?;

    let mut switch_state = read_switch_state(paths);
    switch_state.pending_journal_id = journal.tx_id.clone();
    let _ = write_switch_state(paths, &switch_state).await;

    // 9. 原子写入 auth 文件（带旧内容 SHA256 冲突校验）并清除 logged-out 标记
    let write_res: Result<usize, ManagerError> = (|| {
        atomic::atomic_write_verified(&auth_path, &session_bytes, Some(old_hash_opt))?;
        for marker in logged_out_marker_paths(&auth_path) {
            if marker.exists() {
                std::fs::remove_file(&marker)?;
            }
        }
        journal.state = "auth_written".into();
        journal.updated_at = workbuddy_store::now_ms();
        save_journal(&journal)?;

        // 10. 写后重新读取（若为加密格式则解密并通过 GCM 认证标签校验）
        verify_auth_after_write(&auth_path, &target, official_key_opt.as_ref())?;

        // 11. 可选执行本地聊天记录与数据库 user_id 精确迁移
        let mut migrated_rows = 0usize;
        if let Some(ref db_path) = transfer.db_path {
            migrated_rows = migrate_workbuddy_db_user_id(db_path, &transfer.old_uid, &transfer.new_uid)?;
            journal.db_migrated = true;
            journal.updated_at = workbuddy_store::now_ms();
            save_journal(&journal)?;
        }
        if let (Some(ref src), Some(ref dst)) = (&transfer.source_data_dir, &transfer.target_data_dir) {
            copy_dir_merge_non_destructive(src, dst, &mut journal.copied_session_files)?;
            journal.updated_at = workbuddy_store::now_ms();
            save_journal(&journal)?;
        }
        Ok(migrated_rows)
    })();

    let migrated_rows = match write_res {
        Ok(rows) => rows,
        Err(err) => {
            rollback_journal(&mut journal, &err.to_string());
            switch_state.pending_journal_id.clear();
            let _ = write_switch_state(paths, &switch_state).await;
            return Err(err);
        }
    };

    // 12. 提交 journal 并更新当前账号记录
    journal.state = "committed".into();
    journal.updated_at = workbuddy_store::now_ms();
    let _ = save_journal(&journal);
    let now = workbuddy_store::now_ms();

    switch_state
        .current_account_by_domain
        .insert(domain.as_str().to_string(), target.id.clone());
    switch_state.last_switch_at = now;
    if let Some(inst) = switch_state.instances.iter_mut().find(|i| i.id == instance.id) {
        inst.bound_account_id = target.id.clone();
        inst.updated_at = now;
    }
    switch_state.pending_journal_id.clear();
    write_switch_state(paths, &switch_state).await?;

    target.last_switched_at = now;
    target.last_used = now;
    let _ = workbuddy_store::save_account(paths, &target).await;

    // 13. 可选启动桌面客户端
    let mut launched = false;
    let mut launch_error = String::new();
    if options.launch {
        match launch_desktop_client(paths, domain, &instance) {
            Ok(_) => launched = true,
            Err(err) => launch_error = err.to_string(),
        }
    }

    let display_name = if !target.nickname.trim().is_empty() {
        target.nickname.clone()
    } else if !target.email.trim().is_empty() {
        target.email.clone()
    } else {
        target.id.clone()
    };
    let message = if launched {
        format!("已切换到 {display_name} 并启动客户端")
    } else if !launch_error.is_empty() {
        format!("已切换到 {display_name}，但启动客户端失败：{launch_error}")
    } else {
        format!("已切换到 {display_name}")
    };

    Ok(json!({
        "ok": true,
        "message": message,
        "domain": domain.as_str(),
        "instanceId": instance.id,
        "accountId": target.id,
        "uid": target.uid,
        "authPath": auth_path.to_string_lossy(),
        "stoppedProcesses": stopped_count,
        "migratedDbRows": migrated_rows,
        "copiedSessionFiles": journal.copied_session_files.len(),
        "journalId": journal.tx_id,
        "backupDir": journal.backup_dir,
        "usedOfficialEncryption": used_official_encryption,
        "usedPlaintextFallback": used_plaintext_fallback,
        "launched": launched,
        "launchError": launch_error,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_account(id: &str, domain: WorkBuddyDomain, uid: &str, ent: &str, at: &str, rt: &str) -> WorkBuddyAccount {
        WorkBuddyAccount {
            id: id.into(),
            domain: domain.as_str().into(),
            uid: uid.into(),
            email: format!("{uid}@example.com"),
            nickname: format!("User {uid}"),
            enterprise_id: ent.into(),
            enterprise_name: if ent.is_empty() { String::new() } else { "EntCorp".into() },
            access_token: at.into(),
            refresh_token: rt.into(),
            token_type: "Bearer".into(),
            expires_at: 1_900_000_000_000,
            status: "active".into(),
            auth_raw: json!({
                "auth": {
                    "accessToken": "old-tok",
                    "refreshToken": "old-rt",
                    "domain": if domain == WorkBuddyDomain::International { "www.workbuddy.ai" } else { "www.workbuddy.cn" }
                },
                "account": {
                    "uid": uid,
                    "lastLogin": false
                },
                "accounts": [
                    { "uid": "other-user", "lastLogin": true },
                    { "uid": uid, "enterpriseId": ent, "lastLogin": false }
                ],
                "allAccounts": [
                    { "uid": "other-user", "lastLogin": true },
                    { "uid": uid, "enterpriseId": ent, "lastLogin": false }
                ]
            }),
            ..Default::default()
        }
    }

    #[test]
    fn build_and_verify_target_session_flips_last_login_and_rejects_mismatch() {
        let acc = sample_account("wb_b", WorkBuddyDomain::International, "u-b", "e-1", "at-b", "rt-b");
        let session = build_target_session(&acc).unwrap();
        assert!(verify_session_value(&session, &acc).is_ok());
        assert_eq!(session["account"]["uid"], "u-b");
        assert_eq!(session["account"]["enterpriseId"], "e-1");
        assert_eq!(session["account"]["lastLogin"], true);
        assert_eq!(session["auth"]["accessToken"], "at-b");
        assert_eq!(session["auth"]["refreshToken"], "rt-b");

        let other = session["allAccounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["uid"] == "other-user")
            .unwrap();
        assert_eq!(other["lastLogin"], false);

        let wrong_target = sample_account("wb_c", WorkBuddyDomain::International, "u-c", "e-1", "at-b", "rt-b");
        assert!(verify_session_value(&session, &wrong_target).is_err());
    }

    #[test]
    fn validate_target_account_rejects_reauth_and_mismatch() {
        let mut acc = sample_account("wb_a", WorkBuddyDomain::Domestic, "u-a", "", "at", "rt");
        assert!(validate_target_account(&acc, WorkBuddyDomain::Domestic, Some("u-a"), None).is_ok());
        assert!(validate_target_account(&acc, WorkBuddyDomain::Domestic, Some("u-other"), None).is_err());
        assert!(validate_target_account(&acc, WorkBuddyDomain::International, None, None).is_err());

        acc.status = error::WORKBUDDY_REAUTH_REQUIRED.into();
        assert!(validate_target_account(&acc, WorkBuddyDomain::Domestic, None, None).is_err());
    }

    #[test]
    fn process_classifier_excludes_acp_helpers() {
        assert!(is_desktop_main_process(
            "WorkBuddy.exe",
            r#""D:\WorkBuddy\WorkBuddy.exe""#,
            WorkBuddyDomain::Domestic,
            None
        ));
        assert!(!is_desktop_main_process(
            "WorkBuddy-app.exe",
            r#""D:\WorkBuddy\versions\5.13.1\WorkBuddy-app.exe" "C:\Temp\monkey-thief-wb-acp-123\launcher.cjs""#,
            WorkBuddyDomain::Domestic,
            None
        ));
        assert!(!is_desktop_main_process(
            "WorkBuddy-app.exe",
            r#""D:\WorkBuddy\versions\5.13.1\WorkBuddy-app.exe" --type=renderer"#,
            WorkBuddyDomain::Domestic,
            None
        ));
        assert!(is_desktop_main_process(
            "WorkBuddy.exe",
            r#""D:\WorkBuddy\WorkBuddy.exe" --user-data-dir="D:\instances\acc-a\user-data""#,
            WorkBuddyDomain::Domestic,
            Some(r"D:\instances\acc-a")
        ));
        assert!(!is_desktop_main_process(
            "WorkBuddy.exe",
            r#""D:\WorkBuddy\WorkBuddy.exe" --user-data-dir="D:\instances\acc-b\user-data""#,
            WorkBuddyDomain::Domestic,
            Some(r"D:\instances\acc-a")
        ));
    }

    #[test]
    fn auth_resolution_respects_migrated_and_logged_out_markers() {
        let candidates = vec![
            detect::AuthFileCandidate {
                path: PathBuf::from("/home/.workbuddy/auth/workbuddy-desktop.info"),
                source: "instance",
                exists: false,
                migrated: false,
                logged_out: true,
                size_bytes: 0,
                modified_at: 0,
                format_hint: String::new(),
                identity: None,
            },
            detect::AuthFileCandidate {
                path: PathBuf::from("/shared/workbuddy-desktop.info"),
                source: "shared",
                exists: true,
                migrated: false,
                logged_out: false,
                size_bytes: 100,
                modified_at: 0,
                format_hint: "session-json".into(),
                identity: None,
            },
        ];
        let active = detect::resolve_active_auth_candidate(&candidates).unwrap();
        assert_eq!(active.source, "instance");
        assert!(active.logged_out);
        assert_eq!(active.owner_state(), "logged-out");
    }

    #[test]
    fn db_migration_updates_only_old_uid_and_preserves_third_user() {
        let dir = std::env::temp_dir().join(format!("wb-db-mig-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("workbuddy.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE sessions (id TEXT, user_id TEXT);
             CREATE TABLE spaces (id TEXT, user_id TEXT);
             CREATE TABLE automations (id TEXT, owner_user_id TEXT);
             INSERT INTO sessions VALUES ('s1','A'), ('s2','B'), ('s3','A');
             INSERT INTO spaces VALUES ('sp1','A'), ('sp2','B');
             INSERT INTO automations VALUES ('au1','A'), ('au2','B');",
        )
        .unwrap();
        drop(conn);

        let count = migrate_workbuddy_db_user_id(&db, "A", "C").unwrap();
        assert_eq!(count, 4);

        let conn = Connection::open(&db).unwrap();
        let mut s_stmt = conn.prepare("SELECT id, user_id FROM sessions ORDER BY id").unwrap();
        let rows: Vec<(String, String)> = s_stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(
            rows,
            vec![
                ("s1".into(), "C".into()),
                ("s2".into(), "B".into()),
                ("s3".into(), "C".into()),
            ]
        );
        let b_space: String = conn
            .query_row("SELECT user_id FROM spaces WHERE id='sp2'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(b_space, "B");
        drop(s_stmt);
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dir_merge_and_journal_rollback_restore_original_state() {
        let dir = std::env::temp_dir().join(format!("wb-merge-rb-{}", uuid::Uuid::new_v4()));
        let auth_path = dir.join("auth/workbuddy-desktop.info");
        let src_dir = dir.join("Data/A");
        let dst_dir = dir.join("Data/C");
        std::fs::create_dir_all(auth_path.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();

        let original_auth = br#"{"auth":{"accessToken":"old-a"},"account":{"uid":"A"}}"#;
        std::fs::write(&auth_path, original_auth).unwrap();
        std::fs::write(src_dir.join("s1.json"), b"from-A").unwrap();
        std::fs::write(src_dir.join("shared.json"), b"from-A-should-not-overwrite").unwrap();
        std::fs::write(dst_dir.join("shared.json"), b"existing-C").unwrap();

        let backup_dir = dir.join("bak");
        std::fs::create_dir_all(&backup_dir).unwrap();
        let auth_bak = backup_dir.join("file-0.bak");
        std::fs::copy(&auth_path, &auth_bak).unwrap();

        let mut journal = SwitchJournal {
            tx_id: "tx-1".into(),
            domain: "workbuddy".into(),
            instance_id: "domestic-default".into(),
            auth_path: auth_path.to_string_lossy().into(),
            old_uid: "A".into(),
            new_uid: "C".into(),
            state: "prepared".into(),
            created_at: 0,
            updated_at: 0,
            backup_dir: backup_dir.to_string_lossy().into(),
            backup_files: vec![JournalBackupFile {
                original_path: auth_path.to_string_lossy().into(),
                backup_path: auth_bak.to_string_lossy().into(),
                existed: true,
            }],
            copied_session_files: Vec::new(),
            db_path: String::new(),
            db_backup_path: String::new(),
            db_migrated: false,
            error: String::new(),
        };

        std::fs::write(&auth_path, br#"{"broken":true}"#).unwrap();
        copy_dir_merge_non_destructive(&src_dir, &dst_dir, &mut journal.copied_session_files).unwrap();
        assert_eq!(std::fs::read(dst_dir.join("shared.json")).unwrap(), b"existing-C");
        assert!(dst_dir.join("s1.json").is_file());

        rollback_journal(&mut journal, "injected failure");
        assert_eq!(std::fs::read(&auth_path).unwrap(), original_auth);
        assert!(!dst_dir.join("s1.json").exists());
        assert_eq!(std::fs::read(dst_dir.join("shared.json")).unwrap(), b"existing-C");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn encrypted_auth_detection_flags_wb_and_ciphertext_formats() {
        let wb = br#"{"auth":{"accessToken":{"$wbEncrypted":1,"envelope":"abc"}}}"#;
        assert_eq!(detect_encryption_kind(wb), "wb-encrypted");
        let cw = br#"{"version":1,"ciphertext":"xyz","nonce":"n"}"#;
        assert_eq!(detect_encryption_kind(cw), "ciphertext-wrapper");
        let plain = br#"{"auth":{"accessToken":"plain"},"account":{"uid":"u1"}}"#;
        assert_eq!(detect_encryption_kind(plain), "");
    }
}
