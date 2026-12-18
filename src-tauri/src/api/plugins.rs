use crate::core::error::ManagerError;
use futures_util::future::join_all;
use futures_util::{stream, StreamExt, TryStreamExt};
use reqwest::header::{HeaderMap, ACCEPT, CONTENT_LENGTH, CONTENT_RANGE, RANGE, RETRY_AFTER};
use reqwest::StatusCode as ReqwestStatus;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::http::{header, Response, StatusCode};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;
use url::Url;
use zip::ZipArchive;

const DEFAULT_REPOSITORY: &str = "hxysj/monkey-thief-plugin-catalog";
const SUPPORTED_API_VERSION: u64 = 1;
const MAX_PLUGIN_ZIP_BYTES: usize = 64 * 1024 * 1024;
const API_GITHUB_HOST: &str = "api.github.com";
const GITHUB_HOST: &str = "github.com";
const RAW_GITHUB_HOST: &str = "raw.githubusercontent.com";
static GITHUB_RELEASES_RETRY_AT: AtomicU64 = AtomicU64::new(0);
const SIGNAL_RUNNING: u8 = 0;
const SIGNAL_PAUSE: u8 = 1;
const SIGNAL_CANCEL: u8 = 2;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRegistry {
    #[serde(default = "default_catalog_url")]
    pub catalog_url: String,
    #[serde(default)]
    pub local_catalog_dir: String,
    #[serde(default)]
    pub installed: Vec<InstalledPlugin>,
}

impl Default for PluginRegistry {
    fn default() -> Self {
        Self {
            catalog_url: default_catalog_url(),
            local_catalog_dir: String::new(),
            installed: Vec::new(),
        }
    }
}

fn default_catalog_url() -> String {
    format!("https://{API_GITHUB_HOST}/repos/{DEFAULT_REPOSITORY}/releases")
}

fn build_plugin_asset_url(plugin_id: &str, version: &str, rel: &str) -> String {
    let rel = rel.trim_start_matches('/');
    #[cfg(target_os = "windows")]
    {
        format!("http://mt-plugin.localhost/{plugin_id}/{rel}?v={version}")
    }
    #[cfg(not(target_os = "windows"))]
    {
        format!("mt-plugin://localhost/{plugin_id}/{rel}?v={version}")
    }
}

fn build_plugin_entry_url(plugin_id: &str, version: &str) -> String {
    build_plugin_asset_url(plugin_id, version, "index.html")
}

fn resolve_installed_icon_url(plugin: &InstalledPlugin) -> String {
    let icon = plugin.icon.trim();
    if icon.is_empty() {
        return String::new();
    }
    if icon.starts_with("data:image/") {
        return icon.to_string();
    }
    if sanitize_zip_rel_path(icon).is_some() {
        return build_plugin_asset_url(&plugin.id, &plugin.version, icon);
    }
    String::new()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginBackendConfig {
    pub command: String,
    #[serde(default)]
    pub mode: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPlugin {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub theme: String,
    pub api_version: u64,
    #[serde(default)]
    pub min_app_version: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub backend: Option<PluginBackendConfig>,
    #[serde(default)]
    pub backup: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub dev_url: String,
    #[serde(default)]
    pub installed_at: u64,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadState {
    pub plugin_id: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub download_url: String,
    #[serde(default)]
    pub sha256: String,
    pub status: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: u8,
    pub resumable: bool,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub updated_at: u64,
}

struct DownloadManager {
    signals: HashMap<String, watch::Sender<u8>>,
    states: HashMap<String, DownloadState>,
}

impl DownloadManager {
    fn new() -> Self {
        Self {
            signals: HashMap::new(),
            states: HashMap::new(),
        }
    }
}

fn download_manager() -> &'static Mutex<DownloadManager> {
    static INSTANCE: OnceLock<Mutex<DownloadManager>> = OnceLock::new();
    INSTANCE.get_or_init(|| Mutex::new(DownloadManager::new()))
}

fn lock_registry() -> MutexGuard<'static, ()> {
    static REGISTRY: Mutex<()> = Mutex::new(());
    REGISTRY.lock().unwrap_or_else(|error| error.into_inner())
}

fn lock_plugin_storage() -> MutexGuard<'static, ()> {
    static STORAGE: Mutex<()> = Mutex::new(());
    STORAGE.lock().unwrap_or_else(|error| error.into_inner())
}

const MAX_PLUGIN_STORAGE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PluginManifest {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    version: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    theme: String,
    api_version: u64,
    #[serde(default)]
    min_app_version: String,
    #[serde(default)]
    permissions: Vec<String>,
    #[serde(default)]
    backend: Option<PluginBackendConfig>,
    #[serde(default)]
    backup: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogFile {
    #[serde(default)]
    repository: String,
    #[serde(default)]
    plugins: Vec<CatalogPluginItem>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogPluginItem {
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    version: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    icon_data_url: String,
    #[serde(default)]
    theme: String,
    api_version: u64,
    #[serde(default)]
    min_app_version: String,
    #[serde(default)]
    permissions: Vec<String>,
    #[serde(default)]
    release_tag: String,
    #[serde(default)]
    changelog: String,
    #[serde(default)]
    download: String,
    #[serde(default)]
    sha256: String,
}

#[derive(Clone, Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Clone, Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(super) fn plugins_root(user_data_path: &Path) -> PathBuf {
    user_data_path.join("workspace").join("plugins")
}

fn registry_path(user_data_path: &Path) -> PathBuf {
    plugins_root(user_data_path).join("registry.json")
}

fn installed_root(user_data_path: &Path) -> PathBuf {
    plugins_root(user_data_path).join("installed")
}

fn downloads_root(user_data_path: &Path) -> PathBuf {
    plugins_root(user_data_path).join("downloads")
}

fn storage_file_path(user_data_path: &Path, plugin_id: &str) -> PathBuf {
    plugins_root(user_data_path)
        .join("storage")
        .join(format!("{plugin_id}.json"))
}

fn require_storage_key(payload: &Value) -> Result<String, ManagerError> {
    let key = payload
        .get("key")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if key.is_empty() || key.len() > 128 {
        return Err(ManagerError::System("存储键名无效。".to_string()));
    }
    Ok(key)
}

fn handle_storage_action(
    user_data_path: &Path,
    action: &str,
    payload: &Value,
) -> Result<Value, ManagerError> {
    let plugin_id = require_plugin_id(payload)?;
    let key = require_storage_key(payload)?;
    let _guard = lock_plugin_storage();
    let path = storage_file_path(user_data_path, &plugin_id);
    let mut map: serde_json::Map<String, Value> = fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();

    match action {
        "storage-get" => Ok(json!({ "value": map.get(&key).cloned().unwrap_or(Value::Null) })),
        "storage-set" => {
            let value = payload.get("value").cloned().unwrap_or(Value::Null);
            map.insert(key, value);
            let encoded = serde_json::to_string(&map)?;
            if encoded.len() > MAX_PLUGIN_STORAGE_BYTES {
                return Err(ManagerError::System("插件存储空间超出限制（4 MB）。".to_string()));
            }
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, encoded)?;
            Ok(json!({ "ok": true }))
        }
        "storage-delete" => {
            map.remove(&key);
            if map.is_empty() {
                let _ = fs::remove_file(&path);
            } else if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
                fs::write(&path, serde_json::to_string(&map)?)?;
            }
            Ok(json!({ "ok": true }))
        }
        _ => Err(ManagerError::System(format!("不支持的存储操作：{action}"))),
    }
}

fn part_file_path(user_data_path: &Path, plugin_id: &str) -> PathBuf {
    downloads_root(user_data_path).join(format!("{plugin_id}.part"))
}

fn meta_file_path(user_data_path: &Path, plugin_id: &str) -> PathBuf {
    downloads_root(user_data_path).join(format!("{plugin_id}.meta.json"))
}

pub(crate) fn provider_for_permission(root: &Path, permission: &str) -> Option<String> {
    let _guard = lock_registry();
    read_registry(root).installed.into_iter()
        .find(|plugin| plugin.enabled && plugin.permissions.iter().any(|item| item == permission))
        .map(|plugin| plugin.id)
}

pub(crate) async fn start_background(app:&AppHandle,root:&Path){
 let installed={let _guard=lock_registry();read_registry(root).installed};
 for plugin in installed.into_iter().filter(|p|p.enabled&&p.backend.as_ref().is_some_and(|b|b.mode=="background")){
  if !plugin.permissions.iter().any(|p|p=="backend.process"){continue}
  let Some(backend)=plugin.backend.as_ref() else{continue};
  if let Err(error)=super::plugin_sidecar::call(app,root,&plugin.id,&plugin.version,&backend.command,"ping",json!({}),Value::Null,plugin.permissions.iter().any(|p|p=="system.notifications")).await{
    eprintln!("[plugin:{}] {}",plugin.id,error);
  }
 }
}

