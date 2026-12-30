use super::{
    cli::{inspect_cli, parse_cli_version},
    error::{
        coded, strip_code_prefix, AGY_ACCOUNT_MISMATCH, AGY_LOGIN_REQUIRED, AGY_NOT_FOUND,
        AGY_VERSION_UNSUPPORTED,
    },
    identity::{check_login_status, decode_id_token, verify_identity_match},
    profile::{format_cli_token_payload, normalize_token_json, AuthMode, IsolatedProfile},
    renewal::renew_with_cli,
};
use crate::api::{antigravity, google_account, proxy};
use crate::core::{database, error::ManagerError, paths::AppPaths, service_provider_store as store};
use serde_json::{json, Value};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// Cockpit Tools v1.7.2 手动本机导入要求的客户端最低版本。
pub(crate) const MIN_DESKTOP_IMPORT_VERSION: (u64, u64, u64) = (2, 42, 0);
pub(crate) const MIN_IDE_IMPORT_VERSION: (u64, u64, u64) = (2, 7, 0);

const UNIFIED_CREDENTIAL_TARGET: &str = "gemini:antigravity-unified";
const LEGACY_CREDENTIAL_TARGET: &str = "gemini:antigravity";
const UNIFIED_SESSION_MARKER: &str = "antigravity-unified-session";
const FILE_UNIFIED_SESSION_MARKER: &str = "jetski-standalone-oauth-token-unified-session";
const UNIFIED_FALLBACK_FILE: &str = "jetski-standalone-oauth-token-unified";
const LEGACY_FALLBACK_FILE: &str = "jetski-standalone-oauth-token";
const KEYRING_UNAVAILABLE_CACHE: &str = "antigravity-keyring-unavailable";
const KEYRING_CACHE_TTL: Duration = Duration::from_secs(3600);
const ACCESS_TOKEN_LEEWAY_SECS: i64 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CredentialSlotKind {
    Unified,
    Legacy,
}

impl CredentialSlotKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Unified => "unified",
            Self::Legacy => "legacy",
        }
    }

    pub(crate) fn target_name(self) -> &'static str {
        match self {
            Self::Unified => UNIFIED_CREDENTIAL_TARGET,
            Self::Legacy => LEGACY_CREDENTIAL_TARGET,
        }
    }

    pub(crate) fn fallback_filename(self) -> &'static str {
        match self {
            Self::Unified => UNIFIED_FALLBACK_FILE,
            Self::Legacy => LEGACY_FALLBACK_FILE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LocalCredentialSource {
    CredentialManager,
    FallbackFile,
}

impl LocalCredentialSource {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::CredentialManager => "credential_manager",
            Self::FallbackFile => "fallback_file",
        }
    }

    pub(crate) fn label(self, slot: CredentialSlotKind) -> &'static str {
        match (self, slot) {
            (Self::CredentialManager, CredentialSlotKind::Unified) => {
                "系统凭据管理器（统一槽）"
            }
            (Self::CredentialManager, CredentialSlotKind::Legacy) => "系统凭据管理器（旧槽）",
            (Self::FallbackFile, CredentialSlotKind::Unified) => "本地回退文件（统一槽）",
            (Self::FallbackFile, CredentialSlotKind::Legacy) => "本地回退文件（旧槽）",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SlotSelection {
    slot: CredentialSlotKind,
    marker_name: &'static str,
    marker_present: bool,
    fallback_path: PathBuf,
    skip_keyring: bool,
    skip_keyring_reason: &'static str,
}

#[derive(Clone, Debug)]
struct LocalCredentialCandidate {
    slot: CredentialSlotKind,
    source: LocalCredentialSource,
    normalized: Value,
    is_unified: bool,
    has_refresh_token: bool,
    email: Option<String>,
    subject: Option<String>,
    name: Option<String>,
    picture: Option<String>,
    expires_at: Option<i64>,
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from)
}

fn force_file_token_storage() -> bool {
    env::var("AGY_CLI_FORCE_FILE_TOKEN_STORAGE")
        .ok()
        .map(|value| {
            let trimmed = value.trim();
            trimmed == "1" || trimmed.eq_ignore_ascii_case("true")
        })
        .unwrap_or(false)
}

