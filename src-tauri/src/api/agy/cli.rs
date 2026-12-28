use regex::Regex;
use serde_json::{json, Value};
use std::{
    env,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{OnceLock, RwLock},
    time::Duration,
};
use tokio::process::Command;

pub(crate) const MIN_UNIFIED_VERSION: (u64, u64, u64) = (1, 5, 28);
const INSPECT_TIMEOUT: Duration = Duration::from_secs(8);

static CONFIGURED_CLI_PATH: OnceLock<RwLock<String>> = OnceLock::new();

pub(crate) fn set_configured_path(path: &str) {
    let lock = CONFIGURED_CLI_PATH.get_or_init(|| RwLock::new(String::new()));
    if let Ok(mut guard) = lock.write() {
        *guard = path.trim().to_string();
    }
}

pub(crate) fn get_configured_path() -> String {
    CONFIGURED_CLI_PATH
        .get_or_init(|| RwLock::new(String::new()))
        .read()
        .map(|guard| guard.clone())
        .unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedCli {
    pub(crate) path: PathBuf,
    pub(crate) source: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CliCapabilities {
    pub(crate) no_browser_login: bool,
    pub(crate) login_status: bool,
    pub(crate) usage_json: bool,
    pub(crate) unified_login: bool,
    pub(crate) acp: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct CliInfo {
    pub(crate) installed: bool,
    pub(crate) version: Option<String>,
    pub(crate) path: Option<PathBuf>,
    pub(crate) source: &'static str,
    pub(crate) capabilities: CliCapabilities,
    pub(crate) status: &'static str,
    pub(crate) message: String,
}

impl CliInfo {
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "installed": self.installed,
            "version": self.version,
            "path": self.path.as_ref().map(|path| path.to_string_lossy().to_string()),
            "source": self.source,
            "capabilities": {
                "noBrowserLogin": self.capabilities.no_browser_login,
                "loginStatus": self.capabilities.login_status,
                "usageJson": self.capabilities.usage_json,
                "unifiedLogin": self.capabilities.unified_login,
                "acp": self.capabilities.acp,
            },
            "status": self.status,
            "message": self.message,
            "minUnifiedVersion": format!("{}.{}.{}", MIN_UNIFIED_VERSION.0, MIN_UNIFIED_VERSION.1, MIN_UNIFIED_VERSION.2),
        })
    }

    pub(crate) fn supports_unified_login(&self) -> bool {
        self.capabilities.unified_login && self.capabilities.no_browser_login
    }
}

pub(crate) fn executable_name() -> &'static str {
    if cfg!(windows) {
        "agy.exe"
    } else {
        "agy"
    }
}

pub(crate) fn default_install_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    #[cfg(windows)]
    {
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            candidates.push(PathBuf::from(local).join("agy").join("bin").join("agy.exe"));
        }
        if let Some(profile) = env::var_os("USERPROFILE") {
            let profile = PathBuf::from(profile);
            candidates.push(profile.join(".agy").join("bin").join("agy.exe"));
            candidates.push(profile.join("AppData").join("Local").join("agy").join("bin").join("agy.exe"));
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = env::var_os("HOME") {
            let home = PathBuf::from(home);
            candidates.push(home.join(".local").join("bin").join("agy"));
            candidates.push(home.join(".agy").join("bin").join("agy"));
        }
        candidates.push(PathBuf::from("/opt/homebrew/bin/agy"));
        candidates.push(PathBuf::from("/usr/local/bin/agy"));
    }
    candidates
}

pub(crate) fn resolve_cli(configured_path: &str) -> Option<ResolvedCli> {
    let trimmed = configured_path.trim().trim_matches('"');
    if !trimmed.is_empty() {
        let candidate = PathBuf::from(trimmed);
        if candidate.is_file() {
            return Some(ResolvedCli {
                path: candidate,
                source: "custom",
            });
        }
        return None;
    }

    let exe = executable_name();
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                return Some(ResolvedCli {
                    path: candidate,
                    source: "path",
                });
            }
            #[cfg(windows)]
            {
                let cmd_candidate = dir.join("agy.cmd");
                if cmd_candidate.is_file() {
                    return Some(ResolvedCli {
                        path: cmd_candidate,
                        source: "path",
                    });
                }
            }
        }
    }

    for candidate in default_install_candidates() {
        if candidate.is_file() {
            return Some(ResolvedCli {
                path: candidate,
                source: "default",
            });
        }
    }

    None
}

