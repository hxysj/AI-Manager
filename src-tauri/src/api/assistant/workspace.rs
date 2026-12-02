use crate::api::web_mcp::project_files as files;
use crate::core::{error::ManagerError, paths::AppPaths};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, path::{Path, PathBuf}};

const TEXT_LIMIT: u64 = 1024 * 1024;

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

fn root(paths: &AppPaths) -> Result<PathBuf, ManagerError> {
    let workspace = files::directory(Path::new(&paths.workspace_root))?;
    let root = workspace.join("assistant-files");
    folder(&root)?;
    Ok(root)
}

pub(super) fn execute(paths: &AppPaths, operation: &str, input: &Value) -> Result<Value, ManagerError> {
    let root = root(paths)?;
    let path = input["path"].as_str().unwrap_or("");
    let relative = if path.is_empty() { PathBuf::new() } else { files::relative(path)? };
    let target = root.join(&relative);
    let display_path = || files::program_path(&target).to_string_lossy().into_owned();
    match operation {
        "list" => {
            let offset = input["offset"].as_u64().unwrap_or(0).min(100_000) as usize;
            let (entries, more) = files::entries(&target, offset + 201)?;
            let mut page: Vec<_> = entries.into_iter().skip(offset).take(201).collect();
            let next_offset = (more || page.len() > 200).then_some(offset + 200);
            page.truncate(200);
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
            let bytes = match files::read_bytes(&root, path, limit) {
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
                    json!({"path":path,"kind":"text","content":content})
                }
            } else {
                json!({"path":path,"kind":"unsupported"})
            });
        }
        _ if relative.as_os_str().is_empty() => return Err(error("操作需要工作区内的相对路径")),
        _ => {}
    }
    match operation {
        "read" => {
            let content = String::from_utf8(files::read_bytes(&root, path, TEXT_LIMIT)?)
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
                let previous = String::from_utf8(files::read_bytes(&root, path, TEXT_LIMIT)?)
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
            let destination_path = root.join(files::relative(destination)?);
            files::move_entry(&target, &destination_path)?;
            Ok(json!({"path":destination,"movedFrom":path}))
        }
        "delete" => {
            let trash = root.parent().unwrap().join("assistant-workspace-trash");
            folder(&trash)?;
            files::move_entry(&target, &trash.join(uuid::Uuid::new_v4().to_string()))?;
            Ok(json!({"path":path,"removed":true}))
        }
        _ => Err(error("未知工作区操作")),
    }
}

pub(super) fn snapshot(paths: &AppPaths) -> Result<Value, ManagerError> {
    let root = root(paths)?;
    let mut queue = VecDeque::from([String::new()]);
    let mut documents = Vec::new();
    let mut scanned = 0;
    let mut size = 0;
    let mut truncated = false;
    while let Some(relative) = queue.pop_front() {
        let (mut entries, capped) = files::entries(&root.join(&relative), 4000)?;
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        truncated |= capped;
        for entry in entries {
            let path = if relative.is_empty() { entry.name } else { format!("{relative}/{}", entry.name) };
            if files::relative(&path).is_err() { continue; }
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
            let Ok(bytes) = files::read_bytes(&root, &path, 256 * 1024) else { continue };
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
    fn assistant_workspace_manages_and_indexes_only_its_own_files() {
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let sandbox = temp.join(format!("ai-manager-workspace-test-{}", uuid::Uuid::new_v4()));
        let paths = resolve_app_paths(&sandbox);
        std::fs::create_dir_all(&paths.workspace_root).unwrap();
        let call = |op, input| execute(&paths, op, &input);
        call("mkdir", json!({"path":"记录"})).unwrap();
        call("create", json!({"path":"记录/周报.md","content":"第一行\n备份续传"})).unwrap();
        assert!(call("create", json!({"path":"记录/周报.md","content":"冲突"})).is_err());
        assert_eq!(call("list", json!({})).unwrap()["entries"][0]["name"], "记录");
        assert_eq!(call("preview", json!({"path":"记录/周报.md"})).unwrap()["content"], "第一行\n备份续传");
        assert_eq!(call("read", json!({"path":"记录/周报.md","startLine":2})).unwrap()["content"], "备份续传\n");
        let original = snapshot(&paths).unwrap();
        call("replace", json!({"path":"记录/周报.md","content":"周报已更新"})).unwrap();
        assert_ne!(snapshot(&paths).unwrap()["documents"][0]["hash"], original["documents"][0]["hash"]);

        let outside = Path::new(&paths.workspace_root).join("outside.md");
        std::fs::write(&outside, "工作区外").unwrap();
        assert!(call("read", json!({"path":"../outside.md"})).is_err());
        assert!(call("move", json!({"path":"记录","destination":"../越界"})).is_err());
        let linked = root(&paths).unwrap().join("hard-link.md");
        std::fs::hard_link(&outside, linked).unwrap();
        assert!(call("preview", json!({"path":"hard-link.md"})).is_err());
        assert_eq!(snapshot(&paths).unwrap()["documents"].as_array().unwrap().len(), 1);
        call("move", json!({"path":"记录","destination":"归档"})).unwrap();
        assert_eq!(snapshot(&paths).unwrap()["documents"][0]["path"], "归档/周报.md");
        call("delete", json!({"path":"归档"})).unwrap();
        assert_eq!(snapshot(&paths).unwrap()["documents"], json!([]));
        assert_eq!(std::fs::read_to_string(outside).unwrap(), "工作区外");
        let resolved = sandbox.canonicalize().unwrap();
        assert_eq!(resolved.parent(), Some(temp.as_path()));
        std::fs::remove_dir_all(resolved).unwrap();
    }
}
