use super::AssistantContext;
use crate::{
    api::{skills::parse_frontmatter, web_mcp::project_files as files},
    core::error::ManagerError,
};
use serde_json::{json, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
};
use uuid::Uuid;

const BUILTINS: [&str; 2] = ["skill-creator", "skill-installer"];
const FILE_LIMIT: u64 = 2 * 1024 * 1024;
const PACKAGE_LIMIT: u64 = 32 * 1024 * 1024;

fn error(message: &str) -> ManagerError {
    ManagerError::System(message.into())
}

fn library(context: &AssistantContext) -> PathBuf {
    Path::new(&context.paths.storage_dir).join("assistant-skills")
}

fn builtin_root(context: &AssistantContext) -> PathBuf {
    let development = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/assistant-skills");
    if cfg!(debug_assertions) && development.is_dir() {
        development
    } else {
        context.resource_dir.join("assets/assistant-skills")
    }
}

fn metadata(content: &str, id: &str) -> Result<Value, ManagerError> {
    let (metadata, _) = parse_frontmatter(content);
    let name = metadata.get("name").map(String::as_str).unwrap_or("").trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(error("SKILL.md 的名称不能为空或超过 100 个字符"));
    }
    let description: String = metadata
        .get("description")
        .into_iter()
        .flat_map(|text| text.chars())
        .take(500)
        .collect();
    Ok(json!({"id":id,"name":name,"description":description,"enabled":true}))
}

pub(super) fn builtin_catalog(context: &AssistantContext) -> Result<Vec<Value>, ManagerError> {
    BUILTINS.iter().map(|name| {
        let folder = files::directory(&builtin_root(context).join(name))?;
        let content = files::read(&folder, "SKILL.md")?;
        let mut item = metadata(&content, &format!("builtin:{name}"))?;
        item["builtin"] = json!(true);
        Ok(item)
    }).collect()
}

pub(super) fn software_catalog(snapshot: &Value) -> Vec<Value> {
    snapshot["skills"].as_array().into_iter().flatten().map(|item| json!({
        "id": item["id"], "name": item["name"], "description": item["description"],
        "disabled": item["disabled"], "installedTargets": item["installedTargets"]
    })).collect()
}

pub(super) fn read(
    context: &AssistantContext,
    snapshot: &Value,
    source: &str,
    id: &str,
    input: &Value,
) -> Result<Value, ManagerError> {
    let (name, dir, legacy) = if source == "software" {
        let entry = snapshot["skills"].as_array().into_iter().flatten().find(|item| {
            (!id.is_empty() && item["id"] == id)
                || (id.is_empty() && input["skillName"].is_string() && item["name"] == input["skillName"])
        }).ok_or_else(|| error("软件 Skill 不存在"))?;
        // 软件停用状态按软件安装流程处理，助手仍可读取原目录。
        let dir = entry["sourcePath"].as_str().filter(|path| !path.is_empty())
            .ok_or_else(|| error("软件 Skill 缺少源目录"))?;
        (entry["name"].as_str().unwrap_or("").to_owned(), Some(PathBuf::from(dir)), "")
    } else if let Some(builtin) = id.strip_prefix("builtin:").filter(|name| BUILTINS.contains(name)) {
        (builtin.to_owned(), Some(builtin_root(context).join(builtin)), "")
    } else {
        let item = context.settings.skills.iter().find(|item| item.id == id && (item.enabled || source == "managed"))
            .ok_or_else(|| error("助手 Skill 不存在或已停用"))?;
        let dir = Uuid::parse_str(id).ok().map(|uuid| library(context).join(uuid.to_string()));
        (item.name.clone(), dir.filter(|path| path.exists()), item.instructions.as_str())
    };
    let path = input["path"].as_str().unwrap_or("SKILL.md");
    let text = if let Some(dir) = dir {
        let root = files::directory(&dir)?;
        if input["listFiles"] == true {
            let path = input["path"].as_str().unwrap_or("");
            let directory = if path.is_empty() { root } else { root.join(files::relative(path)?) };
            let (entries, truncated) = files::entries(&directory, 200)?;
            return Ok(json!({"name":name,"path":path,"truncated":truncated,
                "entries":entries.iter().map(|entry| json!({"name":entry.name,"directory":entry.directory})).collect::<Vec<_>>()}));
        }
        String::from_utf8(files::read_bytes(&root, path, 512 * 1024)?)
            .map_err(|_| error("Skill 文件必须是 UTF-8 文本"))?
    } else {
        if input["listFiles"] == true {
            return Ok(json!({"name":name,"entries":[{"name":"SKILL.md","directory":false}]}));
        }
        if path != "SKILL.md" {
            return Err(error("该 Skill 目前只有 SKILL.md"));
        }
        legacy.to_owned()
    };
    if text.contains('\0') {
        return Err(error("Skill 文件必须是 UTF-8 文本"));
    }
    let offset = input["offset"].as_u64().unwrap_or(0).min(512 * 1024) as usize;
    let limit = input["limit"].as_u64().unwrap_or(16000).clamp(1, 24000) as usize;
    let total = text.chars().count();
    let content: String = text.chars().skip(offset).take(limit).collect();
    let field = if source == "software" { "content" } else { "instructions" };
    Ok(json!({"id":id,"name":name,"skillName":name,"path":path,(field):content,
        "offset":offset,"totalCharacters":total,"hasMore":offset + limit < total}))
}