pub(crate) async fn collect_backup_data(
    app: &AppHandle,
    root: &Path,
) -> (Vec<Value>, Vec<Value>) {
    let installed = {
        let _guard = lock_registry();
        read_registry(root).installed
    };
    let mut entries = Vec::new();
    let mut errors = Vec::new();

    for plugin in installed.into_iter().filter(|plugin| plugin.enabled && plugin.backup) {
        let result = async {
            let backend = plugin.backend.as_ref()
                .filter(|backend| !backend.command.trim().is_empty())
                .ok_or_else(|| ManagerError::System("插件未配置后端程序".into()))?;
            if !plugin.permissions.iter().any(|permission| permission == "backend.process") {
                return Err(ManagerError::System("插件未声明 backend.process 权限".into()));
            }
            let manifest = super::plugin_sidecar::call(
                app, root, &plugin.id, &plugin.version, &backend.command,
                "backup.manifest", json!({}), Value::Null,
                plugin.permissions.iter().any(|permission| permission == "system.notifications"),
            ).await?;
            if manifest.get("supported").and_then(Value::as_bool) != Some(true) {
                return Err(ManagerError::System("插件未实现备份协议".into()));
            }
            let format_version = manifest.get("formatVersion").and_then(Value::as_u64).unwrap_or(1);
            if format_version == 0 {
                return Err(ManagerError::System("插件备份格式版本无效".into()));
            }
            let data = super::plugin_sidecar::call(
                app, root, &plugin.id, &plugin.version, &backend.command,
                "backup.export", json!({ "formatVersion": format_version }), Value::Null,
                plugin.permissions.iter().any(|permission| permission == "system.notifications"),
            ).await?;
            if serde_json::to_vec(&data)?.len() > 256 * 1024 * 1024 {
                return Err(ManagerError::System("插件备份数据超过 256 MiB 限制".into()));
            }
            Ok::<_, ManagerError>(json!({
                "pluginId": plugin.id,
                "pluginName": plugin.name,
                "pluginVersion": plugin.version,
                "formatVersion": format_version,
                "manifest": manifest,
                "data": data
            }))
        }.await;

        match result {
            Ok(entry) => entries.push(entry),
            Err(error) => errors.push(json!({ "pluginId": plugin.id, "pluginName": plugin.name, "message": error.to_string() })),
        }
    }
    (entries, errors)
}

pub(crate) async fn validate_backup_data(
    app: &AppHandle,
    root: &Path,
    entry: &Value,
) -> Result<Value, ManagerError> {
    let plugin_id = entry.get("pluginId").and_then(Value::as_str).unwrap_or("");
    let plugin = {
        let _guard = lock_registry();
        read_registry(root).installed.into_iter()
            .find(|plugin| plugin.id == plugin_id && plugin.enabled && plugin.backup)
    };
    let Some(plugin) = plugin else {
        return Ok(json!({ "available": false, "compatible": false, "message": "插件未安装或已禁用" }));
    };
    let backend = plugin.backend.as_ref()
        .filter(|backend| !backend.command.trim().is_empty())
        .ok_or_else(|| ManagerError::System("插件未配置后端程序".into()))?;
    if !plugin.permissions.iter().any(|permission| permission == "backend.process") {
        return Err(ManagerError::System("插件未声明 backend.process 权限".into()));
    }
    let mut request = entry.clone();
    request.as_object_mut().map(|object| { object.remove("pluginName"); });
    super::plugin_sidecar::call(
        app, root, &plugin.id, &plugin.version, &backend.command,
        "backup.validate", request, Value::Null,
        plugin.permissions.iter().any(|permission| permission == "system.notifications"),
    ).await
}

pub(crate) async fn restore_backup_data(
    app: &AppHandle,
    root: &Path,
    entries: &[Value],
    choices: &serde_json::Map<String, Value>,
) -> Result<(), ManagerError> {
    for entry in entries {
        let plugin_id = entry.get("pluginId").and_then(Value::as_str).unwrap_or("");
        if plugin_id.is_empty() || choices.get(&format!("plugin:{plugin_id}")) == Some(&json!("skip")) {
            continue;
        }
        let validation = validate_backup_data(app, root, entry).await?;
        if validation.get("available").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        if validation.get("compatible").and_then(Value::as_bool) != Some(true) {
            return Err(ManagerError::System(format!(
                "插件 {plugin_id} 无法恢复备份数据：{}",
                validation.get("message").and_then(Value::as_str).unwrap_or("备份格式不兼容")
            )));
        }
        let plugin = {
            let _guard = lock_registry();
            read_registry(root).installed.into_iter()
                .find(|plugin| plugin.id == plugin_id && plugin.enabled && plugin.backup)
        }.ok_or_else(|| ManagerError::System(format!("插件 {plugin_id} 已不可用")))?;
        let backend = plugin.backend.as_ref()
            .filter(|backend| !backend.command.trim().is_empty())
            .ok_or_else(|| ManagerError::System(format!("插件 {plugin_id} 未配置后端程序")))?;
        let mut request = entry.clone();
        request.as_object_mut().map(|object| { object.remove("pluginName"); });
        super::plugin_sidecar::call(
            app, root, &plugin.id, &plugin.version, &backend.command,
            "backup.restore", request, Value::Null,
            plugin.permissions.iter().any(|permission| permission == "system.notifications"),
        ).await?;
    }
    Ok(())
}
pub(crate) fn has_permission(root:&Path,id:&str,permission:&str)->bool{
 let _guard=lock_registry();
 read_registry(root).installed.into_iter().any(|p|p.enabled&&p.id==id&&p.permissions.iter().any(|s|s==permission))
}

pub(crate) fn enabled_name(root: &Path, id: &str) -> Option<String> {
    if !is_valid_plugin_id(id) {
        return None;
    }
    let _guard = lock_registry();
    read_registry(root).installed.into_iter()
        .find(|plugin| plugin.enabled && plugin.id == id)
        .map(|plugin| plugin.name)
}

fn is_valid_plugin_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
}

fn is_valid_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 48
        && !version.contains("..")
        && !version.contains('/')
        && !version.contains('\\')
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
}

fn parse_release_tag(tag: &str) -> Option<(String, String)> {
    let rest = tag.strip_prefix("plugins/")?;
    let (plugin_id, ver_part) = rest.split_once("/v")?;
    if is_valid_plugin_id(plugin_id) && is_valid_version(ver_part) {
        Some((plugin_id.to_string(), ver_part.to_string()))
    } else {
        None
    }
}

fn semver_key(version: &str) -> (u64, u64, u64, bool, String) {
    let (core, pre) = match version.split_once('-') {
        Some((c, p)) => (c, p.to_string()),
        None => (version, String::new()),
    };
    let mut parts = core.split('.').map(|s| s.parse::<u64>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    // 正式版优先于同版本号预发布版
    (major, minor, patch, pre.is_empty(), pre)
}

fn resolve_github_repo(catalog_url: &str) -> String {
    let trimmed = catalog_url.trim();
    if trimmed.is_empty() {
        return DEFAULT_REPOSITORY.to_string();
    }
    if let Ok(parsed) = Url::parse(trimmed) {
        let segs: Vec<&str> = parsed
            .path_segments()
            .map(|s| s.filter(|p| !p.is_empty()).collect())
            .unwrap_or_default();
        if parsed.host_str() == Some(API_GITHUB_HOST)
            && segs.len() >= 3
            && segs[0] == "repos"
        {
            return format!("{}/{}", segs[1], segs[2]);
        }
        if segs.len() >= 2 {
            return format!("{}/{}", segs[0], segs[1]);
        }
    }
    if trimmed.contains('/') && !trimmed.contains("://") {
        let parts: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
        if parts.len() >= 2 {
            return format!("{}/{}", parts[0], parts[1]);
        }
    }
    DEFAULT_REPOSITORY.to_string()
}

fn read_registry(user_data_path: &Path) -> PluginRegistry {
    let path = registry_path(user_data_path);
    let Ok(text) = fs::read_to_string(&path) else {
        return PluginRegistry::default();
    };
    let mut reg: PluginRegistry = serde_json::from_str(&text).unwrap_or_default();
    if reg.catalog_url.trim().is_empty() {
        reg.catalog_url = default_catalog_url();
    }
    reg
}

fn write_registry(user_data_path: &Path, registry: &PluginRegistry) -> Result<(), ManagerError> {
    let root = plugins_root(user_data_path);
    fs::create_dir_all(&root)?;
    let text = serde_json::to_string_pretty(registry)?;
    fs::write(registry_path(user_data_path), format!("{text}\n"))?;
    Ok(())
}

fn serialize_installed(plugin: &InstalledPlugin) -> Value {
    let dev_url = if cfg!(debug_assertions) {
        plugin.dev_url.as_str()
    } else {
        ""
    };
    json!({
        "id": plugin.id,
        "name": plugin.name,
        "description": plugin.description,
        "version": plugin.version,
        "icon": plugin.icon,
        "iconUrl": resolve_installed_icon_url(plugin),
        "theme": plugin.theme,
        "apiVersion": plugin.api_version,
        "minAppVersion": plugin.min_app_version,
        "permissions": plugin.permissions,
        "backend": plugin.backend,
        "hasBackend": plugin.backend.is_some(),
        "backup": plugin.backup,
        "enabled": plugin.enabled,
        "source": plugin.source,
        "devUrl": dev_url,
        "installedAt": plugin.installed_at,
        "entryUrl": build_plugin_entry_url(&plugin.id, &plugin.version)
    })
}

fn list_response(registry: &PluginRegistry) -> Value {
    let installed: Vec<Value> = registry.installed.iter().map(serialize_installed).collect();
    json!({
        "config": {
            "catalogUrl": registry.catalog_url,
            "localCatalogDir": registry.local_catalog_dir
        },
        "installed": installed
    })
}

fn compute_percent(downloaded: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    ((downloaded.saturating_mul(100)) / total).min(100) as u8
}

fn save_download_meta(user_data_path: &Path, state: &DownloadState) {
    let dir = downloads_root(user_data_path);
    if fs::create_dir_all(&dir).is_ok() {
        if let Ok(text) = serde_json::to_string_pretty(state) {
            let _ = fs::write(meta_file_path(user_data_path, &state.plugin_id), text);
        }
    }
}

fn read_download_meta(user_data_path: &Path, plugin_id: &str) -> Option<DownloadState> {
    let text = fs::read_to_string(meta_file_path(user_data_path, plugin_id)).ok()?;
    serde_json::from_str(&text).ok()
}

fn remove_download_files(user_data_path: &Path, plugin_id: &str) {
    let _ = fs::remove_file(part_file_path(user_data_path, plugin_id));
    let _ = fs::remove_file(meta_file_path(user_data_path, plugin_id));
}

fn collect_download_states(user_data_path: &Path) -> HashMap<String, DownloadState> {
    let mut map = HashMap::new();
    let guard = download_manager().lock().ok();
    // 先从磁盘恢复未完成/暂停的断点记录
    let dir = downloads_root(user_data_path);
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(plugin_id) = name.strip_suffix(".meta.json") else {
                continue;
            };
            if !is_valid_plugin_id(plugin_id) {
                continue;
            }
            if guard.as_ref().is_some_and(|manager| manager.states.contains_key(plugin_id)) {
                continue;
            }
            let part = part_file_path(user_data_path, plugin_id);
            let Ok(part_meta) = fs::metadata(&part) else {
                continue;
            };
            if part_meta.len() == 0 {
                continue;
            }
            if let Some(mut state) = read_download_meta(user_data_path, plugin_id) {
                state.downloaded_bytes = part_meta.len();
                state.percent = compute_percent(state.downloaded_bytes, state.total_bytes);
                state.resumable = true;
                if matches!(
                    state.status.as_str(),
                    "downloading" | "verifying" | "installing"
                ) {
                    state.status = "paused".to_string();
                }
                map.insert(plugin_id.to_string(), state);
            }
        }
    }
    // 内存中的实时状态覆盖磁盘快照
    if let Some(guard) = guard {
        for (id, state) in &guard.states {
            map.insert(id.clone(), state.clone());
        }
    }
    map
}

