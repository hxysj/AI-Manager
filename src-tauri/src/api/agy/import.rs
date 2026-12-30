use super::{
    cli::{inspect_cli, parse_cli_version},
    error::{
        coded, strip_code_prefix, AGY_ACCOUNT_MISMATCH, AGY_LOGIN_REQUIRED, AGY_NOT_FOUND,
        AGY_VERSION_UNSUPPORTED,
    },
    identity::{check_login_status, decode_id_token, verify_identity_match},
    profile::{
        format_cli_token_payload, normalize_token_json, AuthMode, IsolatedProfile,
        LEGACY_TOKEN_FILE, UNIFIED_TOKEN_FILE,
    },
    renewal::renew_with_cli,
};
use crate::api::{antigravity, google_account, proxy};
use crate::core::{database, error::ManagerError, paths::AppPaths, service_provider_store as store};
use serde_json::{json, Value};
use std::{env, fs, io, path::PathBuf};

/// Cockpit Tools v1.7.2 手动本机导入要求的客户端最低版本。
pub(crate) const MIN_DESKTOP_IMPORT_VERSION: (u64, u64, u64) = (2, 42, 0);
pub(crate) const MIN_IDE_IMPORT_VERSION: (u64, u64, u64) = (2, 7, 0);

const CREDENTIAL_TARGET: &str = "gemini:antigravity";
const ACCESS_TOKEN_LEEWAY_SECS: i64 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LocalCredentialSlot {
    CredentialManager,
    UnifiedFile,
    StandaloneFile,
    LegacyFile,
}

impl LocalCredentialSlot {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::CredentialManager => "credential_manager",
            Self::UnifiedFile => "unified_file",
            Self::StandaloneFile => "standalone_file",
            Self::LegacyFile => "legacy_file",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::CredentialManager => "系统凭据管理器",
            Self::UnifiedFile => "统一登录文件",
            Self::StandaloneFile => "共享回退文件",
            Self::LegacyFile => "旧版登录文件",
        }
    }
}

#[derive(Clone, Debug)]
struct LocalCredentialCandidate {
    slot: LocalCredentialSlot,
    raw: Value,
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
    slot: LocalCredentialSlot,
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
    let is_unified = match (slot, explicit_unified) {
        (LocalCredentialSlot::LegacyFile, Some(true)) => true,
        (LocalCredentialSlot::LegacyFile, _) => false,
        (_, Some(false)) => false,
        (LocalCredentialSlot::UnifiedFile, _) => true,
        (_, Some(true)) => true,
        // 系统凭据管理器和共享回退文件未显式标记 unified 时，交由后续 agy login --status 实测确认。
        (LocalCredentialSlot::CredentialManager | LocalCredentialSlot::StandaloneFile, None) => {
            true
        }
    };
    let expires_at = normalized["expires_at"].as_i64();

