use super::{
    project_files,
    tools::{number, Arguments, Target, ToolResult, DENIED, INVALID},
    ManagerError,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use regex::RegexBuilder;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const FILE_FAILURE: (&str, &str) = ("failed", "文件不存在、无法访问或超过读取上限");
const SCAN_LIMIT: usize = 4_096;
const TEXT_LIMIT: u64 = 1024 * 1024;
const ARTIFACT_LIMIT: u64 = 8 * 1024 * 1024;
const PAGE_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy)]
pub(super) enum Operation {
    Read,
    List,
    Overview,
    Search,
    Context,
    Metadata,
    Chunk,
    Inspect,
}

pub(super) fn execute(operation: Operation, target: &Target<'_>, args: &Arguments) -> ToolResult {
    let input = Value::Object(args.clone());
    match operation {
        Operation::Read => read_files(target, &input),
        Operation::List | Operation::Overview => {
            list_files(target, &input, matches!(operation, Operation::Overview))
        }
        Operation::Search | Operation::Context => {
            search(target, &input, matches!(operation, Operation::Context))
        }
        Operation::Metadata | Operation::Chunk | Operation::Inspect => {
            artifact(operation, target, &input)
        }
    }
}

fn relative(path: &str) -> Result<PathBuf, (&'static str, &'static str)> {
    let parsed = project_files::relative(path).map_err(|_| DENIED)?;
    if parsed.iter().any(|part| part.eq_ignore_ascii_case(".git")) {
        return Err(DENIED);
    }
    Ok(parsed)
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn budget(input: &Value) -> usize {
    number(input.get("max_result_bytes"), PAGE_BYTES)
}

fn read_files(target: &Target<'_>, input: &Value) -> ToolResult {
    let mut remaining = budget(input);
    let mut items = Vec::new();
    let numbers = input["with_line_numbers"] == true;
    for item in input["items"].as_array().ok_or(INVALID)? {
        let path = item["path"].as_str().ok_or(INVALID)?;
        let mut output = json!({"path":path,"status":"denied"});
        if relative(path).is_ok() {
            output["status"] = json!("unavailable");
            let text = project_files::read_bytes(target.root, path, TEXT_LIMIT)
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok());
            if let Some(text) = text.filter(|text| !text.contains('\0')) {
                output = file_page(target, item, path, &text, numbers, &mut remaining);
            }
        }
        items.push(output);
    }
    let truncated = items.iter().any(|item| item["truncated"] == true);
    Ok(json!({"project":target.id,"items":items,"truncated":truncated}))
}

fn file_page(
    target: &Target<'_>,
    item: &Value,
    path: &str,
    text: &str,
    numbers: bool,
    remaining: &mut usize,
) -> Value {
    let mut digest = Sha256::new();
    digest.update(target.generation.as_bytes());
    digest.update(target.grant_revision.to_be_bytes());
    for field in [target.id, path, text] {
        digest.update((field.len() as u64).to_be_bytes());
        digest.update(field.as_bytes());
    }
    let revision =
        (u64::from_be_bytes(digest.finalize()[..8].try_into().unwrap()) & ((1 << 53) - 1)).max(1);
    if item["expected_read_revision"]
        .as_u64()
        .is_some_and(|expected| expected != revision)
    {
        return json!({"path":path,"status":"stale","read_revision":revision});
    }
    let start_line = number(item.get("start_line"), 1);
    let limit = number(item.get("limit"), 100_000);
    let mut text_page = String::new();
    let mut returned = 0;
    let mut next_line = None;
    for (line_index, line) in text.split_inclusive('\n').enumerate().skip(start_line - 1) {
        let line_number = line_index + 1;
        let prefix = if numbers {
            format!("{line_number}: ")
        } else {
            String::new()
        };
        let cost = prefix.len() + serde_json::to_string(line).unwrap().len() - 2;
        if returned == limit || cost > *remaining {
            next_line = Some(line_number);
            break;
        }
        *remaining -= cost;
        text_page.push_str(&prefix);
        text_page.push_str(line);
        returned += 1;
    }
    json!({"path":path,"status":"ok","start_line":start_line,"returned_lines":returned,
           "text":text_page,"read_revision":revision,"next_line":next_line,"truncated":next_line.is_some()})
}

struct Entry {
    path: PathBuf,
    directory: bool,
}

