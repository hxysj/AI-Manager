use super::{
    project_files, shell_tools,
    tools::{number, Arguments, Target, ToolResult, INVALID},
};
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    process::Command,
};

const MAX_EDIT_FILE_BYTES: u64 = 1024 * 1024;

pub(super) fn apply_edits(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let path = args.get("path").and_then(Value::as_str).ok_or(INVALID)?;
    let edits = args.get("edits").and_then(Value::as_array).filter(|a| !a.is_empty()).ok_or(INVALID)?;
    let rel = project_files::relative(path).map_err(|_| ("invalid", "路径无效"))?;
    let dest = target.root.join(rel);
    let bytes = project_files::read_bytes(target.root, path, MAX_EDIT_FILE_BYTES)
        .map_err(|_| ("failed", "目标文件不存在或超过 1 MiB"))?;
    let previous = String::from_utf8(bytes).map_err(|_| ("invalid", "仅支持 UTF-8 文本文件"))?;
    let mut content = previous.clone();
    let mut applied = 0usize;

    for edit in edits {
        let old_text = edit.get("old_text").and_then(Value::as_str).filter(|s| !s.is_empty()).ok_or(INVALID)?;
        let new_text = edit.get("new_text").and_then(Value::as_str).ok_or(INVALID)?;
        let replace_all = edit.get("replace_all") == Some(&Value::Bool(true));
        if replace_all {
            let count = content.matches(old_text).count();
            if count == 0 {
                return Err(("invalid", "编辑片段 old_text 未找到"));
            }
            content = content.replace(old_text, new_text);
            applied += count;
        } else {
            let mut it = content.match_indices(old_text);
            let Some((start, _)) = it.next() else {
                return Err(("invalid", "编辑片段 old_text 未找到"));
            };
            let next = start + old_text.chars().next().unwrap().len_utf8();
            if content[next..].contains(old_text) {
                return Err(("invalid", "编辑片段 old_text 匹配多处，请补充上下文或设置 replace_all=true"));
            }
            content.replace_range(start..start + old_text.len(), new_text);
            applied += 1;
        }
    }

    if content.len() as u64 > MAX_EDIT_FILE_BYTES {
        return Err(("invalid", "修改后的文件超过 1 MiB"));
    }
    let changed = content != previous;
    if changed {
        project_files::write_text(&dest, Some(&previous), &content)
            .map_err(|_| ("failed", "写入文件失败"))?;
    }
    Ok(json!({
        "project": target.id,
        "path": path,
        "applied_edits": applied,
        "changed": changed,
        "bytes_written": content.len()
    }))
}

pub(super) fn apply_unified_diff(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let diff = args.get("diff").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or(INVALID)?;
    validate_unified_diff_paths(target, diff)?;
    let cwd = project_files::program_path(target.root);
    let mut cmd = Command::new("git");
    cmd.args(["apply", "--whitespace=nowarn", "--unidiff-zero", "-"]);
    shell_tools::apply_no_window(&mut cmd);
    let res = shell_tools::run_command_sync(cmd, cwd, 30, Some(diff))?;
    if res["ok"] == true {
        return Ok(json!({
            "project": target.id,
            "applied": true,
            "engine": "git-apply"
        }));
    }
    // 非 Git 仓库时回退到纯 Rust 单文件补丁解析器
    let parsed = parse_and_apply_simple_diff(target, diff)?;
    Ok(json!({
        "project": target.id,
        "applied": true,
        "engine": "native",
        "files": parsed
    }))
}

fn validate_unified_diff_paths(target: &Target<'_>, diff: &str) -> Result<(), (&'static str, &'static str)> {
    let root = fs::canonicalize(target.root).map_err(|_| ("denied", "授权目录不可用"))?;
    for line in diff.lines() {
        let candidate = if let Some(path) = line.strip_prefix("--- ") {
            Some(path)
        } else if let Some(path) = line.strip_prefix("+++ ") {
            Some(path)
        } else if let Some(rest) = line.strip_prefix("diff --git ") {
            let mut parts = rest.split_whitespace();
            let left = parts.next();
            let right = parts.next();
            for item in [left, right].into_iter().flatten() {
                let raw = item.strip_prefix("a/").or_else(|| item.strip_prefix("b/")).unwrap_or(item);
                if raw != "/dev/null" {
                    validate_diff_path(&root, raw)?;
                }
            }
            None
        } else {
            None
        };
        if let Some(path) = candidate {
            let raw = path.split('\t').next().unwrap_or("").trim();
            if raw != "/dev/null" {
                let raw = raw.strip_prefix("a/").or_else(|| raw.strip_prefix("b/")).unwrap_or(raw);
                validate_diff_path(&root, raw)?;
            }
        }
    }
    Ok(())
}