fn copy_files(source: &Path, dest: &Path, remaining: &mut u64, count: &mut usize) -> Result<(), ManagerError> {
    let (entries, truncated) = files::entries(source, 1000)?;
    if truncated {
        return Err(error("Skill 目录超过文件数量限制"));
    }
    for entry in entries {
        *count += 1;
        if *count > 1000 {
            return Err(error("Skill 目录超过文件数量限制"));
        }
        let relative = files::relative(&entry.name)?;
        let target = dest.join(&relative);
        if entry.directory {
            fs::create_dir(&target)?;
            copy_files(&source.join(relative), &target, remaining, count)?;
        } else {
            let data = files::read_bytes(source, &entry.name, FILE_LIMIT.min(*remaining))?;
            *remaining -= data.len() as u64;
            fs::write(target, data)?;
        }
    }
    Ok(())
}

fn extract_zip(source: &Path, dest: &Path) -> Result<(), ManagerError> {
    let archive_error = |cause: zip::result::ZipError| ManagerError::System(cause.to_string());
    let mut archive = zip::ZipArchive::new(File::open(source)?).map_err(archive_error)?;
    if archive.len() > 1000 {
        return Err(error("Skill 压缩包超过文件数量限制"));
    }
    let mut total = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(archive_error)?;
        let name = entry.name().trim_end_matches('/');
        let path = files::relative(name)?;
        if entry.is_symlink() || entry.size() > FILE_LIMIT || total + entry.size() > PACKAGE_LIMIT {
            return Err(error("Skill 压缩包包含不受支持的条目或超过大小限制"));
        }
        let target = dest.join(path);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
        } else {
            total += entry.size();
            fs::create_dir_all(target.parent().unwrap())?;
            let mut file = OpenOptions::new().create_new(true).write(true).open(target)?;
            let size = entry.size();
            if io::copy(&mut (&mut entry).take(size + 1), &mut file)? != size {
                return Err(error("Skill 压缩包条目大小与声明不一致"));
            }
        }
    }
    Ok(())
}

