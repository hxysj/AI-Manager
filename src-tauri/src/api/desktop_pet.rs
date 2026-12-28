use crate::core::{
    error::ManagerError,
    paths::{path_text, AppPaths},
    settings::{DesktopPetDaily, DesktopSettings},
};
use base64::Engine;
use chrono::{Local, TimeZone};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use tauri_plugin_opener::OpenerExt;

const MAX_CUSTOM_PET_ASSET_BYTES: u64 = 5 * 1024 * 1024;
const MAX_CUSTOM_PET_JSON_BYTES: u64 = 2 * 1024 * 1024;

const REWARDS: [(&str, &str, u64, f64); 3] = [
    ("snack", "补给包", 10_000, 25.0),
    ("tonic", "活力药水", 50_000, 50.0),
    ("stone", "突破石", 200_000, 5.0),
];

fn custom_pets_dir(paths: &AppPaths) -> PathBuf {
    Path::new(&paths.workspace_root).join("pets")
}

fn is_safe_pet_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn read_pet_asset_data_url(canonical_pet_dir: &Path, rel_path: &str) -> Option<String> {
    let trimmed = rel_path.trim();
    if trimmed.is_empty() {
        return Some(String::new());
    }
    if trimmed.starts_with("data:image/png;base64,")
        || trimmed.starts_with("data:image/webp;base64,")
        || trimmed.starts_with("data:image/svg+xml;base64,")
    {
        return (trimmed.len() <= 7_000_000).then(|| trimmed.to_string());
    }
    if trimmed.contains('\0') {
        return None;
    }
    let normalized = trimmed.replace('\\', "/");
    let candidate_rel = Path::new(&normalized);
    if candidate_rel.is_absolute() {
        return None;
    }
    for component in candidate_rel.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    let ext = candidate_rel
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())?;
    let mime = match ext.as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => return None,
    };

    let joined = canonical_pet_dir.join(candidate_rel);
    let canonical_file = joined.canonicalize().ok()?;
    if !canonical_file.starts_with(canonical_pet_dir) {
        return None;
    }
    let metadata = std::fs::metadata(&canonical_file).ok()?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_CUSTOM_PET_ASSET_BYTES {
        return None;
    }
    let bytes = std::fs::read(&canonical_file).ok()?;
    let valid = match mime {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        "image/svg+xml" => std::str::from_utf8(&bytes)
            .ok()
            .is_some_and(|text| text.to_ascii_lowercase().contains("<svg")),
        _ => false,
    };
    if !valid {
        return None;
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Some(format!("data:{mime};base64,{encoded}"))
}

fn hydrate_bone_assets(canonical_pet_dir: &Path, bones: &mut Value) {
    let Some(items) = bones.as_array_mut() else {
        return;
    };
    for bone in items {
        let Some(object) = bone.as_object_mut() else {
            continue;
        };
        if let Some(src) = object.get("src").and_then(Value::as_str).map(str::to_owned) {
            let resolved = read_pet_asset_data_url(canonical_pet_dir, &src).unwrap_or_default();
            object.insert("src".into(), json!(resolved));
        }
        if let Some(slots) = object.get_mut("slots").and_then(Value::as_object_mut) {
            let mut next_slots = serde_json::Map::new();
            for (slot_key, rel_value) in slots.iter() {
                if let Some(rel) = rel_value.as_str() {
                    if let Some(data_url) = read_pet_asset_data_url(canonical_pet_dir, rel) {
                        if !data_url.is_empty() {
                            next_slots.insert(slot_key.clone(), json!(data_url));
                        }
                    }
                }
            }
            *slots = next_slots;
        }
        if let Some(children) = object.get_mut("children") {
            hydrate_bone_assets(canonical_pet_dir, children);
        }
    }
}

