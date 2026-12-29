use super::error::{coded, AGY_PROFILE_UNAVAILABLE};
use crate::api::claude_desktop;
use crate::core::error::ManagerError;
use serde_json::{json, Value};
use std::{
    fs, io,
    path::PathBuf,
};
use tokio::process::Command;

pub(crate) const UNIFIED_TOKEN_FILE: &str = "antigravity-oauth-token-unified";
pub(crate) const LEGACY_TOKEN_FILE: &str = "antigravity-oauth-token";

const CLEARED_ENV_VARS: [&str; 6] = [
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_APPLICATION_CREDENTIALS",
    "AGY_ADC_AUTH",
    "GOOGLE_GEMINI_BASE_URL",
    "CLOUD_CODE_URL",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AuthMode {
    Unified,
    Legacy,
}

impl AuthMode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Unified => "unified",
            Self::Legacy => "legacy",
        }
    }

    pub(crate) fn token_filename(self) -> &'static str {
        match self {
            Self::Unified => UNIFIED_TOKEN_FILE,
            Self::Legacy => LEGACY_TOKEN_FILE,
        }
    }

    pub(crate) fn unified_env_value(self) -> &'static str {
        match self {
            Self::Unified => "1",
            Self::Legacy => "0",
        }
    }
}

/// 隔离的临时 HOME + 文件 Token 存储环境，Drop 时自动清理全部临时文件。
pub(crate) struct IsolatedProfile {
    root: PathBuf,
}

impl IsolatedProfile {
    pub(crate) fn create() -> Result<Self, ManagerError> {
        let root = std::env::temp_dir().join(format!("monkey-thief-agy-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join(".gemini").join("antigravity-cli")).map_err(|error| {
            coded(
                AGY_PROFILE_UNAVAILABLE,
                format!("无法创建临时认证目录：{error}"),
            )
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&root, fs::Permissions::from_mode(0o700));
            let _ = fs::set_permissions(root.join(".gemini"), fs::Permissions::from_mode(0o700));
            let _ = fs::set_permissions(
                root.join(".gemini").join("antigravity-cli"),
                fs::Permissions::from_mode(0o700),
            );
        }
        Ok(Self { root })
    }

    pub(crate) fn root(&self) -> &std::path::Path {
        &self.root
    }

    pub(crate) fn gemini_home(&self) -> PathBuf {
        self.root.join(".gemini")
    }

    pub(crate) fn cli_dir(&self) -> PathBuf {
        self.gemini_home().join("antigravity-cli")
    }

    pub(crate) fn token_path(&self, mode: AuthMode) -> PathBuf {
        self.cli_dir().join(mode.token_filename())
    }

    pub(crate) fn apply_env(&self, command: &mut Command, mode: AuthMode, proxy_url: &str) {
        for var in CLEARED_ENV_VARS {
            command.env_remove(var);
        }
        command
            .env("HOME", &self.root)
            .env("USERPROFILE", &self.root)
            .env("TMPDIR", &self.root)
            .env("TMP", &self.root)
            .env("TEMP", &self.root)
            .env("GEMINI_HOME", self.gemini_home())
            .env("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1")
            .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
            .env("NO_BROWSER", "1")
            .env("AGY_UNIFIED_LOGIN", mode.unified_env_value())
            .current_dir(&self.root);

        let explicit = proxy_url.trim();
        let resolved = resolve_effective_proxy(explicit);
        if let Some((proxy, is_auto_system)) = resolved {
            command
                .env("HTTP_PROXY", &proxy)
                .env("HTTPS_PROXY", &proxy)
                .env("ALL_PROXY", &proxy)
                .env("http_proxy", &proxy)
                .env("https_proxy", &proxy)
                .env("all_proxy", &proxy);
            if is_auto_system || std::env::var_os("NO_PROXY").is_none() {
                command
                    .env("NO_PROXY", "localhost,127.0.0.1,::1")
                    .env("no_proxy", "localhost,127.0.0.1,::1");
            }
        }
    }

