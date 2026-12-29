use crate::core::paths::{home_path, path_text, AppPaths};
use crate::core::workbuddy_store::{self, WorkBuddyConfig, WorkBuddyDomain};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthIdentitySnapshot {
    pub uid: String,
    pub email: String,
    pub nickname: String,
    pub enterprise_id: String,
    pub enterprise_name: String,
    pub last_login: Option<bool>,
    pub domain: String,
    pub expires_at: i64,
    pub last_refresh_time: i64,
    pub is_encrypted: bool,
    pub encryption_kind: String,
    pub key_id: String,
    pub has_accounts_array: bool,
    pub has_all_accounts_array: bool,
}

#[derive(Clone, Debug)]
pub struct AuthFileCandidate {
    pub path: PathBuf,
    pub source: &'static str,
    pub exists: bool,
    pub migrated: bool,
    pub logged_out: bool,
    pub size_bytes: u64,
    pub modified_at: i64,
    pub format_hint: String,
    pub identity: Option<AuthIdentitySnapshot>,
}

impl AuthFileCandidate {
    /// 判断该路径是否已形成独立登录态归属（存在主文件、migrated 或 logged-out 标记之一）。
    pub fn has_own_state(&self) -> bool {
        self.exists || self.migrated || self.logged_out
    }

    pub fn owner_state(&self) -> &'static str {
        if self.logged_out {
            "logged-out"
        } else if self.exists && self.migrated {
            "active-migrated"
        } else if self.exists {
            "active"
        } else if self.migrated {
            "migrated"
        } else {
            "missing"
        }
    }
}

pub fn auth_file_name(domain: WorkBuddyDomain) -> &'static str {
    match domain {
        WorkBuddyDomain::Domestic => "workbuddy-desktop.info",
        WorkBuddyDomain::International => "workbuddy-desktop-ai.info",
    }
}

pub fn default_data_root(domain: WorkBuddyDomain) -> PathBuf {
    let home = home_path();
    match domain {
        WorkBuddyDomain::Domestic => home.join(".workbuddy"),
        WorkBuddyDomain::International => home.join(".workbuddy-ai"),
    }
}

pub fn shared_auth_file_path(domain: WorkBuddyDomain) -> Option<PathBuf> {
    let file_name = auth_file_name(domain);
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            return Some(
                local
                    .join("CodeBuddyExtension")
                    .join("Data")
                    .join("Public")
                    .join("auth")
                    .join(file_name),
            );
        }
        let home = home_path();
        if home.is_absolute() {
            return Some(
                home.join("AppData")
                    .join("Local")
                    .join("CodeBuddyExtension")
                    .join("Data")
                    .join("Public")
                    .join("auth")
                    .join(file_name),
            );
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let home = home_path();
        home.is_absolute().then(|| {
            home.join("Library")
                .join("Application Support")
                .join("CodeBuddyExtension")
                .join("Data")
                .join("Public")
                .join("auth")
                .join(file_name)
        })
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let home = home_path();
        home.is_absolute().then(|| {
            home.join(".local")
                .join("share")
                .join("CodeBuddyExtension")
                .join("Data")
                .join("Public")
                .join("auth")
                .join(file_name)
        })
    }
}

/// 按“实例自有目录 → 默认实例目录 → CodeBuddyExtension 共享目录”的顺序解析当前登录态。
/// 若某实例目录已出现主文件、`.migrated` 或 `.logged-out` 任一标记，则视为拥有独立登录态，不再回退共享目录。
pub fn resolve_active_auth_candidate(candidates: &[AuthFileCandidate]) -> Option<&AuthFileCandidate> {
    for candidate in candidates {
        if candidate.source == "custom-instance" || candidate.source == "instance" {
            if candidate.has_own_state() {
                return Some(candidate);
            }
        }
    }
    for candidate in candidates {
        if candidate.source == "default-instance" && candidate.has_own_state() {
            return Some(candidate);
        }
    }
    candidates
        .iter()
        .find(|c| c.exists && !c.logged_out)
        .or_else(|| candidates.iter().find(|c| c.has_own_state()))
}