    LocalCredentialCandidate {
        slot,
        raw,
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

fn read_local_json_file(path: &PathBuf) -> Result<Option<Value>, ManagerError> {
    match fs::read(path) {
        Ok(bytes) => {
            let value = serde_json::from_slice::<Value>(&bytes).map_err(|_| {
                coded(
                    AGY_LOGIN_REQUIRED,
                    format!("本机凭据文件格式无效：{}", path.display()),
                )
            })?;
            Ok(Some(value))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(coded(
            AGY_LOGIN_REQUIRED,
            format!("读取本机凭据文件失败：{error}"),
        )),
    }
}

/// 按槽位优先级读取本机登录态：系统凭据管理器 → 统一登录文件 → 共享回退文件 → 旧版文件。
fn scan_local_credential() -> Result<Option<LocalCredentialCandidate>, ManagerError> {
    let mut legacy_fallback: Option<LocalCredentialCandidate> = None;

    if let Some(bytes) = antigravity::read_windows_credential(CREDENTIAL_TARGET)? {
        if let Ok(raw) = serde_json::from_slice::<Value>(&bytes) {
            let candidate =
                evaluate_credential_candidate(LocalCredentialSlot::CredentialManager, raw);
            if candidate.is_unified && candidate.has_refresh_token {
                return Ok(Some(candidate));
            }
            legacy_fallback = Some(candidate);
        }
    }

    if let Some(home) = home_dir() {
        let gemini = home.join(".gemini");
        let cli_dir = gemini.join("antigravity-cli");
        let file_slots = [
            (
                LocalCredentialSlot::UnifiedFile,
                cli_dir.join(UNIFIED_TOKEN_FILE),
            ),
            (
                LocalCredentialSlot::StandaloneFile,
                gemini.join("jetski-standalone-oauth-token"),
            ),
            (
                LocalCredentialSlot::LegacyFile,
                cli_dir.join(LEGACY_TOKEN_FILE),
            ),
        ];

        for (slot, path) in file_slots {
            let Ok(Some(raw)) = read_local_json_file(&path) else {
                continue;
            };
            let candidate = evaluate_credential_candidate(slot, raw);
            if candidate.is_unified && candidate.has_refresh_token {
                return Ok(Some(candidate));
            }
            if legacy_fallback.is_none() {
                legacy_fallback = Some(candidate);
            }
        }
    }

    Ok(legacy_fallback)
}

/// 返回本机 Antigravity 客户端与可导入登录态的脱敏摘要（不含任何 Token 明文）。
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

    let now = chrono::Utc::now().timestamp();
    let credential = match scan_local_credential() {
        Ok(Some(candidate)) => {
            let expired = candidate
                .expires_at
                .map(|exp| exp <= now + ACCESS_TOKEN_LEEWAY_SECS)
                .unwrap_or(true);
            let importable = candidate.is_unified && candidate.has_refresh_token;
            let reason = if !candidate.is_unified {
                "检测到旧版登录凭据，本机导入仅支持统一 OAuth 登录"
            } else if !candidate.has_refresh_token {
                "检测到登录态但缺少 refresh_token，无法自动续期"
            } else {
                ""
            };
            json!({
                "found": true,
                "importable": importable,
                "source": candidate.slot.as_str(),
                "sourceLabel": candidate.slot.label(),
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
            "reason": "未检测到本机 Antigravity 登录凭据",
        }),
        Err(error) => json!({
            "found": false,
            "importable": false,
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
    let Some(client) = clients.iter().find(|item| item["id"].as_str() == Some(client_id)) else {
        let name = if ide { "Antigravity IDE" } else { "Antigravity" };
        return Err(coded(AGY_LOGIN_REQUIRED, format!("未检测到本机安装 {name}")));
    };
    let version = client["version"].as_str();
    if !is_client_version_supported(version, ide) {
        let name = if ide { "Antigravity IDE" } else { "Antigravity" };
        let min = min_version_text(ide);
        let current = version.unwrap_or("未知");
        return Err(coded(
            AGY_VERSION_UNSUPPORTED,
            format!("{name} 当前版本（{current}）低于本机导入最低要求（{min}），请升级后重试"),
        ));
    }
    Ok(())
}

/// 从本机 Antigravity 桌面版 / IDE 槽位导入统一 OAuth 凭据，经 agy 续期与 --status 校验后加密入库。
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

    let candidate = scan_local_credential()?.ok_or_else(|| {
        coded(
            AGY_LOGIN_REQUIRED,
            "未检测到本机 Antigravity 登录凭据，请先在官方客户端登录或改用浏览器授权",
        )
    })?;
    if !candidate.is_unified {
        return Err(coded(
            AGY_LOGIN_REQUIRED,
            "本机凭据为旧版 OAuth 格式，手动导入仅支持统一 OAuth 登录态，请改用浏览器授权",
        ));
    }
    if !candidate.has_refresh_token {
        return Err(coded(
            AGY_LOGIN_REQUIRED,
            "本机凭据缺少 refresh_token，请先在官方客户端重新登录或改用浏览器授权",
        ));
    }

    let expected_identity_email = expected_email.as_deref().or(candidate.email.as_deref());
    let now = chrono::Utc::now().timestamp();
    let access_empty = candidate
        .normalized["access_token"]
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

    // 在全新隔离 profile 中用 agy login --status 实测凭据身份，不污染用户真实环境。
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
    let _ = &candidate.raw;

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
        "source": candidate.slot.as_str(),
        "sourceLabel": candidate.slot.label(),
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
    fn evaluate_credential_rejects_legacy_and_missing_refresh() {
        let legacy = evaluate_credential_candidate(
            LocalCredentialSlot::LegacyFile,
            json!({
                "access_token": "acc",
                "refresh_token": "ref",
                "id_token_email": "user@example.com"
            }),
        );
        assert!(!legacy.is_unified);
        assert!(legacy.has_refresh_token);

        let no_refresh = evaluate_credential_candidate(
            LocalCredentialSlot::UnifiedFile,
            json!({
                "access_token": "acc",
                "id_token_email": "user@example.com"
            }),
        );
        assert!(no_refresh.is_unified);
        assert!(!no_refresh.has_refresh_token);

        let explicit_false = evaluate_credential_candidate(
            LocalCredentialSlot::CredentialManager,
            json!({
                "access_token": "acc",
                "refresh_token": "ref",
                "unified": false
            }),
        );
        assert!(!explicit_false.is_unified);

        let unified = evaluate_credential_candidate(
            LocalCredentialSlot::CredentialManager,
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