    pub(crate) fn write_token_file(&self, mode: AuthMode, value: &Value) -> Result<PathBuf, ManagerError> {
        let path = self.token_path(mode);
        let bytes = serde_json::to_vec(value).map_err(|error| {
            coded(
                AGY_PROFILE_UNAVAILABLE,
                format!("无法序列化临时 Token：{error}"),
            )
        })?;
        claude_desktop::atomic_write(&path, &bytes).map_err(|error| {
            coded(
                AGY_PROFILE_UNAVAILABLE,
                format!("无法写入临时 Token 文件：{error}"),
            )
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
        Ok(path)
    }

    pub(crate) fn seed_refresh_token(
        &self,
        mode: AuthMode,
        refresh_token: &str,
        id_token: Option<&str>,
    ) -> Result<PathBuf, ManagerError> {
        let is_unified = mode == AuthMode::Unified;
        let inner = json!({
            "refresh_token": refresh_token,
            "token_type": "Bearer",
            "expiry": "1970-01-01T00:00:00Z",
        });
        let mut value = json!({
            "token": inner,
            "auth_method": "consumer",
            "unified": is_unified,
            "expiry": "1970-01-01T00:00:00Z",
        });
        if let Some(id_token) = id_token.filter(|s| !s.is_empty()) {
            value["id_token"] = json!(id_token);
        }
        self.write_token_file(mode, &value)
    }

    pub(crate) fn read_token_raw(&self, mode: AuthMode) -> Result<Option<(PathBuf, Vec<u8>)>, ManagerError> {
        let primary = self.token_path(mode);
        match fs::read(&primary) {
            Ok(bytes) => return Ok(Some((primary, bytes))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(coded(
                    AGY_PROFILE_UNAVAILABLE,
                    format!("读取临时 Token 文件失败：{error}"),
                ))
            }
        }
        let fallback_mode = match mode {
            AuthMode::Unified => AuthMode::Legacy,
            AuthMode::Legacy => AuthMode::Unified,
        };
        let fallback = self.token_path(fallback_mode);
        match fs::read(&fallback) {
            Ok(bytes) => Ok(Some((fallback, bytes))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(coded(
                AGY_PROFILE_UNAVAILABLE,
                format!("读取临时 Token 文件失败：{error}"),
            )),
        }
    }

    pub(crate) fn read_normalized_token(
        &self,
        preferred_mode: AuthMode,
    ) -> Result<Option<(AuthMode, Value)>, ManagerError> {
        let Some((path, bytes)) = self.read_token_raw(preferred_mode)? else {
            return Ok(None);
        };
        let detected_mode = if path
            .file_name()
            .is_some_and(|name| name == UNIFIED_TOKEN_FILE)
        {
            AuthMode::Unified
        } else {
            AuthMode::Legacy
        };
        let raw: Value = serde_json::from_slice(&bytes).map_err(|_| {
            coded(
                AGY_PROFILE_UNAVAILABLE,
                "Antigravity CLI 写入的 Token 文件格式无效",
            )
        })?;
        Ok(Some((detected_mode, normalize_token_json(&raw))))
    }
}

impl Drop for IsolatedProfile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// 兼容扁平格式（access_token/refresh_token/expiry）与嵌套格式（{ token: { ... }, id_token }）。
pub(crate) fn normalize_token_json(raw: &Value) -> Value {
    let nested = raw.get("token").filter(|value| value.is_object());
    let pick_str = |key: &str| -> Option<String> {
        raw.get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                nested
                    .and_then(|obj| obj.get(key))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
            })
            .map(str::to_owned)
    };

    let access_token = pick_str("access_token").unwrap_or_default();
    let refresh_token = pick_str("refresh_token").unwrap_or_default();
    let id_token = pick_str("id_token").unwrap_or_default();
    let id_token_email = pick_str("id_token_email").unwrap_or_default();
    let scope = pick_str("scope").unwrap_or_default();
    let token_type = pick_str("token_type").unwrap_or_else(|| "Bearer".to_string());
    let auth_method = pick_str("auth_method").unwrap_or_default();
    let unified = raw
        .get("unified")
        .and_then(Value::as_bool)
        .or_else(|| nested.and_then(|obj| obj.get("unified")).and_then(Value::as_bool));
    let expires_at = parse_expiry_seconds(raw).or_else(|| nested.and_then(parse_expiry_seconds));

    let mut value = json!({
        "access_token": access_token,
        "refresh_token": refresh_token,
        "token_type": token_type,
    });
    if let Some(expires_at) = expires_at {
        value["expires_at"] = json!(expires_at);
    }
    if !id_token.is_empty() {
        value["id_token"] = json!(id_token);
    }
    if !id_token_email.is_empty() {
        value["id_token_email"] = json!(id_token_email);
    }
    if !scope.is_empty() {
        value["scope"] = json!(scope);
    }
    if !auth_method.is_empty() {
        value["auth_method"] = json!(auth_method);
    }
    if let Some(unified) = unified {
        value["unified"] = json!(unified);
    }
    value
}

pub(crate) fn format_cli_token_payload(tokens: &Value) -> Value {
    let expiry = tokens["expires_at"]
        .as_i64()
        .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0))
        .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Micros, true))
        .unwrap_or_default();
    let mut inner = json!({
        "access_token": tokens["access_token"].as_str().unwrap_or(""),
        "refresh_token": tokens["refresh_token"].as_str().unwrap_or(""),
        "token_type": tokens["token_type"].as_str().unwrap_or("Bearer"),
    });
    if !expiry.is_empty() {
        inner["expiry"] = json!(expiry);
    }
    let mut payload = json!({
        "access_token": tokens["access_token"].as_str().unwrap_or(""),
        "refresh_token": tokens["refresh_token"].as_str().unwrap_or(""),
        "token_type": tokens["token_type"].as_str().unwrap_or("Bearer"),
        "token": inner,
    });
    if !expiry.is_empty() {
        payload["expiry"] = json!(expiry);
    }
    for key in ["id_token", "scope", "auth_method"] {
        if let Some(value) = tokens[key].as_str().filter(|s| !s.is_empty()) {
            payload[key] = json!(value);
        }
    }
    payload
}

