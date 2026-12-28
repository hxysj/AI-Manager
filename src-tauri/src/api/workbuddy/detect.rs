use crate::core::paths::{home_path, path_text, AppPaths};
use crate::core::workbuddy_store::{self, WorkBuddyConfig, WorkBuddyDomain};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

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
}

pub fn detect_installations(paths: &AppPaths) -> Value {
    let cfg = workbuddy_store::read_config(paths);
    let domestic = detect_domain(WorkBuddyDomain::Domestic, &cfg);
    let international = detect_domain(WorkBuddyDomain::International, &cfg);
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

fn detect_domain(domain: WorkBuddyDomain, cfg: &WorkBuddyConfig) -> Value {
    let (custom_client, custom_cli) = match domain {
        WorkBuddyDomain::Domestic => (&cfg.domestic_client_path, &cfg.domestic_cli_path),
        WorkBuddyDomain::International => (&cfg.ai_client_path, &cfg.ai_cli_path),
    };

    let client_path = find_client_executable(domain, custom_client);
    let cli_path = find_cli_executable(domain, custom_cli);
    let auth_candidates = auth_file_candidates(domain);
    let active_auth = auth_candidates
        .iter()
        .find(|c| c.exists && !c.migrated && !c.logged_out)
        .or_else(|| auth_candidates.iter().find(|c| c.exists));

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
                "sizeBytes": c.size_bytes,
                "modifiedAt": c.modified_at,
                "formatHint": c.format_hint,
            })
        })
        .collect();

    let installed = client_path.is_some() || cli_path.is_some();
    let can_import_local = active_auth
        .map(|c| {
            c.exists
                && !c.migrated
                && !c.logged_out
                && c.format_hint != "encrypted-json"
                && c.format_hint != "unreadable"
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
        "running": running,
        "canImportLocal": can_import_local,
        "activeAuthPath": active_auth.map(|c| path_text(&c.path)).unwrap_or_default(),
        "activeAuthFormat": active_auth.map(|c| c.format_hint.as_str()).unwrap_or(""),
        "authFiles": auth_list,
    })
}

pub fn auth_file_candidates(domain: WorkBuddyDomain) -> Vec<AuthFileCandidate> {
    let home = home_path();
    let mut paths: Vec<(PathBuf, &'static str)> = Vec::new();

    match domain {
        WorkBuddyDomain::Domestic => {
            #[cfg(windows)]
            {
                if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
                    paths.push((
                        local
                            .join("CodeBuddyExtension")
                            .join("Data")
                            .join("Public")
                            .join("auth")
                            .join("workbuddy-desktop.info"),
                        "shared",
                    ));
                }
                if home.is_absolute() {
                    paths.push((
                        home.join("AppData")
                            .join("Local")
                            .join("CodeBuddyExtension")
                            .join("Data")
                            .join("Public")
                            .join("auth")
                            .join("workbuddy-desktop.info"),
                        "shared-home",
                    ));
                    paths.push((
                        home.join(".workbuddy")
                            .join("auth")
                            .join("workbuddy-desktop.info"),
                        "instance",
                    ));
                }
            }
            #[cfg(target_os = "macos")]
            if home.is_absolute() {
                paths.push((
                    home.join("Library")
                        .join("Application Support")
                        .join("CodeBuddyExtension")
                        .join("Data")
                        .join("Public")
                        .join("auth")
                        .join("workbuddy-desktop.info"),
                    "shared",
                ));
                paths.push((
                    home.join(".workbuddy")
                        .join("auth")
                        .join("workbuddy-desktop.info"),
                    "instance",
                ));
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            if home.is_absolute() {
                paths.push((
                    home.join(".local")
                        .join("share")
                        .join("CodeBuddyExtension")
                        .join("Data")
                        .join("Public")
                        .join("auth")
                        .join("workbuddy-desktop.info"),
                    "shared",
                ));
                paths.push((
                    home.join(".workbuddy")
                        .join("auth")
                        .join("workbuddy-desktop.info"),
                    "instance",
                ));
            }
        }
        WorkBuddyDomain::International => {
            if home.is_absolute() {
                paths.push((
                    home.join(".workbuddy-ai")
                        .join("auth")
                        .join("workbuddy-desktop-ai.info"),
                    "instance",
                ));
            }
            #[cfg(windows)]
            {
                if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
                    paths.push((
                        local
                            .join("CodeBuddyExtension")
                            .join("Data")
                            .join("Public")
                            .join("auth")
                            .join("workbuddy-desktop-ai.info"),
                        "shared",
                    ));
                }
            }
            #[cfg(target_os = "macos")]
            if home.is_absolute() {
                paths.push((
                    home.join("Library")
                        .join("Application Support")
                        .join("CodeBuddyExtension")
                        .join("Data")
                        .join("Public")
                        .join("auth")
                        .join("workbuddy-desktop-ai.info"),
                    "shared",
                ));
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            if home.is_absolute() {
                paths.push((
                    home.join(".local")
                        .join("share")
                        .join("CodeBuddyExtension")
                        .join("Data")
                        .join("Public")
                        .join("auth")
                        .join("workbuddy-desktop-ai.info"),
                    "shared",
                ));
            }
        }
    }

    // 去重路径（保留优先级顺序）。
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

    let format_hint = if exists {
        sniff_auth_format(&path)
    } else {
        String::new()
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
    }
}

/// 仅探测文件结构类型，不返回任何 token 内容。
fn sniff_auth_format(path: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(path) else {
        return "unreadable".into();
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "empty".into();
    }
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        if value.get("ciphertext").is_some()
            || value.get("encrypted").is_some()
            || is_wb_encrypted_field(value.pointer("/auth/accessToken"))
            || is_wb_encrypted_field(value.pointer("/auth/refreshToken"))
        {
            return "encrypted-json".into();
        }
        if value.get("auth").is_some() && value.get("account").is_some() {
            return "session-json".into();
        }
        if value.get("accessToken").is_some() || value.get("token").is_some() {
            return "token-json".into();
        }
        return "json".into();
    }
    if trimmed.split('.').count() == 3 && !trimmed.contains(' ') {
        return "jwt".into();
    }
    if trimmed.contains('+') {
        return "uid-token".into();
    }
    "raw-token".into()
}

