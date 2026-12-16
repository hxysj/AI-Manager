use super::{
    copy_dir_all, create_skill_signature, create_temp_dir, extract_zip_archive, non_empty_slug,
    parse_skill, refresh_skills_state, remove_dir_all_if_exists, scan_root_collect, string_value,
};
use crate::core::error::ManagerError;
use crate::core::paths::{path_text, AppPaths};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub(crate) async fn import_from_zip(
    paths: &AppPaths,
    state: &mut Value,
    payload: Value,
) -> Result<Value, ManagerError> {
    let batch = payload.get("zipPaths");
    let zip_paths: Vec<String> = match batch {
        Some(zip_paths) => serde_json::from_value(zip_paths.clone())?,
        None => vec![string_value(payload.get("zipPath").or(Some(&payload)))],
    };
    if zip_paths.is_empty() || (batch.is_none() && zip_paths[0].is_empty()) {
        return Err(ManagerError::System("请选择 Skill ZIP 压缩包".into()));
    }

    let mut import = LocalSkillImport::new(state);
    for zip_path in zip_paths {
        if let Err(error) = import.import_archive(paths, &zip_path).await {
            if batch.is_none() {
                if !import.imported.is_empty() {
                    refresh_skills_state(paths, state).await?;
                }
                return Err(error);
            }
            import.record_error(zip_path, error);
        }
    }
    if !import.imported.is_empty() || !import.skipped.is_empty() {
        refresh_skills_state(paths, state).await?;
    }
    if batch.is_none() {
        return Ok(json!({"imported": import.imported, "skipped": import.skipped}));
    }
    Ok(import.into_result())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::{ensure_app_directories, resolve_app_paths};
    use std::io::Write;

    fn write_zip(path: &Path, entries: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, content) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn imports_parent_and_single_skill_directories() {
        tauri::async_runtime::block_on(async {
            let temp = std::env::temp_dir();
            let root = create_temp_dir(&path_text(temp), "skill-directory-test")
                .await
                .unwrap();
            let paths = resolve_app_paths(&root);
            ensure_app_directories(&paths).await.unwrap();
            let parent = root.join("多个 Skills");
            let first = parent.join("first");
            let second = parent.join("nested/second");
            std::fs::create_dir_all(first.join("references")).unwrap();
            std::fs::create_dir_all(&second).unwrap();
            std::fs::write(first.join("SKILL.md"), "---\nname: first\n---\nFirst").unwrap();
            std::fs::write(first.join("references/help.txt"), "Reference").unwrap();
            std::fs::write(second.join("SKILL.md"), "---\nname: second\n---\nSecond").unwrap();
            let mut state = json!({});

            let single = import_from_directory(
                &paths,
                &mut state,
                json!({"directoryPath": path_text(&first)}),
            )
            .await
            .unwrap();
            assert_eq!(single["imported"][0]["name"], "first");
            assert_eq!(
                std::fs::read_to_string(
                    Path::new(&paths.skills_dir).join("first/references/help.txt")
                )
                .unwrap(),
                "Reference"
            );
            let batch = import_from_directory(
                &paths,
                &mut state,
                json!({"directoryPath": path_text(&parent)}),
            )
            .await
            .unwrap();
            assert_eq!(batch["imported"][0]["name"], "second");
            assert_eq!(batch["skipped"][0]["name"], "first");
            assert_eq!(state["skills"].as_array().unwrap().len(), 2);
            assert!(first.join("SKILL.md").is_file());
            assert!(second.join("SKILL.md").is_file());
            assert_eq!(std::fs::read_dir(&paths.temp_dir).unwrap().count(), 0);
            std::fs::remove_dir_all(root).unwrap();
        });
    }

    #[test]
    fn imports_multiple_zip_files_and_reports_failures_without_overwriting() {
        tauri::async_runtime::block_on(async {
            let temp = std::env::temp_dir();
            let root = create_temp_dir(&path_text(temp), "skill-zip-test")
                .await
                .unwrap();
            let paths = resolve_app_paths(&root);
            ensure_app_directories(&paths).await.unwrap();
            let first = root.join("第一个 ZIP.zip");
            let invalid = root.join("invalid.zip");
            let conflict = root.join("conflict.zip");
            let last = root.join("last.ZIP");
            let legacy = root.join("legacy.zip");
            let first_manifest = "---\nname: first\n---\nFirst";
            write_zip(&first, &[("SKILL.md", first_manifest)]);
            std::fs::write(&invalid, "Invalid ZIP").unwrap();
            write_zip(
                &conflict,
                &[("SKILL.md", "---\nname: first\n---\nConflict")],
            );
            write_zip(
                &last,
                &[
                    ("folder/dup/SKILL.md", first_manifest),
                    ("folder/second/SKILL.md", "---\nname: second\n---\nSecond"),
                ],
            );
            write_zip(&legacy, &[("SKILL.md", "---\nname: legacy\n---\nLegacy")]);
            let mut state = json!({});

            let result = import_from_zip(
                &paths,
                &mut state,
                json!({"zipPaths": [path_text(&first), path_text(&invalid), path_text(&conflict), path_text(&last)]}),
            )
            .await
            .unwrap();
            assert_eq!(result["imported"].as_array().unwrap().len(), 2);
            assert_eq!(result["skipped"][0]["name"], "first");
            assert_eq!(result["errors"].as_array().unwrap().len(), 2);
            assert_eq!(result["errors"][0]["sourcePath"], path_text(&invalid));
            assert!(result["errors"][1]["message"]
                .as_str()
                .unwrap()
                .contains("Skill 名称已存在"));
            assert_eq!(
                std::fs::read_to_string(Path::new(&paths.skills_dir).join("first/SKILL.md"))
                    .unwrap(),
                first_manifest
            );
            assert_eq!(state["skills"].as_array().unwrap().len(), 2);

            let result =
                import_from_zip(&paths, &mut state, json!({"zipPath": path_text(&legacy)}))
                    .await
                    .unwrap();
            assert_eq!(result["imported"][0]["name"], "legacy");
            assert_eq!(std::fs::read_dir(&paths.temp_dir).unwrap().count(), 0);
            std::fs::remove_dir_all(root).unwrap();
        });
    }
}

