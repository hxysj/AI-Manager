use crate::api::web_mcp::project_files as files;
use crate::core::{error::ManagerError, paths::AppPaths};
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::{params, Connection, TransactionBehavior};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, path::{Path, PathBuf}};

const TEXT_LIMIT: u64 = 1024 * 1024;
const DEFAULT_ID: &str = "default";
const DEFAULT_CATEGORY: &str = "项目";
const TRASH: &str = ".ai-manager-workspace-trash";

#[derive(Clone)]
pub(super) struct Scope {
    pub id: String,
    pub name: String,
    root: PathBuf,
}

fn error(message: &str) -> ManagerError {
    ManagerError::System(message.into())
}

fn folder(path: &Path) -> Result<(), ManagerError> {
    match files::create_directory(path) {
        Ok(()) => {}
        Err(cause) if cause.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(cause) => return Err(cause.into()),
    }
    files::entries(path, 0)?;
    Ok(())
}

fn default_root(paths: &AppPaths) -> Result<PathBuf, ManagerError> {
    let workspace = files::directory(Path::new(&paths.workspace_root))?;
    let root = workspace.join("assistant-files");
    folder(&root)?;
    Ok(root)
}

fn registry(paths: &AppPaths) -> Result<Connection, ManagerError> {
    std::fs::create_dir_all(&paths.storage_dir)?;
    let db = Connection::open(Path::new(&paths.storage_dir).join("assistant-workspaces.sqlite"))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS workspaces (
            id TEXT PRIMARY KEY, name TEXT NOT NULL, category TEXT NOT NULL, root TEXT UNIQUE
         );
         CREATE TABLE IF NOT EXISTS active_workspace (id TEXT NOT NULL);
         CREATE UNIQUE INDEX IF NOT EXISTS active_workspace_singleton ON active_workspace ((1));
         CREATE TABLE IF NOT EXISTS workspace_categories (name TEXT PRIMARY KEY);
         INSERT OR IGNORE INTO workspaces VALUES ('default', '默认工作区', '项目', NULL);
         INSERT OR IGNORE INTO active_workspace VALUES ('default');
         UPDATE workspaces SET category='项目' WHERE category='';
         INSERT OR IGNORE INTO workspace_categories SELECT DISTINCT category FROM workspaces WHERE category<>'项目';",
    )?;
    Ok(db)
}