pub(crate) fn list_custom_pets(paths: &AppPaths) -> Result<Value, ManagerError> {
    let pets_root = custom_pets_dir(paths);
    if !pets_root.exists() {
        return Ok(json!([]));
    }
    let canonical_root = pets_root.canonicalize()?;
    let mut pets = Vec::new();
    let entries = std::fs::read_dir(&canonical_root)?;
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let entry_path = entry.path();
        if !file_type.is_dir() && !file_type.is_symlink() {
            continue;
        }
        let Ok(canonical_pet_dir) = entry_path.canonicalize() else {
            continue;
        };
        if !canonical_pet_dir.is_dir() || !canonical_pet_dir.starts_with(&canonical_root) {
            continue;
        }
        let Some(dir_name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !is_safe_pet_id(&dir_name) {
            continue;
        }
        let config_path = canonical_pet_dir.join("pet.json");
        let Ok(canonical_config) = config_path.canonicalize() else {
            continue;
        };
        if !canonical_config.starts_with(&canonical_pet_dir) {
            continue;
        }
        let Ok(metadata) = std::fs::metadata(&canonical_config) else {
            continue;
        };
        if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_CUSTOM_PET_JSON_BYTES {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&canonical_config) else {
            continue;
        };
        let Ok(mut config) = serde_json::from_str::<Value>(&content) else {
            eprintln!("跳过无效的外部桌宠配置：{}", canonical_config.display());
            continue;
        };
        let Some(object) = config.as_object_mut() else {
            continue;
        };
        let resolved_id = object
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| is_safe_pet_id(id))
            .map(str::to_owned)
            .unwrap_or_else(|| dir_name.clone());
        object.insert("id".into(), json!(resolved_id));
        object.insert("source".into(), json!("custom"));

        if let Some(bones) = object.get_mut("bones") {
            hydrate_bone_assets(&canonical_pet_dir, bones);
        }
        if let Some(actions) = object.get_mut("actions").and_then(Value::as_array_mut) {
            for act in actions {
                if let Some(act_obj) = act.as_object_mut() {
                    for key in ["poseSrc", "staticOverlaySrc"] {
                        if let Some(rel) = act_obj
                            .get(key)
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                        {
                            let resolved =
                                read_pet_asset_data_url(&canonical_pet_dir, &rel).unwrap_or_default();
                            act_obj.insert(key.into(), json!(resolved));
                        }
                    }
                }
            }
        }
        pets.push((resolved_id, config));
    }
    pets.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(Value::Array(pets.into_iter().map(|(_, config)| config).collect()))
}

pub(crate) fn open_custom_dir(
    app: &tauri::AppHandle,
    paths: &AppPaths,
) -> Result<Value, ManagerError> {
    let dir = custom_pets_dir(paths);
    std::fs::create_dir_all(&dir)?;
    let target = path_text(dir);
    app.opener()
        .open_path(target.clone(), None::<&str>)
        .map_err(|error| ManagerError::System(error.to_string()))?;
    Ok(json!({ "path": target }))
}