fn emit_download_state(app: &AppHandle, state: &DownloadState) {
    if let Ok(mut guard) = download_manager().lock() {
        publish_download_state(app, &mut guard, state);
    }
}

fn publish_download_state(app: &AppHandle, manager: &mut DownloadManager, state: &DownloadState) {
    if state.status == "downloading"
        && manager.states.get(&state.plugin_id).is_some_and(|current| {
            matches!(current.status.as_str(), "pausing" | "cancelling")
        })
    {
        return;
    }
    if matches!(state.status.as_str(), "paused" | "error" | "completed" | "cancelled") {
        manager.signals.remove(&state.plugin_id);
    }
    if matches!(state.status.as_str(), "completed" | "cancelled") {
        manager.states.remove(&state.plugin_id);
    } else {
        manager.states.insert(state.plugin_id.clone(), state.clone());
    }
    let _ = app.emit("plugins:download-progress", state);
}

pub async fn dispatch(
    app: &AppHandle,
    user_data_path: &Path,
    action: &str,
    payload: Option<Value>,
) -> Result<Value, ManagerError> {
    let payload = payload.unwrap_or_else(|| json!({}));
    match action {
        "badges" => return Ok(super::plugin_sidecar::badge_snapshot()),
        "download-states" => {
            let states = collect_download_states(user_data_path);
            return Ok(json!({ "downloads": states }));
        }
        "catalog" => return fetch_catalog(user_data_path, &payload).await,
        "install-remote" => return start_remote_download(app, user_data_path, &payload),
        "pause-download" => return control_remote_download(app, user_data_path, &payload, SIGNAL_PAUSE),
        "cancel-download" => return control_remote_download(app, user_data_path, &payload, SIGNAL_CANCEL),
        "storage-get" | "storage-set" | "storage-delete" => {
            return handle_storage_action(user_data_path, action, &payload);
        }
        "backend-call" => {
            let plugin_id = require_plugin_id(&payload)?;
            let method = payload
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if method.is_empty() {
                return Err(ManagerError::System("缺少插件后端调用方法。".to_string()));
            }
            let call_payload = payload.get("payload").cloned().unwrap_or(Value::Null);
            let plugin = {
                let _guard = lock_registry();
                let registry = read_registry(user_data_path);
                registry
                    .installed
                    .into_iter()
                    .find(|p| p.id == plugin_id)
                    .ok_or_else(|| ManagerError::System(format!("未找到已安装插件：{plugin_id}")))?
            };
            if !plugin.enabled {
                return Err(ManagerError::System(format!("插件已禁用：{plugin_id}")));
            }
            if !plugin.permissions.iter().any(|perm| perm == "backend.process") {
                return Err(ManagerError::System("插件未声明后端进程权限（backend.process）。".to_string()));
            }
            let backend = plugin
                .backend
                .as_ref()
                .filter(|cfg| !cfg.command.trim().is_empty())
                .ok_or_else(|| ManagerError::System("当前插件未配置后端可执行程序。".to_string()))?;
            let cli_targets = if plugin.permissions.iter().any(|perm| perm == "cli.paths") {
                app.state::<crate::core::state::AppState>().plugin_cli_paths().await
            } else {
                Value::Null
            };
            return super::plugin_sidecar::call(
                app,
                user_data_path,
                &plugin.id,
                &plugin.version,
                &backend.command,
                &method,
                call_payload,
                cli_targets,
                plugin.permissions.iter().any(|p|p=="system.notifications"),
            )
            .await;
        }
        "backend-stop" => {
            let plugin_id = require_plugin_id(&payload)?;
            super::plugin_sidecar::stop(&plugin_id).await;
            return Ok(json!({ "ok": true }));
        }
        _ => {}
    }

    // 禁用、卸载或覆盖安装前先停止可能正在运行的插件后端进程，释放可执行文件锁。
    match action {
        "uninstall" | "install-local" => {
            if let Ok(plugin_id) = require_plugin_id(&payload) {
                super::plugin_sidecar::stop(&plugin_id).await;
            }
        }
        "set-enabled" => {
            let enabled = payload
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            if !enabled {
                if let Ok(plugin_id) = require_plugin_id(&payload) {
                    super::plugin_sidecar::stop(&plugin_id).await;
                }
            }
        }
        "install-zip" => {
            let zip_plugin_id = payload
                .get("zipPath")
                .and_then(Value::as_str)
                .and_then(|zip_path| fs::read(zip_path.trim()).ok())
                .and_then(|bytes| {
                    let mut archive = ZipArchive::new(Cursor::new(bytes)).ok()?;
                    let mut entry = archive.by_name("plugin.json").ok()?;
                    let mut text = String::new();
                    entry.read_to_string(&mut text).ok()?;
                    serde_json::from_str::<PluginManifest>(&text)
                        .ok()
                        .map(|manifest| manifest.id)
                });
            if let Some(plugin_id) = zip_plugin_id {
                super::plugin_sidecar::stop(&plugin_id).await;
            }
        }
        _ => {}
    }

    // 下载可并行，注册表的读改写和通知按顺序提交。
    let _guard = lock_registry();
    let result = match action {
        "list" => return Ok(list_response(&read_registry(user_data_path))),
        "save-config" => {
            let mut registry = read_registry(user_data_path);
            if let Some(url) = payload.get("catalogUrl").and_then(Value::as_str) {
                let trimmed = url.trim();
                registry.catalog_url = if trimmed.is_empty() {
                    default_catalog_url()
                } else {
                    trimmed.to_string()
                };
            }
            if let Some(dir) = payload.get("localCatalogDir").and_then(Value::as_str) {
                registry.local_catalog_dir = dir.trim().to_string();
            }
            write_registry(user_data_path, &registry)?;
            Ok(list_response(&registry))
        }
        "install-local" => install_from_local_catalog(user_data_path, &payload),
        "install-zip" => install_from_zip_file(user_data_path, &payload),
        "set-enabled" => {
            let plugin_id = require_plugin_id(&payload)?;
            let enabled = payload
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let mut registry = read_registry(user_data_path);
            let item = registry
                .installed
                .iter_mut()
                .find(|p| p.id == plugin_id)
                .ok_or_else(|| ManagerError::System(format!("未找到已安装插件：{plugin_id}")))?;
            item.enabled = enabled;
            write_registry(user_data_path, &registry)?;
            Ok(list_response(&registry))
        }
        "set-dev-url" => {
            if !cfg!(debug_assertions) {
                return Err(ManagerError::System(
                    "生产环境不支持配置开发调试地址。".to_string(),
                ));
            }
            let plugin_id = require_plugin_id(&payload)?;
            let dev_url = payload
                .get("devUrl")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if !dev_url.is_empty() {
                let parsed = Url::parse(&dev_url)
                    .map_err(|_| ManagerError::System("开发地址格式无效。".to_string()))?;
                let is_local_host = matches!(
                    parsed.host_str(),
                    Some("localhost") | Some("127.0.0.1")
                );
                if parsed.scheme() != "http" || !is_local_host {
                    return Err(ManagerError::System(
                        "开发地址仅支持本机 HTTP 服务（localhost / 127.0.0.1）。".to_string(),
                    ));
                }
            }
            let mut registry = read_registry(user_data_path);
            let item = registry
                .installed
                .iter_mut()
                .find(|p| p.id == plugin_id)
                .ok_or_else(|| ManagerError::System(format!("未找到已安装插件：{plugin_id}")))?;
            item.dev_url = dev_url;
            write_registry(user_data_path, &registry)?;
            Ok(list_response(&registry))
        }
        "uninstall" => {
            let plugin_id = require_plugin_id(&payload)?;
            let mut registry = read_registry(user_data_path);
            registry.installed.retain(|p| p.id != plugin_id);
            write_registry(user_data_path, &registry)?;
            let dir = installed_root(user_data_path).join(&plugin_id);
            if dir.exists() {
                let _ = fs::remove_dir_all(&dir);
            }
            // 同步清理插件私有隔离存储与后端数据目录
            let _storage_guard = lock_plugin_storage();
            let storage_path = storage_file_path(user_data_path, &plugin_id);
            if storage_path.exists() {
                let _ = fs::remove_file(&storage_path);
            }
            let data_dir = plugins_root(user_data_path).join("data").join(&plugin_id);
            // 默认保留插件业务数据，只有显式要求时清理。
            if payload["deleteData"] == true && data_dir.exists() {
                fs::remove_dir_all(&data_dir)?;
            }
            Ok(list_response(&registry))
        }
        _ => Err(ManagerError::System(format!("不支持的插件操作：{action}"))),
    }?;
    let _ = app.emit("plugins:changed", &result);
    Ok(result)
}