fn validate_diff_path(root: &Path, raw: &str) -> Result<(), (&'static str, &'static str)> {
    let relative = project_files::relative(raw).map_err(|_| ("denied", "补丁路径必须位于授权目录内"))?;
    let candidate = root.join(relative);
    let mut existing = candidate.as_path();
    while !existing.exists() {
        existing = existing.parent().ok_or(("denied", "补丁路径无效"))?;
    }
    let canonical = fs::canonicalize(existing).map_err(|_| ("denied", "补丁路径不可用"))?;
    if !canonical.starts_with(root) {
        return Err(("denied", "补丁路径指向授权目录之外"));
    }
    Ok(())
}

fn parse_and_apply_simple_diff(target: &Target<'_>, diff: &str) -> Result<Vec<String>, (&'static str, &'static str)> {
    let lines: Vec<&str> = diff.lines().collect();
    let mut i = 0;
    let mut touched = Vec::new();
    while i < lines.len() {
        if lines[i].starts_with("--- ") && i + 1 < lines.len() && lines[i + 1].starts_with("+++ ") {
            let new_header = lines[i + 1][4..].split('\t').next().unwrap_or("").trim();
            let rel_str = new_header.strip_prefix("b/").unwrap_or(new_header);
            i += 2;
            let rel = project_files::relative(rel_str).map_err(|_| ("invalid", "补丁目标路径无效"))?;
            let dest = target.root.join(&rel);
            let existing = if dest.is_file() {
                let b = project_files::read_bytes(target.root, rel_str, MAX_EDIT_FILE_BYTES)
                    .map_err(|_| ("failed", "读取补丁目标文件失败"))?;
                Some(String::from_utf8(b).map_err(|_| ("invalid", "目标文件非 UTF-8"))?)
            } else {
                None
            };
            let mut file_lines: Vec<String> = existing
                .as_deref()
                .map(|s| s.lines().map(str::to_owned).collect())
                .unwrap_or_default();
            let mut offset: isize = 0;

            while i < lines.len() && lines[i].starts_with("@@ ") {
                let header = lines[i];
                let old_start = header
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.strip_prefix('-'))
                    .and_then(|s| s.split(',').next())
                    .and_then(|n| n.parse::<usize>().ok())
                    .unwrap_or(1);
                i += 1;
                let mut old_block = Vec::new();
                let mut new_block = Vec::new();
                while i < lines.len()
                    && !lines[i].starts_with("@@ ")
                    && !lines[i].starts_with("--- ")
                    && !lines[i].starts_with("diff --git ")
                {
                    let line = lines[i];
                    if let Some(rest) = line.strip_prefix(' ') {
                        old_block.push(rest.to_owned());
                        new_block.push(rest.to_owned());
                    } else if let Some(rest) = line.strip_prefix('-') {
                        old_block.push(rest.to_owned());
                    } else if let Some(rest) = line.strip_prefix('+') {
                        new_block.push(rest.to_owned());
                    } else if line.starts_with("\\ No newline") {
                        // ignore
                    }
                    i += 1;
                }
                let expected_idx = ((old_start.saturating_sub(1)) as isize + offset).max(0) as usize;
                let pos = if expected_idx + old_block.len() <= file_lines.len()
                    && file_lines[expected_idx..expected_idx + old_block.len()] == old_block[..]
                {
                    expected_idx
                } else if !old_block.is_empty() {
                    file_lines
                        .windows(old_block.len())
                        .position(|w| w == old_block.as_slice())
                        .ok_or(("invalid", "补丁上下文与当前文件内容不匹配"))?
                } else {
                    expected_idx.min(file_lines.len())
                };
                file_lines.splice(pos..pos + old_block.len(), new_block.iter().cloned());
                offset += new_block.len() as isize - old_block.len() as isize;
            }
            let mut next = file_lines.join("\n");
            if !next.is_empty() {
                next.push('\n');
            }
            if let Some(parent) = dest.parent() {
                let _ = fs::create_dir_all(parent);
            }
            project_files::write_text(&dest, existing.as_deref(), &next)
                .map_err(|_| ("failed", "写入补丁结果失败"))?;
            touched.push(rel_str.to_owned());
        } else {
            i += 1;
        }
    }
    if touched.is_empty() {
        return Err(("invalid", "未解析到有效的 unified diff 文件块"));
    }
    Ok(touched)
}