pub fn auth_file_candidates_for_instance(
    domain: WorkBuddyDomain,
    instance_user_data_dir: Option<&Path>,
) -> Vec<AuthFileCandidate> {
    let file_name = auth_file_name(domain);
    let mut paths: Vec<(PathBuf, &'static str)> = Vec::new();

    if let Some(dir) = instance_user_data_dir.filter(|p| !p.as_os_str().is_empty()) {
        paths.push((dir.join("auth").join(file_name), "custom-instance"));
    }

    let default_root = default_data_root(domain);
    if default_root.is_absolute() {
        let source = if instance_user_data_dir.is_some() {
            "default-instance"
        } else {
            "instance"
        };
        paths.push((default_root.join("auth").join(file_name), source));
    }

    if let Some(shared) = shared_auth_file_path(domain) {
        paths.push((shared, "shared"));
    }
    #[cfg(windows)]
    {
        let home = home_path();
        if home.is_absolute() {
            paths.push((
                home.join("AppData")
                    .join("Local")
                    .join("CodeBuddyExtension")
                    .join("Data")
                    .join("Public")
                    .join("auth")
                    .join(file_name),
                "shared-home",
            ));
        }
    }

    let mut seen = std::collections::HashSet::new();
    let mut result = Vec::new();
    for (p, source) in paths {
        let key = p.to_string_lossy().to_lowercase();
        if !seen.insert(key) {
            continue;
        }
        result.push(inspect_auth_candidate(p, source));
    }
    result
}

pub fn detect_installations(paths: &AppPaths) -> Value {
    let cfg = workbuddy_store::read_config(paths);
    let domestic = detect_domain(paths, WorkBuddyDomain::Domestic, &cfg);
    let international = detect_domain(paths, WorkBuddyDomain::International, &cfg);
    let node_path = find_node_binary(&cfg.node_path);

    json!({
        "domestic": domestic,
        "international": international,
        "node": {
            "found": node_path.is_some(),
            "path": node_path.as_ref().map(path_text).unwrap_or_default(),
        },
        "config": cfg,
        "checkedAt": workbuddy_store::now_ms(),
    })
}

fn detect_domain(paths: &AppPaths, domain: WorkBuddyDomain, cfg: &WorkBuddyConfig) -> Value {
    let (custom_client, custom_cli) = match domain {
        WorkBuddyDomain::Domestic => (&cfg.domestic_client_path, &cfg.domestic_cli_path),
        WorkBuddyDomain::International => (&cfg.ai_client_path, &cfg.ai_cli_path),
    };

    let client_path = find_client_executable(domain, custom_client);
    let cli_path = find_cli_executable(domain, custom_cli, client_path.as_deref());
    let node_fallback = find_node_binary(&cfg.node_path);
    let (acp_runtime_path, acp_runtime_kind, acp_cli_path) =
        resolve_acp_runtime_and_cli(domain, client_path.as_deref(), node_fallback.as_deref());
    let auth_candidates = auth_file_candidates(domain);
    let active_auth = resolve_active_auth_candidate(&auth_candidates);

    let running = is_desktop_client_running(domain);
    let cli_version = cli_path.as_deref().and_then(read_binary_version);

    let auth_list: Vec<Value> = auth_candidates
        .iter()
        .map(|c| {
            json!({
                "path": path_text(&c.path),
                "source": c.source,
                "exists": c.exists,
                "migrated": c.migrated,
                "loggedOut": c.logged_out,
                "ownerState": c.owner_state(),
                "hasOwnState": c.has_own_state(),
                "sizeBytes": c.size_bytes,
                "modifiedAt": c.modified_at,
                "formatHint": c.format_hint,
                "identity": c.identity,
            })
        })
        .collect();

    let installed = client_path.is_some() || cli_path.is_some();
    let logged_in = active_auth
        .map(|c| c.exists && !c.logged_out)
        .unwrap_or(false);
    let (official_crypto_ready, official_crypto_error) = match active_auth.and_then(|c| c.identity.as_ref()) {
        Some(id) if id.is_encrypted && id.encryption_kind == "wb-encrypted" => {
            let exp_kid = (!id.key_id.is_empty()).then_some(id.key_id.as_str());
            super::wb_crypto::check_official_crypto_status(paths, domain, exp_kid)
        }
        _ => (false, String::new()),
    };
    let can_import_local = active_auth
        .map(|c| {
            c.exists
                && !c.logged_out
                && c.format_hint != "unreadable"
                && (c.format_hint != "encrypted-json" || official_crypto_ready)
        })
        .unwrap_or(false);

    json!({
        "domain": domain.as_str(),
        "label": match domain {
            WorkBuddyDomain::Domestic => "WorkBuddy 国内版",
            WorkBuddyDomain::International => "WorkBuddy AI 国际版",
        },
        "installed": installed,
        "clientFound": client_path.is_some(),
        "clientPath": client_path.as_ref().map(path_text).unwrap_or_default(),
        "cliFound": cli_path.is_some(),
        "cliPath": cli_path.as_ref().map(path_text).unwrap_or_default(),
        "cliVersion": cli_version.unwrap_or_default(),
        "acpCliFound": acp_cli_path.is_some(),
        "acpCliPath": acp_cli_path.as_ref().map(path_text).unwrap_or_default(),
        "acpRuntimeFound": acp_runtime_path.is_some(),
        "acpRuntimePath": acp_runtime_path.as_ref().map(path_text).unwrap_or_default(),
        "acpRuntimeKind": acp_runtime_kind,
        "running": running,
        "desktopRunning": running,
        "loggedIn": logged_in,
        "canImportLocal": can_import_local,
        "authFileName": auth_file_name(domain),
        "activeAuthPath": active_auth.map(|c| path_text(&c.path)).unwrap_or_default(),
        "activeAuthSource": active_auth.map(|c| c.source).unwrap_or(""),
        "activeAuthOwnerState": active_auth.map(|c| c.owner_state()).unwrap_or("missing"),
        "activeAuthFormat": active_auth.map(|c| c.format_hint.as_str()).unwrap_or(""),
        "activeAuthIdentity": active_auth.and_then(|c| c.identity.as_ref()),
        "officialCryptoReady": official_crypto_ready,
        "officialCryptoError": official_crypto_error,
        "authFiles": auth_list,
    })
}

/// 供 Agent 模块展示：返回已检测到登录态（或正在运行）的 WorkBuddy 桌面客户端信息。
/// 不读取任何 token 明文，仅投影安全字段并关联 AI-Manager 账号库记录。
pub fn desktop_clients_state(paths: &AppPaths) -> Vec<Value> {
    let cfg = workbuddy_store::read_config(paths);
    let switch_state = super::switch::read_switch_state(paths);
    let (accounts, _) = workbuddy_store::list_accounts(paths, None).unwrap_or_default();
    let mut out = Vec::new();

    for domain in [WorkBuddyDomain::Domestic, WorkBuddyDomain::International] {
        let custom_client = match domain {
            WorkBuddyDomain::Domestic => &cfg.domestic_client_path,
            WorkBuddyDomain::International => &cfg.ai_client_path,
        };
        let client_path = find_client_executable(domain, custom_client);
        let auth_candidates = auth_file_candidates(domain);
        let active_auth = resolve_active_auth_candidate(&auth_candidates);
        let logged_in = active_auth
            .map(|c| c.exists && !c.logged_out)
            .unwrap_or(false);
        let running = is_desktop_client_running(domain);

        if !logged_in {
            continue;
        }

        let active = active_auth.unwrap();
        let identity = active.identity.as_ref();
        let active_uid = identity.map(|i| i.uid.as_str()).unwrap_or("");
        let active_ent = identity.map(|i| i.enterprise_id.as_str()).unwrap_or("");
        let is_encrypted = identity.map(|i| i.is_encrypted).unwrap_or(false);
        let encryption_kind = identity
            .map(|i| i.encryption_kind.as_str())
            .unwrap_or("");
        let active_key_id = identity.map(|i| i.key_id.as_str()).unwrap_or("");
        let (official_crypto_ready, official_crypto_error) =
            if is_encrypted && encryption_kind == "wb-encrypted" {
                let exp_kid = (!active_key_id.is_empty()).then_some(active_key_id);
                super::wb_crypto::check_official_crypto_status(paths, domain, exp_kid)
            } else {
                (false, String::new())
            };
        let mut display_nickname = identity.map(|i| i.nickname.clone()).unwrap_or_default();
        let mut display_email = identity.map(|i| i.email.clone()).unwrap_or_default();
        if official_crypto_ready && (display_nickname.is_empty() || display_email.is_empty()) {
            // 仅在内存中按需解密非敏感展示字段（nickname / email），绝不读取 token。
            if let Ok(key_mat) = super::wb_crypto::get_official_key(paths, domain) {
                if let Ok(text) = std::fs::read_to_string(&active.path) {
                    if let Ok(doc) = serde_json::from_str::<Value>(text.trim()) {
                        if display_nickname.is_empty() {
                            if let Some(w) = doc.pointer("/account/nickname") {
                                if super::wb_crypto::is_standard_wb_wrapper(w) {
                                    if let Ok(s) = super::wb_crypto::decrypt_wrapper_string(
                                        &key_mat,
                                        w,
                                        super::wb_crypto::Framing::Field,
                                    ) {
                                        display_nickname = s;
                                    }
                                }
                            }
                        }
                        if display_email.is_empty() {
                            if let Some(w) = doc.pointer("/account/email") {
                                if super::wb_crypto::is_standard_wb_wrapper(w) {
                                    if let Ok(s) = super::wb_crypto::decrypt_wrapper_string(
                                        &key_mat,
                                        w,
                                        super::wb_crypto::Framing::Field,
                                    ) {
                                        display_email = s;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let domain_accounts: Vec<&workbuddy_store::WorkBuddyAccount> = accounts
            .iter()
            .filter(|a| a.parsed_domain() == domain)
            .collect();

        // 最终身份以 WorkBuddy 实际读取的 auth 文件为准；记录值仅作辅助对照。
        let matched_account = if !active_uid.is_empty() {
            domain_accounts.iter().copied().find(|acc| {
                acc.uid.trim() == active_uid.trim()
                    && (domain == WorkBuddyDomain::Domestic
                        || acc.enterprise_id.trim() == active_ent.trim())
            })
        } else {
            None
        };
        let recorded_account_id = switch_state
            .current_account_by_domain
            .get(domain.as_str())
            .cloned()
            .unwrap_or_default();
        let recorded_account = if !recorded_account_id.is_empty() {
            domain_accounts
                .iter()
                .copied()
                .find(|acc| acc.id == recorded_account_id)
        } else {
            None
        };

        let id = match domain {
            WorkBuddyDomain::Domestic => "workbuddy",
            WorkBuddyDomain::International => "workbuddy-ai",
        };
        let label = match domain {
            WorkBuddyDomain::Domestic => "WorkBuddy 国内版",
            WorkBuddyDomain::International => "WorkBuddy AI 国际版",
        };
        let version = client_path
            .as_deref()
            .and_then(read_client_dir_version)
            .unwrap_or_default();

        out.push(json!({
            "id": id,
            "domain": domain.as_str(),
            "label": label,
            "installed": client_path.is_some() || logged_in,
            "clientFound": client_path.is_some(),
            "clientPath": client_path.as_ref().map(path_text).unwrap_or_default(),
            "configPath": path_text(&active.path),
            "version": version,
            "running": running,
            "loggedIn": logged_in,
            "supportsAccountSwitch": true,
            "activeAuthPath": path_text(&active.path),
            "activeAuthSource": active.source,
            "activeAuthOwnerState": active.owner_state(),
            "activeAuthFormat": active.format_hint,
            "activeAuthEncrypted": is_encrypted,
            "activeAuthEncryptionKind": encryption_kind,
            "activeAuthKeyId": active_key_id,
            "officialCryptoReady": official_crypto_ready,
            "officialCryptoError": official_crypto_error,
            "activeAuthUid": active_uid,
            "activeAuthEmail": display_email,
            "activeAuthNickname": display_nickname,
            "activeAuthEnterpriseId": active_ent,
            "activeAuthLastRefreshTime": identity.map(|i| i.last_refresh_time).unwrap_or(0),
            "activeAuthExpiresAt": identity.map(|i| i.expires_at).unwrap_or(0),
            "matchedAccountId": matched_account.map(|a| a.id.as_str()).unwrap_or(""),
            "matchedAccountLabel": matched_account.map(|a| {
                if !a.nickname.trim().is_empty() { a.nickname.as_str() }
                else if !a.email.trim().is_empty() { a.email.as_str() }
                else { a.id.as_str() }
            }).unwrap_or(""),
            "recordedAccountId": recorded_account.map(|a| a.id.as_str()).unwrap_or(""),
            "currentIdentityMatchesStore": matched_account.is_some(),
            "availableAccountCount": domain_accounts.len(),
        }));
    }

    out
}

fn read_client_dir_version(client_path: &Path) -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        let dir = if client_path.is_dir() {
            client_path.to_path_buf()
        } else {
            client_path.parent()?.to_path_buf()
        };
        let versions_dir = dir.join("versions");
        if versions_dir.is_dir() {
            let latest = std::fs::read_dir(&versions_dir)
                .ok()?
                .flatten()
                .filter_map(|e| {
                    let s = e.file_name().to_str()?.to_string();
                    let k = parse_semver_key(&s)?;
                    Some((k, s))
                })
                .max_by(|(l, _), (r, _)| l.cmp(r))
                .map(|(_, s)| s);
            if latest.is_some() {
                return latest;
            }
        }
        // 如果直接指向 versions/<ver>/*-app.exe，直接提取父目录名。
        let parent_name = dir.file_name().and_then(|s| s.to_str())?;
        if parse_semver_key(parent_name).is_some() {
            return Some(parent_name.to_string());
        }
    }
    let _ = client_path;
    None
}

pub fn auth_file_candidates(domain: WorkBuddyDomain) -> Vec<AuthFileCandidate> {
    auth_file_candidates_for_instance(domain, None)
}

fn inspect_auth_candidate(path: PathBuf, source: &'static str) -> AuthFileCandidate {
    let exists = path.is_file();
    let migrated_path = PathBuf::from(format!("{}.migrated", path.display()));
    let logged_out_path = PathBuf::from(format!("{}.logged-out", path.display()));
    let parent_logged_out = path.parent().map(|d| d.join(".logged-out"));
    let migrated = migrated_path.exists();
    let logged_out = logged_out_path.exists()
        || parent_logged_out.as_ref().is_some_and(|p| p.exists());

    let (size_bytes, modified_at) = if exists {
        match std::fs::metadata(&path) {
            Ok(meta) => {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                (meta.len(), mtime)
            }
            Err(_) => (0, 0),
        }
    } else {
        (0, 0)
    };

    let (format_hint, identity) = if exists {
        sniff_auth_format_and_identity(&path)
    } else {
        (String::new(), None)
    };

    AuthFileCandidate {
        path,
        source,
        exists,
        migrated,
        logged_out,
        size_bytes,
        modified_at,
        format_hint,
        identity,
    }
}

/// 仅探测文件结构类型与非敏感身份摘要，绝不返回任何 token 或密文内容。
fn sniff_auth_format_and_identity(path: &Path) -> (String, Option<AuthIdentitySnapshot>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return ("unreadable".into(), None);
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return ("empty".into(), None);
    }
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        let is_ciphertext_wrapper =
            value.get("ciphertext").is_some() || value.get("encrypted").is_some();
        let is_wb_enc = is_wb_encrypted_field(value.pointer("/auth/accessToken"))
            || is_wb_encrypted_field(value.pointer("/auth/refreshToken"))
            || is_wb_encrypted_field(value.get("accessToken"))
            || is_wb_encrypted_field(value.pointer("/account/nickname"))
            || is_wb_encrypted_field(value.pointer("/account/email"));
        let is_encrypted = is_ciphertext_wrapper || is_wb_enc;
        let encryption_kind = if is_wb_enc {
            "wb-encrypted"
        } else if is_ciphertext_wrapper {
            "ciphertext-wrapper"
        } else {
            ""
        };

        let auth_node = value.get("auth").unwrap_or(&value);
        let account_node = value.get("account").unwrap_or(&value);
        let plain_str = |node: &Value, keys: &[&str]| -> String {
            for k in keys {
                if let Some(s) = node.get(*k).and_then(Value::as_str) {
                    let t = s.trim();
                    if !t.is_empty() {
                        return t.to_string();
                    }
                }
            }
            String::new()
        };

        let key_id = if is_wb_enc {
            super::wb_crypto::extract_first_key_id(&value).unwrap_or_default()
        } else {
            String::new()
        };

        let identity = AuthIdentitySnapshot {
            uid: plain_str(account_node, &["uid", "userId", "user_id", "sub"]),
            email: plain_str(account_node, &["email"]),
            nickname: plain_str(account_node, &["nickname", "nickName", "name"]),
            enterprise_id: plain_str(account_node, &["enterpriseId", "enterprise_id"]),
            enterprise_name: plain_str(account_node, &["enterpriseName", "enterprise_name"]),
            last_login: account_node.get("lastLogin").and_then(Value::as_bool),
            domain: plain_str(auth_node, &["domain"]),
            expires_at: auth_node
                .get("expiresAt")
                .and_then(Value::as_i64)
                .unwrap_or(0),
            last_refresh_time: auth_node
                .get("lastRefreshTime")
                .and_then(Value::as_i64)
                .unwrap_or(0),
            is_encrypted,
            encryption_kind: encryption_kind.to_string(),
            key_id,
            has_accounts_array: value.get("accounts").is_some_and(Value::is_array),
            has_all_accounts_array: value.get("allAccounts").is_some_and(Value::is_array),
        };

        let format = if is_encrypted {
            "encrypted-json"
        } else if value.get("auth").is_some() && value.get("account").is_some() {
            "session-json"
        } else if value.get("accessToken").is_some() || value.get("token").is_some() {
            "token-json"
        } else {
            "json"
        };
        return (format.into(), Some(identity));
    }
    if trimmed.split('.').count() == 3 && !trimmed.contains(' ') {
        return ("jwt".into(), None);
    }
    if trimmed.contains('+') {
        return ("uid-token".into(), None);
    }
    ("raw-token".into(), None)
}

fn is_wb_encrypted_field(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_object)
        .is_some_and(|obj| obj.contains_key("$wbEncrypted") && obj.contains_key("envelope"))
}

fn parse_semver_key(name: &str) -> Option<Vec<u64>> {
    let parts: Option<Vec<u64>> = name.split('.').map(|s| s.parse::<u64>().ok()).collect();
    parts.filter(|v| !v.is_empty())
}

/// Windows 客户端采用顶层 launcher + versions/<ver>/<app>-app.exe 结构；
/// 执行 ELECTRON_RUN_AS_NODE=1 与查找内置 CLI 时需定位到最新版本目录。
#[cfg(any(target_os = "windows", test))]
fn versioned_electron_executable(path: &Path, launcher_name: &str, app_name: &str) -> PathBuf {
    let (install_dir, launcher) = if path.is_dir() {
        (path.to_path_buf(), path.join(launcher_name))
    } else if path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(launcher_name))
    {
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        (dir, path.to_path_buf())
    } else {
        return path.to_path_buf();
    };

    let versions_dir = install_dir.join("versions");
    let Ok(entries) = std::fs::read_dir(&versions_dir) else {
        return launcher;
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let folder = entry.file_name();
            let ver = parse_semver_key(folder.to_str()?)?;
            let exe = entry.path().join(app_name);
            exe.is_file().then_some((ver, exe))
        })
        .max_by(|(l, _), (r, _)| l.cmp(r))
        .map(|(_, exe)| exe)
        .unwrap_or(launcher)
}

#[cfg(target_os = "windows")]
fn is_install_international(executable: &Path) -> Option<bool> {
    use std::io::{BufReader, Read};
    #[derive(Default, serde::Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    struct ProductMeta {
        is_oversea: bool,
        product_name: String,
        application_name: String,
    }
    let parent = executable.parent()?;
    let meta_path = parent.join("resources/app.asar.unpacked/cli/product.json");
    let file = std::fs::File::open(meta_path).ok()?;
    let product: ProductMeta =
        serde_json::from_reader(BufReader::new(file.take(1024 * 1024))).ok()?;
    Some(
        product.is_oversea
            || product.product_name.eq_ignore_ascii_case("WorkBuddy AI")
            || product.application_name.eq_ignore_ascii_case("workbuddy-ai"),
    )
}

#[cfg(target_os = "macos")]
fn is_install_international(executable: &Path) -> Option<bool> {
    let resolved = std::fs::canonicalize(executable).unwrap_or_else(|_| executable.to_path_buf());
    let bundle = resolved.ancestors().find(|p| {
        p.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
    })?;
    let plist_text = std::fs::read_to_string(bundle.join("Contents/Info.plist")).ok()?;
    Some(plist_text.contains("com.workbuddy.workbuddy-ai"))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn is_install_international(_executable: &Path) -> Option<bool> {
    None
}

fn find_bundled_acp_cli(exe: &Path) -> Option<PathBuf> {
    let parent = exe.parent()?;
    for rel in [
        "resources/app.asar.unpacked/cli/dist/codebuddy-lite-wb.mjs",
        "../Resources/app.asar.unpacked/cli/dist/codebuddy-lite-wb.mjs",
    ] {
        let candidate = parent.join(rel);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub(crate) fn resolve_acp_runtime_and_cli(
    domain: WorkBuddyDomain,
    client_path: Option<&Path>,
    node_fallback: Option<&Path>,
) -> (Option<PathBuf>, &'static str, Option<PathBuf>) {
    let expect_intl = domain == WorkBuddyDomain::International;
    let electron_exe = client_path.and_then(|p| {
        #[cfg(target_os = "windows")]
        let resolved = match domain {
            WorkBuddyDomain::Domestic => {
                versioned_electron_executable(p, "WorkBuddy.exe", "WorkBuddy-app.exe")
            }
            WorkBuddyDomain::International => {
                versioned_electron_executable(p, "WorkBuddyAI.exe", "WorkBuddyAI-app.exe")
            }
        };
        #[cfg(not(target_os = "windows"))]
        let resolved = p.to_path_buf();

        // 若读取到 product.json 且与目标域冲突，拒绝误用跨版本客户端。
        if is_install_international(&resolved).is_some_and(|is_intl| is_intl != expect_intl) {
            return None;
        }
        resolved.is_file().then_some(resolved)
    });

    let acp_cli = electron_exe
        .as_deref()
        .and_then(find_bundled_acp_cli)
        .or_else(|| client_path.and_then(find_bundled_acp_cli));

    if let Some(exe) = electron_exe {
        (Some(exe), "electron", acp_cli)
    } else if let Some(node) = node_fallback.filter(|p| p.is_file()) {
        (Some(node.to_path_buf()), "node", acp_cli)
    } else {
        (None, "", acp_cli)
    }
}

fn is_valid_client_for_domain(domain: WorkBuddyDomain, path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let is_node = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("node.exe"));
    if is_node {
        return false;
    }
    let expect_intl = domain == WorkBuddyDomain::International;
    #[cfg(target_os = "windows")]
    let resolved = match domain {
        WorkBuddyDomain::Domestic => {
            versioned_electron_executable(path, "WorkBuddy.exe", "WorkBuddy-app.exe")
        }
        WorkBuddyDomain::International => {
            versioned_electron_executable(path, "WorkBuddyAI.exe", "WorkBuddyAI-app.exe")
        }
    };
    #[cfg(not(target_os = "windows"))]
    let resolved = path.to_path_buf();
    is_install_international(&resolved).map_or(true, |is_intl| is_intl == expect_intl)
}

#[cfg(any(target_os = "windows", test))]
fn windows_launcher_rels(domain: WorkBuddyDomain) -> &'static [&'static str] {
    match domain {
        WorkBuddyDomain::Domestic => &[
            "WorkBuddy\\WorkBuddy.exe",
            "CodeBuddy\\CodeBuddy.exe",
        ],
        WorkBuddyDomain::International => &[
            "WorkBuddy AI\\WorkBuddyAI.exe",
            "workbuddy-ai\\WorkBuddyAI.exe",
            "WorkBuddyAI\\WorkBuddyAI.exe",
            "WorkBuddy AI\\WorkBuddy AI.exe",
        ],
    }
}

#[cfg(any(target_os = "windows", test))]
fn windows_launcher_names(domain: WorkBuddyDomain) -> &'static [&'static str] {
    match domain {
        WorkBuddyDomain::Domestic => &["WorkBuddy.exe", "CodeBuddy.exe"],
        WorkBuddyDomain::International => &["WorkBuddyAI.exe", "WorkBuddy AI.exe"],
    }
}

/// 解析 Windows 注册表 `DisplayIcon` / `UninstallString` / `InstallLocation` 中包含的可执行路径。
#[cfg(any(target_os = "windows", test))]
fn extract_path_from_registry_value(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let extracted = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or("").trim()
    } else if let Some(idx) = trimmed.to_ascii_lowercase().find(".exe") {
        trimmed[..idx + 4].trim()
    } else {
        trimmed.split(',').next().unwrap_or("").trim()
    };
    let cleaned = extracted.trim_matches('"').trim();
    (!cleaned.is_empty()).then(|| PathBuf::from(cleaned))
}

