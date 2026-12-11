use super::{
    project_files,
    tools::{number, Arguments, Target, ToolResult, INVALID},
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

const DEFAULT_TIMEOUT_SECS: u64 = 60;
const MAX_TIMEOUT_SECS: u64 = 600;
const MAX_CAPTURE_BYTES: usize = 512 * 1024;
const MAX_BUFFER_BYTES: usize = 1024 * 1024;

#[derive(Default)]
pub(super) struct ShellRuntime {
    jobs: Mutex<HashMap<String, Arc<JobRecord>>>,
    shells: Mutex<HashMap<String, Arc<ShellSession>>>,
}

impl ShellRuntime {
    pub(super) fn shutdown_all(&self) {
        let jobs: Vec<_> = self.jobs.lock().unwrap().drain().map(|(_, v)| v).collect();
        for job in jobs {
            job.kill();
        }
        let shells: Vec<_> = self.shells.lock().unwrap().drain().map(|(_, v)| v).collect();
        for shell in shells {
            shell.kill();
        }
    }

    pub(super) fn active_job_summaries(&self) -> Vec<Value> {
        self.jobs.lock().unwrap().values().map(|j| j.summary()).collect()
    }
}

impl Drop for ShellRuntime {
    fn drop(&mut self) {
        self.shutdown_all();
    }
}

struct JobState {
    status: &'static str,
    exit_code: Option<i32>,
    finished_at: Option<String>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    stdout_truncated: bool,
    stderr_truncated: bool,
    pid: u32,
    child: Option<Child>,
}

struct JobRecord {
    id: String,
    project_id: String,
    command: String,
    cwd: String,
    started_at: String,
    started_instant: Instant,
    state: Mutex<JobState>,
    notify: Condvar,
}

impl JobRecord {
    fn kill(&self) {
        let mut g = self.state.lock().unwrap();
        let pid = g.pid;
        if let Some(mut child) = g.child.take() {
            kill_process_tree(pid, &mut child);
            let _ = child.wait();
            if g.status == "running" {
                g.status = "cancelled";
                g.finished_at = Some(chrono::Utc::now().to_rfc3339());
            }
            self.notify.notify_all();
        }
    }

    fn summary(&self) -> Value {
        let g = self.state.lock().unwrap();
        json!({
            "job_id": self.id, "project": self.project_id, "command": self.command, "cwd": self.cwd,
            "pid": g.pid, "status": g.status, "exit_code": g.exit_code, "started_at": self.started_at,
            "finished_at": g.finished_at, "elapsed_ms": self.started_instant.elapsed().as_millis() as u64,
            "stdout_bytes": g.stdout.len(), "stderr_bytes": g.stderr.len(),
            "stdout_truncated": g.stdout_truncated, "stderr_truncated": g.stderr_truncated
        })
    }
}

struct ShellBuffer {
    output: Vec<u8>,
    truncated: bool,
    closed: bool,
}

struct ShellSession {
    id: String,
    project_id: String,
    shell_kind: String,
    cwd: String,
    created_at: String,
    pid: u32,
    stdin: Mutex<Option<ChildStdin>>,
    child: Mutex<Option<Child>>,
    buffer: Mutex<ShellBuffer>,
    notify: Condvar,
}

impl ShellSession {
    fn kill(&self) {
        *self.stdin.lock().unwrap() = None;
        if let Some(mut child) = self.child.lock().unwrap().take() {
            kill_process_tree(self.pid, &mut child);
            let _ = child.wait();
        }
        let mut buf = self.buffer.lock().unwrap();
        buf.closed = true;
        self.notify.notify_all();
    }

    fn summary(&self) -> Value {
        let buf = self.buffer.lock().unwrap();
        json!({
            "session_id": self.id, "project": self.project_id, "shell": self.shell_kind,
            "cwd": self.cwd, "pid": self.pid, "created_at": self.created_at,
            "alive": !buf.closed, "output_bytes": buf.output.len(), "truncated": buf.truncated
        })
    }
}

pub(super) fn resolve_cwd(target: &Target<'_>, raw: Option<&str>) -> Result<PathBuf, (&'static str, &'static str)> {
    let base = fs::canonicalize(project_files::program_path(target.root))
        .map_err(|_| ("denied", "授权工作目录不可用"))?;
    let Some(sub) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(base);
    };
    let candidate = if Path::new(sub).is_absolute() {
        PathBuf::from(sub)
    } else {
        base.join(project_files::relative(sub).map_err(|_| ("invalid", "工作目录路径无效"))?)
    };
    let path = fs::canonicalize(&candidate).map_err(|_| ("invalid", "指定的工作目录不存在"))?;
    if !path.is_dir() {
        return Err(("invalid", "指定的工作目录不存在"));
    }
    if !path.starts_with(&base) {
        return Err(("denied", "工作目录必须位于当前项目授权目录内"));
    }
    Ok(path)
}