pub(crate) fn configure_background_command(command: &mut Command) {
    #[cfg(windows)]
    {
        command.creation_flags(0x0800_0000);
    }
}

async fn run_probe(path: &Path, args: &[&str]) -> Option<String> {
    let mut command = Command::new(path);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .env("NO_BROWSER", "1")
        .kill_on_drop(true);
    configure_background_command(&mut command);
    let output = tokio::time::timeout(INSPECT_TIMEOUT, command.output())
        .await
        .ok()?
        .ok()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.stderr.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&String::from_utf8_lossy(&output.stderr));
    }
    Some(text)
}

pub(crate) fn parse_cli_version(output: &str) -> Option<(u64, u64, u64)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"v?(\d+)\.(\d+)\.(\d+)").unwrap());
    let caps = re.captures(output)?;
    Some((
        caps.get(1)?.as_str().parse().ok()?,
        caps.get(2)?.as_str().parse().ok()?,
        caps.get(3)?.as_str().parse().ok()?,
    ))
}

pub(crate) fn parse_capabilities(
    parsed_version: Option<(u64, u64, u64)>,
    login_help: &str,
    usage_help: &str,
    root_help: &str,
) -> CliCapabilities {
    let no_browser_login = login_help.contains("--no-browser");
    let login_status = login_help.contains("--status");
    let usage_json = usage_help.contains("--json");
    let acp = root_help.contains("acp");
    let unified_login = no_browser_login
        && parsed_version.is_some_and(|version| version >= MIN_UNIFIED_VERSION);
    CliCapabilities {
        no_browser_login,
        login_status,
        usage_json,
        unified_login,
        acp,
    }
}

pub(crate) async fn inspect_cli(configured_path: &str) -> CliInfo {
    let trimmed = configured_path.trim().trim_matches('"');
    let Some(resolved) = resolve_cli(trimmed) else {
        let message = if !trimmed.is_empty() {
            "手动配置的 Antigravity CLI 路径无效或文件不存在".to_string()
        } else {
            "未检测到 Antigravity CLI（agy），请安装后点击重新检测，或手动选择可执行文件"
                .to_string()
        };
        return CliInfo {
            installed: false,
            version: None,
            path: None,
            source: "missing",
            capabilities: CliCapabilities {
                no_browser_login: false,
                login_status: false,
                usage_json: false,
                unified_login: false,
                acp: false,
            },
            status: "missing",
            message,
        };
    };

    let (version_out, login_help, usage_help, root_help) = tokio::join!(
        run_probe(&resolved.path, &["--version"]),
        run_probe(&resolved.path, &["login", "--help"]),
        run_probe(&resolved.path, &["usage", "--help"]),
        run_probe(&resolved.path, &["--help"]),
    );
    let parsed_version = version_out.as_deref().and_then(parse_cli_version);
    let version = parsed_version.map(|(major, minor, patch)| format!("{major}.{minor}.{patch}"));
    let capabilities = parse_capabilities(
        parsed_version,
        login_help.as_deref().unwrap_or(""),
        usage_help.as_deref().unwrap_or(""),
        root_help.as_deref().unwrap_or(""),
    );
    let (status, message) = if !capabilities.unified_login {
        (
            "unsupported",
            format!(
                "当前版本 {} 不支持官方统一登录（需要 >= {}.{}.{} 且支持 login --no-browser）",
                version.as_deref().unwrap_or("未知"),
                MIN_UNIFIED_VERSION.0,
                MIN_UNIFIED_VERSION.1,
                MIN_UNIFIED_VERSION.2
            ),
        )
    } else if !capabilities.usage_json {
        (
            "partial",
            "支持统一登录，但未检测到 usage --json 额度查询能力".to_string(),
        )
    } else {
        ("ready", "Antigravity CLI 已就绪".to_string())
    };

    CliInfo {
        installed: true,
        version,
        path: Some(resolved.path),
        source: resolved.source,
        capabilities,
        status,
        message,
    }
}