pub(super) fn import(context: &AssistantContext, source: &Path) -> Result<Value, ManagerError> {
    if !source.is_absolute() {
        return Err(error("请选择本地 Skill 目录或 ZIP"));
    }
    let id = Uuid::new_v4().to_string();
    let library = library(context);
    fs::create_dir_all(&library)?;
    let library = files::directory(&library)?;
    let staging = library.join(format!("import-{id}"));
    fs::create_dir(&staging)?;
    let result = (|| {
        if source.is_dir() {
            let source = files::directory(source)?;
            if staging.starts_with(&source) {
                return Err(error("请选择 Skill 自身的目录"));
            }
            let mut remaining = PACKAGE_LIMIT;
            let mut count = 0;
            copy_files(&source, &staging, &mut remaining, &mut count)?;
        } else {
            extract_zip(source, &staging)?;
        }
        let mut folder = staging.clone();
        if !folder.join("SKILL.md").is_file() {
            let (entries, _) = files::entries(&folder, 1000)?;
            let mut candidates = entries.iter().filter(|entry| entry.directory && folder.join(&entry.name).join("SKILL.md").is_file());
            let first = candidates.next().filter(|_| candidates.next().is_none())
                .ok_or_else(|| error("请选择一个包含 SKILL.md 的 Skill 目录"))?;
            folder = folder.join(&first.name);
        }
        let content = files::read(&folder, "SKILL.md")?;
        let item = metadata(&content, &id)?;
        files::move_entry(&folder, &library.join(&id))?;
        Ok(item)
    })();
    if fs::canonicalize(&staging).is_ok_and(|resolved| resolved == staging) {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

pub(super) fn save(context: &AssistantContext, input: &Value) -> Result<Value, ManagerError> {
    let id = input["id"].as_str().ok_or_else(|| error("缺少助手 Skill 标识"))?;
    let uuid = Uuid::parse_str(id).map_err(|_| error("助手 Skill 标识无效"))?;
    let content = input["instructions"].as_str().filter(|text| {
        !text.trim().is_empty() && !text.contains('\0') && text.len() <= 64 * 1024
    }).ok_or_else(|| error("SKILL.md 不能为空且大小须在 64 KiB 以内"))?;
    let content = if content.lines().next() == Some("---") {
        content.to_owned()
    } else {
        let name = input["name"].as_str().unwrap_or("");
        let description = input["description"].as_str().unwrap_or("");
        format!("---\nname: {}\ndescription: {}\n---\n\n{content}\n", json!(name), json!(description))
    };
    let item = metadata(&content, id)?;
    let library = library(context);
    fs::create_dir_all(&library)?;
    let dir = files::directory(&library)?.join(uuid.to_string());
    if !dir.exists() {
        files::create_directory(&dir)?;
    }
    let path = dir.join("SKILL.md");
    let previous = path.exists().then(|| files::read(&dir, "SKILL.md")).transpose()?;
    files::write_text(&path, previous.as_deref(), &content)?;
    Ok(item)
}

pub(super) fn reveal(context: &AssistantContext, id: &str) -> Result<PathBuf, ManagerError> {
    let path = if let Some(name) = id.strip_prefix("builtin:").filter(|name| BUILTINS.contains(name)) {
        builtin_root(context).join(name)
    } else {
        let uuid = Uuid::parse_str(id).map_err(|_| error("助手 Skill 标识无效"))?;
        library(context).join(uuid.to_string())
    };
    let path = files::directory(&path)?;
    Ok(files::program_path(&path).to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{
        paths::resolve_app_paths,
        settings::{AssistantSettings, AssistantSkillSettings},
    };
    use zip::write::SimpleFileOptions;
    use std::io::Write;

    #[test]
    fn skill_library_reads_builtin_disabled_and_imported_directories() {
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let root = temp.join(format!("assistant-skill-test-{}", Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let mut context = AssistantContext {
            paths: resolve_app_paths(&root),
            workspace_root: root.clone(),
            resource_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."),
            cli_targets: Value::Null,
            settings: AssistantSettings::default(),
            local_models: Default::default(),
        };

        let builtins = builtin_catalog(&context).unwrap();
        assert_eq!(builtins.len(), 2);
        assert!(read(&context, &Value::Null, "assistant", "builtin:skill-creator",
            &json!({"path":"references/openai_yaml.md"})).unwrap()["instructions"].is_string());
        assert!(read(&context, &Value::Null, "assistant", "builtin:skill-installer",
            &json!({"path":"scripts/github_utils.py"})).unwrap()["instructions"].is_string());

        let source = root.join("software");
        fs::create_dir(&source).unwrap();
        fs::create_dir(source.join("references")).unwrap();
        fs::write(source.join("SKILL.md"), "---\nname: weekly\n---\n正文").unwrap();
        fs::write(source.join("references/example.md"), "引用正文").unwrap();
        let state = json!({"skills":[{"id":"software-1","name":"weekly","disabled":true,"sourcePath":source}]});
        assert_eq!(read(&context, &state, "software", "software-1",
            &json!({"path":"references/example.md"})).unwrap()["content"], "引用正文");
        assert!(read(&context, &state, "software", "software-1",
            &json!({"path":"../app-settings.json"})).is_err());

        let dir_import = import(&context, &source).unwrap();
        let id = dir_import["id"].as_str().unwrap();
        context.settings.skills.push(serde_json::from_value::<AssistantSkillSettings>(dir_import.clone()).unwrap());
        let imported_path = reveal(&context, id).unwrap();
        assert_eq!(fs::read_to_string(imported_path.join("references/example.md")).unwrap(), "引用正文");

        let zip_path = root.join("skill.zip");
        let mut archive = zip::ZipWriter::new(File::create(&zip_path).unwrap());
        for (name, data) in [
            ("bundle/SKILL.md", "---\nname: bundle\n---\n正文"),
            ("bundle/scripts/main.py", "print('hello')"),
        ] {
            archive.start_file(name, SimpleFileOptions::default()).unwrap();
            archive.write_all(data.as_bytes()).unwrap();
        }
        archive.finish().unwrap();
        let item = import(&context, &zip_path).unwrap();
        context.settings.skills.push(serde_json::from_value(item.clone()).unwrap());
        assert_eq!(read(&context, &Value::Null, "assistant", item["id"].as_str().unwrap(),
            &json!({"path":"scripts/main.py"})).unwrap()["instructions"], "print('hello')");
        let resolved = root.canonicalize().unwrap();
        assert_eq!(resolved.parent(), Some(temp.as_path()));
        fs::remove_dir_all(resolved).unwrap();
    }
}