/// 若路径指向 `versions\<ver>\WorkBuddy-app.exe` 等内部版本程序，优先回溯到顶层 launcher。
#[cfg(any(target_os = "windows", test))]
fn resolve_launcher_from_versioned_app(domain: WorkBuddyDomain, exe_path: &Path) -> PathBuf {
    let lower = exe_path.to_string_lossy().to_ascii_lowercase();
    let app_name = match domain {
        WorkBuddyDomain::Domestic => "workbuddy-app.exe",
        WorkBuddyDomain::International => "workbuddyai-app.exe",
    };
    if lower.ends_with(app_name) {
        if let Some(version_dir) = exe_path.parent() {
            if let Some(versions_root) = version_dir.parent() {
                let is_versions_dir = versions_root
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("versions"));
                if is_versions_dir {
                    if let Some(install_root) = versions_root.parent() {
                        for launcher in windows_launcher_names(domain) {
                            let candidate = install_root.join(launcher);
                            if candidate.is_file() {
                                return candidate;
                            }
                        }
                    }
                }
            }
        }
    }
    exe_path.to_path_buf()
}

#[cfg(windows)]
fn registry_client_candidates(domain: WorkBuddyDomain) -> Vec<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;

    let mut candidates = Vec::new();
    let launchers = windows_launcher_names(domain);
    let expect_intl = domain == WorkBuddyDomain::International;

    let uninstall_roots = [
        (HKEY_CURRENT_USER, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
    ];

    for (hive, subkey_path) in uninstall_roots {
        let Ok(root) = RegKey::predef(hive).open_subkey_with_flags(subkey_path, KEY_READ) else {
            continue;
        };
        for name in root.enum_keys().flatten() {
            let Ok(entry) = root.open_subkey_with_flags(&name, KEY_READ) else {
                continue;
            };
            let display_name: String = entry.get_value("DisplayName").unwrap_or_default();
            let lower_name = display_name.to_ascii_lowercase();
            let is_wb_family =
                lower_name.contains("workbuddy") || lower_name.contains("codebuddy");
            if !is_wb_family {
                continue;
            }
            let name_looks_intl =
                lower_name.contains("workbuddy ai") || lower_name.contains("workbuddyai");
            if name_looks_intl != expect_intl {
                continue;
            }

            if let Ok(icon_raw) = entry.get_value::<String, _>("DisplayIcon") {
                if let Some(p) = extract_path_from_registry_value(&icon_raw) {
                    let is_uninstall = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.to_ascii_lowercase().starts_with("uninstall"));
                    if !is_uninstall {
                        candidates.push(p);
                    }
                }
            }
            if let Ok(install_raw) = entry.get_value::<String, _>("InstallLocation") {
                if let Some(dir) = extract_path_from_registry_value(&install_raw) {
                    for launcher in launchers {
                        candidates.push(dir.join(launcher));
                    }
                }
            }
            if let Ok(uninstall_raw) = entry.get_value::<String, _>("UninstallString") {
                if let Some(uninst) = extract_path_from_registry_value(&uninstall_raw) {
                    if let Some(dir) = uninst.parent() {
                        for launcher in launchers {
                            candidates.push(dir.join(launcher));
                        }
                    }
                }
            }
        }
    }

    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for launcher in launchers {
            let key_path = format!(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{launcher}"
            );
            if let Ok(key) = RegKey::predef(hive).open_subkey_with_flags(&key_path, KEY_READ) {
                if let Ok(val) = key.get_value::<String, _>("") {
                    if let Some(p) = extract_path_from_registry_value(&val) {
                        candidates.push(p);
                    }
                }
            }
        }
    }

    candidates
}

