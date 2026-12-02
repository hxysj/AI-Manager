use crate::core::error::ManagerError;
use crate::core::paths::{home_path, path_text, portable_home_prefix, DEFAULT_USER_DATA_PATH};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncSettings {
    pub provider: String,
    pub webdav_url: String,
    pub username: String,
    pub password: String,
    pub file_name: String,
    pub last_updated_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalBackupSettings {
    pub enabled: bool,
    pub interval_minutes: u64,
    pub max_count: u64,
    pub last_backup_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemSettings {
    pub close_action: String,
    #[serde(default = "default_log_enabled")]
    pub log_enabled: bool,
    pub quick_switch_visible: bool,
    #[serde(default)]
    pub quick_switch_tools: BTreeMap<String, bool>,
    #[serde(default)]
    pub quick_switch_position: Option<QuickSwitchPosition>,
    pub auto_launch_enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickSwitchPosition {
    pub x: f64,
    pub y: f64,
}

fn default_log_enabled() -> bool {
    true
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DesktopSettings {
    pub enabled: bool,
    pub pet_id: String,
    pub care: BTreeMap<String, DesktopPetCare>,
    pub daily: DesktopPetDaily,
}

impl DesktopSettings {
    pub(crate) fn initialize_care(&mut self) -> Result<bool, ManagerError> {
        if !self.enabled || self.pet_id.is_empty() || self.care.contains_key(&self.pet_id) {
            return Ok(false);
        }
        let mut random = [0_u8; 3];
        getrandom::getrandom(&mut random)
            .map_err(|error| ManagerError::System(format!("无法初始化桌宠：{error}")))?;
        let [satiety, mood, energy] = random.map(|value| f64::from(60 + value % 31));
        let limits = DesktopPetValues { satiety, mood, energy };
        self.care.insert(self.pet_id.clone(), DesktopPetCare {
            values: limits.clone(),
            limits,
            items: BTreeMap::new(),
            updated_at: chrono::Utc::now().timestamp_millis() as u64,
            last_action: String::new(),
        });
        Ok(true)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DesktopPetDaily {
    pub day: String,
    pub claimed: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesktopPetValues {
    pub satiety: f64,
    pub mood: f64,
    pub energy: f64,
}

fn legacy_pet_limits() -> DesktopPetValues {
    DesktopPetValues { satiety: 100.0, mood: 100.0, energy: 100.0 }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopPetCare {
    #[serde(flatten)]
    pub values: DesktopPetValues,
    #[serde(default = "legacy_pet_limits")]
    pub limits: DesktopPetValues,
    #[serde(default)]
    pub items: BTreeMap<String, u32>,
    pub updated_at: u64,
    pub last_action: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationAgentSettings {
    pub enabled: bool,
    pub target_id: String,
    pub model: String,
    #[serde(default)]
    pub source_language: String,
    pub target_language: String,
    #[serde(default = "default_translation_shortcut")]
    pub shortcut: String,
    #[serde(default = "default_translation_clipboard_shortcut")]
    pub clipboard_shortcut: String,
}

fn default_translation_shortcut() -> String {
    "Ctrl+Alt+T".to_string()
}

fn default_translation_clipboard_shortcut() -> String {
    "Ctrl+Alt+Shift+T".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSettings {
    pub translation: TranslationAgentSettings,
    #[serde(default)]
    pub assistant: AssistantSettings,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AssistantSettings {
    pub enabled: bool,
    pub target_id: String,
    pub model: String,
    pub protocol: String,
    pub reasoning_effort: String,
    pub shortcut: String,
    pub context_window: u64,
    pub auto_compress: bool,
    pub compression_threshold: u64,
    pub compression_prompt: String,
    pub shared_memory_enabled: bool,
    pub disabled_tools: Vec<String>,
    pub skills: Vec<AssistantSkillSettings>,
}

impl Default for AssistantSettings {
    fn default() -> Self {
        Self { enabled: true, target_id: String::new(), model: String::new(), protocol: "auto".into(), reasoning_effort: String::new(), shortcut: "Ctrl+Alt+Space".into(),
            context_window: 128_000, auto_compress: true, compression_threshold: 75,
            compression_prompt: String::new(), shared_memory_enabled: true, disabled_tools: Vec::new(), skills: Vec::new() }
    }
}

// 助手技能独立于软件的 Skills 安装配置，只保存正文和启用状态。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AssistantSkillSettings {
    pub id: String,
    pub name: String,
    pub description: String,
    pub instructions: String,
    pub enabled: bool,
}
impl Default for AssistantSkillSettings {
    fn default() -> Self { Self { id: String::new(), name: String::new(), description: String::new(), instructions: String::new(), enabled: true } }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub data_path: String,
    pub default_data_path: String,
    pub settings_file_path: String,
    pub cli_config_paths: Value,
    pub default_cli_config_paths: Value,
    pub cloud_sync: CloudSyncSettings,
    pub koofr_sync: CloudSyncSettings,
    pub local_backup: LocalBackupSettings,
    pub system: SystemSettings,
    #[serde(default)]
    pub desktop: DesktopSettings,
    pub agents: AgentSettings,
    pub restart_required: bool,
}

pub fn load_app_settings(settings_file_path: PathBuf) -> Result<AppSettings, ManagerError> {
    if !settings_file_path.exists() {
        return Ok(normalize_app_settings(settings_file_path, None));
    }

    let content = std::fs::read_to_string(&settings_file_path)?;
    let payload = serde_json::from_str(&content)?;
    Ok(normalize_app_settings(settings_file_path, Some(payload)))
}

pub fn normalize_app_settings(settings_file_path: PathBuf, payload: Option<Value>) -> AppSettings {
    let input = payload.unwrap_or_else(|| json!({}));
    let portable_home_prefix = portable_home_prefix();
    let default_cli_config_paths = json!({
      "claude": path_text(portable_home_prefix.join(".claude")),
      "codex": path_text(portable_home_prefix.join(".codex"))
    });
    let cli_config_paths = input
        .get("cliConfigPaths")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let cloud_sync = input.get("cloudSync").cloned().unwrap_or_else(|| json!({}));
    let koofr_sync = input.get("koofrSync").cloned().unwrap_or_else(|| json!({}));
    let local_backup = input
        .get("localBackup")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let system = input.get("system").cloned().unwrap_or_else(|| json!({}));
    let desktop = &input["desktop"];
    let translation = &input["agents"]["translation"];

    AppSettings {
        data_path: resolve_portable_path(
            input
                .get("dataPath")
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_USER_DATA_PATH),
        ),
        default_data_path: DEFAULT_USER_DATA_PATH.to_string(),
        settings_file_path: path_text(settings_file_path),
        cli_config_paths: json!({
          "claude": resolve_portable_path(
            cli_config_paths
              .get("claude")
              .and_then(Value::as_str)
              .unwrap_or(default_cli_config_paths["claude"].as_str().unwrap_or(""))
          ),
          "codex": resolve_portable_path(
            cli_config_paths
              .get("codex")
              .and_then(Value::as_str)
              .unwrap_or(default_cli_config_paths["codex"].as_str().unwrap_or(""))
          )
        }),
        default_cli_config_paths,
        cloud_sync: normalize_cloud_sync_settings(&cloud_sync, "jianguoyun"),
        koofr_sync: normalize_cloud_sync_settings(&koofr_sync, "koofr"),
        local_backup: LocalBackupSettings {
            enabled: bool_value(local_backup.get("enabled"), true),
            interval_minutes: number_value(local_backup.get("intervalMinutes"), 60).max(1),
            max_count: number_value(local_backup.get("maxCount"), 20).max(1),
            last_backup_at: number_value(local_backup.get("lastBackupAt"), 0),
        },
        system: SystemSettings {
            close_action: normalize_close_action(system.get("closeAction")),
            log_enabled: bool_value(system.get("logEnabled"), true),
            quick_switch_visible: bool_value(system.get("quickSwitchVisible"), true),
            quick_switch_tools: system
                .get("quickSwitchTools")
                .and_then(Value::as_object)
                .map(|tools| {
                    tools
                        .iter()
                        .filter_map(|(id, value)| {
                            value.as_bool().map(|visible| (id.clone(), visible))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            quick_switch_position: system
                .get("quickSwitchPosition")
                .and_then(|value| {
                    let x = value.get("x").and_then(Value::as_f64)?;
                    let y = value.get("y").and_then(Value::as_f64)?;
                    (x.is_finite() && y.is_finite()).then_some(QuickSwitchPosition { x, y })
                }),
            auto_launch_enabled: bool_value(system.get("autoLaunchEnabled"), false),
        },
        desktop: DesktopSettings {
            enabled: bool_value(desktop.get("enabled"), false),
            pet_id: string_value(desktop.get("petId")),
            care: desktop["care"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(id, value)| {
                    let mut care = serde_json::from_value::<DesktopPetCare>(value.clone()).ok()?;
                    if !matches!(care.last_action.as_str(), "greeting" | "jump" | "sleep") {
                        care.last_action.clear();
                    }
                    care.limits.satiety = care.limits.satiety.clamp(1.0, f64::from(u32::MAX));
                    care.limits.mood = care.limits.mood.clamp(1.0, f64::from(u32::MAX));
                    care.limits.energy = care.limits.energy.clamp(1.0, f64::from(u32::MAX));
                    care.values.satiety = care.values.satiety.clamp(0.0, care.limits.satiety);
                    care.values.mood = care.values.mood.clamp(0.0, care.limits.mood);
                    care.values.energy = care.values.energy.clamp(0.0, care.limits.energy);
                    Some((id.clone(), care))
                })
                .collect(),
            daily: serde_json::from_value(desktop["daily"].clone()).unwrap_or_default(),
        },
        agents: AgentSettings {
            assistant: AssistantSettings {
                enabled: bool_value(input["agents"]["assistant"].get("enabled"), true),
                target_id: string_value(input["agents"]["assistant"].get("targetId")),
                model: string_value(input["agents"]["assistant"].get("model")),
                protocol: non_empty_string(input["agents"]["assistant"].get("protocol"), "auto"),
                reasoning_effort: string_value(input["agents"]["assistant"].get("reasoningEffort")),
                shortcut: non_empty_string(input["agents"]["assistant"].get("shortcut"), "Ctrl+Alt+Space"),
                context_window: input["agents"]["assistant"]["contextWindow"].as_u64().unwrap_or(128_000).clamp(4096, 2_000_000),
                auto_compress: bool_value(input["agents"]["assistant"].get("autoCompress"), true),
                compression_threshold: input["agents"]["assistant"]["compressionThreshold"].as_u64().unwrap_or(75).clamp(30, 95),
                compression_prompt: string_value(input["agents"]["assistant"].get("compressionPrompt")).chars().take(16_000).collect(),
                shared_memory_enabled: bool_value(input["agents"]["assistant"].get("sharedMemoryEnabled"), true),
                disabled_tools: input["agents"]["assistant"]["disabledTools"].as_array().map(|items| items.iter().filter_map(Value::as_str).filter(|id| id.len() <= 100).take(64).map(str::to_string).collect()).unwrap_or_default(),
                skills: input["agents"]["assistant"]["skills"].as_array().map(|items| items.iter().take(32).filter_map(|item| serde_json::from_value::<AssistantSkillSettings>(item.clone()).ok()).filter(|skill| !skill.id.is_empty() && !skill.name.trim().is_empty() && skill.id.len() <= 200 && skill.name.chars().count() <= 100 && skill.description.chars().count() <= 500 && skill.instructions.chars().count() <= 16_000).collect()).unwrap_or_default(),
            },
            translation: TranslationAgentSettings {
                enabled: bool_value(translation.get("enabled"), false),
                target_id: string_value(translation.get("targetId")),
                model: string_value(translation.get("model")),
                source_language: non_empty_string(translation.get("sourceLanguage"), "auto"),
                target_language: non_empty_string(translation.get("targetLanguage"), "简体中文"),
                shortcut: non_empty_string(translation.get("shortcut"), "Ctrl+Alt+T"),
                clipboard_shortcut: non_empty_string(
                    translation.get("clipboardShortcut"),
                    "Ctrl+Alt+Shift+T",
                ),
            },
        },
        restart_required: false,
    }
}

pub fn normalize_cloud_sync_settings(input: &Value, provider: &str) -> CloudSyncSettings {
    let (provider, default_url) = match provider {
        "koofr" => ("koofr", "https://app.koofr.net/dav/Koofr/AI-Manager"),
        _ => ("jianguoyun", "https://dav.jianguoyun.com/dav/AI-Manager"),
    };

    CloudSyncSettings {
        provider: provider.to_string(),
        webdav_url: non_empty_string(input.get("webdavUrl"), default_url),
        username: string_value(input.get("username")),
        password: string_value(input.get("password")),
        file_name: non_empty_string(input.get("fileName"), "ai-manager.aimbackup"),
        last_updated_at: number_value(input.get("lastUpdatedAt"), 0),
    }
}

pub fn serialize_app_settings(app_settings: &AppSettings) -> Value {
    let mut payload = serde_json::to_value(app_settings).unwrap_or_else(|_| json!({}));

    payload["dataPath"] = json!(serialize_portable_path(&app_settings.data_path));
    payload["cliConfigPaths"] = json!({
      "claude": serialize_portable_path(
        app_settings
          .cli_config_paths
          .get("claude")
          .and_then(Value::as_str)
          .unwrap_or("")
      ),
      "codex": serialize_portable_path(
        app_settings
          .cli_config_paths
          .get("codex")
          .and_then(Value::as_str)
          .unwrap_or("")
      )
    });
    payload["defaultCliConfigPaths"] = json!({
      "claude": serialize_portable_path(
        app_settings
          .default_cli_config_paths
          .get("claude")
          .and_then(Value::as_str)
          .unwrap_or("")
      ),
      "codex": serialize_portable_path(
        app_settings
          .default_cli_config_paths
          .get("codex")
          .and_then(Value::as_str)
          .unwrap_or("")
      )
    });

    payload
}

#[cfg(test)]
mod floating_tools_tests {
    use super::*;

    #[test]
    fn log_setting_defaults_on_and_persists_disabled_value() {
        let path = PathBuf::from("settings.json");
        let defaults = normalize_app_settings(path.clone(), None);
        assert!(defaults.system.log_enabled);
        let settings =
            normalize_app_settings(path.clone(), Some(json!({"system": {"logEnabled": false}})));
        let restored = normalize_app_settings(path, Some(serialize_app_settings(&settings)));
        assert!(!restored.system.log_enabled);
        let mut legacy = serialize_app_settings(&defaults);
        legacy["system"]
            .as_object_mut()
            .unwrap()
            .remove("logEnabled");
        assert!(
            serde_json::from_value::<AppSettings>(legacy)
                .unwrap()
                .system
                .log_enabled
        );
    }

    #[test]
    fn assistant_settings_keep_model_and_restore_legacy_defaults() {
        let path = PathBuf::from("settings.json");
        let settings = normalize_app_settings(path.clone(), Some(json!({
            "agents": {"assistant": {"targetId": "provider-1", "model": "agent-model"}}
        })));
        let restored = normalize_app_settings(path.clone(), Some(serialize_app_settings(&settings)));
        assert_eq!(restored.agents.assistant.target_id, "provider-1");
        assert_eq!(restored.agents.assistant.model, "agent-model");
        assert_eq!(restored.agents.assistant.shortcut, "Ctrl+Alt+Space");
        assert_eq!(restored.agents.assistant.context_window, 128_000);
        assert!(restored.agents.assistant.auto_compress);
        assert!(restored.agents.assistant.shared_memory_enabled);
        assert_eq!(restored.agents.assistant.compression_threshold, 75);
        let mut legacy = serialize_app_settings(&settings);
        legacy["agents"].as_object_mut().unwrap().remove("assistant");
        let restored: AppSettings = serde_json::from_value(legacy).unwrap();
        assert!(restored.agents.assistant.target_id.is_empty());
        assert!(restored.agents.assistant.enabled);
        assert!(restored.agents.assistant.skills.is_empty());
        assert!(restored.agents.assistant.disabled_tools.is_empty());
        assert!(normalize_app_settings(path, None).agents.assistant.model.is_empty());
        let disabled = normalize_app_settings(PathBuf::from("settings.json"), Some(json!({
            "agents": {"assistant": {"enabled": false, "targetId": "local", "model": "future-model", "shortcut": "Ctrl+Shift+A"}}
        })));
        let restored: AppSettings = serde_json::from_value(serialize_app_settings(&disabled)).unwrap();
        assert!(!restored.agents.assistant.enabled);
        assert_eq!(restored.agents.assistant.model, "future-model");
        assert_eq!(restored.agents.assistant.shortcut, "Ctrl+Shift+A");
    }

    #[test]
    fn assistant_skills_and_tool_switches_survive_round_trip() {
        let path = PathBuf::from("settings.json");
        let settings = normalize_app_settings(path.clone(), Some(json!({
            "agents": {"assistant": {
                "disabledTools": ["set_pet_action"],
                "skills": [
                    {"id":"own","name":"助手技能","description":"读取配置","instructions":"先读取再回答。"},
                    {"id":"off","name":"停用技能","instructions":"保留正文","enabled":false}
                ]
            }}
        })));
        let restored = normalize_app_settings(path, Some(serialize_app_settings(&settings)));
        assert_eq!(restored.agents.assistant.disabled_tools, vec!["set_pet_action"]);
        assert_eq!(restored.agents.assistant.skills.len(), 2);
        assert!(restored.agents.assistant.skills[0].enabled);
        assert_eq!(restored.agents.assistant.skills[0].instructions, "先读取再回答。");
        assert!(!restored.agents.assistant.skills[1].enabled);
        assert_eq!(restored.agents.assistant.skills[1].instructions, "保留正文");
    }

    #[test]
    fn defaults_and_tool_visibility_survive_round_trip() {
        let path = PathBuf::from("settings.json");
        let defaults = normalize_app_settings(path.clone(), Some(json!({})));
        assert!(defaults.system.quick_switch_visible);
        assert!(defaults.system.quick_switch_tools.is_empty());

        let settings = normalize_app_settings(
            path.clone(),
            Some(json!({
                "system": { "quickSwitchTools": { "git": false, "string-diff": true, "future-tool": false } }
            })),
        );
        let restored = normalize_app_settings(path, Some(serialize_app_settings(&settings)));
        assert_eq!(
            restored.system.quick_switch_tools,
            settings.system.quick_switch_tools
        );
        assert_eq!(restored.system.quick_switch_tools.get("git"), Some(&false));
        assert_eq!(
            restored.system.quick_switch_tools.get("image-workbench"),
            None
        );
    }

    #[test]
    fn quick_switch_position_survives_round_trip_and_invalid_values_are_ignored() {
        let path = PathBuf::from("settings.json");
        let settings = normalize_app_settings(
            path.clone(),
            Some(json!({
                "system": {
                    "quickSwitchPosition": { "x": -1920.5, "y": 860.25 }
                }
            })),
        );
        assert_eq!(
            settings.system.quick_switch_position,
            Some(QuickSwitchPosition { x: -1920.5, y: 860.25 })
        );
        let restored =
            normalize_app_settings(path.clone(), Some(serialize_app_settings(&settings)));
        assert_eq!(
            restored.system.quick_switch_position,
            settings.system.quick_switch_position
        );
        let invalid = normalize_app_settings(
            path,
            Some(json!({
                "system": {
                    "quickSwitchPosition": { "x": "invalid", "y": 100 }
                }
            })),
        );
        assert_eq!(invalid.system.quick_switch_position, None);
    }

    #[test]
    fn desktop_pet_defaults_and_last_selection_survive_round_trip() {
        let path = PathBuf::from("settings.json");
        let defaults = normalize_app_settings(path.clone(), None);
        assert!(!defaults.desktop.enabled);
        assert!(defaults.desktop.pet_id.is_empty());

        for enabled in [true, false] {
            let settings = normalize_app_settings(
                path.clone(),
                Some(json!({ "desktop": { "enabled": enabled, "petId": "monkey_animations" } })),
            );
            let restored =
                normalize_app_settings(path.clone(), Some(serialize_app_settings(&settings)));
            assert_eq!(restored.desktop.enabled, enabled);
            assert_eq!(restored.desktop.pet_id, "monkey_animations");
        }
        let mut old_payload = serialize_app_settings(&defaults);
        old_payload.as_object_mut().unwrap().remove("desktop");
        let restored: AppSettings = serde_json::from_value(old_payload).unwrap();
        assert!(!restored.desktop.enabled);
        assert!(restored.desktop.pet_id.is_empty());
    }
}

pub fn string_value(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

pub fn non_empty_string(value: Option<&Value>, fallback: &str) -> String {
    let text = string_value(value);

    if text.is_empty() {
        fallback.to_string()
    } else {
        text
    }
}

pub fn number_value(value: Option<&Value>, fallback: u64) -> u64 {
    value.and_then(Value::as_u64).unwrap_or(fallback)
}

pub fn bool_value(value: Option<&Value>, fallback: bool) -> bool {
    value.and_then(Value::as_bool).unwrap_or(fallback)
}

fn normalize_close_action(value: Option<&Value>) -> String {
    match value.and_then(Value::as_str).unwrap_or("ask") {
        "minimize" => "minimize".to_string(),
        "quit" => "quit".to_string(),
        _ => "ask".to_string(),
    }
}

pub(crate) fn resolve_portable_path(value: &str) -> String {
    let text = value.trim();

    if text.is_empty() {
        return String::new();
    }

    let actual_prefix = path_text(home_path());
    let portable_prefix = path_text(portable_home_prefix());
    let normalized_text = text.replace('/', "\\");
    let normalized_portable = portable_prefix.replace('/', "\\");

    if same_path_text(&normalized_text, &normalized_portable) {
        return actual_prefix;
    }

    let portable_child_prefix = format!("{}\\", normalized_portable);

    if starts_with_path_text(&normalized_text, &portable_child_prefix) {
        return PathBuf::from(&actual_prefix)
            .join(&normalized_text[portable_child_prefix.len()..])
            .to_string_lossy()
            .to_string();
    }

    text.to_string()
}

pub(crate) fn serialize_portable_path(value: &str) -> String {
    let text = value.trim();

    if text.is_empty() {
        return String::new();
    }

    let actual_prefix = path_text(home_path());
    let portable_prefix = path_text(portable_home_prefix());
    let normalized_text = text.replace('/', "\\");
    let normalized_actual = actual_prefix.replace('/', "\\");

    if same_path_text(&normalized_text, &normalized_actual) {
        return portable_prefix;
    }

    let actual_child_prefix = format!("{}\\", normalized_actual);

    if starts_with_path_text(&normalized_text, &actual_child_prefix) {
        return PathBuf::from(&portable_prefix)
            .join(&normalized_text[actual_child_prefix.len()..])
            .to_string_lossy()
            .to_string();
    }

    text.to_string()
}

fn same_path_text(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
}

fn starts_with_path_text(value: &str, prefix: &str) -> bool {
    value.to_lowercase().starts_with(&prefix.to_lowercase())
}

pub async fn write_json_file(path: &Path, payload: &Value) -> Result<(), ManagerError> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let content = format!("{}\n", serde_json::to_string_pretty(payload)?);
    tokio::fs::write(path, content).await?;
    Ok(())
}
