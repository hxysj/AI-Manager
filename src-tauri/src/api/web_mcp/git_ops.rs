use super::{
    project_files, shell_tools,
    tools::{number, Arguments, Target, ToolResult, INVALID},
};
use serde_json::{json, Value};
use std::process::Command;

fn run_git(target: &Target<'_>, args: &[&str], timeout_secs: u64) -> ToolResult {
    let cwd = project_files::program_path(target.root);
    let mut cmd = Command::new("git");
    cmd.args(["--no-pager"]).args(args);
    shell_tools::apply_no_window(&mut cmd);
    let mut res = shell_tools::run_command_sync(cmd, cwd, timeout_secs, None)?;
    res["project"] = json!(target.id);
    Ok(res)
}

pub(super) fn git_status(target: &Target<'_>, _args: &Arguments) -> ToolResult {
    let res = run_git(target, &["status", "--porcelain=v2", "--branch"], 20)?;
    if res["ok"] != true {
        return Ok(res);
    }
    let stdout = res["stdout"].as_str().unwrap_or("");
    let mut branch = String::new();
    let mut upstream = None::<String>;
    let mut ahead = 0i64;
    let mut behind = 0i64;
    let mut staged = Vec::new();
    let mut unstaged = Vec::new();
    let mut untracked = Vec::new();

    for line in stdout.lines() {
        if let Some(b) = line.strip_prefix("# branch.head ") {
            branch = b.trim().to_owned();
        } else if let Some(u) = line.strip_prefix("# branch.upstream ") {
            upstream = Some(u.trim().to_owned());
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            let mut parts = ab.split_whitespace();
            if let Some(a) = parts.next().and_then(|s| s.strip_prefix('+')).and_then(|n| n.parse::<i64>().ok()) {
                ahead = a;
            }
            if let Some(b) = parts.next().and_then(|s| s.strip_prefix('-')).and_then(|n| n.parse::<i64>().ok()) {
                behind = b;
            }
        } else if let Some(path) = line.strip_prefix("? ") {
            untracked.push(path.to_owned());
        } else if line.starts_with("1 ") || line.starts_with("2 ") {
            let parts: Vec<&str> = line.splitn(9, ' ').collect();
            if parts.len() >= 9 {
                let xy = parts[1].as_bytes();
                let path = parts[8].to_owned();
                if xy.first().copied().unwrap_or(b'.') != b'.' {
                    staged.push(json!({ "status": (xy[0] as char).to_string(), "path": path }));
                }
                if xy.get(1).copied().unwrap_or(b'.') != b'.' {
                    unstaged.push(json!({ "status": (xy[1] as char).to_string(), "path": path }));
                }
            }
        }
    }

    Ok(json!({
        "project": target.id,
        "branch": branch,
        "upstream": upstream,
        "ahead": ahead,
        "behind": behind,
        "clean": staged.is_empty() && unstaged.is_empty() && untracked.is_empty(),
        "staged": staged,
        "unstaged": unstaged,
        "untracked": untracked
    }))
}

pub(super) fn git_branches(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let include_remote = args.get("all") == Some(&Value::Bool(true));
    let git_args: Vec<&str> = if include_remote {
        vec!["branch", "-a", "--format=%(HEAD)%00%(refname:short)%00%(objectname:short)%00%(subject)"]
    } else {
        vec!["branch", "--format=%(HEAD)%00%(refname:short)%00%(objectname:short)%00%(subject)"]
    };
    let res = run_git(target, &git_args, 20)?;
    if res["ok"] != true {
        return Ok(res);
    }
    let mut current = None::<String>;
    let mut branches = Vec::new();
    for line in res["stdout"].as_str().unwrap_or("").lines() {
        let mut fields = line.split('\0');
        let head = fields.next().unwrap_or("").trim();
        let Some(name) = fields.next().filter(|s| !s.is_empty()) else { continue; };
        let commit = fields.next().unwrap_or("");
        let subject = fields.next().unwrap_or("");
        let is_current = head == "*";
        if is_current {
            current = Some(name.to_owned());
        }
        branches.push(json!({
            "name": name,
            "current": is_current,
            "commit": commit,
            "subject": subject
        }));
    }
    Ok(json!({ "project": target.id, "current": current, "branches": branches, "count": branches.len() }))
}

pub(super) fn git_show(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let rev = args.get("rev").and_then(Value::as_str).unwrap_or("HEAD");
    if rev.is_empty() || rev.len() > 256 || rev.starts_with('-') || rev.bytes().any(|b| b.is_ascii_control()) {
        return Err(INVALID);
    }
    let stat_only = args.get("stat_only") == Some(&Value::Bool(true));
    let mut git_args = vec!["show".to_owned(), "--no-color".to_owned()];
    if stat_only {
        git_args.push("--stat".to_owned());
    }
    git_args.push(rev.to_owned());
    git_args.push("--".to_owned());
    git_args.push(match args.get("path").and_then(Value::as_str) {
        Some(path) => validate_path(path)?,
        None => ".".to_owned(),
    });
    let refs: Vec<&str> = git_args.iter().map(String::as_str).collect();
    run_git(target, &refs, 30)
}

pub(super) fn read_workspace_changes(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let status = git_status(target, args)?;
    let diff_stat = run_git(target, &["diff", "--stat", "--no-color", "--", "."], 20)?;
    let staged_stat = run_git(target, &["diff", "--cached", "--stat", "--no-color", "--", "."], 20)?;
    Ok(json!({
        "project": target.id,
        "status": status,
        "unstaged_stat": diff_stat["stdout"],
        "staged_stat": staged_stat["stdout"]
    }))
}