pub(crate) fn parse_expiry_seconds(value: &Value) -> Option<i64> {
    if let Some(seconds) = value.get("expires_at").and_then(Value::as_i64) {
        return Some(seconds);
    }
    if let Some(expiry) = value.get("expiry").and_then(Value::as_str) {
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(expiry) {
            return Some(dt.timestamp());
        }
    }
    if let Some(expires_in) = value.get("expires_in").and_then(Value::as_i64) {
        return Some(chrono::Utc::now().timestamp() + expires_in);
    }
    None
}

/// 返回 (代理地址, 是否来自自动检测的 Windows 系统代理)。
/// 若用户已显式传入代理则优先使用；若当前进程环境变量已配置代理则返回 None 交给子进程继承。
pub(crate) fn resolve_effective_proxy(explicit_proxy: &str) -> Option<(String, bool)> {
    let explicit = explicit_proxy.trim();
    if !explicit.is_empty() {
        return Some((explicit.to_string(), false));
    }
    if has_env_proxy() {
        return None;
    }
    read_windows_system_proxy().map(|proxy| (proxy, true))
}

/// 用于报错诊断中显示实际生效的代理来源（不包含账号密码）。
pub(crate) fn effective_proxy_label(explicit_proxy: &str) -> Option<(String, &'static str)> {
    let explicit = explicit_proxy.trim();
    if !explicit.is_empty() {
        return Some((explicit.to_string(), "手动代理"));
    }
    for key in [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ] {
        if let Ok(value) = std::env::var(key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some((trimmed.to_string(), "环境代理"));
            }
        }
    }
    read_windows_system_proxy().map(|proxy| (proxy, "系统代理"))
}

fn has_env_proxy() -> bool {
    [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ]
    .iter()
    .any(|key| {
        std::env::var_os(key)
            .and_then(|v| v.into_string().ok())
            .is_some_and(|v| !v.trim().is_empty())
    })
}

pub(crate) fn parse_windows_proxy_server(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.contains('=') && !trimmed.contains(';') {
        return normalize_proxy_endpoint(trimmed, "http");
    }
    let mut https_proxy = None;
    let mut http_proxy = None;
    let mut socks_proxy = None;
    for entry in trimmed.split(';') {
        let Some((scheme, addr)) = entry.split_once('=') else {
            continue;
        };
        match scheme.trim().to_ascii_lowercase().as_str() {
            "https" => https_proxy = normalize_proxy_endpoint(addr, "http"),
            "http" => http_proxy = normalize_proxy_endpoint(addr, "http"),
            "socks" | "socks5" => socks_proxy = normalize_proxy_endpoint(addr, "socks5"),
            _ => {}
        }
    }
    https_proxy.or(http_proxy).or(socks_proxy)
}

fn normalize_proxy_endpoint(raw: &str, default_scheme: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("{default_scheme}://{trimmed}")
    };
    let parsed = url::Url::parse(&candidate).ok()?;
    if !matches!(parsed.scheme(), "http" | "https" | "socks5" | "socks5h") {
        return None;
    }
    parsed.host_str()?;
    Some(candidate)
}

#[cfg(windows)]
fn read_windows_system_proxy() -> Option<String> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let settings = hkcu
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;
    let enabled: u32 = settings.get_value("ProxyEnable").ok()?;
    if enabled == 0 {
        return None;
    }
    let server: String = settings.get_value("ProxyServer").ok()?;
    parse_windows_proxy_server(&server)
}

#[cfg(not(windows))]
fn read_windows_system_proxy() -> Option<String> {
    None
}
