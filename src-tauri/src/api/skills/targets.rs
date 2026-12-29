use crate::api::{agy, antigravity, workbuddy};
use crate::core::paths::{home_path, path_text};
use crate::core::workbuddy_store::{self, WorkBuddyDomain};
use crate::core::paths::AppPaths;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

pub(crate) const BUILTIN_EXTENSION_TARGET_IDS: &[&str] = &[
    "workbuddy",
    "workbuddy-ai",
    "antigravity",
    "antigravity-cli",
    "antigravity-legacy",
];

pub(crate) fn is_builtin_extension_target_id(id: &str) -> bool {
    BUILTIN_EXTENSION_TARGET_IDS.contains(&id)
}

/// 发现仅用于 Skills 管理的客户端目标（WorkBuddy / WorkBuddy AI / Antigravity / AGY CLI）。
/// 这些目标均标记 `skillsOnly: true`，避免影响 Rules / Sessions / Tray / Providers 等模块。
pub(crate) fn current_extension_targets(paths: &AppPaths) -> Vec<Value> {
    let mut targets = Vec::new();
    let home = home_path();
    let wb_config = workbuddy_store::read_config(paths);

    // WorkBuddy 国内版 / WorkBuddy AI 国际版
    for (id, name, domain, custom_client) in [
        (
            "workbuddy",
            "WorkBuddy",
            WorkBuddyDomain::Domestic,
            wb_config.domestic_client_path.as_str(),
        ),
        (
            "workbuddy-ai",
            "WorkBuddy AI",
            WorkBuddyDomain::International,
            wb_config.ai_client_path.as_str(),
        ),
    ] {
        let config_dir = workbuddy::detect::default_data_root(domain);
        if config_dir.as_os_str().is_empty() {
            continue;
        }
        let skills_dir = config_dir.join("skills");
        let client_path = workbuddy::detect::find_client_executable(domain, custom_client);
        let installed = client_path.is_some() || config_dir.is_dir() || skills_dir.is_dir();

        targets.push(json!({
            "id": id,
            "type": id,
            "name": name,
            "icon": "codebuddy.svg",
            "configPath": path_text(&config_dir),
            "skillsPath": path_text(&skills_dir),
            "sessionsPath": "",
            "sessionPaths": [],
            "executablePath": client_path.as_ref().map(path_text).unwrap_or_default(),
            "version": "",
            "installed": installed,
            "skillsOnly": true
        }));
    }

    // Antigravity (AGY)
    if home.is_absolute() {
        let gemini_dir = home.join(".gemini");
        let installed_agy_clients = antigravity::installed_clients();
        let desktop_installed = !installed_agy_clients.is_empty();
        let desktop_exe = installed_agy_clients
            .first()
            .and_then(|item| item.get("configPath"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let desktop_version = installed_agy_clients
            .first()
            .and_then(|item| item.get("version"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        let config_dir = gemini_dir.join("config");
        let config_skills_dir = config_dir.join("skills");
        let antigravity_installed =
            desktop_installed || config_dir.is_dir() || config_skills_dir.is_dir();
        targets.push(json!({
            "id": "antigravity",
            "type": "antigravity",
            "name": "Antigravity",
            "icon": "antigravity.svg",
            "configPath": path_text(&config_dir),
            "skillsPath": path_text(&config_skills_dir),
            "sessionsPath": "",
            "sessionPaths": [],
            "executablePath": desktop_exe,
            "version": desktop_version,
            "installed": antigravity_installed,
            "skillsOnly": true
        }));

        let cli_dir = gemini_dir.join("antigravity-cli");
        let cli_skills_dir = cli_dir.join("skills");
        let agy_cli_configured = agy::cli::get_configured_path();
        let agy_cli = agy::cli::resolve_cli(&agy_cli_configured);
        if agy_cli.is_some() || cli_dir.is_dir() || cli_skills_dir.is_dir() {
            targets.push(json!({
                "id": "antigravity-cli",
                "type": "antigravity-cli",
                "name": "Antigravity CLI",
                "icon": "antigravity.svg",
                "configPath": path_text(&cli_dir),
                "skillsPath": path_text(&cli_skills_dir),
                "sessionsPath": "",
                "sessionPaths": [],
                "executablePath": agy_cli.map(|item| path_text(item.path)).unwrap_or_default(),
                "version": "",
                "installed": true,
                "skillsOnly": true
            }));
        }

        // 仅在本机已存在旧版兼容目录 ~/.gemini/antigravity/skills 时展示
        let legacy_dir = gemini_dir.join("antigravity");
        let legacy_skills_dir = legacy_dir.join("skills");
        if legacy_skills_dir.is_dir() {
            targets.push(json!({
                "id": "antigravity-legacy",
                "type": "antigravity-legacy",
                "name": "Antigravity (旧版)",
                "icon": "antigravity.svg",
                "configPath": path_text(&legacy_dir),
                "skillsPath": path_text(&legacy_skills_dir),
                "sessionsPath": "",
                "sessionPaths": [],
                "executablePath": "",
                "version": "",
                "installed": true,
                "skillsOnly": true
            }));
        }
    }

    targets
}

/// 规范化 skills 目录的真实物理路径（不存在时向上解析最近的已存在祖先目录）。
pub(crate) fn canonical_skills_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = Path::new(trimmed);
    let resolved = match std::fs::canonicalize(path) {
        Ok(canonical) => canonical,
        Err(_) => {
            let mut missing = Vec::new();
            let mut current = path;
            let base = loop {
                if current.exists() {
                    if let Ok(canonical) = std::fs::canonicalize(current) {
                        break Some(canonical);
                    }
                }
                let Some(name) = current.file_name() else {
                    break None;
                };
                missing.push(name.to_os_string());
                match current.parent() {
                    Some(parent) if !parent.as_os_str().is_empty() => current = parent,
                    _ => break None,
                }
            };
            match base {
                Some(mut base) => {
                    for part in missing.into_iter().rev() {
                        base.push(part);
                    }
                    base
                }
                None => path.components().collect::<PathBuf>(),
            }
        }
    };
    Some(strip_verbatim_prefix(resolved))
}

fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

pub(crate) fn normalized_skills_dir_key(raw: &str) -> Option<String> {
    let canonical = canonical_skills_path(raw)?;
    let mut normalized = canonical
        .components()
        .filter_map(|component| match component {
            Component::CurDir => None,
            other => Some(other.as_os_str().to_string_lossy().into_owned()),
        })
        .collect::<Vec<_>>()
        .join("/");
    if cfg!(windows) {
        normalized = normalized.to_lowercase();
    }
    Some(normalized)
}

/// 解析每个目标的真实 `skillsPath` 并标记共享物理目录分组信息。
pub(crate) fn annotate_shared_skills_dirs(targets: &mut [Value]) {
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    let mut resolved_paths: Vec<Option<(String, String)>> = vec![None; targets.len()];

    for (index, target) in targets.iter().enumerate() {
        let raw = target
            .get("skillsPath")
            .and_then(Value::as_str)
            .unwrap_or("");
        if let (Some(canonical), Some(key)) =
            (canonical_skills_path(raw), normalized_skills_dir_key(raw))
        {
            groups.entry(key.clone()).or_default().push(index);
            resolved_paths[index] = Some((path_text(canonical), key));
        }
    }

    let snapshot = targets
        .iter()
        .map(|target| {
            (
                target
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                target
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                target
                    .get("installed")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            )
        })
        .collect::<Vec<_>>();

    for (index, target) in targets.iter_mut().enumerate() {
        let Some((display_path, key)) = resolved_paths[index].clone() else {
            target["canonicalSkillsPath"] = json!("");
            target["isSharedSkillsDir"] = json!(false);
            target["sharedPrimaryTargetId"] = json!("");
            target["sharedWith"] = json!([]);
            target["sharedWithNames"] = json!([]);
            target["sharedInherited"] = json!(false);
            continue;
        };

        target["canonicalSkillsPath"] = json!(display_path);
        let group = groups.get(&key).map(Vec::as_slice).unwrap_or(&[]);
        if group.len() > 1 {
            let primary_index = group
                .iter()
                .copied()
                .find(|&idx| snapshot[idx].2)
                .unwrap_or(group[0]);
            let primary_id = snapshot[primary_index].0.clone();
            let self_id = snapshot[index].0.clone();
            let other_ids = group
                .iter()
                .filter(|&&idx| idx != index)
                .map(|&idx| snapshot[idx].0.clone())
                .collect::<Vec<_>>();
            let other_names = group
                .iter()
                .filter(|&&idx| idx != index)
                .map(|&idx| snapshot[idx].1.clone())
                .collect::<Vec<_>>();

            target["isSharedSkillsDir"] = json!(true);
            target["sharedPrimaryTargetId"] = json!(primary_id);
            target["sharedWith"] = json!(other_ids);
            target["sharedWithNames"] = json!(other_names);
            target["sharedInherited"] = json!(self_id != primary_id);
        } else {
            target["isSharedSkillsDir"] = json!(false);
            target["sharedPrimaryTargetId"] = json!("");
            target["sharedWith"] = json!([]);
            target["sharedWithNames"] = json!([]);
            target["sharedInherited"] = json!(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_targets_pointing_to_same_canonical_skills_dir() {
        let root = std::env::temp_dir().join(format!(
            "ai-manager-shared-skills-{}",
            uuid::Uuid::new_v4()
        ));
        let real_skills = root.join("agents/skills");
        let link_a = root.join("wb/skills");
        let link_b = root.join("wb-ai/skills");
        let separate = root.join("claude/skills");
        std::fs::create_dir_all(&real_skills).unwrap();
        std::fs::create_dir_all(link_a.parent().unwrap()).unwrap();
        std::fs::create_dir_all(link_b.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&separate).unwrap();

        tauri::async_runtime::block_on(super::super::create_junction(&real_skills, &link_a))
            .unwrap();
        tauri::async_runtime::block_on(super::super::create_junction(&real_skills, &link_b))
            .unwrap();

        let mut targets = vec![
            json!({
                "id": "workbuddy",
                "name": "WorkBuddy",
                "skillsPath": path_text(&link_a),
                "installed": true
            }),
            json!({
                "id": "workbuddy-ai",
                "name": "WorkBuddy AI",
                "skillsPath": path_text(&link_b),
                "installed": true
            }),
            json!({
                "id": "claude",
                "name": "Claude",
                "skillsPath": path_text(&separate),
                "installed": true
            }),
        ];

        annotate_shared_skills_dirs(&mut targets);

        assert_eq!(targets[0]["isSharedSkillsDir"], true);
        assert_eq!(targets[0]["sharedPrimaryTargetId"], "workbuddy");
        assert_eq!(targets[0]["sharedInherited"], false);
        assert_eq!(targets[0]["sharedWith"], json!(["workbuddy-ai"]));
        assert_eq!(targets[0]["sharedWithNames"], json!(["WorkBuddy AI"]));

        assert_eq!(targets[1]["isSharedSkillsDir"], true);
        assert_eq!(targets[1]["sharedPrimaryTargetId"], "workbuddy");
        assert_eq!(targets[1]["sharedInherited"], true);
        assert_eq!(targets[1]["sharedWith"], json!(["workbuddy"]));
        assert_eq!(targets[1]["sharedWithNames"], json!(["WorkBuddy"]));

        assert_eq!(targets[2]["isSharedSkillsDir"], false);
        assert_eq!(targets[2]["sharedWith"], json!([]));

        let resolved_real = strip_verbatim_prefix(real_skills.canonicalize().unwrap());
        assert_eq!(
            normalized_skills_dir_key(targets[0]["canonicalSkillsPath"].as_str().unwrap()),
            normalized_skills_dir_key(&path_text(&resolved_real))
        );

        let _ = std::fs::remove_dir(&link_a);
        let _ = std::fs::remove_dir(&link_b);
        let resolved_root = root.canonicalize().unwrap();
        assert!(resolved_root.starts_with(std::env::temp_dir().canonicalize().unwrap()));
        std::fs::remove_dir_all(resolved_root).unwrap();
    }

    #[test]
    fn canonical_skills_path_handles_missing_leaf_directories() {
        let root = std::env::temp_dir().join(format!(
            "ai-manager-shared-missing-{}",
            uuid::Uuid::new_v4()
        ));
        let real_parent = root.join("gemini-real");
        let linked_parent = root.join("gemini-link");
        std::fs::create_dir_all(&real_parent).unwrap();
        tauri::async_runtime::block_on(super::super::create_junction(&real_parent, &linked_parent))
            .unwrap();

        let missing_a = real_parent.join("config/skills");
        let missing_b = linked_parent.join("config/skills");

        let mut targets = vec![
            json!({ "id": "a", "name": "A", "skillsPath": path_text(&missing_a), "installed": true }),
            json!({ "id": "b", "name": "B", "skillsPath": path_text(&missing_b), "installed": true }),
        ];
        annotate_shared_skills_dirs(&mut targets);

        assert_eq!(targets[0]["isSharedSkillsDir"], true);
        assert_eq!(targets[1]["isSharedSkillsDir"], true);

        let _ = std::fs::remove_dir(&linked_parent);
        let resolved_root = root.canonicalize().unwrap();
        assert!(resolved_root.starts_with(std::env::temp_dir().canonicalize().unwrap()));
        std::fs::remove_dir_all(resolved_root).unwrap();
    }
}
