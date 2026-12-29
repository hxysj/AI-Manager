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
    let cli_path = find_cli_executable(domain, custom_cli, client_path.as_deref());
    let node_fallback = find_node_binary(&cfg.node_path);
    let (acp_runtime_path, acp_runtime_kind, acp_cli_path) =
        resolve_acp_runtime_and_cli(domain, client_path.as_deref(), node_fallback.as_deref());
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
        "acpCliFound": acp_cli_path.is_some(),
        "acpCliPath": acp_cli_path.as_ref().map(path_text).unwrap_or_default(),
        "acpRuntimeFound": acp_runtime_path.is_some(),
        "acpRuntimePath": acp_runtime_path.as_ref().map(path_text).unwrap_or_default(),
        "acpRuntimeKind": acp_runtime_kind,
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

pub(crate) fn find_client_executable(domain: WorkBuddyDomain, custom: &str) -> Option<PathBuf> {
    // 1. 优先读取用户显式配置的路径，过滤误填 node.exe 或跨版本客户端。
    if !custom.trim().is_empty() {
        let p = PathBuf::from(custom.trim());
        let is_node = p
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("node.exe"));
        if p.is_file() && !is_node {
            let expect_intl = domain == WorkBuddyDomain::International;
            #[cfg(target_os = "windows")]
            let resolved = match domain {
                WorkBuddyDomain::Domestic => {
                    versioned_electron_executable(&p, "WorkBuddy.exe", "WorkBuddy-app.exe")
                }
                WorkBuddyDomain::International => {
                    versioned_electron_executable(&p, "WorkBuddyAI.exe", "WorkBuddyAI-app.exe")
                }
            };
            #[cfg(not(target_os = "windows"))]
            let resolved = p.clone();
            if is_install_international(&resolved).map_or(true, |is_intl| is_intl == expect_intl) {
                return Some(p);
            }
        }
    }

    // 2. 检查默认安装目录。
    let mut candidates = Vec::new();
    #[cfg(windows)]
    {
        let mut roots = Vec::new();
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            roots.push(local.join("Programs"));
        }
        if let Some(prog) = std::env::var_os("ProgramFiles").map(PathBuf::from) {
            roots.push(prog);
        }
        if let Some(prog86) = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from) {
            roots.push(prog86);
        }
        let rels: &[&str] = match domain {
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
        };
        for root in roots {
            for rel in rels {
                candidates.push(root.join(rel));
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

    if let Some(found) = candidates.into_iter().find(|p| p.exists()) {
        return Some(found);
    }

    // 3. 补充检查正在运行的客户端进程路径（支持安装在其他盘符或自定义目录）。
    find_running_client_path(domain)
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
        if let Some(dir) = client_path.and_then(Path::parent) {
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
fn find_running_client_path(domain: WorkBuddyDomain) -> Option<PathBuf> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let targets: &[&str] = match domain {
        WorkBuddyDomain::Domestic => &["workbuddy.exe", "codebuddy.exe"],
        WorkBuddyDomain::International => &["workbuddyai.exe", "workbuddy ai.exe"],
    };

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
                        let lower_path = exe_path.to_string_lossy().to_lowercase();
                        // 国际版过滤 versions\...\WorkBuddyAI-app.exe，优先取顶层 WorkBuddyAI.exe。
                        let is_inner_version_app = domain == WorkBuddyDomain::International
                            && lower_path.contains("\\versions\\")
                            && lower_path.ends_with("workbuddyai-app.exe");
                        if !is_inner_version_app {
                            found = Some(exe_path);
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
fn is_desktop_client_running(domain: WorkBuddyDomain) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let targets: &[&str] = match domain {
        WorkBuddyDomain::Domestic => &["workbuddy.exe", "codebuddy.exe"],
        WorkBuddyDomain::International => &["workbuddyai.exe", "workbuddy ai.exe"],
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
}
