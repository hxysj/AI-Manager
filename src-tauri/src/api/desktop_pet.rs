use crate::core::{
    error::ManagerError,
    paths::{path_text, AppPaths},
};
use base64::Engine;
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use tauri_plugin_opener::OpenerExt;

const MAX_CUSTOM_PET_ASSET_BYTES: u64 = 10 * 1024 * 1024;
const MAX_CUSTOM_PET_JSON_BYTES: u64 = 2 * 1024 * 1024;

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
        || trimmed.starts_with("data:application/octet-stream;base64,")
    {
        return (trimmed.len() <= 14_000_000).then(|| trimmed.to_string());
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
        "riv" => "application/octet-stream",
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
        "application/octet-stream" => bytes.starts_with(b"RIVE"),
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

        if let Some(preview_src) = object
            .get("previewSrc")
            .and_then(Value::as_str)
            .map(str::to_owned)
        {
            let resolved =
                read_pet_asset_data_url(&canonical_pet_dir, &preview_src).unwrap_or_default();
            object.insert("previewSrc".into(), json!(resolved));
        }
        if let Some(rive_obj) = object.get_mut("rive").and_then(Value::as_object_mut) {
            if let Some(rive_src) = rive_obj
                .get("src")
                .and_then(Value::as_str)
                .map(str::to_owned)
            {
                let resolved =
                    read_pet_asset_data_url(&canonical_pet_dir, &rive_src).unwrap_or_default();
                rive_obj.insert("src".into(), json!(resolved));
            }
        }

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

fn resolve_plugin_pet_asset_url(
    canonical_pet_dir: &Path,
    plugin_id: &str,
    version: &str,
    pet_dir_name: &str,
    rel_path: &str,
) -> Option<String> {
    let trimmed = rel_path.trim();
    if trimmed.is_empty() {
        return Some(String::new());
    }
    if trimmed.starts_with("http://mt-plugin.localhost/")
        || trimmed.starts_with("mt-plugin://localhost/")
    {
        return Some(trimmed.to_string());
    }
    if trimmed.contains('\0') {
        return None;
    }
    let normalized = trimmed.replace('\\', "/");
    let normalized = normalized.strip_prefix("./").unwrap_or(&normalized);
    let candidate_rel = Path::new(normalized);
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
    if !matches!(ext.as_str(), "png" | "webp" | "svg" | "riv") {
        return None;
    }
    let joined = canonical_pet_dir.join(candidate_rel);
    let canonical_file = joined.canonicalize().ok()?;
    if !canonical_file.starts_with(canonical_pet_dir) || !canonical_file.is_file() {
        return None;
    }
    let rel_url = format!("assets/pets/{pet_dir_name}/{normalized}");
    Some(super::plugins::build_asset_url(plugin_id, version, &rel_url))
}

fn hydrate_bone_urls(
    canonical_pet_dir: &Path,
    plugin_id: &str,
    version: &str,
    pet_dir_name: &str,
    bones: &mut Value,
) {
    let Some(items) = bones.as_array_mut() else {
        return;
    };
    for bone in items {
        let Some(object) = bone.as_object_mut() else {
            continue;
        };
        if let Some(src) = object.get("src").and_then(Value::as_str).map(str::to_owned) {
            let resolved = resolve_plugin_pet_asset_url(
                canonical_pet_dir,
                plugin_id,
                version,
                pet_dir_name,
                &src,
            )
            .unwrap_or_default();
            object.insert("src".into(), json!(resolved));
        }
        if let Some(slots) = object.get_mut("slots").and_then(Value::as_object_mut) {
            let mut next_slots = serde_json::Map::new();
            for (slot_key, rel_value) in slots.iter() {
                if let Some(rel) = rel_value.as_str() {
                    if let Some(url) = resolve_plugin_pet_asset_url(
                        canonical_pet_dir,
                        plugin_id,
                        version,
                        pet_dir_name,
                        rel,
                    ) {
                        if !url.is_empty() {
                            next_slots.insert(slot_key.clone(), json!(url));
                        }
                    }
                }
            }
            *slots = next_slots;
        }
        if let Some(children) = object.get_mut("children") {
            hydrate_bone_urls(canonical_pet_dir, plugin_id, version, pet_dir_name, children);
        }
    }
}

pub(crate) fn list_plugin_pets(paths: &AppPaths) -> Result<Value, ManagerError> {
    let plugin_id = "desktop-pets";
    let Some((version, assets_dir)) =
        super::plugins::asset_plugin_info(Path::new(&paths.user_data_path), plugin_id)
    else {
        return Ok(json!({ "pluginId": plugin_id, "version": "", "pets": [] }));
    };
    let pets_root = assets_dir.join("pets");
    if !pets_root.is_dir() {
        return Ok(json!({ "pluginId": plugin_id, "version": version, "pets": [] }));
    }
    let canonical_root = pets_root.canonicalize()?;
    let mut pets = Vec::new();
    for entry in std::fs::read_dir(&canonical_root)?.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let Ok(canonical_pet_dir) = entry.path().canonicalize() else {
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
        let Ok(text) = std::fs::read_to_string(&canonical_config) else {
            continue;
        };
        let Ok(mut config) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(object) = config.as_object_mut() else {
            continue;
        };
        let resolved_id = object
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| is_safe_pet_id(id))
            .map(str::to_owned)
            .unwrap_or_else(|| dir_name.clone());
        object.insert("id".into(), json!(resolved_id));
        object.insert("source".into(), json!("plugin"));
        object.insert("pluginVersion".into(), json!(version));
        if let Some(preview) = object
            .get("previewSrc")
            .and_then(Value::as_str)
            .map(str::to_owned)
        {
            let resolved = resolve_plugin_pet_asset_url(
                &canonical_pet_dir,
                plugin_id,
                &version,
                &dir_name,
                &preview,
            )
            .unwrap_or_default();
            object.insert("previewSrc".into(), json!(resolved));
        }
        if let Some(rive_src) = object
            .get("rive")
            .and_then(|rive| rive.get("src"))
            .and_then(Value::as_str)
            .map(str::to_owned)
        {
            let resolved = resolve_plugin_pet_asset_url(
                &canonical_pet_dir,
                plugin_id,
                &version,
                &dir_name,
                &rive_src,
            )
            .unwrap_or_default();
            if let Some(rive_obj) = object.get_mut("rive").and_then(Value::as_object_mut) {
                rive_obj.insert("src".into(), json!(resolved));
            }
        }
        if let Some(bones) = object.get_mut("bones") {
            hydrate_bone_urls(&canonical_pet_dir, plugin_id, &version, &dir_name, bones);
        }
        if let Some(actions) = object.get_mut("actions").and_then(Value::as_array_mut) {
            for action in actions {
                if let Some(act_obj) = action.as_object_mut() {
                    for key in ["poseSrc", "staticOverlaySrc"] {
                        if let Some(rel) = act_obj
                            .get(key)
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                        {
                            let resolved = resolve_plugin_pet_asset_url(
                                &canonical_pet_dir,
                                plugin_id,
                                &version,
                                &dir_name,
                                &rel,
                            )
                            .unwrap_or_default();
                            act_obj.insert(key.into(), json!(resolved));
                        }
                    }
                }
            }
        }
        pets.push((resolved_id, config));
    }
    pets.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(json!({
        "pluginId": plugin_id,
        "version": version,
        "pets": pets.into_iter().map(|(_, config)| config).collect::<Vec<_>>()
    }))
}