fn is_wb_encrypted_field(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_object)
        .is_some_and(|obj| obj.contains_key("$wbEncrypted") && obj.contains_key("envelope"))
}

fn find_client_executable(domain: WorkBuddyDomain, custom: &str) -> Option<PathBuf> {
    if !custom.trim().is_empty() {
        let p = PathBuf::from(custom.trim());
        if p.is_file() {
            return Some(p);
        }
    }

    let mut candidates = Vec::new();
    #[cfg(windows)]
    {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let prog = std::env::var_os("ProgramFiles").map(PathBuf::from);
        let prog86 = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from);
        let names: &[(&str, &str)] = match domain {
            WorkBuddyDomain::Domestic => &[
                ("Programs\\WorkBuddy", "WorkBuddy.exe"),
                ("WorkBuddy", "WorkBuddy.exe"),
                ("Programs\\CodeBuddy", "CodeBuddy.exe"),
                ("CodeBuddy", "CodeBuddy.exe"),
            ],
            WorkBuddyDomain::International => &[
                ("Programs\\WorkBuddy AI", "WorkBuddy AI.exe"),
                ("Programs\\WorkBuddyAI", "WorkBuddyAI.exe"),
                ("WorkBuddy AI", "WorkBuddy AI.exe"),
                ("WorkBuddy", "WorkBuddy AI.exe"),
            ],
        };
        for base in [local, prog, prog86].into_iter().flatten() {
            for (folder, exe) in names {
                candidates.push(base.join(folder).join(exe));
            }
        }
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

    candidates.into_iter().find(|p| p.exists())
}

fn find_cli_executable(domain: WorkBuddyDomain, custom: &str) -> Option<PathBuf> {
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
        if let Some(client) = find_client_executable(domain, "") {
            if let Some(dir) = client.parent() {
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

fn find_node_binary(custom: &str) -> Option<PathBuf> {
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
fn is_desktop_client_running(domain: WorkBuddyDomain) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let targets: &[&str] = match domain {
        WorkBuddyDomain::Domestic => &["workbuddy.exe", "codebuddy.exe"],
        WorkBuddyDomain::International => &["workbuddy ai.exe", "workbuddyai.exe"],
    };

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
