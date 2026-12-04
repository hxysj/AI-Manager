use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DEFAULT_USER_DATA_PATH: &str = "D:\\ai-manager-data";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPaths {
    pub user_data_path: String,
    pub workspace_root: String,
    pub skills_dir: String,
    pub prompts_dir: String,
    pub prompt_profiles_dir: String,
    pub repos_dir: String,
    pub sessions_dir: String,
    pub session_recycle_dir: String,
    pub session_recycle_sessions_dir: String,
    pub session_recycle_metadata_dir: String,
    pub pets_dir: String,
    pub disabled_pets_dir: String,
    pub logs_dir: String,
    pub temp_dir: String,
    pub storage_dir: String,
    pub lan_share_dir: String,
    pub storage_files: StorageFiles,
    pub lan_share_files: LanShareFiles,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageFiles {
    pub database: String,
    pub usage_database: String,
    pub skill_repositories: String,
    pub skill_groups: String,
    pub skill_repository_cache: String,
    pub repos: String,
    pub skills: String,
    pub installs: String,
    pub cli_targets: String,
    pub sessions: String,
    pub usage_logs: String,
    pub usage_request_records: String,
    pub usage_pricing: String,
    pub codex_provider_instances: String,
    pub providers: String,
    pub rules: String,
    pub prompt_runtime_state: String,
    pub runtime_models: String,
    pub runtime_profiles: String,
    pub runtime_provider_state: String,
    pub runtime_provider_keys: String,
    pub claude_proxy_config: String,
    pub claude_proxy_live_backup: String,
    pub claude_proxy_request_logs: String,
    pub claude_desktop_request_logs: String,
    pub codex_proxy_config: String,
    pub codex_proxy_live_backup: String,
    pub codex_proxy_request_logs: String,
    pub codex_accounts: String,
    pub codex_active_account_id: String,
    pub gateway_config: String,
    pub gateway_request_logs: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanShareFiles {
    pub config: String,
    pub files: String,
    pub devices: String,
    pub sessions: String,
    pub groups: String,
    pub messages: String,
    pub downloads: String,
    pub saved_files: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicPaths {
    pub workspace_root: String,
    pub skills_dir: String,
    pub prompts_dir: String,
    pub prompt_profiles_dir: String,
    pub repos_dir: String,
    pub sessions_dir: String,
    pub session_recycle_dir: String,
    pub storage_dir: String,
    #[serde(default)]
    pub antigravity_config_directories: Vec<AntigravityConfigDirectory>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AntigravityConfigDirectory {
    pub label: String,
    pub path: String,
}

pub fn resolve_app_paths(user_data_path: &Path) -> AppPaths {
    let workspace_root = user_data_path.join("workspace");
    let storage_dir = workspace_root.join("storage");
    let logs_dir = workspace_root.join("logs");
    let temp_dir = workspace_root.join("temp");
    let sessions_dir = workspace_root.join("sessions");
    let session_recycle_dir = sessions_dir.join("recycle");
    let prompts_dir = workspace_root.join("prompts");
    let profiles_dir = workspace_root.join("profiles");
    let pets_dir = workspace_root.join("pets");
    let disabled_pets_dir = workspace_root.join("pets-disabled");
    let lan_share_dir = workspace_root.join("lan-share");

    AppPaths {
        user_data_path: path_text(user_data_path),
        workspace_root: path_text(&workspace_root),
        skills_dir: path_text(workspace_root.join("skills")),
        prompts_dir: path_text(&prompts_dir),
        prompt_profiles_dir: path_text(&profiles_dir),
        repos_dir: path_text(workspace_root.join("repos")),
        sessions_dir: path_text(&sessions_dir),
        session_recycle_dir: path_text(&session_recycle_dir),
        session_recycle_sessions_dir: path_text(session_recycle_dir.join("sessions")),
        session_recycle_metadata_dir: path_text(session_recycle_dir.join("metadata")),
        pets_dir: path_text(&pets_dir),
        disabled_pets_dir: path_text(&disabled_pets_dir),
        logs_dir: path_text(&logs_dir),
        temp_dir: path_text(&temp_dir),
        storage_dir: path_text(&storage_dir),
        lan_share_dir: path_text(&lan_share_dir),
        storage_files: StorageFiles {
            database: path_text(storage_dir.join("ai-manager.db")),
            usage_database: path_text(logs_dir.join("usage.db")),
            skill_repositories: path_text(storage_dir.join("skill-repositories.json")),
            skill_groups: path_text(storage_dir.join("skill-groups.json")),
            skill_repository_cache: path_text(temp_dir.join("skill-repositories-cache.json")),
            repos: path_text(storage_dir.join("repos.json")),
            skills: path_text(storage_dir.join("skills.json")),
            installs: path_text(storage_dir.join("installs.json")),
            cli_targets: path_text(storage_dir.join("cli-targets.json")),
            sessions: path_text(temp_dir.join("sessions.json")),
            usage_logs: path_text(logs_dir.join("usage-logs.json")),
            usage_request_records: path_text(logs_dir.join("usage-request-records.json")),
            usage_pricing: path_text(storage_dir.join("usage-pricing.json")),
            codex_provider_instances: path_text(storage_dir.join("codex-provider-instances.json")),
            providers: path_text(storage_dir.join("providers.json")),
            rules: path_text(storage_dir.join("rules.json")),
            prompt_runtime_state: path_text(storage_dir.join("prompt-runtime-state.json")),
            runtime_models: path_text(storage_dir.join("runtime-models.json")),
            runtime_profiles: path_text(storage_dir.join("runtime-profiles.json")),
            runtime_provider_state: path_text(storage_dir.join("runtime-provider-state.json")),
            runtime_provider_keys: path_text(storage_dir.join("runtime-provider-keys.json")),
            claude_proxy_config: path_text(storage_dir.join("claude-proxy-config.json")),
            claude_proxy_live_backup: path_text(storage_dir.join("claude-proxy-live-backup.json")),
            claude_proxy_request_logs: path_text(
                storage_dir.join("claude-proxy-request-logs.json"),
            ),
            codex_proxy_config: path_text(storage_dir.join("codex-proxy-config.json")),
            claude_desktop_request_logs: path_text(
                storage_dir.join("claude-desktop-request-logs.json"),
            ),
            codex_proxy_live_backup: path_text(storage_dir.join("codex-proxy-live-backup.json")),
            codex_proxy_request_logs: path_text(storage_dir.join("codex-proxy-request-logs.json")),
            codex_accounts: path_text(storage_dir.join("codex-accounts.json")),
            codex_active_account_id: path_text(storage_dir.join("codex-active-account-id.json")),
            gateway_config: path_text(storage_dir.join("multi-protocol-gateway.json")),
            gateway_request_logs: path_text(storage_dir.join("multi-protocol-gateway-requests.json")),
        },
        lan_share_files: LanShareFiles {
            config: path_text(lan_share_dir.join("config.json")),
            files: path_text(lan_share_dir.join("files.json")),
            devices: path_text(lan_share_dir.join("devices.json")),
            sessions: path_text(lan_share_dir.join("sessions.json")),
            groups: path_text(lan_share_dir.join("groups.json")),
            messages: path_text(lan_share_dir.join("messages.json")),
            downloads: path_text(lan_share_dir.join("downloads.json")),
            saved_files: path_text(lan_share_dir.join("saved-files.json")),
        },
    }
}

pub async fn ensure_app_directories(paths: &AppPaths) -> Result<(), std::io::Error> {
    for dir in [
        &paths.workspace_root,
        &paths.skills_dir,
        &paths.prompts_dir,
        &path_text(Path::new(&paths.prompts_dir).join("common")),
        &path_text(Path::new(&paths.prompts_dir).join("claude")),
        &path_text(Path::new(&paths.prompts_dir).join("codex")),
        &paths.prompt_profiles_dir,
        &paths.repos_dir,
        &paths.session_recycle_sessions_dir,
        &paths.session_recycle_metadata_dir,
        &paths.pets_dir,
        &paths.disabled_pets_dir,
        &paths.logs_dir,
        &paths.temp_dir,
        &paths.storage_dir,
        &paths.lan_share_dir,
    ] {
        tokio::fs::create_dir_all(dir).await?;
    }

    Ok(())
}

pub fn public_paths(paths: &AppPaths) -> PublicPaths {
    let app_data = std::env::var_os("APPDATA").map(PathBuf::from);
    PublicPaths {
        workspace_root: paths.workspace_root.clone(),
        skills_dir: paths.skills_dir.clone(),
        prompts_dir: paths.prompts_dir.clone(),
        prompt_profiles_dir: paths.prompt_profiles_dir.clone(),
        repos_dir: paths.repos_dir.clone(),
        sessions_dir: paths.sessions_dir.clone(),
        session_recycle_dir: paths.session_recycle_dir.clone(),
        storage_dir: paths.storage_dir.clone(),
        antigravity_config_directories: antigravity_config_directories(
            &home_path(),
            app_data.as_deref(),
        ),
    }
}

fn antigravity_config_directories(
    home: &Path,
    app_data: Option<&Path>,
) -> Vec<AntigravityConfigDirectory> {
    // 只展示本机已存在的用户设置和共享 MCP 配置目录。
    let mut directories = Vec::new();
    if let Some(app_data) = app_data.filter(|path| path.is_absolute()) {
        for name in ["Antigravity", "Antigravity IDE"] {
            let path = app_data.join(name).join("User");
            if path.is_dir() {
                directories.push(AntigravityConfigDirectory {
                    label: format!("{name} 用户设置"),
                    path: path_text(path),
                });
            }
        }
    }
    if home.is_absolute() {
        let gemini = home.join(".gemini");
        for (folder, file, label) in [
            ("config", "mcp_config.json", "共享 MCP 配置"),
            ("antigravity-cli", "settings.json", "Antigravity CLI 用户设置"),
        ] {
            let path = gemini.join(folder);
            if path.join(file).is_file() {
                directories.push(AntigravityConfigDirectory {
                    label: label.into(),
                    path: path_text(path),
                });
            }
        }
    }
    directories
}

pub fn portable_home_prefix() -> PathBuf {
    let home = home_path();

    home.parent()
        .map(|parent| parent.join("%USERNAME%"))
        .unwrap_or(home)
}

pub fn home_path() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(""))
}

pub fn path_text(path: impl AsRef<Path>) -> String {
    path.as_ref().to_string_lossy().to_string()
}

#[cfg(test)]
mod tests {
    use super::{antigravity_config_directories, path_text, resolve_app_paths};
    use std::path::Path;

    #[test]
    fn detects_antigravity_configuration_directories() {
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let root = temp.join(format!("ai-manager-antigravity-paths-{}", uuid::Uuid::new_v4()));
        let home = root.join("home");
        let roaming = root.join("roaming");
        let desktop = roaming.join("Antigravity").join("User");
        let gemini = home.join(".gemini");
        let mcp = gemini.join("config");
        let cli = gemini.join("antigravity-cli");
        std::fs::create_dir_all(&desktop).unwrap();
        std::fs::create_dir_all(&mcp).unwrap();
        std::fs::create_dir_all(&cli).unwrap();
        std::fs::write(mcp.join("mcp_config.json"), "{}").unwrap();

        let paths = antigravity_config_directories(&home, Some(&roaming));
        assert_eq!(
            paths.iter().map(|item| item.path.clone()).collect::<Vec<_>>(),
            [path_text(&desktop), path_text(&mcp)]
        );

        std::fs::write(cli.join("settings.json"), "{}").unwrap();
        let paths = antigravity_config_directories(&home, Some(&roaming));
        assert_eq!(paths.last().unwrap().path, path_text(cli));
        assert_eq!(root.canonicalize().unwrap().parent(), Some(temp.as_path()));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resolves_lan_share_paths_under_workspace() {
        let paths = resolve_app_paths(Path::new(r"D:\ai-manager-data"));

        assert_eq!(
            paths.lan_share_dir.replace('/', "\\"),
            r"D:\ai-manager-data\workspace\lan-share"
        );
        assert_eq!(
            paths.lan_share_files.files.replace('/', "\\"),
            r"D:\ai-manager-data\workspace\lan-share\files.json"
        );
        assert_eq!(
            paths.lan_share_files.messages.replace('/', "\\"),
            r"D:\ai-manager-data\workspace\lan-share\messages.json"
        );
        assert_eq!(
            paths.storage_files.usage_database.replace('/', "\\"),
            r"D:\ai-manager-data\workspace\logs\usage.db"
        );
        assert_eq!(
            paths.storage_files.database.replace('/', "\\"),
            r"D:\ai-manager-data\workspace\storage\ai-manager.db"
        );
        assert_eq!(
            paths.pets_dir.replace('/', "\\"),
            r"D:\ai-manager-data\workspace\pets"
        );
        assert_eq!(
            paths.disabled_pets_dir.replace('/', "\\"),
            r"D:\ai-manager-data\workspace\pets-disabled"
        );
    }
}
