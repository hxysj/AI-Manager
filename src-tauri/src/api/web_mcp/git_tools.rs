use super::{
    project_files,
    tools::{number, Arguments, Target, ToolResult, DENIED},
};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::{
    collections::BTreeSet,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;
const UNAVAILABLE: (&str, &str) = ("unavailable", "本地 Git 索引不可用或格式不受支持");
const GIT_FAILED: (&str, &str) = ("failed", "无法读取本地 Git 数据，请检查 Git 安装与仓库状态");
const RESULT_LIMIT: u64 = 128 * 1024;

pub(super) fn log(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let path = scoped_path(target, args)?;
    let limit = number(args.get("limit"), 20);
    let offset = number(args.get("offset"), 0);
    let limit_arg = format!("--max-count={}", limit + 1);
    let offset_arg = format!("--skip={offset}");
    let bytes = git_output(
        target,
        &[
            "log",
            "--no-show-signature",
            "--no-notes",
            "--no-decorate",
            "--no-patch",
            "--format=%H%x00%aI%x00%s%x00",
            "--encoding=UTF-8",
            &limit_arg,
            &offset_arg,
            "HEAD",
            "--",
            &path,
        ],
        RESULT_LIMIT,
    )?;
    let text = String::from_utf8_lossy(&bytes);
    let mut commits = text
        .lines()
        .take(limit + 1)
        .filter_map(|line| {
            let mut fields = line.split('\0');
            Some(json!({
                "commit":fields.next()?, "authored_at":fields.next()?, "subject":fields.next()?
            }))
        })
        .collect::<Vec<_>>();
    let next_offset = (commits.len() > limit).then_some(offset + limit);
    commits.truncate(limit);
    Ok(json!({
        "project":target.id,"commits":commits,"next_offset":next_offset,"truncated":next_offset.is_some()
    }))
}

pub(super) fn diff(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let path = scoped_path(target, args)?;
    let relative = args["path"].as_str().unwrap();
    if args.get("staged") == Some(&Value::Bool(true)) {
        let bytes = git_output(
            target,
            &[
                "diff",
                "--cached",
                "--no-ext-diff",
                "--no-textconv",
                "--no-renames",
                "--ignore-submodules=all",
                "--no-color",
                "--no-relative",
                "--",
                &path,
            ],
            RESULT_LIMIT,
        )?;
        return Ok(json!({
            "project":target.id,"path":relative,"staged":true,"changed":!bytes.is_empty(),
            "patch":String::from_utf8_lossy(&bytes)
        }));
    }

    // Git 只读取暂存区对象。工作区内容由原有的安全文件读取器取得。
    let current = project_files::read_bytes(target.root, relative, RESULT_LIMIT / 2)
        .map_err(|_| ("unavailable", "工作区文件不可读、已删除或超过 64 KiB"))?;
    let object = format!(":{path}");
    let index = git_output(target, &["cat-file", "blob", &object], RESULT_LIMIT / 2)?;
    let old = text_lines(&index)?;
    let new = text_lines(&current)?;
    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    Ok(json!({
        "project":target.id,"path":relative,"staged":false,"changed":old != new,
        "start_line":prefix + 1, "removed":old[prefix..old.len() - suffix].concat(),
        "added":new[prefix..new.len() - suffix].concat()
    }))
}

fn text_lines(bytes: &[u8]) -> Result<Vec<&str>, (&'static str, &'static str)> {
    std::str::from_utf8(bytes)
        .ok()
        .filter(|text| !text.contains('\0'))
        .map(|text| text.split_inclusive('\n').collect())
        .ok_or(("unavailable", "工作区差异仅支持 UTF-8 文本"))
}

fn scoped_path(
    target: &Target<'_>,
    args: &Arguments,
) -> Result<String, (&'static str, &'static str)> {
    let mut path = PathBuf::from(target.scope);
    if let Some(file) = args.get("path").and_then(Value::as_str) {
        path.push(project_files::relative(file).map_err(|_| DENIED)?);
    }
    if path.iter().any(|part| part.eq_ignore_ascii_case(".git")) {
        return Err(DENIED);
    }
    Ok(if path.as_os_str().is_empty() {
        ".".into()
    } else {
        path.to_string_lossy().replace('\\', "/")
    })
}

fn git_output(
    target: &Target<'_>,
    args: &[&str],
    limit: u64,
) -> Result<Vec<u8>, (&'static str, &'static str)> {
    let git_dir = target.project_root.join(".git");
    if git_dir.canonicalize().ok().as_ref() != Some(&git_dir) || !git_dir.is_dir() {
        return Err(("unavailable", "仅支持项目根目录下有本地 .git 目录的仓库"));
    }
    let git = git_executable().ok_or(GIT_FAILED)?;
    let mut command = Command::new(&git);
    command
        .current_dir(git.parent().unwrap())
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "--no-pager",
            "--no-replace-objects",
            "--literal-pathspecs",
            "-c",
            "core.fsmonitor=false",
            "--git-dir",
        ])
        .arg(project_files::program_path(&git_dir))
        .arg("--work-tree")
        .arg(project_files::program_path(target.project_root))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        if let Some(root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
    }
    let mut child = command.spawn().map_err(|_| GIT_FAILED)?;
    let mut output = Vec::new();
    let result = child
        .stdout
        .take()
        .unwrap()
        .take(limit + 1)
        .read_to_end(&mut output);
    if result.is_err() || output.len() as u64 > limit {
        let _ = child.kill();
        let _ = child.wait();
        return Err(("failed", "Git 输出超过上限或读取中断，请缩小查询范围"));
    }
    if !child.wait().map_err(|_| GIT_FAILED)?.success() {
        return Err(GIT_FAILED);
    }
    Ok(output)
}