pub(super) fn move_entry(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let from = args.get("from").and_then(Value::as_str).ok_or(INVALID)?;
    let to = args.get("to").and_then(Value::as_str).ok_or(INVALID)?;
    let src = target.root.join(project_files::relative(from).map_err(|_| INVALID)?);
    let dst = target.root.join(project_files::relative(to).map_err(|_| INVALID)?);
    if !src.exists() || dst.parent().is_none_or(|parent| !parent.is_dir()) {
        return Err(("invalid", "源路径不存在或目标父目录不存在"));
    }
    let authorized_root = fs::canonicalize(target.root).map_err(|_| ("denied", "授权目录不可用"))?;
    let source = fs::canonicalize(&src).map_err(|_| ("invalid", "源路径不可用"))?;
    let destination_parent = fs::canonicalize(dst.parent().ok_or(INVALID)?)
        .map_err(|_| ("invalid", "目标父目录不可用"))?;
    if !source.starts_with(&authorized_root) || !destination_parent.starts_with(&authorized_root) {
        return Err(("denied", "源路径和目标路径必须位于当前授权目录内"));
    }
    if dst.exists() && !fs::canonicalize(&dst).is_ok_and(|path| path.starts_with(&authorized_root)) {
        return Err(("denied", "目标路径指向授权目录之外"));
    }
    project_files::move_entry(&src, &dst).map_err(|_| ("failed", "移动或重命名失败，请检查源路径和目标路径"))?;
    Ok(json!({ "project": target.id, "from": from, "to": to, "moved": true }))
}

pub(super) fn list_tree(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let max_depth = number(args.get("max_depth"), 4).clamp(1, 10);
    let limit = number(args.get("limit"), 300).clamp(1, 1000);
    let base_rel = args.get("path").and_then(Value::as_str).unwrap_or("");
    let candidate = if base_rel.is_empty() {
        target.root.to_path_buf()
    } else {
        target.root.join(project_files::relative(base_rel).map_err(|_| INVALID)?)
    };
    let root = fs::canonicalize(&candidate).map_err(|_| ("invalid", "指定目录不存在"))?;
    let authorized_root = fs::canonicalize(target.root).map_err(|_| ("denied", "授权目录不可用"))?;
    if !root.starts_with(&authorized_root) || !root.is_dir() {
        return Err(("denied", "目录必须位于当前授权目录内"));
    }
    let mut entries = Vec::new();
    let mut truncated = false;
    walk_tree(&root, &root, 0, max_depth, limit, &mut entries, &mut truncated);
    Ok(json!({
        "project": target.id,
        "path": base_rel,
        "entries": entries,
        "count": entries.len(),
        "truncated": truncated
    }))
}

fn walk_tree(
    base: &Path,
    dir: &Path,
    depth: usize,
    max_depth: usize,
    limit: usize,
    out: &mut Vec<Value>,
    truncated: &mut bool,
) {
    if depth >= max_depth || *truncated {
        return;
    }
    let Ok(read_dir) = fs::read_dir(dir) else { return; };
    let mut items: Vec<_> = read_dir.flatten().collect();
    items.sort_by_key(|e| e.file_name());
    for entry in items {
        let name = entry.file_name().to_string_lossy().into_owned();
        if matches!(name.as_str(), ".git" | "node_modules" | "target" | ".next" | "dist" | "__pycache__") {
            continue;
        }
        if out.len() >= limit {
            *truncated = true;
            return;
        }
        let path = entry.path();
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        let rel = path.strip_prefix(base).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        out.push(json!({
            "path": rel,
            "kind": if is_dir { "directory" } else { "file" },
            "depth": depth + 1
        }));
        if is_dir {
            walk_tree(base, &path, depth + 1, max_depth, limit, out, truncated);
        }
    }
}