pub(crate) async fn dispatch(
    paths: &AppPaths,
    desktop: &DesktopSettings,
    action: &str,
    input: &Value,
) -> Result<(Value, Option<DesktopSettings>), ManagerError> {
    if action == "list-custom" {
        let paths = paths.clone();
        let pets = tauri::async_runtime::spawn_blocking(move || list_custom_pets(&paths))
            .await
            .map_err(|error| ManagerError::System(error.to_string()))??;
        return Ok((pets, None));
    }
    if !matches!(action, "state" | "claim" | "use-item" | "interact") {
        return Err(ManagerError::UnknownChannel(format!("desktop-pet:{action}")));
    }
    let pet_id = input["petId"].as_str().unwrap_or("");
    if action != "state" && (!desktop.enabled || desktop.pet_id != pet_id) {
        return Err(ManagerError::System("请先启动这只桌宠".into()));
    }
    let mut next = desktop.clone();
    if matches!(action, "state" | "claim") {
        let now = Local::now();
        let date = now.date_naive();
        let day = date.format("%Y-%m-%d").to_string();
        let end = now.timestamp_millis() as u64;
        let start = (0..1440)
            .find_map(|minute| {
                let time = date.and_hms_opt(minute / 60, minute % 60, 0)?;
                Local.from_local_datetime(&time).earliest()
            })
            .ok_or_else(|| ManagerError::System("无法读取今日任务的起始时间".into()))?
            .timestamp_millis() as u64;
        let paths = paths.clone();
        let tokens = tauri::async_runtime::spawn_blocking(move || {
            super::usage::daily_model_tokens(&paths, start, end)
        })
        .await
        .map_err(|error| ManagerError::System(error.to_string()))??;
        // 日期变化只重置领奖记录。已经领到背包里的道具继续保留。
        if next.daily.day != day {
            next.daily = DesktopPetDaily { day: day.clone(), claimed: Vec::new() };
        }
        if action == "claim" {
            if input["day"] != day {
                return Err(ManagerError::System("每日任务已刷新，请重新查看进度".into()));
            }
            let (item, _, goal, _) = REWARDS.iter().find(|(item, _, _, _)| input["item"] == *item)
                .ok_or_else(|| ManagerError::System("桌宠奖励不存在".into()))?;
            if tokens < *goal || next.daily.claimed.iter().any(|id| id == item) {
                return Err(ManagerError::System("任务尚未完成或奖励已领取".into()));
            }
            let care = next.care.get_mut(pet_id)
                .ok_or_else(|| ManagerError::System("桌宠存档尚未初始化".into()))?;
            let quantity = care.items.entry((*item).into()).or_default();
            *quantity = quantity.saturating_add(1);
            next.daily.claimed.push((*item).into());
        }
        let tasks = REWARDS.map(|(item, label, goal, effect)| json!({
            "item": item, "label": label, "goal": goal, "effect": effect,
            "claimed": next.daily.claimed.iter().any(|id| id == item)
        }));
        return Ok((json!({"day":day,"tokens":tokens,"tasks":tasks}), (action == "claim").then_some(next)));
    }

    let care = next.care.get_mut(pet_id)
        .ok_or_else(|| ManagerError::System("桌宠存档尚未初始化".into()))?;
    let animation = if action == "interact" {
        match input["interaction"].as_str() {
            Some("play") if care.values.energy >= 8.0 => {
                care.values.energy -= 8.0;
                care.values.mood = (care.values.mood + 10.0).min(care.limits.mood);
                "jump"
            }
            Some("rest") if care.values.satiety >= 5.0 => {
                care.values.satiety -= 5.0;
                care.values.energy = (care.values.energy + 10.0).min(care.limits.energy);
                "sleep"
            }
            _ => return Err(ManagerError::System("桌宠当前无法进行这项互动".into())),
        }
    } else {
        let (item, _, _, effect) = REWARDS.iter().find(|(item, _, _, _)| input["item"] == *item)
            .ok_or_else(|| ManagerError::System("桌宠道具不存在".into()))?;
        let quantity = care.items.get_mut(*item)
            .filter(|quantity| **quantity > 0)
            .ok_or_else(|| ManagerError::System("桌宠道具数量不足".into()))?;
        let (value, limit, animation) = match input["metric"].as_str() {
            Some("satiety") => (&mut care.values.satiety, &mut care.limits.satiety, "greeting"),
            Some("mood") => (&mut care.values.mood, &mut care.limits.mood, "jump"),
            Some("energy") => (&mut care.values.energy, &mut care.limits.energy, "sleep"),
            _ => return Err(ManagerError::System("请选择要调整的桌宠数值".into())),
        };
        if *item == "stone" {
            let limit_increase = (*limit + *effect).min(f64::from(u32::MAX)) - *limit;
            if limit_increase <= 0.0 {
                return Err(ManagerError::System("这项数值已达到可保存的最大上限".into()));
            }
            *limit += limit_increase;
            *value += limit_increase;
        } else {
            if *value >= *limit {
                return Err(ManagerError::System("这项数值已满".into()));
            }
            *value = (*value + *effect).min(*limit);
        }
        *quantity -= 1;
        animation
    };
    care.last_action = animation.into();
    care.updated_at = Local::now().timestamp_millis() as u64;
    Ok((Value::Null, Some(next)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{
        paths::resolve_app_paths,
        usage_store::{self, UsageSessionUpdate},
    };

    #[test]
    fn desktop_pet_rewards_use_daily_tokens_and_keep_each_pet_save() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let parent = std::env::temp_dir().canonicalize().unwrap();
                let root = parent.join(format!("ai-manager-pet-{}", uuid::Uuid::new_v4()));
                let paths = resolve_app_paths(&root);
                let now = Local::now();
                let timestamp = now.timestamp_millis() as u64;
                usage_store::replace_sessions(
                    &paths,
                    &[UsageSessionUpdate {
                        raw_path: "pet-rewards-fixture".into(),
                        app_type: "codex".into(),
                        updated_at: timestamp,
                        logs: vec![json!({
                            "requestId":"desktop-pet-tokens", "appType":"codex",
                            "rawPath":"pet-rewards-fixture", "createdAt":timestamp,
                            "inputTokens":190_000, "cacheReadTokens":80_000, "outputTokens":10_000
                        })],
                        records: Vec::new(),
                    }],
                ).unwrap();
                let mut desktop = DesktopSettings { enabled: true, pet_id: "first".into(), ..Default::default() };
                assert!(desktop.initialize_care().unwrap());
                let initial = &desktop.care["first"];
                assert!((60.0..=90.0).contains(&initial.limits.satiety));
                assert!((60.0..=90.0).contains(&initial.limits.mood));
                assert!((60.0..=90.0).contains(&initial.limits.energy));
                assert_eq!(initial.values.satiety, initial.limits.satiety);
                assert_eq!(initial.values.mood, initial.limits.mood);
                assert_eq!(initial.values.energy, initial.limits.energy);
                desktop.daily = DesktopPetDaily { day: "2000-01-01".into(), claimed: vec!["stone".into()] };
                let (daily, change) = dispatch(&paths, &desktop, "state", &Value::Null).await.unwrap();
                assert!(change.is_none());
                assert_eq!(daily["tokens"], 200_000);
                assert_eq!(daily["tasks"][2]["claimed"], false);
                let claim = json!({"petId":"first","item":"stone","day":daily["day"]});
                let (_, saved) = dispatch(&paths, &desktop, "claim", &claim).await.unwrap();
                let mut desktop = saved.unwrap();
                assert!(dispatch(&paths, &desktop, "claim", &claim).await.is_err());
                assert_eq!(desktop.care["first"].items["stone"], 1);
                let initial_mood_limit = desktop.care["first"].limits.mood;
                let use_stone = json!({"petId":"first","item":"stone","metric":"mood"});
                let (_, saved) = dispatch(&paths, &desktop, "use-item", &use_stone).await.unwrap();
                desktop = saved.unwrap();
                assert_eq!(desktop.care["first"].limits.mood, initial_mood_limit + 5.0);
                assert_eq!(desktop.care["first"].items["stone"], 0);
                let first = serde_json::to_value(&desktop.care["first"]).unwrap();
                desktop.enabled = false;
                assert!(dispatch(&paths, &desktop, "use-item", &use_stone).await.is_err());
                assert!(!desktop.initialize_care().unwrap());
                desktop.enabled = true;
                desktop.pet_id = "second".into();
                assert!(desktop.initialize_care().unwrap());
                let claim = json!({"petId":"second","item":"stone","day":daily["day"]});
                assert!(dispatch(&paths, &desktop, "claim", &claim).await.is_err());
                desktop.pet_id = "first".into();
                assert!(!desktop.initialize_care().unwrap());
                assert_eq!(serde_json::to_value(&desktop.care["first"]).unwrap(), first);
                let restored = crate::core::settings::normalize_app_settings(
                    root.join("app-settings.json"),
                    Some(json!({"desktop":desktop})),
                );
                assert_eq!(serde_json::to_value(&restored.desktop.care["first"]).unwrap(), first);
                let resolved = root.canonicalize().unwrap();
                assert_eq!(resolved.parent(), Some(parent.as_path()));
                std::fs::remove_dir_all(resolved).unwrap();
            });
    }

    #[test]
    fn lists_custom_pets_with_data_urls_and_blocks_traversal() {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let root = parent.join(format!("ai-manager-custom-pet-{}", uuid::Uuid::new_v4()));
        let paths = resolve_app_paths(&root);
        let pet_dir = custom_pets_dir(&paths).join("demo_pet");
        let parts_dir = pet_dir.join("parts");
        std::fs::create_dir_all(&parts_dir).unwrap();
        let png_bytes = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
            .unwrap();
        std::fs::write(parts_dir.join("head.png"), &png_bytes).unwrap();
        std::fs::write(
            parts_dir.join("icon.svg"),
            b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"></svg>",
        )
        .unwrap();
        std::fs::write(root.join("secret.png"), &png_bytes).unwrap();
        std::fs::write(parts_dir.join("bad.txt"), b"not image").unwrap();
        std::fs::write(
            pet_dir.join("pet.json"),
            serde_json::to_string_pretty(&json!({
                "id": "demo_pet",
                "name": "测试宠物",
                "bones": [
                    {
                        "id": "head",
                        "src": "parts/head.png",
                        "slots": {
                            "svg_slot": "parts/icon.svg",
                            "traversal": "../../../secret.png",
                            "wrong_ext": "parts/bad.txt"
                        }
                    }
                ],
                "actions": [
                    { "id": "idle", "name": "待机", "poseSrc": "parts/head.png" }
                ]
            }))
            .unwrap(),
        )
        .unwrap();

        let listed = list_custom_pets(&paths).unwrap();
        let items = listed.as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["id"], "demo_pet");
        assert_eq!(items[0]["source"], "custom");
        assert!(items[0]["bones"][0]["src"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        let slots = items[0]["bones"][0]["slots"].as_object().unwrap();
        assert!(slots["svg_slot"]
            .as_str()
            .unwrap()
            .starts_with("data:image/svg+xml;base64,"));
        assert!(!slots.contains_key("traversal"));
        assert!(!slots.contains_key("wrong_ext"));

        let resolved = root.canonicalize().unwrap();
        assert_eq!(resolved.parent(), Some(parent.as_path()));
        std::fs::remove_dir_all(resolved).unwrap();
    }
}