pub(super) fn require_full_project(target: &Target<'_>) -> Result<(), (&'static str, &'static str)> {
    if target.scope.is_empty() {
        Ok(())
    } else {
        Err(("denied", "Shell、Job 和构建执行需要完整项目授权，不能只授权子目录"))
    }
}

#[cfg(windows)]
fn windows_powershell() -> PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        let ps = PathBuf::from(root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        if ps.is_file() {
            return ps;
        }
    }
    PathBuf::from("powershell.exe")
}

#[cfg(windows)]
pub(super) fn apply_no_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x08000000);
}

#[cfg(not(windows))]
pub(super) fn apply_no_window(_cmd: &mut Command) {}

pub(super) fn build_shell_command(command_text: &str, shell_kind: Option<&str>) -> Command {
    #[cfg(windows)]
    {
        let kind = shell_kind.unwrap_or("powershell").to_ascii_lowercase();
        let mut cmd = if kind == "cmd" {
            let mut c = Command::new("cmd.exe");
            c.args(["/d", "/c", command_text]);
            c
        } else if kind == "bash" || kind == "git-bash" {
            let mut c = Command::new("bash");
            c.args(["-lc", command_text]);
            c
        } else {
            let mut c = Command::new(windows_powershell());
            c.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", command_text]);
            c
        };
        apply_no_window(&mut cmd);
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new(shell_kind.unwrap_or("sh"));
        cmd.args(["-c", command_text]);
        cmd
    }
}

fn apply_env(cmd: &mut Command, args: &Arguments) {
    if let Some(map) = args.get("env").and_then(Value::as_object) {
        for (k, v) in map {
            if let Some(val) = v.as_str() {
                cmd.env(k, val);
            }
        }
    }
}

pub(super) fn kill_process_tree(pid: u32, child: &mut Child) {
    #[cfg(windows)]
    {
        let mut k = Command::new("taskkill");
        k.args(["/F", "/T", "/PID", &pid.to_string()])
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        apply_no_window(&mut k);
        let _ = k.status();
    }
    let _ = pid;
    let _ = child.kill();
}

pub(super) fn run_command_sync(mut cmd: Command, cwd: &Path, timeout_secs: u64, stdin_text: Option<&str>) -> ToolResult {
    let started = Instant::now();
    cmd.current_dir(cwd)
        .stdin(if stdin_text.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|_| ("failed", "无法启动目标命令或可执行程序"))?;
    let pid = child.id();
    if let Some(input) = stdin_text {
        if let Some(mut stdin) = child.stdin.take() {
            let bytes = input.as_bytes().to_vec();
            thread::spawn(move || { let _ = stdin.write_all(&bytes); });
        }
    }
    let out_t = thread::spawn({ let p = child.stdout.take(); move || read_bounded(p, MAX_CAPTURE_BYTES) });
    let err_t = thread::spawn({ let p = child.stderr.take(); move || read_bounded(p, MAX_CAPTURE_BYTES) });
    let deadline = Instant::now() + Duration::from_secs(timeout_secs.clamp(1, MAX_TIMEOUT_SECS));
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    kill_process_tree(pid, &mut child);
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(_) => break None,
        }
    };
    let (stdout, stdout_truncated) = out_t.join().unwrap_or_default();
    let (stderr, stderr_truncated) = err_t.join().unwrap_or_default();
    let exit_code = status.and_then(|s| s.code());
    Ok(json!({
        "ok": !timed_out && exit_code == Some(0),
        "exit_code": exit_code, "timed_out": timed_out,
        "duration_ms": started.elapsed().as_millis() as u64,
        "cwd": cwd.to_string_lossy(),
        "stdout": String::from_utf8_lossy(&stdout), "stderr": String::from_utf8_lossy(&stderr),
        "stdout_truncated": stdout_truncated, "stderr_truncated": stderr_truncated
    }))
}