#[cfg(windows)]
fn fixed_drive_client_candidates(domain: WorkBuddyDomain) -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    const DRIVE_FIXED: u32 = 3;

    let mut candidates = Vec::new();
    let rels = windows_launcher_rels(domain);
    let subdirs = [
        "",
        "Programs",
        "Program Files",
        "Program Files (x86)",
        "Software",
        "Apps",
        "Tools",
    ];
    let mask = unsafe { GetLogicalDrives() };
    for idx in 0..26u32 {
        if (mask & (1 << idx)) == 0 {
            continue;
        }
        let letter = (b'A' + idx as u8) as char;
        let root_str = format!("{letter}:\\");
        let wide: Vec<u16> = root_str.encode_utf16().chain(std::iter::once(0)).collect();
        if unsafe { GetDriveTypeW(wide.as_ptr()) } != DRIVE_FIXED {
            continue;
        }
        let root = PathBuf::from(&root_str);
        for sub in subdirs {
            let base = if sub.is_empty() {
                root.clone()
            } else {
                root.join(sub)
            };
            for rel in rels {
                candidates.push(base.join(rel));
            }
        }
    }
    candidates
}

pub(crate) fn find_client_executable(domain: WorkBuddyDomain, custom: &str) -> Option<PathBuf> {
    // 1. 优先读取用户显式配置的路径，过滤误填 node.exe 或跨版本客户端。
    if !custom.trim().is_empty() {
        let p = PathBuf::from(custom.trim());
        if is_valid_client_for_domain(domain, &p) {
            return Some(p);
        }
    }

    // 2. 检查默认安装目录。
    let mut candidates = Vec::new();
    #[cfg(windows)]
    {
        let mut roots = Vec::new();
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            roots.push(local.join("Programs"));
            roots.push(local);
        }
        if let Some(prog) = std::env::var_os("ProgramFiles").map(PathBuf::from) {
            roots.push(prog);
        }
        if let Some(prog86) = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from) {
            roots.push(prog86);
        }
        let rels = windows_launcher_rels(domain);
        for root in roots {
            for rel in rels {
                candidates.push(root.join(rel));
            }
        }
        // 3. Windows 注册表（Uninstall / App Paths），覆盖自定义盘符与目录安装。
        candidates.extend(registry_client_candidates(domain));
    }
    #[cfg(target_os = "macos")]
    {
        let home = home_path();
        let apps: &[&str] = match domain {
            WorkBuddyDomain::Domestic => &["WorkBuddy.app", "CodeBuddy.app"],
            WorkBuddyDomain::International => &["WorkBuddy AI.app", "WorkBuddyAI.app"],
        };
        for app in apps {
            candidates.push(PathBuf::from("/Applications").join(app));
            if home.is_absolute() {
                candidates.push(home.join("Applications").join(app));
            }
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let names: &[&str] = match domain {
            WorkBuddyDomain::Domestic => &["workbuddy", "WorkBuddy", "codebuddy"],
            WorkBuddyDomain::International => &["workbuddy-ai", "WorkBuddyAI"],
        };
        for name in names {
            if let Some(found) = which_in_path(name) {
                candidates.push(found);
            }
        }
    }

    if let Some(found) = candidates
        .into_iter()
        .find(|p| is_valid_client_for_domain(domain, p))
    {
        return Some(found);
    }

    // 4. 补充检查正在运行的客户端进程路径（含 versions/<ver>/*-app.exe）。
    if let Some(running) = find_running_client_path(domain) {
        if is_valid_client_for_domain(domain, &running) {
            return Some(running);
        }
    }

    // 5. 最后浅层扫描其他本地磁盘常见安装目录（兼容无注册表的便携版）。
    #[cfg(windows)]
    if let Some(found) = fixed_drive_client_candidates(domain)
        .into_iter()
        .find(|p| is_valid_client_for_domain(domain, p))
    {
        return Some(found);
    }

    None
}