pub(super) fn project_build(target: &Target<'_>, args: &Arguments) -> ToolResult {
    run_project_task(target, args, "build")
}

pub(super) fn project_test(target: &Target<'_>, args: &Arguments) -> ToolResult {
    run_project_task(target, args, "test")
}

pub(super) fn project_format(target: &Target<'_>, args: &Arguments) -> ToolResult {
    run_project_task(target, args, "format")
}

fn run_project_task(target: &Target<'_>, args: &Arguments, task: &str) -> ToolResult {
    shell_tools::require_full_project(target)?;
    let cwd = shell_tools::resolve_cwd(target, args.get("cwd").and_then(Value::as_str))?;
    let timeout = number(args.get("timeout_secs"), 180) as u64;
    let extra: Vec<String> = args
        .get("args")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();

    let (program, mut base_args): (String, Vec<String>) = if let Some(custom) = args.get("command").and_then(Value::as_str) {
        let mut cmd = shell_tools::build_shell_command(custom, None);
        let mut res = shell_tools::run_command_sync(cmd, &cwd, timeout, None)?;
        res["project"] = json!(target.id);
        res["task"] = json!(task);
        return Ok(res);
    } else if cwd.join("Cargo.toml").is_file() {
        let a = match task {
            "build" => vec!["build".into()],
            "test" => vec!["test".into()],
            "format" => vec!["fmt".into()],
            _ => unreachable!(),
        };
        ("cargo".into(), a)
    } else if cwd.join("package.json").is_file() {
        let pm = if cwd.join("pnpm-lock.yaml").is_file() {
            "pnpm"
        } else if cwd.join("yarn.lock").is_file() {
            "yarn"
        } else {
            "npm"
        };
        #[cfg(windows)]
        let prog = format!("{pm}.cmd");
        #[cfg(not(windows))]
        let prog = pm.to_owned();
        let a = match task {
            "build" => vec!["run".into(), "build".into()],
            "test" => vec!["test".into()],
            "format" => {
                #[cfg(windows)]
                { return run_npx(&cwd, &["prettier", "--write", "."], &extra, timeout, target.id, task); }
                #[cfg(not(windows))]
                { return run_npx(&cwd, &["prettier", "--write", "."], &extra, timeout, target.id, task); }
            }
            _ => unreachable!(),
        };
        (prog, a)
    } else if cwd.join("go.mod").is_file() {
        match task {
            "build" => ("go".into(), vec!["build".into(), "./...".into()]),
            "test" => ("go".into(), vec!["test".into(), "./...".into()]),
            "format" => ("gofmt".into(), vec!["-w".into(), ".".into()]),
            _ => unreachable!(),
        }
    } else if cwd.join("pyproject.toml").is_file() || cwd.join("requirements.txt").is_file() {
        match task {
            "build" => ("python".into(), vec!["-m".into(), "build".into()]),
            "test" => ("pytest".into(), vec![]),
            "format" => ("ruff".into(), vec!["format".into(), ".".into()]),
            _ => unreachable!(),
        }
    } else {
        return Err(("invalid", "未能自动识别项目类型，请传入 command 参数指定执行命令"));
    };

    base_args.extend(extra);
    let mut cmd = Command::new(&program);
    cmd.args(&base_args);
    shell_tools::apply_no_window(&mut cmd);
    let mut res = shell_tools::run_command_sync(cmd, &cwd, timeout, None)?;
    res["project"] = json!(target.id);
    res["task"] = json!(task);
    res["program"] = json!(program);
    Ok(res)
}

fn run_npx(
    cwd: &Path,
    base: &[&str],
    extra: &[String],
    timeout: u64,
    project_id: &str,
    task: &str,
) -> ToolResult {
    #[cfg(windows)]
    let prog = "npx.cmd";
    #[cfg(not(windows))]
    let prog = "npx";
    let mut cmd = Command::new(prog);
    cmd.args(base).args(extra);
    shell_tools::apply_no_window(&mut cmd);
    let mut res = shell_tools::run_command_sync(cmd, cwd, timeout, None)?;
    res["project"] = json!(project_id);
    res["task"] = json!(task);
    res["program"] = json!(prog);
    Ok(res)
}