pub(crate) async fn dispatch(paths: &AppPaths, action: &str) -> Result<Value, ManagerError> {
    if action == "list-custom" {
        let paths = paths.clone();
        return tauri::async_runtime::spawn_blocking(move || list_custom_pets(&paths))
            .await
            .map_err(|error| ManagerError::System(error.to_string()))?;
    }
    if action == "list-plugin" {
        let paths = paths.clone();
        return tauri::async_runtime::spawn_blocking(move || list_plugin_pets(&paths))
            .await
            .map_err(|error| ManagerError::System(error.to_string()))?;
    }
    Err(ManagerError::UnknownChannel(format!("desktop-pet:{action}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::resolve_app_paths;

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

    #[test]
    fn lists_custom_rive_pets_and_validates_rive_header() {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let root = parent.join(format!("ai-manager-rive-pet-{}", uuid::Uuid::new_v4()));
        let paths = resolve_app_paths(&root);
        let pet_dir = custom_pets_dir(&paths).join("rive_pet");
        std::fs::create_dir_all(&pet_dir).unwrap();
        let png_bytes = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
            .unwrap();
        std::fs::write(pet_dir.join("preview.png"), &png_bytes).unwrap();
        std::fs::write(pet_dir.join("character.riv"), b"RIVE\x07\x00\x00\x00demo").unwrap();
        std::fs::write(pet_dir.join("fake.riv"), b"NOT_RIVE_DATA").unwrap();
        std::fs::write(
            pet_dir.join("pet.json"),
            serde_json::to_string_pretty(&json!({
                "schemaVersion": 3,
                "id": "rive_pet",
                "renderer": "rive",
                "name": "Rive 测试宠物",
                "previewSrc": "preview.png",
                "rive": { "src": "character.riv", "stateMachine": "PetFSM" },
                "actions": [{ "id": "idle", "name": "待机", "code": 0 }]
            }))
            .unwrap(),
        )
        .unwrap();

        let bad_dir = custom_pets_dir(&paths).join("bad_rive_pet");
        std::fs::create_dir_all(&bad_dir).unwrap();
        std::fs::write(bad_dir.join("fake.riv"), b"NOT_RIVE_DATA").unwrap();
        std::fs::write(
            bad_dir.join("pet.json"),
            serde_json::to_string_pretty(&json!({
                "id": "bad_rive_pet",
                "renderer": "rive",
                "rive": { "src": "fake.riv" },
                "actions": [{ "id": "idle", "code": 0 }]
            }))
            .unwrap(),
        )
        .unwrap();

        let listed = list_custom_pets(&paths).unwrap();
        let items = listed.as_array().unwrap();
        let good = items.iter().find(|item| item["id"] == "rive_pet").unwrap();
        assert!(good["rive"]["src"]
            .as_str()
            .unwrap()
            .starts_with("data:application/octet-stream;base64,"));
        assert!(good["previewSrc"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        let bad = items.iter().find(|item| item["id"] == "bad_rive_pet").unwrap();
        assert_eq!(bad["rive"]["src"], "");

        let resolved = root.canonicalize().unwrap();
        assert_eq!(resolved.parent(), Some(parent.as_path()));
        std::fs::remove_dir_all(resolved).unwrap();
    }
}