fn require_plugin_id(payload: &Value) -> Result<String, ManagerError> {
    let id = payload
        .get("pluginId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !is_valid_plugin_id(&id) {
        return Err(ManagerError::System("插件 ID 无效。".to_string()));
    }
    Ok(id)
}

async fn fetch_catalog(user_data_path: &Path, payload: &Value) -> Result<Value, ManagerError> {
    let registry = {
        let _guard = lock_registry();
        read_registry(user_data_path)
    };
    let requested_source = payload
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("auto");
    let local_dir = payload
        .get("localCatalogDir")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let saved = registry.local_catalog_dir.trim();
            (!saved.is_empty()).then(|| PathBuf::from(saved))
        });

    let use_local = match requested_source {
        "local" => true,
        "remote" => false,
        _ => local_dir
            .as_ref()
            .is_some_and(|dir| dir.join("catalog.json").is_file()),
    };

    if use_local {
        return fetch_local_catalog(&registry, local_dir.as_ref());
    }

    fetch_remote_releases_catalog(&registry).await
}

fn fetch_local_catalog(
    registry: &PluginRegistry,
    local_dir: Option<&PathBuf>,
) -> Result<Value, ManagerError> {
    let dir = local_dir
        .ok_or_else(|| ManagerError::System("请先配置本地插件仓库目录。".to_string()))?;
    let path = dir.join("catalog.json");
    let text = fs::read_to_string(&path).map_err(|error| {
        ManagerError::System(format!("读取本地目录失败（{}）：{error}", path.display()))
    })?;
    let catalog_file: CatalogFile = serde_json::from_str(&text)
        .map_err(|error| ManagerError::System(format!("本地 catalog.json 格式错误：{error}")))?;
    let repo = if catalog_file.repository.contains('/') {
        catalog_file.repository.clone()
    } else {
        DEFAULT_REPOSITORY.to_string()
    };

    let plugins: Vec<Value> = catalog_file
        .plugins
        .into_iter()
        .map(|item| {
            let installed = registry.installed.iter().find(|p| p.id == item.id);
            let tag = if item.release_tag.is_empty() {
                format!("plugins/{}/v{}", item.id, item.version)
            } else {
                item.release_tag.clone()
            };
            let download_url = if !item.download.is_empty() {
                item.download.clone()
            } else {
                format!(
                    "https://{GITHUB_HOST}/{repo}/releases/download/{tag}/monkey-thief-plugin-{}-{}.zip",
                    item.id, item.version
                )
            };
            let zip_path = find_local_plugin_zip(dir, &item.id, &item.version);
            let local_size = zip_path
                .as_ref()
                .and_then(|p| fs::metadata(p).ok())
                .map(|m| m.len())
                .unwrap_or(0);
            let local_ready = zip_path.is_some()
                || dir
                    .join("plugins")
                    .join(&item.id)
                    .join("dist")
                    .join("index.html")
                    .is_file();
            let icon_url = if !item.icon_data_url.is_empty() {
                item.icon_data_url.clone()
            } else {
                installed.map(resolve_installed_icon_url).unwrap_or_default()
            };
            json!({
                "id": item.id,
                "name": item.name,
                "description": item.description,
                "version": item.version,
                "icon": item.icon,
                "iconUrl": icon_url,
                "theme": item.theme,
                "apiVersion": item.api_version,
                "minAppVersion": item.min_app_version,
                "permissions": item.permissions,
                "releaseTag": tag,
                "changelog": item.changelog,
                "downloadUrl": download_url,
                "sha256": item.sha256,
                "size": local_size,
                "localReady": local_ready,
                "installed": installed.is_some(),
                "installedVersion": installed.map(|p| p.version.clone()).unwrap_or_default(),
                "enabled": installed.map(|p| p.enabled).unwrap_or(false)
            })
        })
        .collect();

    Ok(json!({
        "source": "local",
        "catalogUrl": registry.catalog_url,
        "localCatalogDir": registry.local_catalog_dir,
        "plugins": plugins
    }))
}

async fn fetch_remote_releases_catalog(registry: &PluginRegistry) -> Result<Value, ManagerError> {
    let repo = resolve_github_repo(&registry.catalog_url);
    let releases_url = format!("https://{API_GITHUB_HOST}/repos/{repo}/releases?per_page=100");
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .user_agent("Monkey-Thief-Plugin-Host/1.0")
        .build()
        .map_err(|error| ManagerError::System(format!("创建网络客户端失败：{error}")))?;

    let retry_at = GITHUB_RELEASES_RETRY_AT.load(Ordering::Relaxed);
    if retry_at > now_millis() / 1000 {
        return fetch_rate_limited_catalog(&client, registry, &repo, &releases_url, retry_at).await;
    }

    let response = client
        .get(&releases_url)
        .header(ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| ManagerError::System(format!("查询 GitHub Releases 失败：{error}")))?;

    if !response.status().is_success() {
        let status = response.status();
        if matches!(status, ReqwestStatus::FORBIDDEN | ReqwestStatus::TOO_MANY_REQUESTS) {
            let headers = response.headers().clone();
            let body = response.json::<Value>().await.unwrap_or(Value::Null);
            let message = body.get("message").and_then(Value::as_str).unwrap_or_default();
            if let Some(retry_at) = github_rate_limit_retry_at(status, &headers, message, now_millis() / 1000) {
                GITHUB_RELEASES_RETRY_AT.fetch_max(retry_at, Ordering::Relaxed);
                return fetch_rate_limited_catalog(&client, registry, &repo, &releases_url, retry_at)
                    .await;
            }
        }
        return Err(ManagerError::System(format!(
            "查询 GitHub Releases 失败，服务返回 {status}。"
        )));
    }

    let releases: Vec<GitHubRelease> = response
        .json()
        .await
        .map_err(|error| ManagerError::System(format!("解析 GitHub Releases 失败：{error}")))?;

    // 按 plugin_id 聚合，仅保留包含有效 ZIP 资产的最新版本 Release
    let mut latest_by_plugin: HashMap<String, (String, GitHubRelease, GitHubAsset)> =
        HashMap::new();
    for release in releases {
        if release.draft {
            continue;
        }
        let Some((plugin_id, version)) = parse_release_tag(&release.tag_name) else {
            continue;
        };
        let expected_zip = format!("monkey-thief-plugin-{plugin_id}-{version}.zip");
        let zip_asset = release
            .assets
            .iter()
            .find(|a| a.name == expected_zip)
            .or_else(|| release.assets.iter().find(|a| a.name.ends_with(".zip")))
            .cloned();
        let Some(zip_asset) = zip_asset else {
            continue;
        };

        let should_replace = match latest_by_plugin.get(&plugin_id) {
            Some((existing_ver, _, _)) => semver_key(&version) > semver_key(existing_ver),
            None => true,
        };
        if should_replace {
            latest_by_plugin.insert(plugin_id, (version, release, zip_asset));
        }
    }

    let mut items: Vec<(String, String, GitHubRelease, GitHubAsset)> = latest_by_plugin
        .into_iter()
        .map(|(id, (ver, rel, zip))| (id, ver, rel, zip))
        .collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));

    // 并发拉取各 Release 附带的 catalog.json / .sha256 资产，补全中文名称、权限与校验值
    let enriched = join_all(items.into_iter().map(|(plugin_id, version, release, zip)| {
        let client = client.clone();
        async move {
            let catalog_asset = release
                .assets
                .iter()
                .find(|a| a.name == "catalog.json")
                .map(|a| a.browser_download_url.clone());
            let sha_asset = release
                .assets
                .iter()
                .find(|a| a.name == format!("{}.sha256", zip.name) || a.name.ends_with(".sha256"))
                .map(|a| a.browser_download_url.clone());

            let catalog_item = if let Some(url) = catalog_asset {
                fetch_release_catalog_item(&client, &url, &plugin_id).await
            } else {
                None
            };

            let mut sha256 = catalog_item
                .as_ref()
                .map(|c| c.sha256.clone())
                .unwrap_or_default();
            if sha256.is_empty() {
                if let Some(url) = sha_asset {
                    sha256 = fetch_release_sha256(&client, &url).await.unwrap_or_default();
                }
            }

            (plugin_id, version, release, zip, catalog_item, sha256)
        }
    }))
    .await;

    let plugins: Vec<Value> = enriched
        .into_iter()
        .map(|(plugin_id, version, release, zip, catalog_item, sha256)| {
            let installed = registry.installed.iter().find(|p| p.id == plugin_id);
            let name = catalog_item
                .as_ref()
                .map(|c| c.name.clone())
                .filter(|s| !s.is_empty())
                .or_else(|| release.name.clone().filter(|s| !s.trim().is_empty()))
                .unwrap_or_else(|| plugin_id.clone());
            let description = catalog_item
                .as_ref()
                .map(|c| c.description.clone())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    release
                        .body
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.lines().next().unwrap_or("").trim().to_string())
                })
                .unwrap_or_default();
            let api_version = catalog_item
                .as_ref()
                .map(|c| c.api_version)
                .unwrap_or(SUPPORTED_API_VERSION);
            let min_app_version = catalog_item
                .as_ref()
                .map(|c| c.min_app_version.clone())
                .unwrap_or_default();
            let permissions = catalog_item
                .as_ref()
                .map(|c| c.permissions.clone())
                .unwrap_or_default();

            let icon = catalog_item
                .as_ref()
                .map(|c| c.icon.clone())
                .unwrap_or_default();
            let theme = catalog_item
                .as_ref()
                .map(|c| c.theme.clone())
                .unwrap_or_default();
            let icon_url = catalog_item
                .as_ref()
                .map(|c| c.icon_data_url.clone())
                .filter(|s| !s.is_empty())
                .or_else(|| installed.map(resolve_installed_icon_url).filter(|s| !s.is_empty()))
                .unwrap_or_default();

            json!({
                "id": plugin_id,
                "name": name,
                "description": description,
                "version": version,
                "icon": icon,
                "iconUrl": icon_url,
                "theme": theme,
                "apiVersion": api_version,
                "minAppVersion": min_app_version,
                "permissions": permissions,
                "releaseTag": release.tag_name,
                "publishedAt": release.published_at.unwrap_or_default(),
                "changelog": catalog_item
                    .as_ref()
                    .map(|c| c.changelog.clone())
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| release.body.clone().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
                    .unwrap_or_default(),
                "downloadUrl": zip.browser_download_url,
                "size": zip.size,
                "sha256": sha256,
                "localReady": false,
                "installed": installed.is_some(),
                "installedVersion": installed.map(|p| p.version.clone()).unwrap_or_default(),
                "enabled": installed.map(|p| p.enabled).unwrap_or(false)
            })
        })
        .collect();

    Ok(json!({
        "source": "remote",
        "repository": repo,
        "catalogUrl": releases_url,
        "localCatalogDir": registry.local_catalog_dir,
        "plugins": plugins
    }))
}