fn read_bounded<R: Read>(pipe: Option<R>, limit: usize) -> (Vec<u8>, bool) {
    let Some(mut r) = pipe else { return (Vec::new(), false); };
    let (mut out, mut trunc, mut buf) = (Vec::new(), false, [0u8; 8192]);
    while let Ok(n) = r.read(&mut buf) {
        if n == 0 { break; }
        append_capped(&mut out, &mut trunc, &buf[..n], limit);
    }
    (out, trunc)
}

fn append_capped(target: &mut Vec<u8>, truncated: &mut bool, chunk: &[u8], limit: usize) {
    if target.len() < limit {
        let take = (limit - target.len()).min(chunk.len());
        target.extend_from_slice(&chunk[..take]);
        if take < chunk.len() { *truncated = true; }
    } else {
        *truncated = true;
    }
}

pub(super) fn run_shell(target: &Target<'_>, args: &Arguments) -> ToolResult {
    require_full_project(target)?;
    let command = args.get("command").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or(INVALID)?;
    let cwd = resolve_cwd(target, args.get("cwd").and_then(Value::as_str))?;
    let timeout = number(args.get("timeout_secs"), DEFAULT_TIMEOUT_SECS as usize) as u64;
    let mut cmd = build_shell_command(command, args.get("shell").and_then(Value::as_str));
    apply_env(&mut cmd, args);
    let mut res = run_command_sync(cmd, &cwd, timeout, args.get("stdin").and_then(Value::as_str))?;
    res["project"] = json!(target.id);
    Ok(res)
}

pub(super) fn run_process(target: &Target<'_>, args: &Arguments) -> ToolResult {
    require_full_project(target)?;
    let program = args.get("program").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or(INVALID)?;
    let cwd = resolve_cwd(target, args.get("cwd").and_then(Value::as_str))?;
    let timeout = number(args.get("timeout_secs"), DEFAULT_TIMEOUT_SECS as usize) as u64;
    let mut cmd = Command::new(program);
    if let Some(items) = args.get("args").and_then(Value::as_array) {
        for item in items { cmd.arg(item.as_str().ok_or(INVALID)?); }
    }
    apply_no_window(&mut cmd);
    apply_env(&mut cmd, args);
    let mut res = run_command_sync(cmd, &cwd, timeout, args.get("stdin").and_then(Value::as_str))?;
    res["project"] = json!(target.id);
    res["program"] = json!(program);
    Ok(res)
}