fn find_cli_executable(
    domain: WorkBuddyDomain,
    custom: &str,
    client_path: Option<&Path>,
) -> Option<PathBuf> {
    if !custom.trim().is_empty() {
        let p = PathBuf::from(custom.trim());
        if p.is_file() {
            return Some(p);
        }
    }

    let names: &[&str] = match domain {
        WorkBuddyDomain::Domestic => &["workbuddy", "codebuddy", "cbc"],
        WorkBuddyDomain::International => &["workbuddy-ai", "workbuddy"],
    };
    for name in names {
        if let Some(found) = which_in_path(name) {
            return Some(found);
        }
    }

    // 检查 npm 全局目录与客户端内置 CLI 目录。
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
            for name in names {
                for ext in [".cmd", ".exe", ""] {
                    let p = appdata.join("npm").join(format!("{name}{ext}"));
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
        if let Some(client) = client_path {
            let mut dirs = Vec::new();
            if let Some(dir) = client.parent() {
                dirs.push(dir.to_path_buf());
            }
            let versioned = match domain {
                WorkBuddyDomain::Domestic => {
                    versioned_electron_executable(client, "WorkBuddy.exe", "WorkBuddy-app.exe")
                }
                WorkBuddyDomain::International => {
                    versioned_electron_executable(client, "WorkBuddyAI.exe", "WorkBuddyAI-app.exe")
                }
            };
            if let Some(dir) = versioned.parent() {
                if !dirs.iter().any(|existing| existing == dir) {
                    dirs.push(dir.to_path_buf());
                }
            }
            for dir in dirs {
                for rel in [
                    "resources\\app\\node_modules\\.bin\\codebuddy.cmd",
                    "resources\\cli\\workbuddy.exe",
                    "resources\\cli\\codebuddy.exe",
                    "bin\\codebuddy.cmd",
                    "bin\\workbuddy.cmd",
                ] {
                    let p = dir.join(rel);
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

pub(crate) fn find_node_binary(custom: &str) -> Option<PathBuf> {
    if !custom.trim().is_empty() {
        let p = PathBuf::from(custom.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    which_in_path("node")
}

fn which_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    #[cfg(windows)]
    let exts: &[&str] = &[".exe", ".cmd", ".bat", ""];
    #[cfg(not(windows))]
    let exts: &[&str] = &[""];

    for dir in std::env::split_paths(&path_var) {
        for ext in exts {
            let candidate = if name.ends_with(ext) {
                dir.join(name)
            } else {
                dir.join(format!("{name}{ext}"))
            };
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn read_binary_version(path: &Path) -> Option<String> {
    let mut cmd = std::process::Command::new(path);
    cmd.arg("--version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        (!err.is_empty()).then_some(err.lines().next().unwrap_or("").to_string())
    } else {
        Some(text.lines().next().unwrap_or("").to_string())
    }
}

#[cfg(windows)]
fn process_exe_path(pid: u32) -> Option<PathBuf> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Module32FirstW, MODULEENTRY32W, TH32CS_SNAPMODULE,
        TH32CS_SNAPMODULE32,
    };

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry = MODULEENTRY32W {
            dwSize: std::mem::size_of::<MODULEENTRY32W>() as u32,
            ..std::mem::zeroed()
        };
        let path = if Module32FirstW(snap, &mut entry) != 0 {
            let len = entry
                .szExePath
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExePath.len());
            let raw = String::from_utf16_lossy(&entry.szExePath[..len]);
            let p = PathBuf::from(raw);
            p.is_file().then_some(p)
        } else {
            None
        };
        CloseHandle(snap);
        path
    }
}

#[cfg(windows)]
fn running_process_targets(domain: WorkBuddyDomain) -> &'static [&'static str] {
    match domain {
        WorkBuddyDomain::Domestic => &["workbuddy.exe", "workbuddy-app.exe", "codebuddy.exe"],
        WorkBuddyDomain::International => {
            &["workbuddyai.exe", "workbuddyai-app.exe", "workbuddy ai.exe"]
        }
    }
}

#[cfg(windows)]
fn find_running_client_path(domain: WorkBuddyDomain) -> Option<PathBuf> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let targets = running_process_targets(domain);

    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..std::mem::zeroed()
        };
        let mut found: Option<PathBuf> = None;
        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
                if targets.iter().any(|t| *t == name) {
                    if let Some(exe_path) = process_exe_path(entry.th32ProcessID) {
                        let resolved = resolve_launcher_from_versioned_app(domain, &exe_path);
                        if is_valid_client_for_domain(domain, &resolved) {
                            found = Some(resolved);
                            break;
                        }
                    }
                }
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);
        found
    }
}

#[cfg(not(windows))]
fn find_running_client_path(_domain: WorkBuddyDomain) -> Option<PathBuf> {
    None
}

#[cfg(windows)]
pub(crate) fn is_desktop_client_running(domain: WorkBuddyDomain) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let targets = running_process_targets(domain);

    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..std::mem::zeroed()
        };
        let mut found = false;
        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
                if targets.iter().any(|t| *t == name) {
                    found = true;
                    break;
                }
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);
        found
    }
}