fn github_rate_limit_retry_at(
    status: ReqwestStatus,
    headers: &HeaderMap,
    message: &str,
    now: u64,
) -> Option<u64> {
    let header_number = |name: &str| {
        headers.get(name).and_then(|value| value.to_str().ok())?.parse::<u64>().ok()
    };
    let retry_after = header_number(RETRY_AFTER.as_str());
    let exhausted = header_number("x-ratelimit-remaining") == Some(0);
    let rate_limited = match status {
        ReqwestStatus::TOO_MANY_REQUESTS => true,
        ReqwestStatus::FORBIDDEN => {
            exhausted || retry_after.is_some() || message.to_ascii_lowercase().contains("rate limit")
        }
        _ => false,
    };
    if !rate_limited {
        return None;
    }
    if let Some(seconds) = retry_after {
        return Some(now.saturating_add(seconds.max(1)));
    }
    if exhausted {
        if let Some(reset) = header_number("x-ratelimit-reset").filter(|reset| *reset > now) {
            return Some(reset);
        }
    }
    Some(now + 60)
}

async fn fetch_rate_limited_catalog(
    client: &reqwest::Client,
    registry: &PluginRegistry,
    repo: &str,
    releases_url: &str,
    retry_at: u64,
) -> Result<Value, ManagerError> {
    let index_url = format!("https://{RAW_GITHUB_HOST}/{repo}/HEAD/catalog.json");
    let asset_base = format!("https://{GITHUB_HOST}/{repo}/releases/download");
    let plugins = fetch_published_catalog_index(client, registry, &index_url, &asset_base)
        .await
        .map_err(|error| {
            let wait = retry_at.saturating_sub(now_millis() / 1000).div_ceil(60).max(1);
            ManagerError::System(format!(
                "GitHub Releases API 请求受限，备用插件目录暂不可用（{error}）。请约 {wait} 分钟后刷新。"
            ))
        })?;
    Ok(json!({
        "source": "remote",
        "repository": repo,
        "catalogUrl": releases_url,
        "localCatalogDir": registry.local_catalog_dir,
        "notice": "GitHub API 请求受限，正在显示公开目录中已确认发布的插件。",
        "plugins": plugins
    }))
}

async fn fetch_published_catalog_index(
    client: &reqwest::Client,
    registry: &PluginRegistry,
    index_url: &str,
    asset_base: &str,
) -> Result<Vec<Value>, reqwest::Error> {
    let catalog = client
        .get(index_url)
        .send()
        .await?
        .error_for_status()?
        .json::<CatalogFile>()
        .await?;
    let candidates = catalog.plugins.into_iter().filter_map(|item| {
        if !is_valid_plugin_id(&item.id) || !is_valid_version(&item.version) {
            return None;
        }
        let tag = format!("plugins/{}/v{}", item.id, item.version);
        if !item.release_tag.is_empty() && item.release_tag != tag {
            return None;
        }
        let base = format!("{asset_base}/{tag}/");
        let url = if item.download.strip_prefix(&base).is_some_and(|filename| {
            filename.ends_with(".zip") && !filename.contains(['/', '\\', '%', '?', '#'])
        }) {
            item.download.clone()
        } else {
            format!("{base}monkey-thief-plugin-{}-{}.zip", item.id, item.version)
        };
        Some((item, tag, url))
    });
    let verified: Vec<_> = stream::iter(candidates)
        .map(|(item, tag, url)| async move {
            let response = client.head(&url).send().await?;
            if matches!(response.status(), ReqwestStatus::NOT_FOUND | ReqwestStatus::GONE) {
                return Ok(None);
            }
            let response = response.error_for_status()?;
            if response.status() != ReqwestStatus::OK {
                return Ok(None);
            }
            let size = response.headers().get(CONTENT_LENGTH)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or_default();
            Ok(Some((item, tag, url, size)))
        })
        .buffer_unordered(6)
        .try_collect()
        .await?;

    let mut verified: Vec<_> = verified.into_iter().flatten().collect();
    verified.sort_by_cached_key(|(item, _, _, _)| {
        (item.id.clone(), std::cmp::Reverse(semver_key(&item.version)))
    });
    verified.dedup_by(|a, b| a.0.id == b.0.id);
    Ok(verified.into_iter().map(|(item, tag, url, size)| {
        let installed = registry.installed.iter().find(|plugin| plugin.id == item.id);
        let icon_url = if !item.icon_data_url.is_empty() {
            item.icon_data_url.clone()
        } else {
            installed.map(resolve_installed_icon_url).unwrap_or_default()
        };
        json!({
            "id": item.id,
            "name": item.name,
            "description": item.description,
            "version": item.version,
            "icon": item.icon,
            "iconUrl": icon_url,
            "theme": item.theme,
            "apiVersion": item.api_version,
            "minAppVersion": item.min_app_version,
            "permissions": item.permissions,
            "releaseTag": tag,
            "changelog": item.changelog,
            "downloadUrl": url,
            "size": size,
            "sha256": item.sha256,
            "localReady": false,
            "installed": installed.is_some(),
            "installedVersion": installed.map(|plugin| plugin.version.as_str()).unwrap_or_default(),
            "enabled": installed.is_some_and(|plugin| plugin.enabled)
        })
    }).collect())
}

async fn fetch_release_catalog_item(
    client: &reqwest::Client,
    url: &str,
    plugin_id: &str,
) -> Option<CatalogPluginItem> {
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let catalog: CatalogFile = resp.json().await.ok()?;
    catalog
        .plugins
        .into_iter()
        .find(|item| item.id == plugin_id)
}

async fn fetch_release_sha256(client: &reqwest::Client, url: &str) -> Option<String> {
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let text = resp.text().await.ok()?;
    let token = text.trim().split_whitespace().next()?;
    if token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(token.to_ascii_lowercase())
    } else {
        None
    }
}

fn find_local_plugin_zip(catalog_dir: &Path, plugin_id: &str, version: &str) -> Option<PathBuf> {
    let exact = catalog_dir
        .join("dist")
        .join(format!("monkey-thief-plugin-{plugin_id}-{version}.zip"));
    exact.is_file().then_some(exact)
}

fn install_from_local_catalog(
    user_data_path: &Path,
    payload: &Value,
) -> Result<Value, ManagerError> {
    let plugin_id = require_plugin_id(payload)?;
    let mut registry = read_registry(user_data_path);
    let catalog_dir_str = payload
        .get("localCatalogDir")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(registry.local_catalog_dir.trim());
    if catalog_dir_str.is_empty() {
        return Err(ManagerError::System("请先配置本地插件仓库目录。".to_string()));
    }
    let catalog_dir = PathBuf::from(catalog_dir_str);
    let manifest_path = catalog_dir
        .join("plugins")
        .join(&plugin_id)
        .join("plugin.json");
    let manifest_text = fs::read_to_string(&manifest_path).map_err(|error| {
        ManagerError::System(format!(
            "读取插件清单失败（{}）：{error}",
            manifest_path.display()
        ))
    })?;
    let manifest: PluginManifest = serde_json::from_str(&manifest_text)
        .map_err(|error| ManagerError::System(format!("解析 plugin.json 失败：{error}")))?;
    validate_manifest(&manifest, Some(&plugin_id))?;

    if let Some(zip_path) = find_local_plugin_zip(&catalog_dir, &manifest.id, &manifest.version) {
        let bytes = fs::read(&zip_path)?;
        return install_zip_bytes(user_data_path, &mut registry, &bytes, None, "local");
    }

    let dist_dir = catalog_dir.join("plugins").join(&plugin_id).join("dist");
    if !dist_dir.join("index.html").is_file() {
        return Err(ManagerError::System(format!(
            "插件 {plugin_id} 尚未构建，请先在插件仓库执行打包或构建。"
        )));
    }

    let target_dir = installed_root(user_data_path)
        .join(&manifest.id)
        .join(&manifest.version);
    if target_dir.exists() {
        fs::remove_dir_all(&target_dir)?;
    }
    let ui_dir = target_dir.join("ui");
    copy_dir_recursive(&dist_dir, &ui_dir)?;
    let bin_src = catalog_dir.join("plugins").join(&plugin_id).join("bin");
    if bin_src.is_dir() {
        copy_dir_recursive(&bin_src, &target_dir.join("bin"))?;
    }
    if let Some(clean_icon) = sanitize_zip_rel_path(manifest.icon.trim()) {
        let icon_src = catalog_dir.join("plugins").join(&plugin_id).join(&clean_icon);
        if icon_src.is_file() {
            let icon_dst = ui_dir.join(&clean_icon);
            if let Some(parent) = icon_dst.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(icon_src, icon_dst)?;
        }
    }
    fs::write(target_dir.join("plugin.json"), manifest_text)?;

    upsert_installed_plugin(&mut registry, manifest, "local");
    write_registry(user_data_path, &registry)?;
    Ok(list_response(&registry))
}