pub(super) fn read_git_diff_hunks(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let staged = args.get("staged") == Some(&Value::Bool(true));
    let max_hunks = number(args.get("max_hunks"), 50).clamp(1, 200);
    let mut git_args = vec!["diff".to_owned(), "--no-color".to_owned(), "--unified=3".to_owned()];
    if staged {
        git_args.push("--cached".to_owned());
    }
    git_args.push("--".to_owned());
    git_args.push(match args.get("path").and_then(Value::as_str) {
        Some(path) => validate_path(path)?,
        None => ".".to_owned(),
    });
    let refs: Vec<&str> = git_args.iter().map(String::as_str).collect();
    let res = run_git(target, &refs, 30)?;
    if res["ok"] != true {
        return Ok(res);
    }
    let stdout = res["stdout"].as_str().unwrap_or("");
    let mut hunks = Vec::new();
    let mut current_file = String::new();
    let mut cur_header = None::<String>;
    let mut cur_lines: Vec<String> = Vec::new();

    let flush = |hunks: &mut Vec<Value>, file: &str, hdr: &mut Option<String>, lines: &mut Vec<String>| {
        if let Some(header) = hdr.take() {
            hunks.push(json!({
                "file": file,
                "header": header,
                "lines": std::mem::take(lines)
            }));
        }
    };

    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("+++ b/") {
            flush(&mut hunks, &current_file, &mut cur_header, &mut cur_lines);
            current_file = rest.to_owned();
        } else if line.starts_with("@@ ") {
            flush(&mut hunks, &current_file, &mut cur_header, &mut cur_lines);
            if hunks.len() >= max_hunks {
                break;
            }
            cur_header = Some(line.to_owned());
        } else if cur_header.is_some() {
            cur_lines.push(line.to_owned());
        }
    }
    if hunks.len() < max_hunks {
        flush(&mut hunks, &current_file, &mut cur_header, &mut cur_lines);
    }
    Ok(json!({ "project": target.id, "staged": staged, "hunks": hunks, "count": hunks.len() }))
}

pub(super) fn git_stage(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let unstage = args.get("unstage") == Some(&Value::Bool(true));
    let all = args.get("all") == Some(&Value::Bool(true));
    let paths: Vec<String> = args.get("paths").and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    let mut git_args: Vec<String> = if unstage {
        vec!["reset".into(), "HEAD".into()]
    } else {
        vec!["add".into()]
    };
    if all {
        if unstage {
            git_args.extend(["--".into(), ".".into()]);
        } else {
            git_args.extend(["-A".into(), "--".into(), ".".into()]);
        }
    } else if !paths.is_empty() {
        git_args.push("--".into());
        for path in paths {
            git_args.push(validate_path(&path)?);
        }
    } else {
        return Err(INVALID);
    }
    let refs: Vec<&str> = git_args.iter().map(String::as_str).collect();
    run_git(target, &refs, 30)
}

pub(super) fn git_commit(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let message = args.get("message").and_then(Value::as_str)
        .map(str::trim).filter(|s| !s.is_empty()).ok_or(INVALID)?;
    if args.get("stage_all") == Some(&Value::Bool(true)) {
        let _ = run_git(target, &["add", "-A", "--", "."], 30)?;
    }
    ensure_staged_paths_scoped(target)?;
    run_git(target, &["commit", "-m", message], 30)
}

pub(super) fn git_checkout(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let branch = args.get("branch").and_then(Value::as_str).filter(|s| !s.trim().is_empty());
    let create = args.get("create") == Some(&Value::Bool(true));
    let paths: Vec<String> = args.get("paths").and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    if branch.is_some_and(|b| b.starts_with('-') || b.len() > 256 || b.bytes().any(|c| c.is_ascii_control())) {
        return Err(INVALID);
    }
    if branch.is_some() && paths.is_empty() && !target.scope.is_empty() {
        return Err(("denied", "仅授权了项目子目录，不能切换会影响整个仓库的分支"));
    }
    if create && !paths.is_empty() {
        return Err(INVALID);
    }
    let mut git_args: Vec<String> = vec!["checkout".into()];
    if create { git_args.push("-b".into()); }
    if let Some(branch) = branch { git_args.push(branch.to_owned()); }
    if !paths.is_empty() {
        git_args.push("--".into());
        for path in paths { git_args.push(validate_path(&path)?); }
    }
    if git_args.len() == 1 { return Err(INVALID); }
    let refs: Vec<&str> = git_args.iter().map(String::as_str).collect();
    run_git(target, &refs, 30)
}

fn validate_path(path: &str) -> Result<String, (&'static str, &'static str)> {
    let relative = project_files::relative(path).map_err(|_| ("denied", "Git 路径必须位于授权目录内"))?;
    if relative.as_os_str().is_empty() { return Err(INVALID); }
    Ok(relative.to_string_lossy().replace('\\', "/"))
}

fn ensure_staged_paths_scoped(target: &Target<'_>) -> Result<(), (&'static str, &'static str)> {
    if target.scope.is_empty() { return Ok(()); }
    let mut command = Command::new("git");
    command.args(["diff", "--cached", "--name-only", "-z"])
        .current_dir(project_files::program_path(target.project_root));
    shell_tools::apply_no_window(&mut command);
    let output = command.output().map_err(|_| ("failed", "无法检查 Git 暂存区"))?;
    if !output.status.success() { return Err(("failed", "无法检查 Git 暂存区")); }
    let scope = target.scope.replace('\\', "/").trim_matches('/').to_owned();
    for raw in String::from_utf8_lossy(&output.stdout).split('\0').filter(|path| !path.is_empty()) {
        let path = raw.replace('\\', "/");
        if path != scope && !path.starts_with(&format!("{scope}/")) {
            return Err(("denied", "暂存区包含授权目录之外的变更，拒绝提交"));
        }
    }
    Ok(())
}