pub(super) fn run_script(target: &Target<'_>, args: &Arguments) -> ToolResult {
    require_full_project(target)?;
    let script = args.get("script").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or(INVALID)?;
    let cwd = resolve_cwd(target, args.get("cwd").and_then(Value::as_str))?;
    let timeout = number(args.get("timeout_secs"), 120) as u64;
    let extra: Vec<String> = args.get("args").and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    if Path::new(script).is_absolute() {
        return Err(("denied", "脚本必须位于当前项目授权目录内"));
    }
    let has_separator = script.contains('/') || script.contains('\\');
    let candidate = if has_separator {
        Some(cwd.join(project_files::relative(script).map_err(|_| ("denied", "脚本路径必须位于当前项目授权目录内"))?))
    } else {
        let direct = cwd.join(script);
        direct.is_file().then_some(direct)
    };
    let package_script = candidate.is_none()
        && !has_separator
        && cwd.join("package.json").is_file()
        && !script.starts_with('-')
        && script.len() <= 128
        && !script.chars().any(char::is_control);
    let mut cmd = if package_script {
        let pm = if cwd.join("pnpm-lock.yaml").is_file() { "pnpm" } else if cwd.join("yarn.lock").is_file() { "yarn" } else { "npm" };
        #[cfg(windows)] let prog = format!("{pm}.cmd");
        #[cfg(not(windows))] let prog = pm.to_owned();
        let mut c = Command::new(prog);
        c.args(["run", script]);
        if !extra.is_empty() { c.arg("--").args(&extra); }
        apply_no_window(&mut c);
        c
    } else {
        let script_path = match candidate {
            Some(path) => path,
            None => cwd.join(project_files::relative(script).map_err(|_| ("denied", "脚本路径必须位于当前项目授权目录内"))?),
        };
        if !script_path.is_file() {
            return Err(("invalid", "脚本文件不存在，且当前目录没有可运行的项目脚本"));
        }
        let canonical = fs::canonicalize(&script_path).map_err(|_| ("failed", "无法解析脚本路径"))?;
        if !canonical.starts_with(&cwd) {
            return Err(("denied", "脚本必须位于当前项目授权目录内"));
        }
        let ext = canonical.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let mut c = match ext.as_str() {
            "py" => { let mut c = Command::new("python"); c.arg(&canonical); c }
            "js" | "mjs" | "cjs" => { let mut c = Command::new("node"); c.arg(&canonical); c }
            "ps1" => {
                #[cfg(windows)] let mut c = Command::new(windows_powershell());
                #[cfg(not(windows))] let mut c = Command::new("pwsh");
                c.args(["-NoLogo", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(&canonical);
                c
            }
            "sh" => { let mut c = Command::new("sh"); c.arg(&canonical); c }
            "bat" | "cmd" => { let mut c = Command::new("cmd.exe"); c.args(["/d", "/c"]).arg(&canonical); c }
            _ => Command::new(&canonical),
        };
        c.args(&extra);
        apply_no_window(&mut c);
        c
    };
    apply_env(&mut cmd, args);
    let mut res = run_command_sync(cmd, &cwd, timeout, None)?;
    res["project"] = json!(target.id);
    res["script"] = json!(script);
    Ok(res)
}

pub(super) fn start_job(rt: &ShellRuntime, target: &Target<'_>, args: &Arguments) -> ToolResult {
    require_full_project(target)?;
    let cwd = resolve_cwd(target, args.get("cwd").and_then(Value::as_str))?;
    let (mut cmd, display) = if let Some(program) = args.get("program").and_then(Value::as_str) {
        let mut c = Command::new(program);
        let mut parts = vec![program.to_owned()];
        if let Some(items) = args.get("args").and_then(Value::as_array) {
            for item in items { let s = item.as_str().ok_or(INVALID)?; c.arg(s); parts.push(s.to_owned()); }
        }
        apply_no_window(&mut c);
        (c, parts.join(" "))
    } else if let Some(command) = args.get("command").and_then(Value::as_str) {
        (build_shell_command(command, args.get("shell").and_then(Value::as_str)), command.to_owned())
    } else {
        return Err(INVALID);
    };
    apply_env(&mut cmd, args);
    cmd.current_dir(&cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|_| ("failed", "无法启动后台作业进程"))?;
    let pid = child.id();
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let id = Uuid::new_v4().to_string();
    let rec = Arc::new(JobRecord {
        id: id.clone(), project_id: target.id.to_owned(), command: display,
        cwd: cwd.to_string_lossy().into_owned(), started_at: chrono::Utc::now().to_rfc3339(),
        started_instant: Instant::now(),
        state: Mutex::new(JobState {
            status: "running", exit_code: None, finished_at: None, stdout: Vec::new(), stderr: Vec::new(),
            stdout_truncated: false, stderr_truncated: false, pid, child: Some(child),
        }),
        notify: Condvar::new(),
    });
    if let Some(mut pipe) = stdout {
        let r = Arc::clone(&rec);
        thread::spawn(move || {
            let mut b = [0u8; 4096];
            while let Ok(n) = pipe.read(&mut b) {
                if n == 0 { break; }
                let mut st = r.state.lock().unwrap();
                let JobState { stdout, stdout_truncated, .. } = &mut *st;
                append_capped(stdout, stdout_truncated, &b[..n], MAX_BUFFER_BYTES);
                r.notify.notify_all();
            }
        });
    }
    if let Some(mut pipe) = stderr {
        let r = Arc::clone(&rec);
        thread::spawn(move || {
            let mut b = [0u8; 4096];
            while let Ok(n) = pipe.read(&mut b) {
                if n == 0 { break; }
                let mut st = r.state.lock().unwrap();
                let JobState { stderr, stderr_truncated, .. } = &mut *st;
                append_capped(stderr, stderr_truncated, &b[..n], MAX_BUFFER_BYTES);
                r.notify.notify_all();
            }
        });
    }
    {
        let r = Arc::clone(&rec);
        thread::spawn(move || loop {
            {
                let mut st = r.state.lock().unwrap();
                let Some(child) = st.child.as_mut() else { break; };
                match child.try_wait() {
                    Ok(Some(code)) => {
                        st.exit_code = code.code();
                        st.status = if code.success() { "succeeded" } else { "failed" };
                        st.finished_at = Some(chrono::Utc::now().to_rfc3339());
                        st.child = None;
                        r.notify.notify_all();
                        break;
                    }
                    Ok(None) => {}
                    Err(_) => {
                        st.status = "failed";
                        st.finished_at = Some(chrono::Utc::now().to_rfc3339());
                        st.child = None;
                        r.notify.notify_all();
                        break;
                    }
                }
            }
            thread::sleep(Duration::from_millis(50));
        });
    }
    let summary = rec.summary();
    rt.jobs.lock().unwrap().insert(id, rec);
    Ok(summary)
}

pub(super) fn list_jobs(rt: &ShellRuntime, target: &Target<'_>, args: &Arguments) -> ToolResult {
    require_full_project(target)?;
    let status = args.get("status").and_then(Value::as_str);
    let items: Vec<Value> = rt.jobs.lock().unwrap().values()
        .filter(|j| j.project_id == target.id)
        .map(|j| j.summary())
        .filter(|s| status.is_none_or(|st| s["status"] == st))
        .collect();
    Ok(json!({ "jobs": items, "count": items.len() }))
}

pub(super) fn get_job_status(rt: &ShellRuntime, target: &Target<'_>, args: &Arguments) -> ToolResult {
    let id = args.get("job_id").and_then(Value::as_str).ok_or(INVALID)?;
    Ok(job_for_target(rt, target, id)?.summary())
}

pub(super) fn read_job_output(rt: &ShellRuntime, target: &Target<'_>, args: &Arguments) -> ToolResult {
    let id = args.get("job_id").and_then(Value::as_str).ok_or(INVALID)?;
    let stream = args.get("stream").and_then(Value::as_str).unwrap_or("both");
    let offset = number(args.get("offset"), 0);
    let limit = number(args.get("limit"), 65536).min(262144);
    let job = job_for_target(rt, target, id)?;
    let st = job.state.lock().unwrap();
    let slice = |d: &[u8]| {
        let s = offset.min(d.len());
        let e = (s + limit).min(d.len());
        (String::from_utf8_lossy(&d[s..e]).into_owned(), e, e < d.len())
    };
    let mut out = json!({ "job_id": id, "status": st.status, "exit_code": st.exit_code, "offset": offset });
    if stream == "stdout" || stream == "both" {
        let (t, n, m) = slice(&st.stdout);
        out["stdout"] = json!(t); out["stdout_next_offset"] = json!(n);
        out["stdout_has_more"] = json!(m); out["stdout_total_bytes"] = json!(st.stdout.len());
    }
    if stream == "stderr" || stream == "both" {
        let (t, n, m) = slice(&st.stderr);
        out["stderr"] = json!(t); out["stderr_next_offset"] = json!(n);
        out["stderr_has_more"] = json!(m); out["stderr_total_bytes"] = json!(st.stderr.len());
    }
    Ok(out)
}

pub(super) fn wait_for_job(rt: &ShellRuntime, target: &Target<'_>, args: &Arguments) -> ToolResult {
    let id = args.get("job_id").and_then(Value::as_str).ok_or(INVALID)?;
    let timeout = number(args.get("timeout_secs"), 15).min(120) as u64;
    let job = job_for_target(rt, target, id)?;
    let deadline = Instant::now() + Duration::from_secs(timeout.max(1));
    let mut g = job.state.lock().unwrap();
    while g.status == "running" {
        let Some(rem) = deadline.checked_duration_since(Instant::now()) else { break; };
        let (next, res) = job.notify.wait_timeout(g, rem).unwrap();
        g = next;
        if res.timed_out() { break; }
    }
    let tail_out = String::from_utf8_lossy(&g.stdout[g.stdout.len().saturating_sub(8192)..]).into_owned();
    let tail_err = String::from_utf8_lossy(&g.stderr[g.stderr.len().saturating_sub(8192)..]).into_owned();
    drop(g);
    let mut summary = job.summary();
    summary["stdout_tail"] = json!(tail_out);
    summary["stderr_tail"] = json!(tail_err);
    Ok(summary)
}

pub(super) fn cancel_job(rt: &ShellRuntime, target: &Target<'_>, args: &Arguments) -> ToolResult {
    let id = args.get("job_id").and_then(Value::as_str).ok_or(INVALID)?;
    let job = job_for_target(rt, target, id)?;
    job.kill();
    Ok(job.summary())
}

pub(super) fn open_shell_session(rt: &ShellRuntime, target: &Target<'_>, args: &Arguments) -> ToolResult {
    require_full_project(target)?;
    let cwd = resolve_cwd(target, args.get("cwd").and_then(Value::as_str))?;
    #[cfg(windows)]
    let (mut cmd, kind) = {
        let k = args.get("shell").and_then(Value::as_str).unwrap_or("powershell").to_ascii_lowercase();
        if k == "cmd" {
            let mut c = Command::new("cmd.exe"); c.args(["/Q", "/K"]); apply_no_window(&mut c); (c, "cmd".to_owned())
        } else {
            let mut c = Command::new(windows_powershell());
            c.args(["-NoLogo", "-NoProfile", "-ExecutionPolicy", "Bypass", "-NoExit", "-Command", "-"]);
            apply_no_window(&mut c); (c, "powershell".to_owned())
        }
    };
    #[cfg(not(windows))]
    let (mut cmd, kind) = {
        let k = args.get("shell").and_then(Value::as_str).unwrap_or("sh");
        (Command::new(k), k.to_owned())
    };
    apply_env(&mut cmd, args);
    cmd.current_dir(&cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|_| ("failed", "无法启动持久终端会话"))?;
    let pid = child.id();
    let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let id = Uuid::new_v4().to_string();
    let session = Arc::new(ShellSession {
        id: id.clone(), project_id: target.id.to_owned(), shell_kind: kind,
        cwd: cwd.to_string_lossy().into_owned(), created_at: chrono::Utc::now().to_rfc3339(),
        pid, stdin: Mutex::new(stdin), child: Mutex::new(Some(child)),
        buffer: Mutex::new(ShellBuffer { output: Vec::new(), truncated: false, closed: false }),
        notify: Condvar::new(),
    });
    for pipe in [
        stdout.map(|p| Box::new(p) as Box<dyn Read + Send>),
        stderr.map(|p| Box::new(p) as Box<dyn Read + Send>),
    ].into_iter().flatten() {
        let sess = Arc::clone(&session);
        thread::spawn(move || {
            let (mut r, mut b) = (pipe, [0u8; 4096]);
            while let Ok(n) = r.read(&mut b) {
                if n == 0 { break; }
                let mut buf = sess.buffer.lock().unwrap();
                let ShellBuffer { output, truncated, .. } = &mut *buf;
                append_capped(output, truncated, &b[..n], MAX_BUFFER_BYTES);
                sess.notify.notify_all();
            }
            let mut buf = sess.buffer.lock().unwrap();
            buf.closed = true;
            sess.notify.notify_all();
        });
    }
    let summary = session.summary();
    rt.shells.lock().unwrap().insert(id, session);
    Ok(summary)
}

pub(super) fn list_shell_sessions(rt: &ShellRuntime, target: &Target<'_>, _args: &Arguments) -> ToolResult {
    require_full_project(target)?;
    let items: Vec<Value> = rt.shells.lock().unwrap().values()
        .filter(|s| s.project_id == target.id)
        .map(|s| s.summary()).collect();
    Ok(json!({ "sessions": items, "count": items.len() }))
}

pub(super) fn exec_in_shell(rt: &ShellRuntime, target: &Target<'_>, args: &Arguments) -> ToolResult {
    let id = args.get("session_id").and_then(Value::as_str).ok_or(INVALID)?;
    let command = args.get("command").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or(INVALID)?;
    let timeout = number(args.get("timeout_secs"), 30).min(300) as u64;
    let session = shell_for_target(rt, target, id)?;
    let start_offset = session.buffer.lock().unwrap().output.len();
    let sentinel = format!("__AIMGR_DONE_{}__", Uuid::new_v4().simple());
    let payload = if session.shell_kind == "powershell" {
        format!("{command}\nWrite-Output '{sentinel}'\n")
    } else if session.shell_kind == "cmd" {
        format!("{command}\r\necho {sentinel}\r\n")
    } else {
        format!("{command}\necho '{sentinel}'\n")
    };
    {
        let mut g = session.stdin.lock().unwrap();
        let stdin = g.as_mut().ok_or(("failed", "持久终端会话已关闭"))?;
        stdin.write_all(payload.as_bytes()).and_then(|_| stdin.flush()).map_err(|_| ("failed", "写入持久终端失败"))?;
    }
    let deadline = Instant::now() + Duration::from_secs(timeout.max(1));
    let mut g = session.buffer.lock().unwrap();
    loop {
        let slice = &g.output[start_offset.min(g.output.len())..];
        if let Some(pos) = slice.windows(sentinel.len()).position(|w| w == sentinel.as_bytes()) {
            return Ok(json!({
                "session_id": id, "completed": true,
                "output": String::from_utf8_lossy(&slice[..pos]), "next_offset": g.output.len()
            }));
        }
        if g.closed { break; }
        let Some(rem) = deadline.checked_duration_since(Instant::now()) else { break; };
        let (next, res) = session.notify.wait_timeout(g, rem).unwrap();
        g = next;
        if res.timed_out() { break; }
    }
    let slice = &g.output[start_offset.min(g.output.len())..];
    Ok(json!({
        "session_id": id, "completed": false, "timed_out": !g.closed,
        "output": String::from_utf8_lossy(slice), "next_offset": g.output.len()
    }))
}

pub(super) fn write_shell_input(rt: &ShellRuntime, target: &Target<'_>, args: &Arguments) -> ToolResult {
    let id = args.get("session_id").and_then(Value::as_str).ok_or(INVALID)?;
    let input = args.get("input").and_then(Value::as_str).ok_or(INVALID)?;
    let session = shell_for_target(rt, target, id)?;
    let mut g = session.stdin.lock().unwrap();
    let stdin = g.as_mut().ok_or(("failed", "持久终端会话已关闭"))?;
    stdin.write_all(input.as_bytes()).and_then(|_| stdin.flush()).map_err(|_| ("failed", "写入持久终端失败"))?;
    Ok(json!({ "session_id": id, "bytes_written": input.len() }))
}

pub(super) fn read_shell_output(rt: &ShellRuntime, target: &Target<'_>, args: &Arguments) -> ToolResult {
    let id = args.get("session_id").and_then(Value::as_str).ok_or(INVALID)?;
    let offset = number(args.get("offset"), 0);
    let limit = number(args.get("limit"), 65536).min(262144);
    let session = shell_for_target(rt, target, id)?;
    let buf = session.buffer.lock().unwrap();
    let s = offset.min(buf.output.len());
    let e = (s + limit).min(buf.output.len());
    Ok(json!({
        "session_id": id, "alive": !buf.closed, "output": String::from_utf8_lossy(&buf.output[s..e]),
        "offset": s, "next_offset": e, "has_more": e < buf.output.len(), "total_bytes": buf.output.len()
    }))
}

pub(super) fn close_shell_session(rt: &ShellRuntime, target: &Target<'_>, args: &Arguments) -> ToolResult {
    let id = args.get("session_id").and_then(Value::as_str).ok_or(INVALID)?;
    let session = shell_for_target(rt, target, id)?;
    rt.shells.lock().unwrap().remove(id);
    session.kill();
    Ok(json!({ "session_id": id, "closed": true }))
}

fn job_for_target(rt: &ShellRuntime, target: &Target<'_>, id: &str) -> Result<Arc<JobRecord>, (&'static str, &'static str)> {
    require_full_project(target)?;
    let job = rt.jobs.lock().unwrap().get(id).cloned().ok_or(("invalid", "未找到指定作业"))?;
    if job.project_id != target.id {
        return Err(("denied", "该作业不属于当前授权项目"));
    }
    Ok(job)
}

fn shell_for_target(rt: &ShellRuntime, target: &Target<'_>, id: &str) -> Result<Arc<ShellSession>, (&'static str, &'static str)> {
    require_full_project(target)?;
    let session = rt.shells.lock().unwrap().get(id).cloned().ok_or(("invalid", "未找到指定持久终端会话"))?;
    if session.project_id != target.id {
        return Err(("denied", "该终端会话不属于当前授权项目"));
    }
    Ok(session)
}