fn install_from_zip_file(user_data_path: &Path, payload: &Value) -> Result<Value, ManagerError> {
    let zip_path = payload
        .get("zipPath")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if zip_path.is_empty() {
        return Err(ManagerError::System("请选择插件 ZIP 包。".to_string()));
    }
    let bytes = fs::read(zip_path)
        .map_err(|error| ManagerError::System(format!("读取插件包失败：{error}")))?;
    let mut registry = read_registry(user_data_path);
    install_zip_bytes(user_data_path, &mut registry, &bytes, None, "zip")
}

fn start_remote_download(
    app: &AppHandle,
    user_data_path: &Path,
    payload: &Value,
) -> Result<Value, ManagerError> {
    let plugin_id = require_plugin_id(payload)?;
    let download_url = payload
        .get("downloadUrl")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let parsed = Url::parse(&download_url)
        .map_err(|_| ManagerError::System("无效的插件下载地址。".to_string()))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(ManagerError::System("无效的插件下载地址。".to_string()));
    }
    let version = payload
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let sha256 = payload
        .get("sha256")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let hinted_total = payload
        .get("totalBytes")
        .and_then(Value::as_u64)
        .unwrap_or(0);

    // 若该插件已有进行中的下载任务，直接返回当前状态而不重复启动
    let mut guard = download_manager()
        .lock()
        .map_err(|_| ManagerError::System("下载任务锁异常。".to_string()))?;
    if guard.signals.contains_key(&plugin_id) {
        if let Some(existing) = guard.states.get(&plugin_id) {
            return Ok(json!({ "download": existing }));
        }
    }
    let (tx, rx) = watch::channel(SIGNAL_RUNNING);
    guard.signals.insert(plugin_id.clone(), tx);

    let existing_part = resolve_resumable_offset(user_data_path, &plugin_id, &version, &download_url);
    let initial_state = DownloadState {
        plugin_id: plugin_id.clone(),
        version: version.clone(),
        download_url: download_url.clone(),
        sha256: sha256.clone(),
        status: "downloading".to_string(),
        downloaded_bytes: existing_part,
        total_bytes: hinted_total,
        percent: compute_percent(existing_part, hinted_total),
        resumable: existing_part > 0,
        error: String::new(),
        updated_at: now_millis(),
    };
    save_download_meta(user_data_path, &initial_state);
    publish_download_state(app, &mut guard, &initial_state);
    drop(guard);

    let app_handle = app.clone();
    let data_path = user_data_path.to_path_buf();
    tauri::async_runtime::spawn(async move {
        run_resumable_download(
            app_handle,
            data_path,
            plugin_id,
            version,
            download_url,
            sha256,
            hinted_total,
            rx,
        )
        .await;
    });

    Ok(json!({ "download": initial_state }))
}

fn resolve_resumable_offset(
    user_data_path: &Path,
    plugin_id: &str,
    version: &str,
    download_url: &str,
) -> u64 {
    let part = part_file_path(user_data_path, plugin_id);
    let Ok(file_meta) = fs::metadata(&part) else {
        return 0;
    };
    if file_meta.len() == 0 {
        return 0;
    }
    let Some(saved_meta) = read_download_meta(user_data_path, plugin_id) else {
        let _ = fs::remove_file(&part);
        return 0;
    };
    if saved_meta.download_url == download_url && saved_meta.version == version {
        file_meta.len()
    } else {
        let _ = fs::remove_file(&part);
        0
    }
}

fn resumed_content_range(header: &str, offset: u64) -> Option<u64> {
    let (range, total) = header.strip_prefix("bytes ")?.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let total: u64 = total.parse().ok()?;
    let end: u64 = end.parse().ok()?;
    (start.parse::<u64>().ok()? == offset && end >= offset && end.checked_add(1) == Some(total))
        .then_some(total)
}