fn is_keyring_unavailable_recent(gemini_dir: &Path, now: SystemTime) -> bool {
    let cache_path = gemini_dir.join("cache").join(KEYRING_UNAVAILABLE_CACHE);
    let Ok(metadata) = fs::metadata(cache_path) else {
        return false;
    };
    let Ok(modified) = metadata.modified() else {
        return false;
    };
    match now.duration_since(modified) {
        Ok(age) => age <= KEYRING_CACHE_TTL,
        // 文件时间戳略超前于系统时间时仍按近期不可用处理，避免误调凭据管理器。
        Err(_) => true,
    }
}

fn resolve_slot_selection(
    gemini_dir: &Path,
    force_file: bool,
    now: SystemTime,
) -> SlotSelection {
    let keyring_cache_recent = is_keyring_unavailable_recent(gemini_dir, now);
    let (skip_keyring, skip_keyring_reason) = if force_file {
        (true, "force_file_storage")
    } else if keyring_cache_recent {
        (true, "keyring_unavailable_cache")
    } else {
        (false, "")
    };
    let marker_name = if force_file {
        FILE_UNIFIED_SESSION_MARKER
    } else {
        UNIFIED_SESSION_MARKER
    };
    let marker_present = gemini_dir.join(marker_name).exists();
    let slot = if marker_present {
        CredentialSlotKind::Unified
    } else {
        CredentialSlotKind::Legacy
    };
    SlotSelection {
        slot,
        marker_name,
        marker_present,
        fallback_path: gemini_dir.join(slot.fallback_filename()),
        skip_keyring,
        skip_keyring_reason,
    }
}

fn is_client_version_supported(version: Option<&str>, ide: bool) -> bool {
    let Some(parsed) = version.and_then(parse_cli_version) else {
        return false;
    };
    let min = if ide {
        MIN_IDE_IMPORT_VERSION
    } else {
        MIN_DESKTOP_IMPORT_VERSION
    };
    parsed >= min
}

fn min_version_text(ide: bool) -> String {
    let (major, minor, patch) = if ide {
        MIN_IDE_IMPORT_VERSION
    } else {
        MIN_DESKTOP_IMPORT_VERSION
    };
    format!("{major}.{minor}.{patch}")
}

fn evaluate_credential_candidate(
    slot: CredentialSlotKind,
    source: LocalCredentialSource,
    raw: Value,
) -> LocalCredentialCandidate {
    let normalized = normalize_token_json(&raw);
    let jwt = normalized["id_token"]
        .as_str()
        .map(decode_id_token)
        .unwrap_or_default();
    let email = jwt.email.clone().or_else(|| {
        normalized["id_token_email"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    });
    let has_refresh_token = !normalized["refresh_token"]
        .as_str()
        .unwrap_or("")
        .trim()
        .is_empty();
    let explicit_unified = normalized.get("unified").and_then(Value::as_bool);
    let scope = normalized["scope"].as_str().unwrap_or("");
    let has_unified_scope = scope.contains("https://www.googleapis.com/auth/cloud-platform")
        || scope.contains("https://www.googleapis.com/auth/generative-language")
        || scope.contains("https://www.googleapis.com/auth/cclog");
    let has_unified_hint = explicit_unified == Some(true) || has_unified_scope;
    let is_unified = match (slot, explicit_unified) {
        (_, Some(false)) => false,
        (CredentialSlotKind::Unified, _) => true,
        (CredentialSlotKind::Legacy, _) => has_unified_hint,
    };
    let expires_at = normalized["expires_at"].as_i64();

    LocalCredentialCandidate {
        slot,
        source,
        normalized,
        is_unified,
        has_refresh_token,
        email,
        subject: jwt.subject,
        name: jwt.name,
        picture: jwt.picture,
        expires_at,
    }
}

fn parse_credential_bytes(bytes: &[u8], origin: &str) -> Result<Value, ManagerError> {
    serde_json::from_slice::<Value>(bytes).map_err(|_| {
        coded(
            AGY_LOGIN_REQUIRED,
            format!("选定凭据槽（{origin}）存在但 JSON 解析失败，已中止读取"),
        )
    })
}

fn read_fallback_file(path: &Path) -> Result<Option<Value>, ManagerError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(parse_credential_bytes(
            &bytes,
            &path.file_name().unwrap_or_default().to_string_lossy(),
        )?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(coded(
            AGY_LOGIN_REQUIRED,
            format!("读取本地回退凭据文件失败：{error}"),
        )),
    }
}

