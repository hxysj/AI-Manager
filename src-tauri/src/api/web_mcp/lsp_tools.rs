use super::{
    project_files, shell_tools,
    tools::{number, Arguments, Target, ToolResult, INVALID},
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicI64, Ordering},
        Arc, Condvar, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct LspManager {
    servers: Mutex<HashMap<(String, String), Arc<LspServer>>>,
}

impl LspManager {
    pub(super) fn shutdown_all(&self) {
        let all: Vec<_> = self.servers.lock().unwrap().drain().map(|(_, v)| v).collect();
        for srv in all {
            srv.kill();
        }
    }

    pub(super) fn status(&self, project: Option<&str>) -> Value {
        let items: Vec<Value> = self
            .servers
            .lock()
            .unwrap()
            .iter()
            .filter(|((p, _), _)| project.is_none_or(|f| f == p))
            .map(|((p, lang), srv)| {
                json!({
                    "project": p,
                    "language": lang,
                    "program": srv.program,
                    "pid": srv.pid,
                    "alive": !srv.closed.lock().unwrap().0,
                    "diagnostics_files": srv.diagnostics.lock().unwrap().len()
                })
            })
            .collect();
        json!({ "servers": items, "count": items.len() })
    }
}

impl Drop for LspManager {
    fn drop(&mut self) {
        self.shutdown_all();
    }
}

struct PendingResponse {
    responses: HashMap<i64, Value>,
}

struct LspServer {
    program: String,
    pid: u32,
    next_id: AtomicI64,
    stdin: Mutex<Option<ChildStdin>>,
    child: Mutex<Option<Child>>,
    pending: Mutex<PendingResponse>,
    diagnostics: Mutex<HashMap<String, Value>>,
    opened_docs: Mutex<HashMap<String, i64>>,
    closed: Mutex<(bool,)>,
    notify: Condvar,
}