#[allow(clippy::too_many_arguments)]
async fn run_resumable_download(
    app: AppHandle,
    user_data_path: PathBuf,
    plugin_id: String,
    version: String,
    download_url: String,
    sha256: String,
    hinted_total: u64,
    mut signal_rx: watch::Receiver<u8>,
) {
    let dir = downloads_root(&user_data_path);
    if let Err(error) = tokio::fs::create_dir_all(&dir).await {
        let state = DownloadState {
            plugin_id: plugin_id.clone(),
            version,
            download_url,
            sha256,
            status: "error".to_string(),
            downloaded_bytes: 0,
            total_bytes: hinted_total,
            percent: 0,
            resumable: false,
            error: format!("创建下载目录失败：{error}"),
            updated_at: now_millis(),
        };
        emit_download_state(&app, &state);
        return;
    }

    let part_path = part_file_path(&user_data_path, &plugin_id);
    let existing_len = resolve_resumable_offset(&user_data_path, &plugin_id, &version, &download_url);

    let client = match reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .user_agent("Monkey-Thief-Plugin-Host/1.0")
        .build()
    {
        Ok(c) => c,
        Err(error) => {
            let state = DownloadState {
                plugin_id: plugin_id.clone(),
                version,
                download_url,
                sha256,
                status: "error".to_string(),
                downloaded_bytes: existing_len,
                total_bytes: hinted_total,
                percent: compute_percent(existing_len, hinted_total),
                resumable: existing_len > 0,
                error: format!("创建下载客户端失败：{error}"),
                updated_at: now_millis(),
            };
            save_download_meta(&user_data_path, &state);
            emit_download_state(&app, &state);
            return;
        }
    };

    let mut req = client.get(&download_url);
    if existing_len > 0 {
        req = req.header(RANGE, format!("bytes={existing_len}-"));
    }

    let response = tokio::select! {
        biased;
        _ = signal_rx.changed() => {
            handle_download_signal(&app, &user_data_path, &plugin_id, &version, &download_url, &sha256, existing_len, hinted_total);
            return;
        }
        res = req.send() => res,
    };

    let response = match response {
        Ok(resp) => resp,
        Err(error) => {
            let state = DownloadState {
                plugin_id: plugin_id.clone(),
                version,
                download_url,
                sha256,
                status: "error".to_string(),
                downloaded_bytes: existing_len,
                total_bytes: hinted_total,
                percent: compute_percent(existing_len, hinted_total),
                resumable: existing_len > 0,
                error: format!("下载连接失败：{error}"),
                updated_at: now_millis(),
            };
            save_download_meta(&user_data_path, &state);
            emit_download_state(&app, &state);
            return;
        }
    };

    let status_code = response.status();
    let mut downloaded_bytes: u64;
    let mut total_bytes: u64 = hinted_total;
    let skip_stream: bool;
    let content_range = response
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let resume_total = resumed_content_range(content_range, existing_len);
    let complete_part = content_range.strip_prefix("bytes */")
        .and_then(|value| value.parse().ok()) == Some(existing_len);

    if let Some(full_size) = resume_total.filter(|_| {
        status_code == ReqwestStatus::PARTIAL_CONTENT && existing_len > 0
    }) {
        downloaded_bytes = existing_len;
        total_bytes = full_size;
        skip_stream = false;
    } else if status_code == ReqwestStatus::OK {
        // 服务端不支持 Range 或从头下载
        downloaded_bytes = 0;
        if let Some(cl) = response.content_length() {
            total_bytes = cl;
        }
        skip_stream = false;
    } else if status_code == ReqwestStatus::RANGE_NOT_SATISFIABLE && existing_len > 0 && complete_part {
        // 服务端确认断点文件字节数与完整包一致。
        downloaded_bytes = existing_len;
        total_bytes = existing_len;
        skip_stream = true;
    } else {
        let invalid_range = matches!(
            status_code,
            ReqwestStatus::PARTIAL_CONTENT | ReqwestStatus::RANGE_NOT_SATISFIABLE
        );
        let offset = if invalid_range {
            remove_download_files(&user_data_path, &plugin_id);
            0
        } else {
            existing_len
        };
        let state = DownloadState {
            plugin_id: plugin_id.clone(),
            version,
            download_url,
            sha256,
            status: "error".to_string(),
            downloaded_bytes: offset,
            total_bytes: hinted_total,
            percent: compute_percent(offset, hinted_total),
            resumable: offset > 0,
            error: if invalid_range {
                "服务端返回的下载范围与断点不一致，请重新下载。".to_string()
            } else {
                format!("下载插件包失败，服务返回 {status_code}。")
            },
            updated_at: now_millis(),
        };
        save_download_meta(&user_data_path, &state);
        emit_download_state(&app, &state);
        return;
    }

    if total_bytes > MAX_PLUGIN_ZIP_BYTES as u64 {
        remove_download_files(&user_data_path, &plugin_id);
        let state = DownloadState {
            plugin_id: plugin_id.clone(),
            version,
            download_url,
            sha256,
            status: "error".to_string(),
            downloaded_bytes: 0,
            total_bytes,
            percent: 0,
            resumable: false,
            error: "插件包体积超出限制（64 MB）。".to_string(),
            updated_at: now_millis(),
        };
        emit_download_state(&app, &state);
        return;
    }

    if !skip_stream {
        let mut open_opts = tokio::fs::OpenOptions::new();
        open_opts.create(true).write(true);
        if downloaded_bytes > 0 {
            open_opts.append(true);
        } else {
            open_opts.truncate(true);
        }

        let mut file = match open_opts.open(&part_path).await {
            Ok(f) => f,
            Err(error) => {
                let state = DownloadState {
                    plugin_id: plugin_id.clone(),
                    version,
                    download_url,
                    sha256,
                    status: "error".to_string(),
                    downloaded_bytes,
                    total_bytes,
                    percent: compute_percent(downloaded_bytes, total_bytes),
                    resumable: downloaded_bytes > 0,
                    error: format!("打开临时下载文件失败：{error}"),
                    updated_at: now_millis(),
                };
                save_download_meta(&user_data_path, &state);
                emit_download_state(&app, &state);
                return;
            }
        };

        let mut stream = response.bytes_stream();
        let mut last_emit = Instant::now() - Duration::from_secs(1);

        loop {
            let next_chunk = tokio::select! {
                biased;
                _ = signal_rx.changed() => {
                    let _ = file.flush().await;
                    drop(file);
                    handle_download_signal(&app, &user_data_path, &plugin_id, &version, &download_url, &sha256, downloaded_bytes, total_bytes);
                    return;
                }
                chunk = stream.next() => chunk,
            };

            match next_chunk {
                Some(Ok(chunk)) => {
                    downloaded_bytes = downloaded_bytes.saturating_add(chunk.len() as u64);
                    if downloaded_bytes > MAX_PLUGIN_ZIP_BYTES as u64 {
                        drop(file);
                        remove_download_files(&user_data_path, &plugin_id);
                        let state = DownloadState {
                            plugin_id: plugin_id.clone(),
                            version,
                            download_url,
                            sha256,
                            status: "error".to_string(),
                            downloaded_bytes: 0,
                            total_bytes,
                            percent: 0,
                            resumable: false,
                            error: "插件包体积超出限制（64 MB）。".to_string(),
                            updated_at: now_millis(),
                        };
                        emit_download_state(&app, &state);
                        return;
                    }
                    if let Err(error) = file.write_all(&chunk).await {
                        let _ = file.flush().await;
                        let state = DownloadState {
                            plugin_id: plugin_id.clone(),
                            version,
                            download_url,
                            sha256,
                            status: "error".to_string(),
                            downloaded_bytes,
                            total_bytes,
                            percent: compute_percent(downloaded_bytes, total_bytes),
                            resumable: downloaded_bytes > 0,
                            error: format!("写入下载数据失败：{error}"),
                            updated_at: now_millis(),
                        };
                        save_download_meta(&user_data_path, &state);
                        emit_download_state(&app, &state);
                        return;
                    }
                    if last_emit.elapsed() >= Duration::from_millis(90) {
                        last_emit = Instant::now();
                        let state = DownloadState {
                            plugin_id: plugin_id.clone(),
                            version: version.clone(),
                            download_url: download_url.clone(),
                            sha256: sha256.clone(),
                            status: "downloading".to_string(),
                            downloaded_bytes,
                            total_bytes,
                            percent: compute_percent(downloaded_bytes, total_bytes),
                            resumable: true,
                            error: String::new(),
                            updated_at: now_millis(),
                        };
                        emit_download_state(&app, &state);
                    }
                }
                Some(Err(error)) => {
                    let _ = file.flush().await;
                    let state = DownloadState {
                        plugin_id: plugin_id.clone(),
                        version,
                        download_url,
                        sha256,
                        status: "error".to_string(),
                        downloaded_bytes,
                        total_bytes,
                        percent: compute_percent(downloaded_bytes, total_bytes),
                        resumable: downloaded_bytes > 0,
                        error: format!("下载中断：{error}"),
                        updated_at: now_millis(),
                    };
                    save_download_meta(&user_data_path, &state);
                    emit_download_state(&app, &state);
                    return;
                }
                None => {
                    let _ = file.flush().await;
                    break;
                }
            }
        }
    }

    // 校验与解压安装
    let final_total = total_bytes.max(downloaded_bytes);
    let verifying_state = DownloadState {
        plugin_id: plugin_id.clone(),
        version: version.clone(),
        download_url: download_url.clone(),
        sha256: sha256.clone(),
        status: "verifying".to_string(),
        downloaded_bytes,
        total_bytes: final_total,
        percent: 100,
        resumable: false,
        error: String::new(),
        updated_at: now_millis(),
    };
    {
        let Ok(mut guard) = download_manager().lock() else {
            return;
        };
        if *signal_rx.borrow() != SIGNAL_RUNNING {
            drop(guard);
            handle_download_signal(&app, &user_data_path, &plugin_id, &version, &download_url, &sha256, downloaded_bytes, total_bytes);
            return;
        }
        publish_download_state(&app, &mut guard, &verifying_state);
    }

    let bytes = match tokio::fs::read(&part_path).await {
        Ok(b) => b,
        Err(error) => {
            remove_download_files(&user_data_path, &plugin_id);
            let state = DownloadState {
                plugin_id: plugin_id.clone(),
                version,
                download_url,
                sha256,
                status: "error".to_string(),
                downloaded_bytes: 0,
                total_bytes: final_total,
                percent: 0,
                resumable: false,
                error: format!("读取已下载插件包失败：{error}"),
                updated_at: now_millis(),
            };
            emit_download_state(&app, &state);
            return;
        }
    };

    let installing_state = DownloadState {
        status: "installing".to_string(),
        ..verifying_state.clone()
    };
    emit_download_state(&app, &installing_state);

    let expected_sha = (!sha256.is_empty()).then_some(sha256.as_str());
    super::plugin_sidecar::stop(&plugin_id).await;
    let _guard = lock_registry();
    let mut registry = read_registry(&user_data_path);
    match install_zip_bytes(
        &user_data_path,
        &mut registry,
        &bytes,
        expected_sha,
        "remote",
    ) {
        Ok(updated_list) => {
            remove_download_files(&user_data_path, &plugin_id);
            let done_state = DownloadState {
                status: "completed".to_string(),
                updated_at: now_millis(),
                ..installing_state
            };
            emit_download_state(&app, &done_state);
            let _ = app.emit("plugins:changed", &updated_list);
        }
        Err(error) => {
            // 校验或解压失败说明包损坏，清理断点文件避免下次继续复用坏包
            remove_download_files(&user_data_path, &plugin_id);
            let err_state = DownloadState {
                plugin_id: plugin_id.clone(),
                version,
                download_url,
                sha256,
                status: "error".to_string(),
                downloaded_bytes: 0,
                total_bytes: final_total,
                percent: 0,
                resumable: false,
                error: error.to_string(),
                updated_at: now_millis(),
            };
            emit_download_state(&app, &err_state);
        }
    }

}

#[allow(clippy::too_many_arguments)]
fn handle_download_signal(
    app: &AppHandle,
    user_data_path: &Path,
    plugin_id: &str,
    version: &str,
    download_url: &str,
    sha256: &str,
    downloaded_bytes: u64,
    total_bytes: u64,
) {
    let Ok(mut guard) = download_manager().lock() else {
        return;
    };
    let Some(signal) = guard.signals.get(plugin_id).map(|tx| *tx.borrow()) else {
        return;
    };
    if signal == SIGNAL_CANCEL {
        remove_download_files(user_data_path, plugin_id);
        let state = DownloadState {
            plugin_id: plugin_id.to_string(),
            version: version.to_string(),
            download_url: download_url.to_string(),
            sha256: sha256.to_string(),
            status: "cancelled".to_string(),
            downloaded_bytes: 0,
            total_bytes,
            percent: 0,
            resumable: false,
            error: String::new(),
            updated_at: now_millis(),
        };
        publish_download_state(app, &mut guard, &state);
    } else {
        let state = DownloadState {
            plugin_id: plugin_id.to_string(),
            version: version.to_string(),
            download_url: download_url.to_string(),
            sha256: sha256.to_string(),
            status: "paused".to_string(),
            downloaded_bytes,
            total_bytes,
            percent: compute_percent(downloaded_bytes, total_bytes),
            resumable: downloaded_bytes > 0,
            error: String::new(),
            updated_at: now_millis(),
        };
        save_download_meta(user_data_path, &state);
        publish_download_state(app, &mut guard, &state);
    }
}