/// 严格按选定的单个槽位读取本机凭据，绝不跨槽回退；存在但解析失败时立即报错。
fn read_selected_slot(
    selection: &SlotSelection,
) -> Result<Option<LocalCredentialCandidate>, ManagerError> {
    let target = selection.slot.target_name();
    if !selection.skip_keyring {
        if let Some(bytes) = antigravity::read_windows_credential(target)? {
            let raw = parse_credential_bytes(&bytes, target)?;
            return Ok(Some(evaluate_credential_candidate(
                selection.slot,
                LocalCredentialSource::CredentialManager,
                raw,
            )));
        }
    }

    if let Some(raw) = read_fallback_file(&selection.fallback_path)? {
        return Ok(Some(evaluate_credential_candidate(
            selection.slot,
            LocalCredentialSource::FallbackFile,
            raw,
        )));
    }

    Ok(None)
}

/// 返回本机 Antigravity 客户端与当前选中槽位登录态的脱敏摘要（不含任何 Token 明文）。
pub(crate) fn detect_local_sources() -> Value {
    let clients = antigravity::installed_clients()
        .into_iter()
        .map(|mut client| {
            let ide = client["id"].as_str() == Some("antigravity-ide");
            let version = client["version"].as_str();
            let supports_import = is_client_version_supported(version, ide);
            client["supportsLocalImport"] = json!(supports_import);
            client["minImportVersion"] = json!(min_version_text(ide));
            client
        })
        .collect::<Vec<_>>();

    let Some(home) = home_dir() else {
        return json!({
            "clients": clients,
            "credential": {
                "found": false,
                "importable": false,
                "reason": "无法确定当前用户目录",
            },
            "minDesktopVersion": min_version_text(false),
            "minIdeVersion": min_version_text(true),
        });
    };

    let gemini_dir = home.join(".gemini");
    let selection =
        resolve_slot_selection(&gemini_dir, force_file_token_storage(), SystemTime::now());
    let now = chrono::Utc::now().timestamp();

    let credential = match read_selected_slot(&selection) {
        Ok(Some(candidate)) => {
            let expired = candidate
                .expires_at
                .map(|exp| exp <= now + ACCESS_TOKEN_LEEWAY_SECS)
                .unwrap_or(true);
            let importable = candidate.is_unified && candidate.has_refresh_token;
            let reason = if !candidate.is_unified {
                "当前选中的是旧槽凭据（gemini:antigravity），本机导入仅支持统一 OAuth"
            } else if !candidate.has_refresh_token {
                "检测到登录态但缺少 refresh_token，无法自动续期"
            } else {
                ""
            };
            json!({
                "found": true,
                "importable": importable,
                "source": candidate.source.as_str(),
                "sourceLabel": candidate.source.label(candidate.slot),
                "selectedSlot": selection.slot.as_str(),
                "credentialTarget": selection.slot.target_name(),
                "fallbackFile": selection.slot.fallback_filename(),
                "markerName": selection.marker_name,
                "markerPresent": selection.marker_present,
                "skipKeyring": selection.skip_keyring,
                "skipKeyringReason": selection.skip_keyring_reason,
                "isUnified": candidate.is_unified,
                "hasRefreshToken": candidate.has_refresh_token,
                "email": candidate.email,
                "expiresAt": candidate.expires_at,
                "expired": expired,
                "reason": reason,
            })
        }
        Ok(None) => json!({
            "found": false,
            "importable": false,
            "selectedSlot": selection.slot.as_str(),
            "credentialTarget": selection.slot.target_name(),
            "fallbackFile": selection.slot.fallback_filename(),
            "markerName": selection.marker_name,
            "markerPresent": selection.marker_present,
            "skipKeyring": selection.skip_keyring,
            "skipKeyringReason": selection.skip_keyring_reason,
            "reason": format!(
                "未在当前槽位（{}）检测到本机登录凭据",
                selection.slot.target_name()
            ),
        }),
        Err(error) => json!({
            "found": false,
            "importable": false,
            "selectedSlot": selection.slot.as_str(),
            "credentialTarget": selection.slot.target_name(),
            "fallbackFile": selection.slot.fallback_filename(),
            "markerName": selection.marker_name,
            "markerPresent": selection.marker_present,
            "skipKeyring": selection.skip_keyring,
            "skipKeyringReason": selection.skip_keyring_reason,
            "reason": strip_code_prefix(&error.to_string()),
        }),
    };

    json!({
        "clients": clients,
        "credential": credential,
        "minDesktopVersion": min_version_text(false),
        "minIdeVersion": min_version_text(true),
    })
}