pub(super) fn manage(paths: &AppPaths, action: &str, input: &Value) -> Result<Value, ManagerError> {
    let mut db = registry(paths)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = input["id"].as_str().unwrap_or("");
    let name = input["name"].as_str().unwrap_or("").trim();
    let category = input["category"].as_str().unwrap_or("").trim();
    let category = if category.is_empty() { DEFAULT_CATEGORY } else { category };
    if matches!(action, "workspace-add" | "workspace-edit")
        && (name.is_empty() || name.chars().count() > 64 || category.chars().count() > 40)
    {
        return Err(error("名称须为 1–64 个字符，分类最多 40 个字符"));
    }
    match action {
        "workspace-catalog" => {}
        "workspace-add" => {
            let path = Path::new(input["path"].as_str().unwrap_or(""));
            if !path.is_absolute() {
                return Err(error("请选择本机目录"));
            }
            let root = files::directory(path)?;
            files::entries(&root, 0)?;
            if same_root(&root, &default_root(paths)?) {
                return Err(error("这个目录已经是默认工作区"));
            }
            let mut query = tx.prepare("SELECT root FROM workspaces WHERE root IS NOT NULL")?;
            for existing in query.query_map([], |row| row.get::<_, String>(0))? {
                if same_root(&root, Path::new(&existing?)) {
                    return Err(error("该目录已添加到工作区"));
                }
            }
            drop(query);
            let id = uuid::Uuid::new_v4().to_string();
            let root = root.to_str().ok_or_else(|| error("路径不是有效的 UTF-8 文本"))?;
            tx.execute("INSERT INTO workspaces VALUES (?1, ?2, ?3, ?4)", params![id, name, category, root])?;
            tx.execute("UPDATE active_workspace SET id=?1", [id])?;
        }
        "workspace-edit" => {
            if tx.execute("UPDATE workspaces SET name=?2, category=?3 WHERE id=?1", params![id, name, category])? == 0 {
                return Err(error("工作区不存在"));
            }
        }
        "workspace-recategorize" => {
            if category != DEFAULT_CATEGORY
                && !tx.query_row("SELECT EXISTS(SELECT 1 FROM workspace_categories WHERE name=?1)", [category], |row| row.get::<_, bool>(0))?
            {
                return Err(error("目标分类不存在"));
            }
            if tx.execute("UPDATE workspaces SET category=?2 WHERE id=?1", params![id, category])? == 0 {
                return Err(error("工作区不存在"));
            }
        }
        "workspace-category-add" | "workspace-category-rename" => {
            if name.is_empty() || name.chars().count() > 40 || name == DEFAULT_CATEGORY {
                return Err(error("请输入 1–40 个字符的自定义分类名称"));
            }
            if tx.execute("INSERT OR IGNORE INTO workspace_categories VALUES (?1)", [name])? == 0 {
                return Err(error("该分类已存在"));
            }
            if action == "workspace-category-rename" {
                if category == DEFAULT_CATEGORY
                    || tx.execute("DELETE FROM workspace_categories WHERE name=?1", [category])? == 0
                {
                    return Err(error("该分类不可重命名"));
                }
                tx.execute("UPDATE workspaces SET category=?2 WHERE category=?1", params![category, name])?;
            }
        }
        "workspace-category-remove" => {
            if category == DEFAULT_CATEGORY
                || tx.execute("DELETE FROM workspace_categories WHERE name=?1", [category])? == 0
            {
                return Err(error("该分类不可移除"));
            }
            tx.execute("UPDATE workspaces SET category=?2 WHERE category=?1", params![category, DEFAULT_CATEGORY])?;
        }
        "workspace-select" => {
            if tx.execute(
                "UPDATE active_workspace SET id=?1 WHERE EXISTS(SELECT 1 FROM workspaces WHERE id=?1)", [id],
            )? == 0 {
                return Err(error("工作区不存在"));
            }
        }
        "workspace-remove" => {
            if id == DEFAULT_ID {
                return Err(error("默认工作区不可移除"));
            }
            if tx.execute("DELETE FROM workspaces WHERE id=?1", [id])? == 0 {
                return Err(error("工作区不存在"));
            }
            tx.execute("UPDATE active_workspace SET id='default' WHERE id=?1", [id])?;
        }
        _ => return Err(error("未知工作区管理操作")),
    }
    if matches!(action, "workspace-add" | "workspace-edit") && category != DEFAULT_CATEGORY {
        tx.execute("INSERT OR IGNORE INTO workspace_categories VALUES (?1)", [category])?;
    }
    let active: String = tx.query_row("SELECT id FROM active_workspace", [], |row| row.get(0))?;
    let workspaces = {
        let mut query = tx.prepare(
            "SELECT id, name, category, root FROM workspaces ORDER BY root IS NOT NULL, category, name, id",
        )?;
        let rows = query.query_map([], |row| Ok(json!({
            "id":row.get::<_, String>(0)?, "name":row.get::<_, String>(1)?,
            "category":row.get::<_, String>(2)?,
            "path":row.get::<_, Option<String>>(3)?.as_deref().map(Path::new)
                .map(files::program_path).map(|path| path.to_string_lossy().into_owned())
        })))?;
        rows.collect::<Result<Vec<Value>, _>>()?
    };
    let categories = {
        let mut query = tx.prepare("SELECT name FROM workspace_categories ORDER BY name")?;
        let rows = query.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    tx.commit()?;
    Ok(json!({"activeId":active,"workspaces":workspaces,"categories":categories}))
}

fn same_root(left: &Path, right: &Path) -> bool {
    #[cfg(windows)]
    {
        left.to_string_lossy().to_lowercase() == right.to_string_lossy().to_lowercase()
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

pub(super) fn scope(paths: &AppPaths, id: Option<&str>) -> Result<Scope, ManagerError> {
    use rusqlite::OptionalExtension;
    let db = registry(paths)?;
    let (id, name, recorded): (String, String, Option<String>) = db.query_row(
        "SELECT id, name, root FROM workspaces WHERE id=COALESCE(?1, (SELECT id FROM active_workspace))",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).optional()?.ok_or_else(|| error("工作区不存在，请重新选择"))?;
    let root = if let Some(recorded) = recorded {
        let recorded = Path::new(&recorded);
        let root = files::directory(recorded).map_err(|_| error("工作区目录不可用，请恢复目录或选择其他工作区"))?;
        if !same_root(recorded, &root) {
            return Err(error("工作区目录位置已变化，请重新添加"));
        }
        root
    } else {
        default_root(paths)?
    };
    Ok(Scope { id, name, root })
}

pub(super) async fn git_operation(scope: &Scope, operation: &str) -> Result<Value, ManagerError> {
    let cwd = files::program_path(&scope.root);
    let cwd = cwd.to_str().ok_or_else(|| error("工作区目录不是有效的 UTF-8 路径"))?;
    let root = crate::api::git_command::run_git(&["rev-parse", "--show-toplevel"], cwd).await
        .map_err(|_| error("当前工作区不是 Git 仓库根目录"))?;
    let actual_root = files::directory(Path::new(root.trim()))?;
    if !same_root(&scope.root, &actual_root) {
        return Err(error("当前工作区不是 Git 仓库根目录"));
    }
    let args: &[&str] = match operation {
        "git-status" => &["--no-optional-locks", "status", "--short", "--branch", "--ignore-submodules=all"],
        "git-pull" => &["pull", "--ff-only", "--no-recurse-submodules"],
        _ => return Err(error("不支持的工作区 Git 操作")),
    };
    let output = crate::api::git_command::run_git(args, cwd).await?;
    Ok(json!({"operation":operation,"output":output.chars().take(6000).collect::<String>()}))
}

fn relative(path: &str) -> Result<PathBuf, ManagerError> {
    let path = files::relative(path)?;
    if path.iter().any(|part| part.eq_ignore_ascii_case(TRASH)) {
        return Err(error("此目录由工作区管理"));
    }
    Ok(path)
}

pub(super) fn execute(scope: &Scope, operation: &str, input: &Value) -> Result<Value, ManagerError> {
    let root = &scope.root;
    let path = input["path"].as_str().unwrap_or("");
    let target = if path.is_empty() { root.clone() } else { root.join(relative(path)?) };
    let display_path = || files::program_path(&target).to_string_lossy().into_owned();
    match operation {
        "list" => {
            let offset = input["offset"].as_u64().unwrap_or(0).min(100_000) as usize;
            let (entries, more) = files::entries(&target, offset + 201)?;
            let mut page: Vec<_> = entries.into_iter().skip(offset).take(201).collect();
            let next_offset = (more || page.len() > 200).then_some(offset + 200);
            page.truncate(200);
            page.retain(|entry| !entry.name.eq_ignore_ascii_case(TRASH));
            page.sort_by(|a, b| b.directory.cmp(&a.directory).then_with(|| a.name.cmp(&b.name)));
            return Ok(json!({
                "path":path, "localPath":display_path(),
                "entries":page.iter().map(|entry| {
                    let relative = if path.is_empty() { entry.name.clone() } else { format!("{path}/{}",entry.name) };
                    json!({"name":entry.name,"path":relative,"directory":entry.directory})
                }).collect::<Vec<_>>(),
                "nextOffset":next_offset
            }));
        }
        "preview" => {
            let extension = target.extension().and_then(|ext| ext.to_str()).unwrap_or("").to_ascii_lowercase();
            let mime = match extension.as_str() {
                "png" => Some("image/png"),
                "jpg" | "jpeg" => Some("image/jpeg"),
                "gif" => Some("image/gif"),
                "webp" => Some("image/webp"),
                "bmp" => Some("image/bmp"),
                _ => None,
            };
            let limit = if mime.is_some() { 8 * TEXT_LIMIT } else { TEXT_LIMIT };
            let bytes = match files::read_bytes(root, path, limit) {
                Ok(bytes) => bytes,
                Err(ManagerError::System(_)) => return Ok(json!({"path":path,"kind":"unsupported"})),
                Err(cause) => return Err(cause),
            };
            return Ok(if let Some(mime) = mime {
                json!({"path":path,"kind":"image","url":format!("data:{mime};base64,{}", STANDARD.encode(bytes))})
            } else if let Ok(content) = String::from_utf8(bytes) {
                if content.contains('\0') {
                    json!({"path":path,"kind":"unsupported"})
                } else {
                    json!({"path":path,"kind":"text","revision":text_revision(&content),"content":content})
                }
            } else {
                json!({"path":path,"kind":"unsupported"})
            });
        }
        _ if path.is_empty() => return Err(error("操作需要工作区内的相对路径")),
        _ => {}
    }
    match operation {
        "read" => {
            let content = String::from_utf8(files::read_bytes(root, path, TEXT_LIMIT)?)
                .map_err(|_| error("文件不是 UTF-8 文本"))?;
            if content.contains('\0') {
                return Err(error("文件不是 UTF-8 文本"));
            }
            let start = input["startLine"].as_u64().unwrap_or(1).clamp(1, 1_000_000) as usize;
            let limit = input["lines"].as_u64().unwrap_or(24).clamp(1, 50) as usize;
            let total = content.lines().count();
            let mut text = String::new();
            let mut truncated = false;
            let mut end = start.saturating_sub(1);
            for line in content.lines().skip(start - 1).take(limit) {
                if text.len() + line.len() >= 4096 {
                    if text.is_empty() {
                        let mut offset = 4096.min(line.len());
                        while !line.is_char_boundary(offset) { offset -= 1; }
                        text.push_str(&line[..offset]);
                        end += 1;
                    }
                    truncated = true;
                    break;
                }
                text.push_str(line);
                text.push('\n');
                end += 1;
            }
            Ok(json!({"path":path,"content":text,"startLine":start,"endLine":end,
                "nextLine":(end < total).then_some(end + 1),"truncated":truncated}))
        }
        "mkdir" => {
            files::create_directory(&target)?;
            Ok(json!({"path":path,"created":true}))
        }
        "create" | "replace" => {
            let content = input["content"].as_str()
                .filter(|text| text.len() <= TEXT_LIMIT as usize && !text.contains('\0'))
                .ok_or_else(|| error("请输入 1 MiB 以内的 UTF-8 内容"))?;
            let previous = if operation == "replace" {
                let previous = String::from_utf8(files::read_bytes(root, path, TEXT_LIMIT)?)
                    .map_err(|_| error("只能修改 UTF-8 文本文件"))?;
                if previous.contains('\0') { return Err(error("只能修改 UTF-8 文本文件")); }
                Some(previous)
            } else {
                None
            };
            files::write_text(&target, previous.as_deref(), content)?;
            Ok(json!({"path":path,"saved":true}))
        }
        "move" => {
            let destination = input["destination"].as_str().ok_or_else(|| error("缺少移动目标"))?;
            let destination_path = root.join(relative(destination)?);
            files::move_entry(&target, &destination_path)?;
            Ok(json!({"path":destination,"movedFrom":path}))
        }
        "delete" => {
            let trash = if scope.id == DEFAULT_ID {
                root.parent().unwrap().join("assistant-workspace-trash")
            } else {
                root.join(TRASH)
            };
            folder(&trash)?;
            files::move_entry(&target, &trash.join(uuid::Uuid::new_v4().to_string()))?;
            Ok(json!({"path":path,"removed":true}))
        }
        _ => Err(error("未知工作区操作")),
    }
}

fn text_revision(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

pub(super) fn replace_selection(scope: &Scope, input: &Value) -> Result<Value, ManagerError> {
    let path = input["path"].as_str().unwrap_or("");
    let target = scope.root.join(relative(path)?);
    let original = String::from_utf8(files::read_bytes(&scope.root, path, TEXT_LIMIT)?)
        .map_err(|_| error("只能修改 UTF-8 文本文件"))?;
    if original.contains('\0') {
        return Err(error("只能修改 UTF-8 文本文件"));
    }
    if input["revision"].as_str() != Some(text_revision(&original).as_str()) {
        return Err(error("文件已经更新，请刷新预览后重新选择文本"));
    }
    let start = input["start"].as_u64().ok_or_else(|| error("选区无效"))?;
    let end = input["end"].as_u64().filter(|end| *end > start)
        .ok_or_else(|| error("选区无效"))?;
    let replacement = input["replacement"].as_str()
        .filter(|text| !text.contains('\0') && text.len() <= TEXT_LIMIT as usize)
        .ok_or_else(|| error("改写内容无效"))?;

    // 浏览器的选区以 UTF-16 为单位，写入时按 UTF-8 边界拼回原文。
    let mut units = 0u64;
    let mut from = None;
    let mut to = None;
    for (offset, character) in original.char_indices().chain(std::iter::once((original.len(), '\0'))) {
        if units == start { from = Some(offset); }
        if units == end {
            to = Some(offset);
            break;
        }
        units += character.len_utf16() as u64;
    }
    let (from, to) = from.zip(to).ok_or_else(|| error("选区无效，请重新选择文本"))?;
    let replacement = if original.contains("\r\n") {
        replacement.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        replacement.to_owned()
    };
    if original.len() - (to - from) + replacement.len() > TEXT_LIMIT as usize {
        return Err(error("改写后的文件超过 1 MiB"));
    }
    let mut content = original.clone();
    content.replace_range(from..to, &replacement);
    files::write_text(&target, Some(&original), &content)?;
    Ok(json!({"path":path,"kind":"text","revision":text_revision(&content),"content":content}))
}

pub(super) fn attach(scope: &Scope, input: &Value) -> Result<Value, ManagerError> {
    let selected = input["paths"].as_array()
        .filter(|paths| !paths.is_empty())
        .ok_or_else(|| error("请选择要添加的文件"))?;
    let sources = selected.iter().map(|item| {
        let source = Path::new(item.as_str().unwrap_or(""));
        let name = source.file_name().and_then(|name| name.to_str())
            .filter(|name| !name.contains(['/', '\\']))
            .ok_or_else(|| error("文件名无效"))?;
        relative(name)?;
        if !source.is_absolute() || !source.is_file() {
            return Err(error("请选择本机文件"));
        }
        Ok((source, name))
    }).collect::<Result<Vec<_>, ManagerError>>()?;
    let folder_path = scope.root.join("attachments");
    folder(&folder_path)?;
    let mut attached = Vec::with_capacity(sources.len());
    for (source, name) in sources {
        let id = uuid::Uuid::new_v4().to_string();
        let destination = folder_path.join(&id);
        files::create_directory(&destination)?;
        let file_path = destination.join(name);
        let result = (|| {
            let mut input = std::fs::File::open(source)?;
            let mut output = std::fs::OpenOptions::new().write(true).create_new(true).open(&file_path)?;
            std::io::copy(&mut input, &mut output)
        })();
        match result {
            Ok(size) => attached.push(json!({"name":name,"size":size,"path":format!("attachments/{id}/{name}")})),
            Err(cause) => {
                let _ = std::fs::remove_file(&file_path);
                let _ = std::fs::remove_dir(&destination);
                return Ok(json!({"files":attached,"error":format!("无法添加文件 {name}：{cause}")}));
            }
        }
    }
    Ok(json!({"files":attached}))
}

pub(super) fn snapshot(scope: &Scope) -> Result<Value, ManagerError> {
    let root = &scope.root;
    let mut queue = VecDeque::from([String::new()]);
    let mut documents = Vec::new();
    let mut scanned = 0;
    let mut size = 0;
    let mut truncated = false;
    while let Some(directory) = queue.pop_front() {
        let (mut entries, capped) = files::entries(&root.join(&directory), 4000)?;
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        truncated |= capped;
        for entry in entries {
            let path = if directory.is_empty() { entry.name } else { format!("{directory}/{}", entry.name) };
            if relative(&path).is_err() { continue; }
            scanned += 1;
            if scanned > 4000 || size >= 8 * TEXT_LIMIT as usize {
                return Ok(json!({"documents":documents,"truncated":true}));
            }
            if entry.directory {
                if !matches!(path.rsplit('/').next(), Some(".git" | "node_modules" | "target")) {
                    queue.push_back(path);
                }
                continue;
            }
            let extension = Path::new(&path).extension().map(|ext| ext.to_string_lossy().to_ascii_lowercase());
            if !matches!(extension.as_deref(), None | Some("md" | "txt" | "json" | "csv" | "tsv" | "log" | "yaml" | "yml" | "xml" | "html" | "toml" | "ini" | "js" | "ts" | "vue" | "py" | "rs" | "go" | "sql" | "css" | "less" | "scss")) {
                continue;
            }
            let Ok(bytes) = files::read_bytes(root, &path, 256 * 1024) else { continue };
            let Ok(text) = String::from_utf8(bytes) else { continue };
            if text.trim().is_empty() || text.contains('\0') { continue; }
            size += text.len();
            documents.push(json!({"path":path,"hash":format!("{:x}",Sha256::digest(text.as_bytes())),"text":text}));
        }
    }
    Ok(json!({"documents":documents,"truncated":truncated}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::resolve_app_paths;

    #[test]
    fn workspace_git_uses_the_exact_repository_root() {
        tauri::async_runtime::block_on(async {
            let temp = std::env::temp_dir().canonicalize().unwrap();
            let sandbox = temp.join(format!("ai-manager-workspace-git-{}", uuid::Uuid::new_v4()));
            let paths = files::program_path(&sandbox);
            let cwd = paths.to_str().unwrap();
            std::fs::create_dir(&sandbox).unwrap();
            let git = crate::api::git_command::run_git;
            git(&["init", "-q", "--bare", "--initial-branch=workspace-test", "upstream.git"], cwd).await.unwrap();
            git(&["clone", "-q", "upstream.git", "seed"], cwd).await.unwrap();
            let seed = paths.join("seed");
            let publisher = seed.to_str().unwrap();
            std::fs::write(seed.join("样例.txt"), "初始内容").unwrap();
            git(&["add", "--", "样例.txt"], publisher).await.unwrap();
            let commit = ["-c", "user.name=Workspace Test", "-c", "user.email=test@localhost",
                "-c", "commit.gpgsign=false", "commit", "-qm", "workspace fixture"];
            git(&commit, publisher).await.unwrap();
            git(&["push", "-q", "origin", "workspace-test"], publisher).await.unwrap();
            git(&["clone", "-q", "upstream.git", "project"], cwd).await.unwrap();
            let project = sandbox.join("project");
            std::fs::create_dir(project.join("nested")).unwrap();
            std::fs::write(seed.join("样例.txt"), "更新内容").unwrap();
            git(&["add", "--", "样例.txt"], publisher).await.unwrap();
            git(&commit, publisher).await.unwrap();
            git(&["push", "-q", "origin", "workspace-test"], publisher).await.unwrap();

            let root = Scope { id: "root".into(), name: "测试仓库".into(), root: project.clone() };
            let nested = Scope { id: "nested".into(), name: "子目录".into(), root: project.join("nested") };
            let result = git_operation(&root, "git-status").await.unwrap();
            assert!(result["output"].as_str().unwrap().starts_with("##"));
            assert!(git_operation(&nested, "git-pull").await.is_err());
            assert_eq!(std::fs::read_to_string(project.join("样例.txt")).unwrap(), "初始内容");
            git_operation(&root, "git-pull").await.unwrap();
            assert_eq!(std::fs::read_to_string(project.join("样例.txt")).unwrap(), "更新内容");
            let resolved = sandbox.canonicalize().unwrap();
            assert_eq!(resolved.parent(), Some(temp.as_path()));
            std::fs::remove_dir_all(resolved).unwrap();
        });
    }

    #[test]
    fn assistant_workspace_manages_and_indexes_only_its_own_files() {
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let sandbox = temp.join(format!("ai-manager-workspace-test-{}", uuid::Uuid::new_v4()));
        let paths = resolve_app_paths(&sandbox);
        std::fs::create_dir_all(&paths.workspace_root).unwrap();
        let default = super::scope(&paths, None).unwrap();
        let catalog = manage(&paths, "workspace-catalog", &Value::Null).unwrap();
        assert_eq!(catalog["workspaces"][0]["category"], "项目");
        manage(&paths, "workspace-category-add", &json!({"name":"空分类"})).unwrap();
        assert_eq!(manage(&paths, "workspace-catalog", &Value::Null).unwrap()["categories"], json!(["空分类"]));
        let call = |op, input| execute(&default, op, &input);
        call("mkdir", json!({"path":"记录"})).unwrap();
        call("create", json!({"path":"记录/周报.md","content":"第一行\n备份续传"})).unwrap();
        assert!(call("create", json!({"path":"记录/周报.md","content":"冲突"})).is_err());
        assert_eq!(call("list", json!({})).unwrap()["entries"][0]["name"], "记录");
        assert_eq!(call("preview", json!({"path":"记录/周报.md"})).unwrap()["content"], "第一行\n备份续传");
        call("replace", json!({"path":"记录/周报.md","content":"甲📝要改\r\n尾"})).unwrap();
        let preview = call("preview", json!({"path":"记录/周报.md"})).unwrap();
        let request = json!({"path":"记录/周报.md","revision":preview["revision"],
            "start":3,"end":5,"replacement":"新\n段"});
        let mut split_character = request.clone();
        split_character["start"] = json!(2);
        assert!(replace_selection(&default, &split_character).is_err());
        assert_eq!(replace_selection(&default, &request).unwrap()["content"], "甲📝新\r\n段\r\n尾");
        assert!(replace_selection(&default, &request).is_err());
        assert_eq!(call("preview", json!({"path":"记录/周报.md"})).unwrap()["content"], "甲📝新\r\n段\r\n尾");
        call("replace", json!({"path":"记录/周报.md","content":"第一行\n备份续传"})).unwrap();
        assert_eq!(call("read", json!({"path":"记录/周报.md","startLine":2})).unwrap()["content"], "备份续传\n");
        let original = snapshot(&default).unwrap();
        call("replace", json!({"path":"记录/周报.md","content":"周报已更新"})).unwrap();
        assert_ne!(snapshot(&default).unwrap()["documents"][0]["hash"], original["documents"][0]["hash"]);

        let outside = Path::new(&paths.workspace_root).join("outside.md");
        std::fs::write(&outside, "工作区外").unwrap();
        assert!(call("read", json!({"path":"../outside.md"})).is_err());
        assert!(call("move", json!({"path":"记录","destination":"../越界"})).is_err());
        let linked = default.root.join("hard-link.md");
        std::fs::hard_link(&outside, linked).unwrap();
        assert!(call("preview", json!({"path":"hard-link.md"})).is_err());
        assert_eq!(snapshot(&default).unwrap()["documents"].as_array().unwrap().len(), 1);
        call("move", json!({"path":"记录","destination":"归档"})).unwrap();
        assert_eq!(snapshot(&default).unwrap()["documents"][0]["path"], "归档/周报.md");
        call("delete", json!({"path":"归档"})).unwrap();
        assert_eq!(snapshot(&default).unwrap()["documents"], json!([]));
        assert_eq!(std::fs::read_to_string(outside).unwrap(), "工作区外");
        let directory = sandbox.join("第二个目录");
        std::fs::create_dir(&directory).unwrap();
        let registered = manage(&paths, "workspace-add", &json!({"name":"资料","category":"工作","path":directory})).unwrap();
        let id = registered["activeId"].as_str().unwrap();
        let added = scope(&paths, None).unwrap();
        assert_eq!(&added.id, id);
        assert_eq!(registered["workspaces"][1]["category"], "工作");
        assert!(manage(&paths, "workspace-add", &json!({"name":"重复目录","path":directory})).is_err());
        execute(&added, "create", &json!({"path":"独立.md","content":"第二个工作区"})).unwrap();
        assert_eq!(snapshot(&added).unwrap()["documents"][0]["path"], "独立.md");
        assert_eq!(snapshot(&default).unwrap()["documents"], json!([]));
        let edited = manage(&paths, "workspace-edit", &json!({"id":id,"name":"文档","category":"资料"})).unwrap();
        assert_eq!(edited["workspaces"][1]["name"], "文档");
        let moved = manage(&paths, "workspace-recategorize", &json!({"id":id,"category":"空分类"})).unwrap();
        assert_eq!(moved["workspaces"][1]["category"], "空分类");
        assert_eq!(moved["activeId"], id);
        let removed_category = manage(&paths, "workspace-category-remove", &json!({"category":"空分类"})).unwrap();
        assert_eq!(removed_category["workspaces"][1]["category"], "项目");
        assert!(directory.join("独立.md").is_file());
        assert_eq!(edited["workspaces"][1]["category"], "资料");
        manage(&paths, "workspace-select", &json!({"id":"default"})).unwrap();
        assert_eq!(scope(&paths, None).unwrap().id, DEFAULT_ID);
        manage(&paths, "workspace-select", &json!({"id":id})).unwrap();
        let removed = manage(&paths, "workspace-remove", &json!({"id":id})).unwrap();
        assert_eq!(removed["activeId"], DEFAULT_ID);
        assert!(scope(&paths, Some(id)).is_err());
        assert!(directory.join("独立.md").is_file());
        let resolved = sandbox.canonicalize().unwrap();
        assert_eq!(resolved.parent(), Some(temp.as_path()));
        std::fs::remove_dir_all(resolved).unwrap();
    }
}