fn control_remote_download(
    app: &AppHandle,
    user_data_path: &Path,
    payload: &Value,
    signal: u8,
) -> Result<Value, ManagerError> {
    let plugin_id = require_plugin_id(payload)?;
    let mut guard = download_manager()
        .lock()
        .map_err(|_| ManagerError::System("下载任务锁异常。".to_string()))?;
    if let Some(tx) = guard.signals.get(&plugin_id) {
        let mut state = guard.states[&plugin_id].clone();
        if matches!(state.status.as_str(), "verifying" | "installing") {
            return Err(ManagerError::System("插件包已开始校验或安装。".to_string()));
        }
        if state.status == "downloading" || (state.status == "pausing" && signal == SIGNAL_CANCEL) {
            tx.send(signal)
                .map_err(|_| ManagerError::System("下载任务已结束。".to_string()))?;
            state.status = if signal == SIGNAL_CANCEL { "cancelling" } else { "pausing" }.to_string();
            state.updated_at = now_millis();
            publish_download_state(app, &mut guard, &state);
        }
        return Ok(json!({ "ok": true, "pluginId": plugin_id, "download": state }));
    }
    if signal == SIGNAL_CANCEL {
        remove_download_files(user_data_path, &plugin_id);
        let state = DownloadState {
            plugin_id: plugin_id.clone(),
            version: String::new(),
            download_url: String::new(),
            sha256: String::new(),
            status: "cancelled".to_string(),
            downloaded_bytes: 0,
            total_bytes: 0,
            percent: 0,
            resumable: false,
            error: String::new(),
            updated_at: now_millis(),
        };
        publish_download_state(app, &mut guard, &state);
        return Ok(json!({ "ok": true, "pluginId": plugin_id, "download": state }));
    }

    Ok(json!({ "ok": true, "pluginId": plugin_id, "download": guard.states.get(&plugin_id) }))
}

fn install_zip_bytes(
    user_data_path: &Path,
    registry: &mut PluginRegistry,
    bytes: &[u8],
    expected_sha256: Option<&str>,
    source: &str,
) -> Result<Value, ManagerError> {
    if bytes.len() > MAX_PLUGIN_ZIP_BYTES {
        return Err(ManagerError::System("插件包体积超出限制（64 MB）。".to_string()));
    }
    if let Some(expected) = expected_sha256 {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let actual = format!("{:x}", hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(ManagerError::System(format!(
                "插件包 SHA-256 校验失败（期望 {expected}，实际 {actual}）。"
            )));
        }
    }

    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| ManagerError::System(format!("插件包不是有效的 ZIP：{error}")))?;

    let manifest: PluginManifest = {
        let mut manifest_entry = archive.by_name("plugin.json").map_err(|_| {
            ManagerError::System("插件包缺少根目录 plugin.json。".to_string())
        })?;
        let mut text = String::new();
        manifest_entry.read_to_string(&mut text)?;
        serde_json::from_str(&text)
            .map_err(|error| ManagerError::System(format!("解析 plugin.json 失败：{error}")))?
    };
    validate_manifest(&manifest, None)?;

    let target_dir = installed_root(user_data_path)
        .join(&manifest.id)
        .join(&manifest.version);
    if target_dir.exists() {
        fs::remove_dir_all(&target_dir)?;
    }
    fs::create_dir_all(&target_dir)?;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| ManagerError::System(format!("解压插件条目失败：{error}")))?;
        let Some(rel_path) = sanitize_zip_rel_path(entry.name()) else {
            return Err(ManagerError::System(format!(
                "插件包包含非法路径：{}",
                entry.name()
            )));
        };
        let out_path = target_dir.join(&rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out_file = fs::File::create(&out_path)?;
            std::io::copy(&mut entry, &mut out_file)?;
        }
    }

    if !target_dir.join("ui").join("index.html").is_file() {
        let _ = fs::remove_dir_all(&target_dir);
        return Err(ManagerError::System(
            "插件包缺少 ui/index.html 入口文件。".to_string(),
        ));
    }

    upsert_installed_plugin(registry, manifest, source);
    write_registry(user_data_path, registry)?;
    Ok(list_response(registry))
}

fn validate_manifest(
    manifest: &PluginManifest,
    expected_id: Option<&str>,
) -> Result<(), ManagerError> {
    if !is_valid_plugin_id(&manifest.id) {
        return Err(ManagerError::System("插件清单 ID 无效。".to_string()));
    }
    if let Some(expected) = expected_id {
        if manifest.id != expected {
            return Err(ManagerError::System(format!(
                "插件清单 ID（{}）与预期（{expected}）不一致。",
                manifest.id
            )));
        }
    }
    if !is_valid_version(&manifest.version) {
        return Err(ManagerError::System("插件版本号格式无效。".to_string()));
    }
    if manifest.api_version != SUPPORTED_API_VERSION {
        return Err(ManagerError::System(format!(
            "当前宿主仅支持 apiVersion = {SUPPORTED_API_VERSION}，插件要求 {}。",
            manifest.api_version
        )));
    }
    Ok(())
}

fn upsert_installed_plugin(
    registry: &mut PluginRegistry,
    manifest: PluginManifest,
    source: &str,
) {
    let existing = registry.installed.iter().find(|p| p.id == manifest.id);
    let enabled = existing.map(|p| p.enabled).unwrap_or(true);
    let dev_url = existing.map(|p| p.dev_url.clone()).unwrap_or_default();
    let record = InstalledPlugin {
        id: manifest.id.clone(),
        name: manifest.name,
        description: manifest.description,
        version: manifest.version,
        icon: manifest.icon,
        theme: manifest.theme,
        api_version: manifest.api_version,
        min_app_version: manifest.min_app_version,
        permissions: manifest.permissions,
        backend: manifest.backend,
        backup: manifest.backup,
        enabled,
        source: source.to_string(),
        dev_url,
        installed_at: now_millis(),
    };
    registry.installed.retain(|p| p.id != manifest.id);
    registry.installed.push(record);
    registry.installed.sort_by(|a, b| a.id.cmp(&b.id));
}

fn sanitize_zip_rel_path(raw: &str) -> Option<PathBuf> {
    let path = Path::new(raw);
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if clean.as_os_str().is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), ManagerError> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else if file_type.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

// 为自定义协议 mt-plugin 提供已安装插件的静态资源只读托管
pub fn handle_protocol(
    user_data_path: &Path,
    request: tauri::http::Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let raw_path = request.uri().path().trim_start_matches('/');
    let mut segments = raw_path.splitn(2, '/');
    let plugin_id = segments.next().unwrap_or("").trim();
    let rel = segments.next().unwrap_or("").trim();
    let rel = if rel.is_empty() { "index.html" } else { rel };

    if !is_valid_plugin_id(plugin_id) {
        return text_response(StatusCode::BAD_REQUEST, "invalid plugin id");
    }

    let registry = {
        let _guard = lock_registry();
        read_registry(user_data_path)
    };
    let Some(plugin) = registry.installed.iter().find(|p| p.id == plugin_id) else {
        return text_response(StatusCode::NOT_FOUND, "plugin not installed");
    };

    let Some(clean_rel) = sanitize_zip_rel_path(rel) else {
        return text_response(StatusCode::BAD_REQUEST, "invalid asset path");
    };

    let ui_root = installed_root(user_data_path)
        .join(&plugin.id)
        .join(&plugin.version)
        .join("ui");
    let asset_path = ui_root.join(&clean_rel);

    let (Ok(canon_root), Ok(canon_asset)) =
        (fs::canonicalize(&ui_root), fs::canonicalize(&asset_path))
    else {
        return text_response(StatusCode::NOT_FOUND, "asset not found");
    };
    if !canon_asset.starts_with(&canon_root) || !canon_asset.is_file() {
        return text_response(StatusCode::FORBIDDEN, "forbidden");
    }

    match fs::read(&canon_asset) {
        Ok(bytes) => {
            let mime = mime_guess::from_path(&canon_asset)
                .first_or_octet_stream()
                .essence_str()
                .to_string();
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime)
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .header(header::CACHE_CONTROL, "no-cache")
                .body(bytes)
                .unwrap_or_else(|_| {
                    text_response(StatusCode::INTERNAL_SERVER_ERROR, "response error")
                })
        }
        Err(_) => text_response(StatusCode::INTERNAL_SERVER_ERROR, "read asset failed"),
    }
}

fn text_response(status: StatusCode, body: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(body.as_bytes().to_vec())
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

#[cfg(test)]
mod backup_tests {
    use super::{CatalogFile, CatalogPluginItem, InstalledPlugin, PluginManifest};
    use serde_json::json;

    #[test]
    fn backup_capability_defaults_off_for_existing_plugin_manifests() {
        let manifest: PluginManifest = serde_json::from_value(json!({
            "id": "legacy-plugin",
            "name": "旧插件",
            "version": "1.0.0",
            "apiVersion": 1
        })).unwrap();
        assert!(!manifest.backup);

        let installed: InstalledPlugin = serde_json::from_value(json!({
            "id": "legacy-plugin",
            "name": "旧插件",
            "description": "",
            "version": "1.0.0",
            "apiVersion": 1
        })).unwrap();
        assert!(!installed.backup);
    }

    #[test]
    fn catalog_changelog_is_parsed_and_optional() {
        let catalog: CatalogFile = serde_json::from_value(json!({
            "repository": "monkey-thief-plugin-catalog",
            "plugins": [
                {"id": "simo", "name": "SIMO", "version": "0.1.0", "apiVersion": 1,
                 "changelog": "- 迁入 SIMO 独立插件\n- 接入统一备份协议"},
                {"id": "legacy", "name": "旧条目", "version": "1.0.0", "apiVersion": 1}
            ]
        })).unwrap();
        assert_eq!(catalog.plugins.len(), 2);
        assert!(catalog.plugins[0].changelog.contains("统一备份协议"));
        assert_eq!(catalog.plugins[1].changelog, "");

        let item: CatalogPluginItem = serde_json::from_value(json!({
            "id": "simo", "name": "SIMO", "version": "0.1.0", "apiVersion": 1
        })).unwrap();
        assert_eq!(item.changelog, "");
    }
}