#[cfg(not(windows))]
fn is_desktop_client_running(_domain: WorkBuddyDomain) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versioned_electron_picks_latest_semver_for_domestic_and_international() {
        let root = std::env::temp_dir().join(format!(
            "monkey-thief-wb-detect-{}",
            uuid::Uuid::new_v4()
        ));
        let domestic_launcher = root.join("domestic/WorkBuddy.exe");
        let intl_launcher = root.join("intl/WorkBuddyAI.exe");
        std::fs::create_dir_all(domestic_launcher.parent().unwrap()).unwrap();
        std::fs::create_dir_all(intl_launcher.parent().unwrap()).unwrap();
        std::fs::write(&domestic_launcher, b"stub").unwrap();
        std::fs::write(&intl_launcher, b"stub").unwrap();

        for ver in ["5.9.1", "5.12.5", "pending"] {
            let d = root.join("domestic/versions").join(ver);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("WorkBuddy-app.exe"), b"stub").unwrap();

            let i = root.join("intl/versions").join(ver);
            std::fs::create_dir_all(&i).unwrap();
            std::fs::write(i.join("WorkBuddyAI-app.exe"), b"stub").unwrap();
        }
        let d_cli = root.join("domestic/versions/5.12.5/resources/app.asar.unpacked/cli/dist/codebuddy-lite-wb.mjs");
        std::fs::create_dir_all(d_cli.parent().unwrap()).unwrap();
        std::fs::write(&d_cli, b"// cli").unwrap();

        let i_cli = root.join("intl/versions/5.12.5/resources/app.asar.unpacked/cli/dist/codebuddy-lite-wb.mjs");
        std::fs::create_dir_all(i_cli.parent().unwrap()).unwrap();
        std::fs::write(&i_cli, b"// cli").unwrap();

        let d_exe = versioned_electron_executable(&domestic_launcher, "WorkBuddy.exe", "WorkBuddy-app.exe");
        assert_eq!(d_exe, root.join("domestic/versions/5.12.5/WorkBuddy-app.exe"));
        let i_exe = versioned_electron_executable(&intl_launcher, "WorkBuddyAI.exe", "WorkBuddyAI-app.exe");
        assert_eq!(i_exe, root.join("intl/versions/5.12.5/WorkBuddyAI-app.exe"));

        let (rt_d, kind_d, cli_d) =
            resolve_acp_runtime_and_cli(WorkBuddyDomain::Domestic, Some(&domestic_launcher), None);
        assert_eq!(kind_d, "electron");
        assert_eq!(rt_d.as_deref(), Some(d_exe.as_path()));
        assert_eq!(cli_d.as_deref(), Some(d_cli.as_path()));

        let (rt_i, kind_i, cli_i) =
            resolve_acp_runtime_and_cli(WorkBuddyDomain::International, Some(&intl_launcher), None);
        assert_eq!(kind_i, "electron");
        assert_eq!(rt_i.as_deref(), Some(i_exe.as_path()));
        assert_eq!(cli_i.as_deref(), Some(i_cli.as_path()));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_registry_values_and_resolves_launcher_from_versioned_app() {
        assert_eq!(
            extract_path_from_registry_value(r"D:\WorkBuddy\WorkBuddy.exe,0"),
            Some(PathBuf::from(r"D:\WorkBuddy\WorkBuddy.exe"))
        );
        assert_eq!(
            extract_path_from_registry_value(
                r#""D:\WorkBuddy AI\Uninstall WorkBuddyAI.exe" /currentuser"#
            ),
            Some(PathBuf::from(r"D:\WorkBuddy AI\Uninstall WorkBuddyAI.exe"))
        );
        assert_eq!(
            extract_path_from_registry_value(r"D:\WorkBuddy\WorkBuddy.exe /arg"),
            Some(PathBuf::from(r"D:\WorkBuddy\WorkBuddy.exe"))
        );
        assert_eq!(extract_path_from_registry_value("   "), None);

        let root = std::env::temp_dir().join(format!(
            "monkey-thief-wb-launcher-{}",
            uuid::Uuid::new_v4()
        ));
        let launcher = root.join("WorkBuddy.exe");
        let app = root.join("versions/5.13.2/WorkBuddy-app.exe");
        std::fs::create_dir_all(app.parent().unwrap()).unwrap();
        std::fs::write(&launcher, b"stub").unwrap();
        std::fs::write(&app, b"stub").unwrap();

        assert_eq!(
            resolve_launcher_from_versioned_app(WorkBuddyDomain::Domestic, &app),
            launcher
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn auto_detects_installed_workbuddy_clients_without_manual_path() {
        let domestic = find_client_executable(WorkBuddyDomain::Domestic, "");
        let intl = find_client_executable(WorkBuddyDomain::International, "");
        if Path::new(r"D:\WorkBuddy\WorkBuddy.exe").is_file() {
            assert!(domestic.is_some(), "domestic WorkBuddy should be auto-detected");
            let (rt, kind, cli) =
                resolve_acp_runtime_and_cli(WorkBuddyDomain::Domestic, domestic.as_deref(), None);
            assert_eq!(kind, "electron");
            assert!(rt.is_some());
            assert!(cli.is_some());
        }
        if Path::new(r"D:\WorkBuddyAI\WorkBuddyAI.exe").is_file() {
            assert!(intl.is_some(), "international WorkBuddy AI should be auto-detected");
        }
    }
}