impl LspServer {
    fn start(root: &Path, program: &str, args: &[&str]) -> Result<Arc<Self>, (&'static str, &'static str)> {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        shell_tools::apply_no_window(&mut cmd);
        let mut child = cmd
            .spawn()
            .map_err(|_| ("unavailable", "未找到或无法启动语言服务器（请确认已安装并加入 PATH）"))?;
        let pid = child.id();
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().ok_or(("failed", "无法读取语言服务器输出"))?;
        let srv = Arc::new(Self {
            program: program.to_owned(),
            pid,
            next_id: AtomicI64::new(1),
            stdin: Mutex::new(stdin),
            child: Mutex::new(Some(child)),
            pending: Mutex::new(PendingResponse { responses: HashMap::new() }),
            diagnostics: Mutex::new(HashMap::new()),
            opened_docs: Mutex::new(HashMap::new()),
            closed: Mutex::new((false,)),
            notify: Condvar::new(),
        });

        let reader_srv = Arc::clone(&srv);
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            while let Some(msg) = read_lsp_message(&mut reader) {
                if let Some(id) = msg.get("id").and_then(Value::as_i64) {
                    reader_srv.pending.lock().unwrap().responses.insert(id, msg);
                    reader_srv.notify.notify_all();
                } else if msg.get("method").and_then(Value::as_str) == Some("textDocument/publishDiagnostics") {
                    if let Some(uri) = msg.pointer("/params/uri").and_then(Value::as_str) {
                        let diags = msg.pointer("/params/diagnostics").cloned().unwrap_or_else(|| json!([]));
                        reader_srv.diagnostics.lock().unwrap().insert(uri.to_owned(), diags);
                        reader_srv.notify.notify_all();
                    }
                }
            }
            reader_srv.closed.lock().unwrap().0 = true;
            reader_srv.notify.notify_all();
        });

        let root_uri = path_to_uri(root);
        let init_params = json!({
            "processId": std::process::id(),
            "rootUri": root_uri,
            "capabilities": {
                "textDocument": {
                    "hover": { "contentFormat": ["markdown", "plaintext"] },
                    "publishDiagnostics": {}
                }
            }
        });
        let _ = srv.request("initialize", init_params, Duration::from_secs(15))?;
        let _ = srv.notify_server("initialized", json!({}));
        Ok(srv)
    }

    fn send_json(&self, value: &Value) -> Result<(), (&'static str, &'static str)> {
        let body = value.to_string();
        let frame = format!("Content-Length: {}\r\n\r\n{}", body.len(), body);
        let mut g = self.stdin.lock().unwrap();
        let stdin = g.as_mut().ok_or(("failed", "语言服务器已关闭"))?;
        stdin
            .write_all(frame.as_bytes())
            .and_then(|_| stdin.flush())
            .map_err(|_| ("failed", "写入语言服务器请求失败"))
    }

    fn notify_server(&self, method: &str, params: Value) -> Result<(), (&'static str, &'static str)> {
        self.send_json(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }

    fn request(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, (&'static str, &'static str)> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        self.send_json(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        let deadline = Instant::now() + timeout;
        let mut g = self.pending.lock().unwrap();
        loop {
            if let Some(resp) = g.responses.remove(&id) {
                if let Some(err) = resp.get("error") {
                    let _ = err;
                    return Err(("failed", "语言服务器返回错误"));
                }
                return Ok(resp.get("result").cloned().unwrap_or(Value::Null));
            }
            if self.closed.lock().unwrap().0 {
                return Err(("failed", "语言服务器意外退出"));
            }
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                return Err(("failed", "语言服务器请求超时"));
            };
            let (next, res) = self.notify.wait_timeout(g, rem).unwrap();
            g = next;
            if res.timed_out() {
                return Err(("failed", "语言服务器请求超时"));
            }
        }
    }

    fn sync_document(&self, path: &Path, language_id: &str) -> Result<String, (&'static str, &'static str)> {
        let uri = path_to_uri(path);
        let text = std::fs::read_to_string(path).map_err(|_| ("failed", "读取源码文件失败"))?;
        let mut opened = self.opened_docs.lock().unwrap();
        if let Some(ver) = opened.get_mut(&uri) {
            *ver += 1;
            let version = *ver;
            drop(opened);
            self.notify_server(
                "textDocument/didChange",
                json!({
                    "textDocument": { "uri": uri, "version": version },
                    "contentChanges": [{ "text": text }]
                }),
            )?;
        } else {
            opened.insert(uri.clone(), 1);
            drop(opened);
            self.notify_server(
                "textDocument/didOpen",
                json!({
                    "textDocument": {
                        "uri": uri,
                        "languageId": language_id,
                        "version": 1,
                        "text": text
                    }
                }),
            )?;
        }
        Ok(uri)
    }

    fn kill(&self) {
        let _ = self.notify_server("exit", Value::Null);
        *self.stdin.lock().unwrap() = None;
        if let Some(mut child) = self.child.lock().unwrap().take() {
            shell_tools::kill_process_tree(self.pid, &mut child);
            let _ = child.wait();
        }
        self.closed.lock().unwrap().0 = true;
        self.notify.notify_all();
    }
}

fn read_lsp_message(reader: &mut BufReader<std::process::ChildStdout>) -> Option<Value> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some(val) = trimmed
            .strip_prefix("Content-Length:")
            .or_else(|| trimmed.strip_prefix("content-length:"))
        {
            content_length = val.trim().parse::<usize>().ok();
        }
    }
    let len = content_length?;
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

fn path_to_uri(path: &Path) -> String {
    let clean = project_files::program_path(path);
    url::Url::from_file_path(clean)
        .map(|u| u.to_string())
        .unwrap_or_else(|_| format!("file:///{}", clean.to_string_lossy().replace('\\', "/")))
}

