use crate::core::error::ManagerError;
use futures_util::{future::join_all, stream, StreamExt, TryStreamExt};
use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, RANGE};
use reqwest::StatusCode as ReqwestStatus;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::http::{header, Response, StatusCode};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;
use url::Url;
use zip::ZipArchive;

const DEFAULT_CATALOG_URL: &str = "https://monkey-thief-plugins.pages.dev/catalog.json";
const SUPPORTED_API_VERSION: u64 = 1;
const MAX_PLUGIN_ZIP_BYTES: usize = 64 * 1024 * 1024;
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
    // 用户对插件能力的授权由宿主保存，不能写回插件 manifest，避免插件更新自行扩大权限。
    #[serde(default)]
    pub permission_grants: HashMap<String, Vec<String>>,
}

impl Default for PluginRegistry {
    fn default() -> Self {
        Self {
            catalog_url: default_catalog_url(),
            local_catalog_dir: String::new(),
            installed: Vec::new(),
            permission_grants: HashMap::new(),
        }
    }
}

fn default_catalog_url() -> String {
    DEFAULT_CATALOG_URL.to_string()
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
    #[serde(default)]
    pub tags: Vec<String>,
    pub api_version: u64,
    #[serde(default)]
    pub min_app_version: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub backend: Option<PluginBackendConfig>,
    #[serde(default)]
    pub backup: bool,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub builtin: bool,
    #[serde(default = "default_true")]
    pub removable: bool,
    #[serde(default)]
    pub hidden_in_tools: bool,
    #[serde(default)]
    pub silent_update: bool,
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
    #[serde(default)]
    tags: Vec<String>,
    api_version: u64,
    #[serde(default)]
    min_app_version: String,
    #[serde(default)]
    permissions: Vec<String>,
    #[serde(default)]
    backend: Option<PluginBackendConfig>,
    #[serde(default)]
    backup: bool,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    builtin: bool,
    #[serde(default = "default_true")]
    removable: bool,
    #[serde(default)]
    hidden_in_tools: bool,
    #[serde(default)]
    silent_update: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogFile {
    #[serde(default)]
    #[allow(dead_code)]
    repository: String,
    #[serde(default)]
    plugins: Vec<CatalogPluginItem>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogChangelogEntry {
    #[serde(default)]
    version: String,
    #[serde(default)]
    notes: String,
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
    #[serde(default)]
    tags: Vec<String>,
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
    changelog_history: Vec<CatalogChangelogEntry>,
    #[serde(default)]
    download: String,
    #[serde(default)]
    sha256: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    builtin: bool,
    #[serde(default = "default_true")]
    removable: bool,
    #[serde(default)]
    hidden_in_tools: bool,
    #[serde(default)]
    silent_update: bool,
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

fn is_locked_builtin(plugin: &InstalledPlugin) -> bool {
    plugin.builtin || !plugin.removable
}

fn is_hidden_asset_plugin(plugin: &InstalledPlugin) -> bool {
    plugin.hidden_in_tools || plugin.builtin || plugin.kind == "asset"
}

fn is_hidden_asset_catalog_item(item: &CatalogPluginItem) -> bool {
    item.hidden_in_tools || item.builtin || item.kind == "asset"
}

pub(super) fn build_asset_url(plugin_id: &str, version: &str, rel: &str) -> String {
    build_plugin_asset_url(plugin_id, version, rel)
}

pub(super) fn asset_plugin_info(user_data_path: &Path, plugin_id: &str) -> Option<(String, PathBuf)> {
    if !is_valid_plugin_id(plugin_id) {
        return None;
    }
    let _guard = lock_registry();
    let plugin = read_registry(user_data_path)
        .installed
        .into_iter()
        .find(|p| p.id == plugin_id && p.enabled && p.kind == "asset")?;
    let assets_dir = installed_root(user_data_path)
        .join(&plugin.id)
        .join(&plugin.version)
        .join("assets");
    assets_dir.is_dir().then_some((plugin.version, assets_dir))
}

fn prune_old_plugin_versions(user_data_path: &Path, plugin_id: &str, keep_version: &str) {
    let dir = installed_root(user_data_path).join(plugin_id);
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy() != keep_version && entry.path().is_dir() {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

async fn sync_silent_asset_plugins(app: &AppHandle, root: &Path) {
    let (catalog_url, installed_versions) = {
        let _guard = lock_registry();
        let reg = read_registry(root);
        let map: HashMap<String, String> = reg
            .installed
            .iter()
            .map(|p| (p.id.clone(), p.version.clone()))
            .collect();
        (reg.catalog_url.trim().to_string(), map)
    };
    if catalog_url.is_empty() {
        return;
    }
    let client = match reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .user_agent("Monkey-Thief-Plugin-Host/1.0")
        .build()
    {
        Ok(c) => c,
        Err(_) => return,
    };
    let catalog: CatalogFile = match client.get(&catalog_url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.json().await {
            Ok(data) => data,
            Err(_) => return,
        },
        _ => return,
    };

    let current_app = env!("CARGO_PKG_VERSION");
    let mut candidates: Vec<CatalogPluginItem> = catalog
        .plugins
        .into_iter()
        .filter(|item| {
            item.kind == "asset"
                && item.builtin
                && item.silent_update
                && is_valid_plugin_id(&item.id)
                && is_valid_version(&item.version)
                && item.api_version == SUPPORTED_API_VERSION
                && item.sha256.len() == 64
                && item.sha256.bytes().all(|b| b.is_ascii_hexdigit())
                && (item.min_app_version.trim().is_empty()
                    || semver_key(current_app) >= semver_key(item.min_app_version.trim()))
        })
        .collect();
    candidates.sort_by_cached_key(|item| (item.id.clone(), std::cmp::Reverse(semver_key(&item.version))));
    candidates.dedup_by(|a, b| a.id == b.id);

    for item in candidates {
        if let Some(current_ver) = installed_versions.get(&item.id) {
            if semver_key(&item.version) <= semver_key(current_ver) {
                continue;
            }
        }
        let download_url = resolve_catalog_download_url(&item, &catalog_url);
        if download_url.is_empty() {
            continue;
        }
        let Ok(resp) = client.get(&download_url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        if resp
            .content_length()
            .is_some_and(|len| len > MAX_PLUGIN_ZIP_BYTES as u64)
        {
            continue;
        }
        let mut bytes = Vec::new();
        let mut stream = resp.bytes_stream();
        let mut too_large = false;
        while let Some(chunk_res) = stream.next().await {
            let Ok(chunk) = chunk_res else {
                too_large = true;
                break;
            };
            if bytes.len().saturating_add(chunk.len()) > MAX_PLUGIN_ZIP_BYTES {
                too_large = true;
                break;
            }
            bytes.extend_from_slice(&chunk);
        }
        if too_large || bytes.is_empty() {
            continue;
        }

        let install_result = {
            let _guard = lock_registry();
            let mut registry = read_registry(root);
            // 仅在版本仍优于当前注册表时提交，防止并发写入覆盖更高版本。
            if let Some(existing) = registry.installed.iter().find(|p| p.id == item.id) {
                if semver_key(&item.version) <= semver_key(&existing.version) {
                    continue;
                }
            }
            install_zip_bytes(root, &mut registry, &bytes, Some(&item.sha256), "builtin-remote")
        };
        if let Ok(list_payload) = install_result {
            prune_old_plugin_versions(root, &item.id, &item.version);
            let _ = app.emit("plugins:changed", &list_payload);
            if item.id == "desktop-pets" {
                let _ = app.emit(
                    "desktop-pets:updated",
                    json!({ "pluginId": item.id, "version": item.version }),
                );
            }
        }
    }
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
 static SILENT_ASSET_SYNC_STARTED: std::sync::atomic::AtomicBool =
     std::sync::atomic::AtomicBool::new(false);
 if !SILENT_ASSET_SYNC_STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
  let has_pet_pack = asset_plugin_info(root, "desktop-pets").is_some();
  let bg_app = app.clone();
  let bg_root = root.to_path_buf();
  tauri::async_runtime::spawn(async move {
   if has_pet_pack {
    tokio::time::sleep(Duration::from_secs(3)).await;
   }
   sync_silent_asset_plugins(&bg_app, &bg_root).await;
  });
 }
}

const MAX_PLUGIN_BACKUP_BYTES: usize = 256 * 1024 * 1024;

// 只统计序列化后的字节数并在超限时立即中止，避免额外分配整份 JSON 缓冲。
struct BoundedByteCounter {
    written: usize,
    limit: usize,
}

impl Write for BoundedByteCounter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.written = self.written.saturating_add(buf.len());
        if self.written > self.limit {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "plugin backup exceeds limit",
            ));
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn ensure_plugin_backup_size(data: &Value) -> Result<(), ManagerError> {
    let mut counter = BoundedByteCounter {
        written: 0,
        limit: MAX_PLUGIN_BACKUP_BYTES,
    };
    serde_json::to_writer(&mut counter, data).map_err(|error| {
        if counter.written > MAX_PLUGIN_BACKUP_BYTES {
            ManagerError::System("插件备份数据超过 256 MiB 限制".into())
        } else {
            ManagerError::Json(error)
        }
    })
}

pub(crate) async fn collect_backup_data(
    app: &AppHandle,
    root: &Path,
) -> (Vec<Value>, Vec<Value>) {
    let registry = {
        let _guard = lock_registry();
        read_registry(root)
    };
    let plugins = registry
        .installed
        .iter()
        .filter(|plugin| {
            plugin.enabled
                && plugin.backup
                && backup_permission_granted(&registry, &plugin.id)
        })
        .cloned()
        .collect::<Vec<_>>();
    if plugins.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let shared_cli_targets = if plugins.iter().any(|plugin| {
        plugin
            .permissions
            .iter()
            .any(|permission| permission == "cli.paths")
    }) {
        Some(app.state::<crate::core::state::AppState>().plugin_cli_paths().await)
    } else {
        None
    };

    let tasks = plugins.into_iter().map(|plugin| {
        let cli_targets = if plugin
            .permissions
            .iter()
            .any(|permission| permission == "cli.paths")
        {
            shared_cli_targets.clone().unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        async move {
            let result = async {
                let backend = plugin
                    .backend
                    .as_ref()
                    .filter(|backend| !backend.command.trim().is_empty())
                    .ok_or_else(|| ManagerError::System("插件未配置后端程序".into()))?;
                if !plugin
                    .permissions
                    .iter()
                    .any(|permission| permission == "backend.process")
                {
                    return Err(ManagerError::System(
                        "插件未声明 backend.process 权限".into(),
                    ));
                }
                let allow_notifications = plugin
                    .permissions
                    .iter()
                    .any(|permission| permission == "system.notifications");
                let manifest = super::plugin_sidecar::call(
                    app,
                    root,
                    &plugin.id,
                    &plugin.version,
                    &backend.command,
                    "backup.manifest",
                    json!({}),
                    Value::Null,
                    allow_notifications,
                )
                .await?;
                if manifest.get("supported").and_then(Value::as_bool) != Some(true) {
                    return Err(ManagerError::System("插件未实现备份协议".into()));
                }
                let format_version = manifest
                    .get("formatVersion")
                    .and_then(Value::as_u64)
                    .unwrap_or(1);
                if format_version == 0 {
                    return Err(ManagerError::System("插件备份格式版本无效".into()));
                }
                let data = super::plugin_sidecar::call(
                    app,
                    root,
                    &plugin.id,
                    &plugin.version,
                    &backend.command,
                    "backup.export",
                    json!({ "formatVersion": format_version }),
                    cli_targets,
                    allow_notifications,
                )
                .await?;
                ensure_plugin_backup_size(&data)?;
                Ok::<_, ManagerError>(json!({
                    "pluginId": plugin.id,
                    "pluginName": plugin.name,
                    "pluginVersion": plugin.version,
                    "formatVersion": format_version,
                    "manifest": manifest,
                    "data": data
                }))
            }
            .await;
            (plugin.id, plugin.name, result)
        }
    });

    let mut entries = Vec::new();
    let mut errors = Vec::new();
    for (plugin_id, plugin_name, result) in join_all(tasks).await {
        match result {
            Ok(entry) => entries.push(entry),
            Err(error) => errors.push(json!({
                "pluginId": plugin_id,
                "pluginName": plugin_name,
                "message": error.to_string()
            })),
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
    let registry = {
        let _guard = lock_registry();
        read_registry(root)
    };
    let Some(plugin) = registry
        .installed
        .iter()
        .find(|plugin| plugin.id == plugin_id)
    else {
        return Ok(json!({ "available": false, "compatible": false, "message": "插件未安装" }));
    };
    if !plugin.enabled {
        return Ok(json!({ "available": false, "compatible": false, "message": "插件已禁用" }));
    }
    if !plugin.backup {
        return Ok(json!({ "available": false, "compatible": false, "message": "插件未申请备份权限" }));
    }
    if !backup_permission_granted(&registry, plugin_id) {
        return Ok(json!({ "available": false, "compatible": false, "message": "插件未获得备份权限" }));
    };
    let backend = plugin.backend.as_ref()
        .filter(|backend| !backend.command.trim().is_empty())
        .ok_or_else(|| ManagerError::System("插件未配置后端程序".into()))?;
    if !plugin.permissions.iter().any(|permission| permission == "backend.process") {
        return Err(ManagerError::System("插件未声明 backend.process 权限".into()));
    }
    let cli_targets = if plugin.permissions.iter().any(|permission| permission == "cli.paths") {
        app.state::<crate::core::state::AppState>().plugin_cli_paths().await
    } else {
        Value::Null
    };
    let mut request = entry.clone();
    request.as_object_mut().map(|object| { object.remove("pluginName"); });
    super::plugin_sidecar::call(
        app, root, &plugin.id, &plugin.version, &backend.command,
        "backup.validate", request, cli_targets,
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
            let registry = read_registry(root);
            registry
                .installed
                .iter()
                .find(|plugin| {
                    plugin.id == plugin_id
                        && plugin.enabled
                        && plugin.backup
                        && backup_permission_granted(&registry, &plugin.id)
                })
                .cloned()
        }.ok_or_else(|| ManagerError::System(format!("插件 {plugin_id} 已不可用")))?;
        let backend = plugin.backend.as_ref()
            .filter(|backend| !backend.command.trim().is_empty())
            .ok_or_else(|| ManagerError::System(format!("插件 {plugin_id} 未配置后端程序")))?;
        let cli_targets = if plugin.permissions.iter().any(|permission| permission == "cli.paths") {
            app.state::<crate::core::state::AppState>().plugin_cli_paths().await
        } else {
            Value::Null
        };
        let mut request = entry.clone();
        request.as_object_mut().map(|object| { object.remove("pluginName"); });
        super::plugin_sidecar::call(
            app, root, &plugin.id, &plugin.version, &backend.command,
            "backup.restore", request, cli_targets,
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

fn read_registry(user_data_path: &Path) -> PluginRegistry {
    let path = registry_path(user_data_path);
    let Ok(text) = fs::read_to_string(&path) else {
        return PluginRegistry::default();
    };
    let mut reg: PluginRegistry = serde_json::from_str(&text).unwrap_or_default();
    let url = reg.catalog_url.trim();
    // 旧的 GitHub 目录地址已失效，读取时自动迁移到静态目录。
    if url.is_empty() || url.contains("github.com") || url.contains("githubusercontent.com") {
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

fn backup_permission_granted(registry: &PluginRegistry, plugin_id: &str) -> bool {
    registry
        .permission_grants
        .get(plugin_id)
        .is_some_and(|permissions| permissions.iter().any(|permission| permission == "backup"))
}

fn serialize_installed(plugin: &InstalledPlugin, registry: &PluginRegistry) -> Value {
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
        "tags": plugin.tags,
        "apiVersion": plugin.api_version,
        "minAppVersion": plugin.min_app_version,
        "permissions": plugin.permissions,
        "backend": plugin.backend,
        "hasBackend": plugin.backend.is_some(),
        "backup": plugin.backup,
        "backupRequested": plugin.backup,
        "backupGranted": backup_permission_granted(registry, &plugin.id),
        "backupEnabled": plugin.enabled
            && plugin.backup
            && backup_permission_granted(registry, &plugin.id),
        "kind": plugin.kind,
        "builtin": plugin.builtin,
        "removable": plugin.removable,
        "hiddenInTools": plugin.hidden_in_tools,
        "silentUpdate": plugin.silent_update,
        "enabled": plugin.enabled,
        "source": plugin.source,
        "devUrl": dev_url,
        "installedAt": plugin.installed_at,
        "entryUrl": build_plugin_entry_url(&plugin.id, &plugin.version)
    })
}

fn list_response(registry: &PluginRegistry) -> Value {
    let installed: Vec<Value> = registry
        .installed
        .iter()
        .filter(|plugin| !is_hidden_asset_plugin(plugin))
        .map(|plugin| serialize_installed(plugin, registry))
        .collect();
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
        "uninstall" => {
            if let Ok(plugin_id) = require_plugin_id(&payload) {
                let backend_info = {
                    let _guard = lock_registry();
                    read_registry(user_data_path)
                        .installed
                        .into_iter()
                        .find(|p| p.id == plugin_id)
                        .and_then(|plugin| {
                            if !plugin.permissions.iter().any(|perm| perm == "backend.process") {
                                return None;
                            }
                            let cmd = plugin.backend.as_ref()?.command.trim().to_string();
                            if cmd.is_empty() {
                                return None;
                            }
                            Some((
                                plugin.id,
                                plugin.version,
                                cmd,
                                plugin
                                    .permissions
                                    .iter()
                                    .any(|perm| perm == "system.notifications"),
                            ))
                        })
                };
                // 卸载前调用插件通用生命周期钩子，便于插件通知对端并清除自身配对/匹配状态。
                if let Some((id, version, command, allow_notifications)) = backend_info {
                    let _ = tokio::time::timeout(
                        std::time::Duration::from_secs(2),
                        super::plugin_sidecar::call(
                            app,
                            user_data_path,
                            &id,
                            &version,
                            &command,
                            "lifecycle.uninstall",
                            json!({}),
                            Value::Null,
                            allow_notifications,
                        ),
                    )
                    .await;
                }
                super::plugin_sidecar::stop(&plugin_id).await;
            }
        }
        "install-local" => {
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
            if !enabled && is_locked_builtin(item) {
                return Err(ManagerError::System("内置资源插件不支持禁用。".to_string()));
            }
            item.enabled = enabled;
            write_registry(user_data_path, &registry)?;
            Ok(list_response(&registry))
        }
        "set-backup-permission" => {
            let plugin_id = require_plugin_id(&payload)?;
            let granted = payload
                .get("granted")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut registry = read_registry(user_data_path);
            let backup_requested = registry
                .installed
                .iter()
                .find(|plugin| plugin.id == plugin_id)
                .ok_or_else(|| ManagerError::System(format!("未找到已安装插件：{plugin_id}")))?
                .backup;
            if !backup_requested {
                return Err(ManagerError::System("该插件未申请备份权限。".to_string()));
            }
            if granted {
                let permissions = registry
                    .permission_grants
                    .entry(plugin_id)
                    .or_default();
                if !permissions.iter().any(|permission| permission == "backup") {
                    permissions.push("backup".to_string());
                }
            } else if let Some(permissions) = registry.permission_grants.get_mut(&plugin_id) {
                permissions.retain(|permission| permission != "backup");
                if permissions.is_empty() {
                    registry.permission_grants.remove(&plugin_id);
                }
            }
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
            if registry
                .installed
                .iter()
                .any(|p| p.id == plugin_id && is_locked_builtin(p))
            {
                return Err(ManagerError::System("内置资源插件不支持卸载。".to_string()));
            }
            registry.installed.retain(|p| p.id != plugin_id);
            registry.permission_grants.remove(&plugin_id);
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

    fetch_direct_catalog(&registry).await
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

    let plugins: Vec<Value> = catalog_file
        .plugins
        .into_iter()
        .filter(|item| !is_hidden_asset_catalog_item(item))
        .map(|item| {
            let installed = registry.installed.iter().find(|p| p.id == item.id);
            let tag = if item.release_tag.is_empty() {
                format!("plugins/{}/v{}", item.id, item.version)
            } else {
                item.release_tag.clone()
            };
            let download_url = item.download.clone();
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
                "tags": item.tags,
                "apiVersion": item.api_version,
                "minAppVersion": item.min_app_version,
                "permissions": item.permissions,
                "releaseTag": tag,
                "changelog": item.changelog,
                "changelogHistory": item
                    .changelog_history
                    .iter()
                    .map(|entry| json!({ "version": entry.version, "notes": entry.notes }))
                    .collect::<Vec<_>>(),
                "downloadUrl": download_url,
                "sha256": item.sha256,
                "size": local_size,
                "localReady": local_ready,
                "kind": item.kind,
                "builtin": item.builtin,
                "removable": item.removable,
                "hiddenInTools": item.hidden_in_tools,
                "silentUpdate": item.silent_update,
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

fn resolve_catalog_download_url(item: &CatalogPluginItem, catalog_url: &str) -> String {
    let download = item.download.trim();
    let fallback = format!("monkey-thief-plugin-{}-{}.zip", item.id, item.version);
    let candidate = if download.is_empty() {
        fallback.as_str()
    } else {
        download
    };
    if let Ok(parsed) = Url::parse(candidate) {
        if matches!(parsed.scheme(), "http" | "https") {
            return candidate.to_string();
        }
    }
    if let Ok(base) = Url::parse(catalog_url) {
        if let Ok(joined) = base.join(candidate) {
            if matches!(joined.scheme(), "http" | "https") {
                return joined.to_string();
            }
        }
    }
    String::new()
}

/// 从静态托管的 catalog.json 读取插件目录。
/// 下载地址与校验值直接取自 catalog 条目，不依赖 GitHub Releases API。
async fn fetch_direct_catalog(registry: &PluginRegistry) -> Result<Value, ManagerError> {
    let catalog_url = registry.catalog_url.trim().to_string();
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .user_agent("Monkey-Thief-Plugin-Host/1.0")
        .build()
        .map_err(|error| ManagerError::System(format!("创建网络客户端失败：{error}")))?;

    let response = client
        .get(&catalog_url)
        .send()
        .await
        .map_err(|error| ManagerError::System(format!("查询远程插件目录失败：{error}")))?;
    if !response.status().is_success() {
        return Err(ManagerError::System(format!(
            "查询远程插件目录失败，服务返回 {}。",
            response.status()
        )));
    }
    let catalog: CatalogFile = response
        .json()
        .await
        .map_err(|error| ManagerError::System(format!("解析远程 catalog.json 失败：{error}")))?;

    let mut candidates: Vec<(CatalogPluginItem, String, String)> = catalog
        .plugins
        .into_iter()
        .filter(|item| {
            !is_hidden_asset_catalog_item(item)
                && is_valid_plugin_id(&item.id)
                && is_valid_version(&item.version)
        })
        .map(|item| {
            let tag = if item.release_tag.is_empty() {
                format!("plugins/{}/v{}", item.id, item.version)
            } else {
                item.release_tag.clone()
            };
            let url = resolve_catalog_download_url(&item, &catalog_url);
            (item, tag, url)
        })
        .filter(|(_, _, url)| !url.is_empty())
        .collect();
    candidates.sort_by_cached_key(|(item, _, _)| {
        (
            item.id.clone(),
            std::cmp::Reverse(semver_key(&item.version)),
        )
    });
    candidates.dedup_by(|a, b| a.0.id == b.0.id);

    let verified: Vec<Option<(CatalogPluginItem, String, String, u64)>> =
        stream::iter(candidates)
            .map(|(item, tag, url)| {
                let client = client.clone();
                async move {
                    let response = client.head(&url).send().await.map_err(|error| {
                        ManagerError::System(format!("校验插件下载地址失败：{error}"))
                    })?;
                    if matches!(
                        response.status(),
                        ReqwestStatus::NOT_FOUND | ReqwestStatus::GONE
                    ) {
                        return Ok::<Option<(CatalogPluginItem, String, String, u64)>, ManagerError>(
                            None,
                        );
                    }
                    let response = response.error_for_status().map_err(|error| {
                        ManagerError::System(format!("校验插件下载地址失败：{error}"))
                    })?;
                    let size = response
                        .headers()
                        .get(CONTENT_LENGTH)
                        .and_then(|value| value.to_str().ok())
                        .and_then(|value| value.parse::<u64>().ok())
                        .unwrap_or_default();
                    Ok(Some((item, tag, url, size)))
                }
            })
            .buffer_unordered(6)
            .try_collect::<Vec<_>>()
            .await?;

    let plugins: Vec<Value> = verified
        .into_iter()
        .flatten()
        .map(|(item, tag, url, size)| {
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
                "tags": item.tags,
                "apiVersion": item.api_version,
                "minAppVersion": item.min_app_version,
                "permissions": item.permissions,
                "releaseTag": tag,
                "changelog": item.changelog,
                "changelogHistory": item
                    .changelog_history
                    .iter()
                    .map(|entry| json!({ "version": entry.version, "notes": entry.notes }))
                    .collect::<Vec<_>>(),
                "downloadUrl": url,
                "size": size,
                "sha256": item.sha256,
                "localReady": false,
                "kind": item.kind,
                "builtin": item.builtin,
                "removable": item.removable,
                "hiddenInTools": item.hidden_in_tools,
                "silentUpdate": item.silent_update,
                "installed": installed.is_some(),
                "installedVersion": installed.map(|plugin| plugin.version.as_str()).unwrap_or_default(),
                "enabled": installed.is_some_and(|plugin| plugin.enabled)
            })
        })
        .collect();

    Ok(json!({
        "source": "remote",
        "catalogUrl": catalog_url,
        "localCatalogDir": registry.local_catalog_dir,
        "plugins": plugins
    }))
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

    let plugin_dir = catalog_dir.join("plugins").join(&plugin_id);
    let target_dir = installed_root(user_data_path)
        .join(&manifest.id)
        .join(&manifest.version);
    if target_dir.exists() {
        fs::remove_dir_all(&target_dir)?;
    }
    if manifest.kind == "asset" {
        let assets_src = plugin_dir.join("assets");
        if !assets_src.is_dir() {
            return Err(ManagerError::System(format!(
                "资源插件 {plugin_id} 缺少 assets 目录。"
            )));
        }
        copy_dir_recursive(&assets_src, &target_dir.join("assets"))?;
        if let Some(clean_icon) = sanitize_zip_rel_path(manifest.icon.trim()) {
            let icon_src = plugin_dir.join(&clean_icon);
            if icon_src.is_file() {
                let icon_dst = target_dir.join(&clean_icon);
                if let Some(parent) = icon_dst.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(icon_src, icon_dst)?;
            }
        }
        fs::write(target_dir.join("plugin.json"), manifest_text)?;
        upsert_installed_plugin(&mut registry, manifest, "local");
        write_registry(user_data_path, &registry)?;
        return Ok(list_response(&registry));
    }

    let dist_dir = plugin_dir.join("dist");
    if !dist_dir.join("index.html").is_file() {
        return Err(ManagerError::System(format!(
            "插件 {plugin_id} 尚未构建，请先在插件仓库执行打包或构建。"
        )));
    }

    let ui_dir = target_dir.join("ui");
    copy_dir_recursive(&dist_dir, &ui_dir)?;
    let bin_src = catalog_dir.join("plugins").join(&plugin_id).join("bin");
    if bin_src.is_dir() {
        copy_dir_recursive(&bin_src, &target_dir.join("bin"))?;
    }
    let assets_src = plugin_dir.join("assets");
    if assets_src.is_dir() {
        copy_dir_recursive(&assets_src, &target_dir.join("assets"))?;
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

    if manifest.kind == "asset" {
        if !target_dir.join("assets").is_dir() {
            let _ = fs::remove_dir_all(&target_dir);
            return Err(ManagerError::System(
                "资源插件包缺少 assets 目录。".to_string(),
            ));
        }
    } else if !target_dir.join("ui").join("index.html").is_file() {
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
    let tags = if manifest.tags.is_empty() {
        existing.map(|p| p.tags.clone()).unwrap_or_default()
    } else {
        manifest.tags.clone()
    };
    let record = InstalledPlugin {
        id: manifest.id.clone(),
        name: manifest.name,
        description: manifest.description,
        version: manifest.version,
        icon: manifest.icon,
        theme: manifest.theme,
        tags,
        api_version: manifest.api_version,
        min_app_version: manifest.min_app_version,
        permissions: manifest.permissions,
        backend: manifest.backend,
        backup: manifest.backup,
        kind: manifest.kind,
        builtin: manifest.builtin,
        removable: manifest.removable,
        hidden_in_tools: manifest.hidden_in_tools,
        silent_update: manifest.silent_update,
        enabled,
        source: source.to_string(),
        dev_url,
        installed_at: now_millis(),
    };
    registry.installed.retain(|p| p.id != manifest.id);
    registry.installed.push(record);
    registry.installed.sort_by(|a, b| a.id.cmp(&b.id));
    if !manifest.backup {
        registry.permission_grants.remove(&manifest.id);
    }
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

    let version_root = installed_root(user_data_path)
        .join(&plugin.id)
        .join(&plugin.version);
    let (serve_root, asset_path) = if plugin.kind == "asset" {
        let rel_str = clean_rel.to_string_lossy().replace('\\', "/");
        if let Some(sub) = rel_str.strip_prefix("assets/") {
            let Some(sub_rel) = sanitize_zip_rel_path(sub) else {
                return text_response(StatusCode::BAD_REQUEST, "invalid asset path");
            };
            let assets_root = version_root.join("assets");
            let candidate = assets_root.join(sub_rel);
            (assets_root, candidate)
        } else {
            let candidate = version_root.join(&clean_rel);
            (version_root, candidate)
        }
    } else {
        let ui_root = version_root.join("ui");
        let candidate = ui_root.join(&clean_rel);
        (ui_root, candidate)
    };

    let (Ok(canon_root), Ok(canon_asset)) =
        (fs::canonicalize(&serve_root), fs::canonicalize(&asset_path))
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
    use super::{
        backup_permission_granted, CatalogFile, CatalogPluginItem, InstalledPlugin, PluginManifest,
        PluginRegistry,
    };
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
        assert!(manifest.tags.is_empty());

        let installed: InstalledPlugin = serde_json::from_value(json!({
            "id": "legacy-plugin",
            "name": "旧插件",
            "description": "",
            "version": "1.0.0",
            "apiVersion": 1
        })).unwrap();
        assert!(!installed.backup);
        assert!(installed.tags.is_empty());
    }

    #[test]
    fn backup_requires_host_grant_in_addition_to_manifest_request() {
        let mut registry = PluginRegistry::default();
        let plugin: InstalledPlugin = serde_json::from_value(json!({
            "id": "requested-plugin",
            "name": "申请备份的插件",
            "description": "",
            "version": "1.0.0",
            "apiVersion": 1,
            "backup": true
        }))
        .unwrap();
        registry.installed.push(plugin);

        assert!(!backup_permission_granted(&registry, "requested-plugin"));
        registry
            .permission_grants
            .insert("requested-plugin".into(), vec!["backup".into()]);
        assert!(backup_permission_granted(&registry, "requested-plugin"));
    }

    #[test]
    fn plugin_tags_are_parsed_for_manifest_and_catalog() {
        let manifest: PluginManifest = serde_json::from_value(json!({
            "id": "simo",
            "name": "SIMO",
            "version": "1.0.0",
            "apiVersion": 1,
            "tags": ["效率", "笔记"]
        }))
        .unwrap();
        assert_eq!(manifest.tags, vec!["效率", "笔记"]);

        let item: CatalogPluginItem = serde_json::from_value(json!({
            "id": "simo",
            "name": "SIMO",
            "version": "1.0.0",
            "apiVersion": 1,
            "tags": ["效率"]
        }))
        .unwrap();
        assert_eq!(item.tags, vec!["效率"]);
    }

    #[test]
    fn catalog_changelog_is_parsed_and_optional() {
        let catalog: CatalogFile = serde_json::from_value(json!({
            "repository": "monkey-thief-plugin-catalog",
            "plugins": [
                {"id": "simo", "name": "SIMO", "version": "0.1.0", "apiVersion": 1,
                 "changelog": "- 迁入 SIMO 独立插件\n- 接入统一备份协议",
                 "changelogHistory": [
                     {"version": "0.1.0", "notes": "- 迁入 SIMO 独立插件\n- 接入统一备份协议"},
                     {"version": "0.0.9", "notes": "- 初始版本"}
                 ]},
                {"id": "legacy", "name": "旧条目", "version": "1.0.0", "apiVersion": 1}
            ]
        })).unwrap();
        assert_eq!(catalog.plugins.len(), 2);
        assert!(catalog.plugins[0].changelog.contains("统一备份协议"));
        assert_eq!(catalog.plugins[0].changelog_history.len(), 2);
        assert_eq!(catalog.plugins[0].changelog_history[1].version, "0.0.9");
        assert_eq!(
            catalog.plugins[0].changelog_history[1].notes,
            "- 初始版本"
        );
        assert_eq!(catalog.plugins[1].changelog, "");
        assert!(catalog.plugins[1].changelog_history.is_empty());

        let item: CatalogPluginItem = serde_json::from_value(json!({
            "id": "simo", "name": "SIMO", "version": "0.1.0", "apiVersion": 1
        })).unwrap();
        assert_eq!(item.changelog, "");
    }

    #[test]
    fn default_catalog_url_points_to_static_catalog() {
        assert_eq!(
            super::default_catalog_url(),
            "https://monkey-thief-plugins.pages.dev/catalog.json"
        );
    }

    #[test]
    fn direct_catalog_prefers_item_download_url() {
        let item: CatalogPluginItem = serde_json::from_value(json!({
            "id": "simo",
            "name": "SIMO",
            "version": "0.1.0",
            "apiVersion": 1,
            "download": "https://monkey-thief-plugins.pages.dev/monkey-thief-plugin-simo-0.1.0.zip"
        }))
        .unwrap();
        assert_eq!(
            super::resolve_catalog_download_url(
                &item,
                "https://monkey-thief-plugins.pages.dev/catalog.json"
            ),
            "https://monkey-thief-plugins.pages.dev/monkey-thief-plugin-simo-0.1.0.zip"
        );

        let relative: CatalogPluginItem = serde_json::from_value(json!({
            "id": "simo",
            "name": "SIMO",
            "version": "0.1.0",
            "apiVersion": 1
        }))
        .unwrap();
        assert_eq!(
            super::resolve_catalog_download_url(
                &relative,
                "https://monkey-thief-plugins.pages.dev/catalog.json"
            ),
            "https://monkey-thief-plugins.pages.dev/monkey-thief-plugin-simo-0.1.0.zip"
        );
    }

    #[test]
    fn hidden_asset_plugins_excluded_from_list_and_catalog() {
        let pet_json = json!({
            "id": "desktop-pets",
            "name": "桌宠资源包",
            "version": "1.0.0",
            "apiVersion": 1,
            "kind": "asset",
            "builtin": true,
            "removable": false,
            "hiddenInTools": true,
            "silentUpdate": true
        });
        let normal_json = json!({
            "id": "port-monitor",
            "name": "端口监测",
            "version": "0.1.1",
            "apiVersion": 1
        });
        let pet: CatalogPluginItem = serde_json::from_value(pet_json.clone()).unwrap();
        let normal: CatalogPluginItem = serde_json::from_value(normal_json.clone()).unwrap();
        assert!(super::is_hidden_asset_catalog_item(&pet));
        assert!(!super::is_hidden_asset_catalog_item(&normal));

        let temp_dir = std::env::temp_dir().join(format!(
            "ai_manager_plugin_list_filter_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        let catalog_json = json!({
            "schemaVersion": 1,
            "plugins": [pet_json, normal_json]
        });
        std::fs::write(
            temp_dir.join("catalog.json"),
            serde_json::to_string(&catalog_json).unwrap(),
        )
        .unwrap();
        let mut registry = PluginRegistry::default();
        registry.installed.push(InstalledPlugin {
            id: "desktop-pets".into(),
            name: "桌宠资源包".into(),
            description: String::new(),
            version: "1.0.0".into(),
            icon: String::new(),
            theme: String::new(),
            tags: Vec::new(),
            api_version: 1,
            min_app_version: String::new(),
            permissions: Vec::new(),
            backend: None,
            backup: false,
            kind: "asset".into(),
            builtin: true,
            removable: false,
            hidden_in_tools: true,
            silent_update: true,
            enabled: true,
            source: "builtin-remote".into(),
            dev_url: String::new(),
            installed_at: 0,
        });
        registry.installed.push(InstalledPlugin {
            id: "port-monitor".into(),
            name: "端口监测".into(),
            description: String::new(),
            version: "0.1.1".into(),
            icon: String::new(),
            theme: String::new(),
            tags: Vec::new(),
            api_version: 1,
            min_app_version: String::new(),
            permissions: Vec::new(),
            backend: None,
            backup: false,
            kind: String::new(),
            builtin: false,
            removable: true,
            hidden_in_tools: false,
            silent_update: false,
            enabled: true,
            source: "remote".into(),
            dev_url: String::new(),
            installed_at: 0,
        });
        let local = super::fetch_local_catalog(&registry, Some(&temp_dir)).unwrap();
        let catalog_ids: Vec<&str> = local["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| item["id"].as_str())
            .collect();
        assert_eq!(catalog_ids, vec!["port-monitor"]);

        let list = super::list_response(&registry);
        let list_ids: Vec<&str> = list["installed"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| item["id"].as_str())
            .collect();
        assert_eq!(list_ids, vec!["port-monitor"]);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