pub(crate) async fn import_from_directory(
    paths: &AppPaths,
    state: &mut Value,
    payload: Value,
) -> Result<Value, ManagerError> {
    let directory_path = string_value(payload.get("directoryPath").or(Some(&payload)));
    let source = Path::new(&directory_path);
    if directory_path.is_empty() || !source.is_dir() {
        return Err(ManagerError::System("请选择存在的 Skill 目录".into()));
    }

    let temp_root = create_temp_dir(&paths.temp_dir, "monkey-thief-skill").await?;
    let mut import = LocalSkillImport::new(state);
    let result = import.import_root(paths, source, &temp_root).await;
    let _ = remove_dir_all_if_exists(&temp_root).await;
    if let Err(error) = result {
        if import.imported.is_empty() {
            return Err(error);
        }
        import.record_error(directory_path, error);
    }
    refresh_skills_state(paths, state).await?;
    Ok(import.into_result())
}

struct LocalSkillImport {
    known_skills: HashMap<String, Value>,
    imported: Vec<Value>,
    skipped: Vec<Value>,
    errors: Vec<Value>,
}

impl LocalSkillImport {
    fn new(state: &Value) -> Self {
        let known_skills = state["skills"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|skill| (string_value(skill.get("name")), skill.clone()))
            .collect();
        Self {
            known_skills,
            imported: Vec::new(),
            skipped: Vec::new(),
            errors: Vec::new(),
        }
    }

    fn record_error(&mut self, source_path: String, error: ManagerError) {
        self.errors.push(json!({
            "sourcePath": source_path,
            "message": error.to_string()
        }));
    }

    fn into_result(self) -> Value {
        json!({
            "imported": self.imported,
            "skipped": self.skipped,
            "errors": self.errors
        })
    }

