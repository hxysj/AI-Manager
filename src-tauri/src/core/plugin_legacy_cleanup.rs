use crate::core::error::ManagerError;
use crate::core::paths::AppPaths;
use rusqlite::OptionalExtension;
use std::path::Path;

pub fn cleanup(paths: &AppPaths) -> Result<(), ManagerError> {
    let connection = crate::core::database::open(paths)?;
    let image_outputs_type = connection
        .query_row(
            "SELECT type FROM sqlite_schema WHERE name = 'image_outputs' AND type IN ('table', 'view')",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    if let Some(object_type) = image_outputs_type {
        connection.execute_batch(match object_type.as_str() {
            "view" => "DROP VIEW image_outputs;",
            _ => "DROP TABLE image_outputs;",
        })?;
    }
    connection.execute_batch(
        "DROP TABLE IF EXISTS image_tasks;
         DROP TABLE IF EXISTS image_tasks_legacy;
         DROP TABLE IF EXISTS image_web_sessions;
         DROP TABLE IF EXISTS image_web_sessions_legacy;
         DROP TABLE IF EXISTS image_web_conversations;
         DROP TABLE IF EXISTS image_outputs_compact;
         DROP TABLE IF EXISTS image_inputs;
         DROP TABLE IF EXISTS image_inputs_compact;
         DROP TABLE IF EXISTS image_assets;
         DROP TABLE IF EXISTS image_prompt_templates;
         DROP TABLE IF EXISTS image_prompt_templates_legacy;
         DROP TABLE IF EXISTS image_prompt_categories;
         DROP TABLE IF EXISTS image_prompt_categories_legacy;
         DROP TABLE IF EXISTS image_prompt_catalog;
         DROP TABLE IF EXISTS web_mcp_goals;
         DROP TABLE IF EXISTS web_mcp_memory;",
    )?;
    drop(connection);

    let workspace_root = Path::new(&paths.workspace_root);
    for dir_name in ["image-outputs", "image-inputs", "lan-share", "git-tool"] {
        remove_legacy_dir(&workspace_root.join(dir_name))?;
    }
    let storage_dir = Path::new(&paths.storage_dir);
    for dir_name in ["zhishu-browser", "browser-assistant", "web-mcp"] {
        remove_legacy_dir(&storage_dir.join(dir_name))?;
    }

    let traffic_profile = Path::new(&paths.user_data_path).join("traffic-profile.sqlite");
    for suffix in ["", "-wal", "-shm", "-journal"] {
        remove_legacy_file(
            &traffic_profile.with_file_name(format!("traffic-profile.sqlite{suffix}")),
        )?;
    }
    Ok(())
}

fn remove_legacy_dir(path: &Path) -> Result<(), ManagerError> {
    if path.try_exists().map_err(|error| {
        ManagerError::System(format!(
            "检查迁移遗留目录失败（{}）：{error}",
            path.display()
        ))
    })? {
        std::fs::remove_dir_all(path).map_err(|error| {
            ManagerError::System(format!(
                "清理迁移遗留目录失败（{}）：{error}",
                path.display()
            ))
        })?;
        eprintln!("[迁移清理] 已删除旧目录：{}", path.display());
    }
    Ok(())
}

fn remove_legacy_file(path: &Path) -> Result<(), ManagerError> {
    if path.try_exists().map_err(|error| {
        ManagerError::System(format!(
            "检查迁移遗留文件失败（{}）：{error}",
            path.display()
        ))
    })? {
        std::fs::remove_file(path).map_err(|error| {
            ManagerError::System(format!(
                "清理迁移遗留文件失败（{}）：{error}",
                path.display()
            ))
        })?;
        eprintln!("[迁移清理] 已删除旧文件：{}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::cleanup;
    use crate::core::database::open;
    use crate::core::paths::resolve_app_paths;
    use std::path::Path;

    #[test]
    fn removes_extracted_plugin_legacy_tables_and_files() {
        for image_outputs_sql in [
            "CREATE TABLE image_outputs(id TEXT PRIMARY KEY);",
            "CREATE VIEW image_outputs AS SELECT 1 AS id;",
        ] {
            let root = std::env::temp_dir()
                .join(format!("plugin-legacy-cleanup-{}", uuid::Uuid::new_v4()));
            let paths = resolve_app_paths(&root);
            let connection = open(&paths).unwrap();
            connection
                .execute_batch(&format!(
                    "CREATE TABLE image_tasks(id TEXT PRIMARY KEY);
                     CREATE TABLE image_inputs(id TEXT PRIMARY KEY);
                     CREATE TABLE web_mcp_goals(id TEXT PRIMARY KEY);
                     CREATE TABLE web_mcp_memory(id TEXT PRIMARY KEY);
                     {image_outputs_sql}"
                ))
                .unwrap();
            drop(connection);

            for dir_name in ["image-outputs", "image-inputs", "lan-share", "git-tool"] {
                let dir = Path::new(&paths.workspace_root).join(dir_name);
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("legacy.json"), "{}").unwrap();
            }
            for dir_name in ["zhishu-browser", "browser-assistant", "web-mcp"] {
                let dir = Path::new(&paths.storage_dir).join(dir_name);
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("legacy.json"), "{}").unwrap();
            }
            for suffix in ["", "-wal", "-shm", "-journal"] {
                std::fs::write(
                    root.join(format!("traffic-profile.sqlite{suffix}")),
                    "legacy",
                )
                .unwrap();
            }

            cleanup(&paths).unwrap();
            crate::core::database::initialize(&paths).unwrap();

            let connection = open(&paths).unwrap();
            let legacy_objects = connection
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_schema WHERE name IN ('image_tasks', 'image_inputs', 'image_outputs', 'web_mcp_goals', 'web_mcp_memory')",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap();
            assert_eq!(legacy_objects, 0);
            drop(connection);
            for dir_name in ["image-outputs", "image-inputs", "lan-share", "git-tool"] {
                assert!(!Path::new(&paths.workspace_root).join(dir_name).exists());
            }
            for dir_name in ["zhishu-browser", "browser-assistant", "web-mcp"] {
                assert!(!Path::new(&paths.storage_dir).join(dir_name).exists());
            }
            for suffix in ["", "-wal", "-shm", "-journal"] {
                assert!(!root
                    .join(format!("traffic-profile.sqlite{suffix}"))
                    .exists());
            }
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}