pub(super) fn git_executable() -> Option<PathBuf> {
    #[cfg(windows)]
    let candidates = ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|root| PathBuf::from(root).join("Git/cmd/git.exe"));
    #[cfg(unix)]
    let candidates = [
        "/usr/bin/git",
        "/usr/local/bin/git",
        "/opt/homebrew/bin/git",
    ]
    .into_iter()
    .map(PathBuf::from);
    candidates
        .filter(|path| path.is_absolute())
        .find(|path| path.is_file())
}

pub(super) fn list_tracked(target: &Target<'_>, args: &Arguments) -> ToolResult {
    let filter = args
        .get("path")
        .and_then(Value::as_str)
        .map(project_files::relative)
        .transpose()
        .map_err(|_| DENIED)?;
    let scope = Path::new(target.scope);
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .map(str::to_lowercase);
    let depth = number(args.get("depth"), usize::MAX);
    let index = project_files::read_bytes(target.project_root, ".git/index", MAX_INDEX_BYTES)
        .map_err(|_| UNAVAILABLE)?;
    let names = index_paths(&index).ok_or(UNAVAILABLE)?;
    let entries = names
        .into_iter()
        .filter_map(|path| {
            let path = std::str::from_utf8(&path).ok()?;
            if path.contains('\\') {
                return None;
            }
            let path = project_files::relative(path).ok()?;
            let within_grant = path.strip_prefix(scope).ok()?;
            let within_filter = match &filter {
                Some(filter) => within_grant.strip_prefix(filter).ok()?,
                None => within_grant,
            };
            if within_grant.as_os_str().is_empty() || within_filter.components().count() > depth {
                return None;
            }
            let text = within_grant.to_str()?.replace('\\', "/");
            query
                .as_ref()
                .is_none_or(|query| text.to_lowercase().contains(query))
                .then_some(text)
        })
        .collect::<BTreeSet<_>>();
    let offset = number(args.get("offset"), 0);
    let limit = number(args.get("limit"), 200);
    let count = entries.len();
    let next_offset = (offset + limit < count).then_some(offset + limit);
    let page = entries
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    Ok(json!({
        "project":target.id,"source":"git_index","entries":page,
        "returned":page.len(),"total_entries":count,"offset":offset,
        "next_offset":next_offset,"truncated":next_offset.is_some()
    }))
}

fn index_paths(index: &[u8]) -> Option<Vec<Vec<u8>>> {
    let (data, hash_size) = checked_index(index)?;
    if data.get(..4)? != b"DIRC" {
        return None;
    }
    let version = uint(data.get(4..8)?)? as usize;
    if !(2..=4).contains(&version) {
        return None;
    }
    let count = uint(data.get(8..12)?)? as usize;
    let mut cursor = 12;
    let mut previous = Vec::new();
    let mut paths = Vec::new();
    let mut decoded_bytes = 0;
    for _ in 0..count {
        let start = cursor;
        let flags_offset = start + 40 + hash_size;
        let flags = u16::from_be_bytes(data.get(flags_offset..flags_offset + 2)?.try_into().ok()?);
        cursor = flags_offset + 2;
        if flags & 0x4000 != 0 {
            if version == 2 {
                return None;
            }
            cursor += 2;
        }
        let prefix_length = if version == 4 {
            let removed = decode_removal(data, &mut cursor)?;
            previous.len().checked_sub(removed)?
        } else {
            0
        };
        let end = data
            .get(cursor..)?
            .iter()
            .take(1025)
            .position(|byte| *byte == 0)?;
        let mut name = previous.get(..prefix_length)?.to_vec();
        name.extend_from_slice(data.get(cursor..cursor + end)?);
        if name.is_empty() || name.len() > 1024 {
            return None;
        }
        decoded_bytes += name.len();
        if decoded_bytes as u64 > MAX_INDEX_BYTES * 2 {
            return None;
        }
        cursor += end + 1;
        if version < 4 {
            cursor = start + (cursor - start).next_multiple_of(8);
        }
        previous.clone_from(&name);
        paths.push(name);
    }
    while cursor < data.len() {
        let signature = data.get(cursor..cursor + 4)?;
        let size = uint(data.get(cursor + 4..cursor + 8)?)? as usize;
        // 小写签名表示必需扩展。分离索引和稀疏索引需要其他数据源。
        if !signature[0].is_ascii_uppercase() {
            return None;
        }
        cursor = cursor.checked_add(8)?.checked_add(size)?;
    }
    (cursor == data.len()).then_some(paths)
}

fn checked_index(index: &[u8]) -> Option<(&[u8], usize)> {
    for hash_size in [20, 32] {
        let split = match index.len().checked_sub(hash_size) {
            Some(split) if split >= 12 => split,
            _ => continue,
        };
        let (data, checksum) = index.split_at(split);
        let valid = if hash_size == 20 {
            Sha1::digest(data).as_slice() == checksum
        } else {
            Sha256::digest(data).as_slice() == checksum
        };
        if valid {
            return Some((data, hash_size));
        }
    }
    None
}

fn decode_removal(data: &[u8], cursor: &mut usize) -> Option<usize> {
    let mut result = 0usize;
    for _ in 0..3 {
        let byte = *data.get(*cursor)?;
        *cursor += 1;
        result = (result << 7) | usize::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Some(result);
        }
        result += 1;
    }
    None
}

fn uint(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}