fn validate_selected_client(client_id: &str) -> Result<(), ManagerError> {
    if client_id.is_empty() {
        return Ok(());
    }
    let ide = client_id == "antigravity-ide";
    if client_id != "antigravity" && !ide {
        return Err(coded(
            AGY_LOGIN_REQUIRED,
            "请选择有效的本机导入来源（Antigravity 或 Antigravity IDE）",
        ));
    }
    let clients = antigravity::installed_clients();
    let Some(client) = clients
        .iter()
        .find(|item| item["id"].as_str() == Some(client_id))
    else {
        let name = if ide {
            "Antigravity IDE"
        } else {
            "Antigravity"
        };
        return Err(coded(
            AGY_LOGIN_REQUIRED,
            format!("未检测到本机安装 {name}"),
        ));
    };
    let version = client["version"].as_str();
    if !is_client_version_supported(version, ide) {
        let name = if ide {
            "Antigravity IDE"
        } else {
            "Antigravity"
        };
        let min = min_version_text(ide);
        let current = version.unwrap_or("未知");
        return Err(coded(
            AGY_VERSION_UNSUPPORTED,
            format!("{name} 当前版本（{current}）低于本机导入最低要求（{min}），请升级后重试"),
        ));
    }
    Ok(())
}

/// 从本机 Antigravity 当前选定凭据槽导入统一 OAuth 凭据，经 agy 续期与 --status 校验后加密入库。
pub(crate) async fn import_local_account(
    paths: &AppPaths,
    configured_cli_path: &str,
    payload: &Value,
) -> Result<Value, ManagerError> {
    let service_mode = store::active(paths)?;
    let mode_generation = store::generation(&database::open(paths)?)?;

    let client_id = payload["clientId"].as_str().unwrap_or("").trim();
    validate_selected_client(client_id)?;

    let proxy_url = payload["proxy"].as_str().unwrap_or("").trim().to_string();
    proxy::http_client(&proxy_url)?;

    let target = payload["providerId"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string();
    let (expected_email, expected_subject) = if !target.is_empty() {
        let existing = google_account::find_account(paths, &target)?;
        (
            existing["google"]["email"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned),
            existing["google"]["subject"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned),
        )
    } else {
        (None, None)
    };

    let cli_info = inspect_cli(configured_cli_path).await;
    let cli_path = cli_info
        .path
        .clone()
        .ok_or_else(|| coded(AGY_NOT_FOUND, &cli_info.message))?;
    if !cli_info.supports_unified_login() {
        return Err(coded(AGY_VERSION_UNSUPPORTED, &cli_info.message));
    }
    let cli_version = cli_info.version.clone().unwrap_or_default();

    let home = home_dir().ok_or_else(|| coded(AGY_LOGIN_REQUIRED, "无法确定当前用户目录"))?;
    let selection =
        resolve_slot_selection(&home.join(".gemini"), force_file_token_storage(), SystemTime::now());
    let candidate = read_selected_slot(&selection)?.ok_or_else(|| {
        coded(
            AGY_LOGIN_REQUIRED,
            format!(
                "未在当前槽位（{}）检测到本机登录凭据，请先在官方客户端登录或改用浏览器授权",
                selection.slot.target_name()
            ),
        )
    })?;
    if !candidate.is_unified {
        return Err(coded(
            AGY_LOGIN_REQUIRED,
            "选定凭据为旧版 OAuth 格式，手动导入仅支持统一 OAuth 登录态，请改用浏览器授权",
        ));
    }
    if !candidate.has_refresh_token {
        return Err(coded(
            AGY_LOGIN_REQUIRED,
            "选定凭据缺少 refresh_token，请先在官方客户端重新登录或改用浏览器授权",
        ));
    }

    let expected_identity_email = expected_email.as_deref().or(candidate.email.as_deref());
    let now = chrono::Utc::now().timestamp();
    let access_empty = candidate.normalized["access_token"]
        .as_str()
        .unwrap_or("")
        .trim()
        .is_empty();
    let access_expired = candidate
        .expires_at
        .map(|exp| exp <= now + ACCESS_TOKEN_LEEWAY_SECS)
        .unwrap_or(true);

    // Access Token 缺失或快过期时，在隔离环境运行 agy usage --json 触发续期。
    let mut tokens = if access_empty || access_expired {
        renew_with_cli(
            &cli_path,
            &proxy_url,
            &candidate.normalized,
            expected_identity_email,
            AuthMode::Unified,
        )
        .await?
    } else {
        candidate.normalized.clone()
    };

    // 在全新隔离 profile 中用 agy login --status 实测凭据身份，不污染桌面版登录态。
    let verify_profile = IsolatedProfile::create()?;
    verify_profile.write_token_file(AuthMode::Unified, &format_cli_token_payload(&tokens))?;
    let status_email =
        check_login_status(&cli_path, &verify_profile, AuthMode::Unified, &proxy_url).await?;
    drop(verify_profile);

    let jwt = tokens["id_token"]
        .as_str()
        .map(decode_id_token)
        .unwrap_or_default();
    let subject = jwt
        .subject
        .or(candidate.subject)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| coded(AGY_LOGIN_REQUIRED, "无法获取稳定的 Google 账号标识（subject）"))?;
    if let Some(expected_sub) = expected_subject.as_deref().filter(|s| !s.is_empty()) {
        if expected_sub != subject {
            return Err(coded(
                AGY_ACCOUNT_MISMATCH,
                "本机登录账号与待更新的 Google 账号不一致，已拒绝覆盖原有账号",
            ));
        }
    }
    let email = jwt
        .email
        .or(candidate.email)
        .unwrap_or_else(|| status_email.clone());
    verify_identity_match(
        Some(&status_email),
        Some(email.as_str()),
        expected_email.as_deref(),
    )?;

    if tokens["expires_at"].as_i64().unwrap_or(0) <= 0 {
        tokens["expires_at"] = json!(chrono::Utc::now().timestamp() + 3600);
    }
    tokens["auth_provider"] = json!("agy_cli");
    tokens["auth_mode"] = json!(AuthMode::Unified.as_str());
    tokens["auth_version"] = json!(1);
    if !cli_version.is_empty() {
        tokens["cli_version"] = json!(cli_version);
    }

    let name = jwt
        .name
        .or(candidate.name)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| email.clone());
    let picture = jwt.picture.or(candidate.picture).unwrap_or_default();
    let now_ms = chrono::Utc::now().timestamp_millis();

    let provider_id = google_account::save_agy_login(
        paths,
        &target,
        &subject,
        &email,
        &name,
        &picture,
        &proxy_url,
        AuthMode::Unified.as_str(),
        &cli_version,
        now_ms,
        &tokens,
        mode_generation,
        service_mode,
    )?;

    // 额度刷新失败不回滚已成功的导入。
    let quota_warning = if service_mode {
        google_account::refresh_account_quota(paths, &provider_id, configured_cli_path)
            .await
            .err()
            .map(|error| strip_code_prefix(&error.to_string()).to_string())
    } else {
        None
    };

    Ok(json!({
        "providerId": provider_id,
        "email": email,
        "source": candidate.source.as_str(),
        "sourceLabel": candidate.source.label(candidate.slot),
        "selectedSlot": candidate.slot.as_str(),
        "credentialTarget": candidate.slot.target_name(),
        "authProvider": "agy_cli",
        "authMode": AuthMode::Unified.as_str(),
        "cliVersion": cli_version,
        "quotaRefreshed": quota_warning.is_none(),
        "quotaWarning": quota_warning,
        "status": "success",
        "message": if quota_warning.is_some() {
            "本机账号已导入，额度暂时获取失败，可稍后手动刷新"
        } else {
            "已从本机导入 Google 账号"
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_import_version_gates_match_spec() {
        assert!(!is_client_version_supported(Some("2.41.9"), false));
        assert!(is_client_version_supported(Some("2.42.0"), false));
        assert!(is_client_version_supported(Some("2.43.1"), false));
        assert!(!is_client_version_supported(None, false));

        assert!(!is_client_version_supported(Some("2.6.9"), true));
        assert!(is_client_version_supported(Some("2.7.0"), true));
        assert!(is_client_version_supported(Some("2.8.1"), true));
    }

    #[test]
    fn slot_selection_follows_markers_and_keyring_cache() {
        let root = env::temp_dir().join(format!(
            "monkey-thief-agy-slot-test-{}",
            uuid::Uuid::new_v4()
        ));
        let cache = root.join("cache");
        fs::create_dir_all(&cache).unwrap();
        let now = SystemTime::now();

        // 无标记 → 旧槽
        let sel = resolve_slot_selection(&root, false, now);
        assert_eq!(sel.slot, CredentialSlotKind::Legacy);
        assert_eq!(sel.slot.target_name(), "gemini:antigravity");
        assert!(!sel.skip_keyring);

        // 普通统一标记 → 统一槽
        fs::write(root.join(UNIFIED_SESSION_MARKER), b"").unwrap();
        let sel = resolve_slot_selection(&root, false, now);
        assert_eq!(sel.slot, CredentialSlotKind::Unified);
        assert_eq!(sel.slot.target_name(), "gemini:antigravity-unified");
        assert_eq!(
            sel.slot.fallback_filename(),
            "jetski-standalone-oauth-token-unified"
        );
        assert!(!sel.skip_keyring);

        // 仅文件存储模式 → 改用文件模式标记并跳过凭据管理器
        let sel = resolve_slot_selection(&root, true, now);
        assert_eq!(sel.slot, CredentialSlotKind::Legacy);
        assert_eq!(sel.marker_name, FILE_UNIFIED_SESSION_MARKER);
        assert!(sel.skip_keyring);
        assert_eq!(sel.skip_keyring_reason, "force_file_storage");

        fs::write(root.join(FILE_UNIFIED_SESSION_MARKER), b"").unwrap();
        let sel = resolve_slot_selection(&root, true, now);
        assert_eq!(sel.slot, CredentialSlotKind::Unified);
        assert!(sel.skip_keyring);

        // 1 小时内更新的 keyring-unavailable 缓存 → 跳过凭据管理器但仍用普通标记
        fs::write(cache.join(KEYRING_UNAVAILABLE_CACHE), b"").unwrap();
        let sel = resolve_slot_selection(&root, false, now);
        assert_eq!(sel.slot, CredentialSlotKind::Unified);
        assert_eq!(sel.marker_name, UNIFIED_SESSION_MARKER);
        assert!(sel.skip_keyring);
        assert_eq!(sel.skip_keyring_reason, "keyring_unavailable_cache");

        // 超过 1 小时 → 不再跳过凭据管理器
        let later = now + Duration::from_secs(3601);
        let sel = resolve_slot_selection(&root, false, later);
        assert!(!sel.skip_keyring);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_failure_errors_without_falling_back() {
        let root = env::temp_dir().join(format!(
            "monkey-thief-agy-parse-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(FILE_UNIFIED_SESSION_MARKER), b"").unwrap();
        fs::write(root.join(UNIFIED_FALLBACK_FILE), b"{not-json").unwrap();
        // 即使旧槽回退文件有效，也不应跨槽读取。
        fs::write(
            root.join(LEGACY_FALLBACK_FILE),
            br#"{"refresh_token":"legacy-ref","unified":true}"#,
        )
        .unwrap();

        let sel = resolve_slot_selection(&root, true, SystemTime::now());
        assert_eq!(sel.slot, CredentialSlotKind::Unified);
        let err = read_selected_slot(&sel).unwrap_err();
        assert!(err.to_string().contains("JSON 解析失败"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn evaluate_credential_rejects_legacy_and_missing_refresh() {
        let legacy = evaluate_credential_candidate(
            CredentialSlotKind::Legacy,
            LocalCredentialSource::CredentialManager,
            json!({
                "access_token": "acc",
                "refresh_token": "ref",
                "id_token_email": "user@example.com"
            }),
        );
        assert!(!legacy.is_unified);
        assert!(legacy.has_refresh_token);

        let no_refresh = evaluate_credential_candidate(
            CredentialSlotKind::Unified,
            LocalCredentialSource::CredentialManager,
            json!({
                "access_token": "acc",
                "id_token_email": "user@example.com"
            }),
        );
        assert!(no_refresh.is_unified);
        assert!(!no_refresh.has_refresh_token);

        let explicit_false = evaluate_credential_candidate(
            CredentialSlotKind::Unified,
            LocalCredentialSource::CredentialManager,
            json!({
                "access_token": "acc",
                "refresh_token": "ref",
                "unified": false
            }),
        );
        assert!(!explicit_false.is_unified);

        let unified = evaluate_credential_candidate(
            CredentialSlotKind::Unified,
            LocalCredentialSource::CredentialManager,
            json!({
                "auth_method": "consumer",
                "token": {
                    "access_token": "acc",
                    "refresh_token": "ref",
                    "token_type": "Bearer"
                },
                "id_token_email": "user@example.com"
            }),
        );
        assert!(unified.is_unified);
        assert!(unified.has_refresh_token);
        assert_eq!(unified.email.as_deref(), Some("user@example.com"));
    }
}