fn detect_language(path: &Path) -> (&'static str, &'static str, &'static [&'static str]) {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "rs" => ("rust", "rust-analyzer", &[]),
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => (
            "typescript",
            "typescript-language-server",
            &["--stdio"],
        ),
        "py" => ("python", "pyright-langserver", &["--stdio"]),
        "go" => ("go", "gopls", &[]),
        "c" | "cc" | "cpp" | "h" | "hpp" => ("cpp", "clangd", &[]),
        "vue" => ("vue", "vue-language-server", &["--stdio"]),
        _ => ("plaintext", "rust-analyzer", &[]),
    }
}

fn get_or_start_server(
    mgr: &LspManager,
    target: &Target<'_>,
    file_path: &Path,
) -> Result<(Arc<LspServer>, &'static str), (&'static str, &'static str)> {
    let (lang, program, args) = detect_language(file_path);
    let key = (target.id.to_owned(), lang.to_owned());
    {
        let servers = mgr.servers.lock().unwrap();
        if let Some(existing) = servers.get(&key) {
            if !existing.closed.lock().unwrap().0 {
                return Ok((Arc::clone(existing), lang));
            }
        }
    }
    let root = project_files::program_path(target.root);
    let srv = LspServer::start(root, program, args)?;
    mgr.servers.lock().unwrap().insert(key, Arc::clone(&srv));
    Ok((srv, lang))
}

fn resolve_file(target: &Target<'_>, args: &Arguments) -> Result<PathBuf, (&'static str, &'static str)> {
    let path = args.get("path").and_then(Value::as_str).ok_or(INVALID)?;
    let full = project_files::program_path(target.root)
        .join(project_files::relative(path).map_err(|_| INVALID)?);
    if !full.is_file() {
        return Err(("invalid", "目标源码文件不存在"));
    }
    Ok(full)
}

pub(super) fn lsp_query(
    mgr: &LspManager,
    target: &Target<'_>,
    method: &str,
    args: &Arguments,
) -> ToolResult {
    let file = resolve_file(target, args)?;
    let (srv, lang) = get_or_start_server(mgr, target, &file)?;
    let uri = srv.sync_document(&file, lang)?;

    match method {
        "diagnostics" => {
            thread::sleep(Duration::from_millis(600));
            let diags = srv
                .diagnostics
                .lock()
                .unwrap()
                .get(&uri)
                .cloned()
                .unwrap_or_else(|| json!([]));
            Ok(json!({ "project": target.id, "uri": uri, "diagnostics": diags }))
        }
        "symbols" => {
            let result = srv.request(
                "textDocument/documentSymbol",
                json!({ "textDocument": { "uri": uri } }),
                Duration::from_secs(15),
            )?;
            Ok(json!({ "project": target.id, "uri": uri, "symbols": result }))
        }
        "definition" | "references" | "hover" => {
            let line = number(args.get("line"), 1).saturating_sub(1);
            let character = number(args.get("character"), 1).saturating_sub(1);
            let lsp_method = match method {
                "definition" => "textDocument/definition",
                "references" => "textDocument/references",
                _ => "textDocument/hover",
            };
            let mut params = json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character }
            });
            if method == "references" {
                params["context"] = json!({ "includeDeclaration": true });
            }
            let result = srv.request(lsp_method, params, Duration::from_secs(15))?;
            Ok(json!({ "project": target.id, "uri": uri, "result": result }))
        }
        _ => Err(INVALID),
    }
}

pub(super) fn lsp_shutdown(mgr: &LspManager, args: &Arguments) -> ToolResult {
    let project = args.get("project").and_then(Value::as_str);
    let mut servers = mgr.servers.lock().unwrap();
    let keys: Vec<_> = servers
        .keys()
        .filter(|(p, _)| project.is_none_or(|f| f == p))
        .cloned()
        .collect();
    let count = keys.len();
    for key in keys {
        if let Some(srv) = servers.remove(&key) {
            srv.kill();
        }
    }
    Ok(json!({ "stopped": count }))
}