fn scan(
    root: &Path,
    path: PathBuf,
    max_depth: Option<usize>,
    deadline: Instant,
) -> Result<(Vec<Entry>, bool), (&'static str, &'static str)> {
    let mut directories = vec![(path, 0)];
    let mut entries = Vec::new();
    let mut complete = true;
    while let Some((directory, depth)) = directories.pop() {
        if Instant::now() >= deadline || entries.len() >= SCAN_LIMIT {
            complete = false;
            break;
        }
        let available = SCAN_LIMIT.saturating_sub(entries.len());
        let (mut children, truncated) =
            match project_files::entries(&root.join(&directory), available) {
                Ok(result) => result,
                Err(_) if depth > 0 => {
                    complete = false;
                    continue;
                }
                Err(_) => return Err(FILE_FAILURE),
            };
        complete &= !truncated;
        children.sort_by(|a, b| a.name.cmp(&b.name));
        for child in children {
            if child.name.contains('\\') || relative(&child.name).is_err() {
                continue;
            }
            let path = directory.join(child.name);
            if path.to_string_lossy().len() > 1024 {
                complete = false;
                continue;
            }
            if let Some(max_depth) = max_depth.filter(|_| child.directory) {
                if depth + 1 < max_depth {
                    directories.push((path.clone(), depth + 1));
                } else {
                    complete = false;
                }
            }
            entries.push(Entry {
                path,
                directory: child.directory,
            });
        }
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((entries, complete))
}

fn list_files(target: &Target<'_>, input: &Value, overview: bool) -> ToolResult {
    let path = input["path"]
        .as_str()
        .map(relative)
        .transpose()?
        .unwrap_or_default();
    let max_depth = overview.then(|| number(input.get("max_depth"), 2));
    let (entries, complete) = scan(
        target.root,
        path.clone(),
        max_depth,
        Instant::now() + Duration::from_secs(3),
    )?;
    let offset = number(input.get("offset"), 0);
    let limit = number(input.get("limit"), 200);
    let next = (offset + limit < entries.len()).then_some(offset + limit);
    let page = entries.iter().skip(offset).take(limit).map(|entry| {
        json!({"path":display_path(&entry.path),"kind":if entry.directory {"directory"} else {"file"}})
    }).collect::<Vec<_>>();
    if !overview {
        return Ok(json!({
            "project":target.id,"path":display_path(&path),"entries":page,"returned":page.len(),
            "total_entries":entries.len(),"offset":offset,"next_offset":next,
            "truncated":next.is_some() || !complete,"total_is_lower_bound":!complete
        }));
    }
    let mut project_types = Vec::new();
    let mut manifests = Vec::new();
    let mut key_files = Vec::new();
    for entry in entries.iter().take(limit).filter(|entry| !entry.directory) {
        let name = entry
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        let kind = match name {
            "Cargo.toml" => Some("rust"),
            "package.json" => Some("javascript"),
            "go.mod" => Some("go"),
            "pyproject.toml" | "requirements.txt" => Some("python"),
            "pom.xml" => Some("java"),
            _ => None,
        };
        if let Some(kind) = kind {
            if !project_types.contains(&kind) {
                project_types.push(kind);
            }
            manifests.push(display_path(&entry.path));
        }
        if name.eq_ignore_ascii_case("readme.md") {
            key_files.push(display_path(&entry.path));
        }
    }
    Ok(json!({
        "schema_version":1,"project":target.id,"path":display_path(&path),"project_types":project_types,
        "manifests":manifests,"key_files":key_files,"top_level":page,"deterministic":true,
        "scan":{"max_depth":max_depth,"entries_seen":entries.len(),"truncated":!complete || next.is_some()}
    }))
}

fn search(target: &Target<'_>, input: &Value, context: bool) -> ToolResult {
    let queries = match (input.get("query"), input["queries"].as_array()) {
        (Some(query), None) if context => std::slice::from_ref(query),
        (None, Some(queries)) => queries,
        _ => return Err(INVALID),
    };
    let mut outputs = Vec::new();
    let mut remaining = budget(input);
    let request_deadline = Instant::now() + Duration::from_secs(5);
    for query in queries {
        let output = search_query(
            target.root,
            query,
            context.then_some(input),
            request_deadline,
            &mut remaining,
        )?;
        outputs.push(output);
    }
    let truncated = outputs.iter().any(|output| output["truncated"] == true);
    Ok(json!({"project":target.id,"results":outputs,"truncated":truncated}))
}

fn search_query(
    root: &Path,
    query: &Value,
    context: Option<&Value>,
    request_deadline: Instant,
    remaining: &mut usize,
) -> ToolResult {
    let path = query["path"].as_str().map(relative).transpose()?;
    if context.is_some() && path.is_none() {
        return Err(INVALID);
    }
    let pattern = query["pattern"].as_str().ok_or(INVALID)?;
    let pattern = if query["pattern_mode"] == "literal" {
        regex::escape(pattern)
    } else {
        pattern.to_owned()
    };
    let expression = RegexBuilder::new(&pattern)
        .size_limit(256 * 1024)
        .build()
        .map_err(|_| INVALID)?;
    let deadline = request_deadline
        .min(Instant::now() + Duration::from_secs(number(query.get("timeout_secs"), 5) as u64));
    let mut candidate_text = None;
    let (paths, mut complete) = match path {
        Some(path) => {
            let file = project_files::read_bytes(root, &display_path(&path), TEXT_LIMIT);
            match file {
                Ok(bytes) => {
                    candidate_text = Some(bytes);
                    (vec![path], true)
                }
                Err(_) if context.is_some() => return Err(FILE_FAILURE),
                Err(_) => {
                    let (entries, complete) = scan(root, path, Some(12), deadline)?;
                    (file_paths(entries), complete)
                }
            }
        }
        None => {
            let (entries, complete) = scan(root, PathBuf::new(), Some(12), deadline)?;
            (file_paths(entries), complete)
        }
    };
    let mut count = 0;
    let mut matches = Vec::new();
    let mut scanned = 0;
    let mut unreadable = 0;
    let mode = query["result_mode"].as_str().unwrap_or("matches");
    let limit = context.map_or_else(
        || number(query.get("limit"), 50),
        |config| number(config.get("max_reads"), 8).min(number(query.get("limit"), 8)),
    );
    let before = context.map_or_else(
        || number(query.get("context_before"), 0),
        |config| number(config.get("read_before"), 40),
    );
    let after = context.map_or_else(
        || number(query.get("context_after"), 0),
        |config| number(config.get("read_after"), 40),
    );
    let numbers = context.is_some_and(|config| config["with_line_numbers"] == true);
    'files: for path in paths {
        if Instant::now() >= deadline {
            complete = false;
            break;
        }
        let path = display_path(&path);
        let bytes = candidate_text
            .take()
            .or_else(|| project_files::read_bytes(root, &path, TEXT_LIMIT).ok());
        let Some(bytes) = bytes else {
            unreadable += 1;
            complete = false;
            continue;
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        if text.contains('\0') {
            continue;
        }
        scanned += 1;
        let lines = text.lines().collect::<Vec<_>>();
        for (line, text) in lines.iter().enumerate() {
            if line % 64 == 0 && Instant::now() >= deadline {
                complete = false;
                break 'files;
            }
            if !expression.is_match(text) {
                continue;
            }
            if count == limit {
                complete = false;
                break 'files;
            }
            if mode == "count" {
                count += 1;
                continue;
            }
            let entry = if mode == "files_with_matches" {
                json!({"path":path})
            } else {
                let start = line.saturating_sub(before);
                let end = (line + after + 1).min(lines.len());
                let context = lines[start..end]
                    .iter()
                    .enumerate()
                    .map(|(index, text)| {
                        if numbers {
                            format!("{}: {text}", start + index + 1)
                        } else {
                            (*text).to_owned()
                        }
                    })
                    .collect::<Vec<_>>();
                json!({"path":path,"line":line+1,"text":text,"context_start_line":start+1,"context":context})
            };
            let cost = entry.to_string().len();
            if cost > *remaining {
                complete = false;
                break 'files;
            }
            *remaining -= cost;
            count += 1;
            matches.push(entry);
            if mode == "files_with_matches" {
                break;
            }
        }
    }
    Ok(
        json!({"count":count,"matches":matches,"scanned_files":scanned,
              "unreadable_files":unreadable,"truncated":!complete,"result_mode":mode}),
    )
}

fn file_paths(entries: Vec<Entry>) -> Vec<PathBuf> {
    entries
        .into_iter()
        .filter(|entry| !entry.directory)
        .map(|entry| entry.path)
        .collect()
}

fn artifact(operation: Operation, target: &Target<'_>, input: &Value) -> ToolResult {
    let path = input["path"].as_str().ok_or(INVALID)?;
    relative(path)?;
    let metadata = matches!(operation, Operation::Metadata)
        || matches!(operation, Operation::Inspect) && input["action"] == "metadata";
    if metadata && (input.get("offset").is_some() || input.get("length").is_some()) {
        return Err(INVALID);
    }
    let expected = input["expected_sha256"].as_str();
    if expected.is_some_and(|digest| {
        digest.len() != 64
            || !digest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    }) {
        return Err(INVALID);
    }
    let bytes = match project_files::read_bytes(target.root, path, ARTIFACT_LIMIT) {
        Ok(bytes) => bytes,
        Err(ManagerError::Io(error))
            if input["allow_missing"] == true && error.kind() == io::ErrorKind::NotFound =>
        {
            return Ok(json!({"project":target.id,"path":path,"exists":false,"missing":true}));
        }
        Err(_) => return Err(FILE_FAILURE),
    };
    let sha256 = format!("{:x}", Sha256::digest(&bytes));
    if expected.is_some_and(|expected| expected != sha256) {
        return Err(("stale", "产物版本已变化，请重新读取元数据"));
    }
    let mime = mime_guess::from_path(path)
        .first_or_octet_stream()
        .to_string();
    if metadata {
        return Ok(
            json!({"project":target.id,"path":path,"exists":true,"missing":false,
                         "bytes":bytes.len(),"sha256":sha256,"mime_type":mime}),
        );
    }
    let offset = number(input.get("offset"), 0);
    let length = number(input.get("length"), PAGE_BYTES);
    if offset > bytes.len() {
        return Err(INVALID);
    }
    let end = (offset + length).min(bytes.len());
    let eof = end == bytes.len();
    Ok(json!({
        "project":target.id,"path":path,"mime_type":mime,"file_bytes":bytes.len(),"sha256":sha256,
        "offset":offset,"bytes_returned":end-offset,"content_base64":STANDARD.encode(&bytes[offset..end]),
        "next_offset":(!eof).then_some(end),"truncated":!eof,"eof":eof
    }))
}