    async fn import_archive(
        &mut self,
        paths: &AppPaths,
        zip_path: &str,
    ) -> Result<(), ManagerError> {
        let source = Path::new(zip_path);
        if !source
            .extension()
            .and_then(|value| value.to_str())
            .is_some_and(|value| value.eq_ignore_ascii_case("zip"))
        {
            return Err(ManagerError::System("只能导入 ZIP 压缩包".into()));
        }
        if !source.is_file() {
            return Err(ManagerError::System("ZIP 压缩包不存在".into()));
        }

        let temp_root = create_temp_dir(&paths.temp_dir, "monkey-thief-skill").await?;
        let result = async {
            let extracted = temp_root.join(format!("skill-{}", uuid::Uuid::new_v4()));
            let zip_path = source.to_path_buf();
            let extract_path = extracted.clone();
            tauri::async_runtime::spawn_blocking(move || {
                extract_zip_archive(&zip_path, &extract_path)
            })
            .await
            .map_err(|error| ManagerError::System(error.to_string()))??;
            self.import_root(paths, &extracted, &temp_root).await
        }
        .await;
        let _ = remove_dir_all_if_exists(&temp_root).await;
        result
    }

    async fn import_root(
        &mut self,
        paths: &AppPaths,
        source: &Path,
        temp_root: &Path,
    ) -> Result<(), ManagerError> {
        let scanned = scan_root_collect(source, Value::Null)?;
        if scanned.is_empty() {
            return Err(ManagerError::System("所选来源中未找到 SKILL.md".into()));
        }

        let managed_root = Path::new(&paths.skills_dir);
        let canonical_managed = managed_root.canonicalize()?;
        let canonical_temp = temp_root.canonicalize()?;
        let staging = temp_root.join("staging");
        let mut seen_names = HashSet::new();
        let mut seen_directories = HashSet::new();
        let mut planned = Vec::new();
        let mut skipped = Vec::new();

        for item in scanned {
            let source_path = PathBuf::from(&item.skill_root);
            if !std::fs::symlink_metadata(source_path.join("SKILL.md"))?.is_file() {
                return Err(ManagerError::System(format!(
                    "SKILL.md 必须是普通文件：{}",
                    item.skill_root
                )));
            }
            let parsed = parse_skill(&item.skill_root, Value::Null)?;
            let name = string_value(parsed.get("name"));
            if !seen_names.insert(name.clone()) {
                return Err(ManagerError::System(format!(
                    "来源中存在重复 Skill 名称：{name}"
                )));
            }
            if let Some(existing) = self.known_skills.get(&name) {
                if create_skill_signature(&parsed)? == create_skill_signature(existing)? {
                    skipped.push(json!({"name": name, "reason": "same-signature"}));
                    continue;
                }
                return Err(ManagerError::System(format!(
                    "Skill 名称已存在，请先处理同名 Skill：{name}"
                )));
            }

            let canonical_source = source_path.canonicalize()?;
            if canonical_managed.starts_with(&canonical_source)
                || canonical_temp.starts_with(&canonical_source)
            {
                return Err(ManagerError::System(format!(
                    "请选择具体的 Skill 目录，来源包含应用的管理目录：{}",
                    item.skill_root
                )));
            }
            let fallback = source_path
                .file_name()
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or_else(|| format!("skill-{}", uuid::Uuid::new_v4()));
            let directory_name = non_empty_slug(&name, &fallback);
            let managed_path = managed_root.join(&directory_name);
            let directory_key = if cfg!(windows) {
                directory_name.to_lowercase()
            } else {
                directory_name
            };
            if managed_path.try_exists()? || !seen_directories.insert(directory_key) {
                return Err(ManagerError::System(format!(
                    "Skill 目标目录有冲突：{}",
                    path_text(&managed_path)
                )));
            }
            planned.push((name, parsed, source_path, managed_path));
        }

        // 先把同一来源的 Skill 复制完整，再移入集中目录。
        for (index, (_, _, source_path, _)) in planned.iter().enumerate() {
            copy_dir_all(source_path, &staging.join(index.to_string())).await?;
        }

        self.skipped.extend(skipped);
        for (index, (name, mut parsed, _, managed_path)) in planned.into_iter().enumerate() {
            tokio::fs::rename(staging.join(index.to_string()), &managed_path).await?;
            parsed["sourcePath"] = json!(path_text(&managed_path));
            self.imported.push(json!({
                "name": name,
                "sourcePath": parsed["sourcePath"]
            }));
            self.known_skills.insert(name, parsed);
        }
        Ok(())
    }
}
