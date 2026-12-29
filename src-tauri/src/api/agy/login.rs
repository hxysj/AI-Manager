use super::{
    cli::{configure_background_command, inspect_cli},
    error::{
        classify_cli_auth_error, coded, extract_code, redact_proxy_url, sanitize_cli_error_detail,
        strip_code_prefix, AGY_ACCOUNT_MISMATCH, AGY_LOGIN_CANCELLED, AGY_LOGIN_REQUIRED,
        AGY_LOGIN_TIMEOUT, AGY_NETWORK_ERROR, AGY_NOT_FOUND, AGY_VERSION_UNSUPPORTED,
    },
    identity::{check_login_status, decode_id_token, verify_identity_match},
    profile::{effective_proxy_label, AuthMode, IsolatedProfile},
};
use crate::api::{google_account, proxy};
use crate::core::{database, error::ManagerError, paths::AppPaths, service_provider_store as store};
use regex::Regex;
use serde_json::{json, Value};
use std::{
    process::Stdio,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, OnceLock,
    },
    time::Duration,
};
use tauri_plugin_opener::OpenerExt;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::{mpsc, Mutex},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

const LOGIN_TIMEOUT_SECS: u64 = 600;
const AUTH_URL_WAIT_SECS: u64 = 25;

struct ActiveLoginFlow {
    flow_id: String,
    generation: u64,
    snapshot: Arc<Mutex<Value>>,
    cancel_token: CancellationToken,
    input_tx: mpsc::Sender<String>,
    task: JoinHandle<()>,
}

#[derive(Clone, Default)]
pub struct AgyLoginManager {
    inner: Arc<Mutex<AgyLoginState>>,
    next_generation: Arc<AtomicU64>,
}

#[derive(Default)]
struct AgyLoginState {
    active: Option<ActiveLoginFlow>,
    last_snapshot: Option<Value>,
}

impl Drop for ActiveLoginFlow {
    fn drop(&mut self) {
        self.cancel_token.cancel();
        self.task.abort();
    }
}

impl AgyLoginManager {
    pub async fn state(&self, flow_id: Option<&str>) -> Value {
        let (snapshot_arc, fallback) = {
            let guard = self.inner.lock().await;
            if let Some(active) = &guard.active {
                if flow_id.is_none_or(|id| id == active.flow_id) {
                    (Some(active.snapshot.clone()), None)
                } else {
                    (None, Some(json!({
                        "flowId": flow_id,
                        "status": "cancelled",
                        "message": "登录任务已过期或被新任务替换"
                    })))
                }
            } else {
                (None, guard.last_snapshot.clone())
            }
        };
        if let Some(arc) = snapshot_arc {
            return arc.lock().await.clone();
        }
        fallback.unwrap_or_else(|| json!({ "status": "idle", "message": "" }))
    }

    pub async fn cancel(&self, flow_id: Option<&str>) -> Value {
        let cancelled = {
            let mut guard = self.inner.lock().await;
            let matches = guard
                .active
                .as_ref()
                .is_some_and(|active| flow_id.is_none_or(|id| id == active.flow_id));
            if !matches {
                return guard
                    .last_snapshot
                    .clone()
                    .unwrap_or_else(|| json!({ "status": "cancelled", "message": "已取消 Google 登录" }));
            }
            guard.active.take()
        };
        if let Some(active) = cancelled {
            active.cancel_token.cancel();
            active.task.abort();
            let result = json!({
                "flowId": active.flow_id,
                "generation": active.generation,
                "status": "cancelled",
                "errorCode": AGY_LOGIN_CANCELLED,
                "message": "已取消 Google 登录"
            });
            *active.snapshot.lock().await = result.clone();
            self.inner.lock().await.last_snapshot = Some(result.clone());
            return result;
        }
        json!({ "status": "cancelled", "errorCode": AGY_LOGIN_CANCELLED, "message": "已取消 Google 登录" })
    }

    pub async fn submit(&self, flow_id: &str, input: &str) -> Result<Value, ManagerError> {
        let trimmed = validate_authorization_input(input)?;
        let tx = {
            let guard = self.inner.lock().await;
            let active = guard
                .active
                .as_ref()
                .ok_or_else(|| coded(AGY_LOGIN_CANCELLED, "当前没有等待中的登录任务"))?;
            if !flow_id.is_empty() && active.flow_id != flow_id {
                return Err(coded(AGY_LOGIN_CANCELLED, "登录任务已变更，请重新发起授权"));
            }
            if active.task.is_finished() {
                return Err(coded(AGY_LOGIN_CANCELLED, "登录任务已结束，请重新发起授权"));
            }
            let snapshot = active.snapshot.clone();
            let tx = active.input_tx.clone();
            drop(guard);
            let mut snap = snapshot.lock().await;
            snap["status"] = json!("verifying");
            snap["codeSubmitted"] = json!(true);
            snap["message"] = json!("正在向官方 CLI 提交授权结果并验证账号…");
            drop(snap);
            tx
        };
        tx.send(trimmed)
            .await
            .map_err(|_| coded(AGY_LOGIN_CANCELLED, "官方 CLI 登录进程已结束，请重新发起授权"))?;
        Ok(self.state(Some(flow_id).filter(|s| !s.is_empty())).await)
    }

    pub async fn start(
        &self,
        app: &tauri::AppHandle,
        paths: &AppPaths,
        configured_cli_path: &str,
        payload: Value,
    ) -> Result<Value, ManagerError> {
        // 如果存在已完成的旧任务先清理，只允许同时存在一个交互式登录任务。
        {
            let mut guard = self.inner.lock().await;
            if let Some(active) = &guard.active {
                if !active.task.is_finished() {
                    return Err(ManagerError::System("Google 登录正在进行中，请先完成或取消当前授权".into()));
                }
                guard.active = None;
            }
        }

        let proxy_url = payload["proxy"].as_str().unwrap_or("").trim().to_string();
        proxy::http_client(&proxy_url)?;
        let target = payload["providerId"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        let service_mode = store::active(paths)?;
        let mode_generation = store::generation(&database::open(paths)?)?;
        let (expected_email, expected_subject) = if !target.is_empty() {
            let existing = google_account::find_account(paths, &target)?;
            (
                existing["google"]["email"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned),
                existing["google"]["subject"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned),
            )
        } else {
            (None, None)
        };

        let cli_info = inspect_cli(configured_cli_path).await;
        let cli_path = cli_info
            .path
            .clone()
            .ok_or_else(|| coded(AGY_NOT_FOUND, &cli_info.message))?;
        if !cli_info.supports_unified_login() {
            return Err(coded(AGY_VERSION_UNSUPPORTED, &cli_info.message));
        }
        let auth_mode = AuthMode::Unified;

        let flow_id = format!("agy-flow-{}", uuid::Uuid::new_v4());
        let generation = self.next_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let now_ms = chrono::Utc::now().timestamp_millis();
        let expires_at = now_ms + (LOGIN_TIMEOUT_SECS as i64) * 1000;
        let cancel_token = CancellationToken::new();
        let (input_tx, input_rx) = mpsc::channel::<String>(4);
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<()>();

        let initial_snapshot = json!({
            "flowId": flow_id,
            "generation": generation,
            "providerId": if target.is_empty() { Value::Null } else { json!(target) },
            "authMode": auth_mode.as_str(),
            "cliVersion": cli_info.version,
            "status": "starting_cli",
            "requiresManualInput": true,
            "expiresAt": expires_at,
            "message": "正在启动官方 Antigravity CLI…",
        });
        let snapshot = Arc::new(Mutex::new(initial_snapshot.clone()));

        let manager = self.clone();
        let task_snapshot = snapshot.clone();
        let task_cancel = cancel_token.clone();
        let task_flow_id = flow_id.clone();
        let task_paths = paths.clone();
        let task_app = app.clone();
        let task_cli_version = cli_info.version.clone().unwrap_or_default();
        let task_cli_path = cli_path.clone();
        let task_configured_cli = configured_cli_path.to_string();
        let task_target = target.clone();
        let task_proxy = proxy_url.clone();

        let task = tokio::spawn(async move {
            let outcome = run_login_flow(
                task_app,
                task_paths,
                task_cli_path,
                task_configured_cli,
                task_cli_version,
                auth_mode,
                task_flow_id.clone(),
                generation,
                task_target,
                expected_email,
                expected_subject,
                task_proxy,
                service_mode,
                mode_generation,
                task_snapshot.clone(),
                task_cancel.clone(),
                input_rx,
                ready_tx,
            )
            .await;

            if task_cancel.is_cancelled() {
                return;
            }
            let final_snapshot = match outcome {
                Ok(value) => value,
                Err(error) => {
                    let msg = error.to_string();
                    let code = extract_code(&msg).unwrap_or(AGY_LOGIN_REQUIRED);
                    let status = if code == AGY_LOGIN_TIMEOUT {
                        "expired"
                    } else if code == AGY_LOGIN_CANCELLED {
                        "cancelled"
                    } else {
                        "failed"
                    };
                    let (previous_step, submitted_code, previous_detail) = {
                        let prev = task_snapshot.lock().await;
                        (
                            prev["status"].as_str().unwrap_or("").to_string(),
                            prev["codeSubmitted"].as_bool().unwrap_or(false),
                            prev["errorDetail"].as_str().map(str::to_owned),
                        )
                    };
                    let mut snap = json!({
                        "flowId": task_flow_id,
                        "generation": generation,
                        "authMode": auth_mode.as_str(),
                        "status": status,
                        "failedStep": previous_step,
                        "codeSubmitted": submitted_code,
                        "errorCode": code,
                        "message": strip_code_prefix(&msg),
                    });
                    if let Some(detail) = previous_detail {
                        snap["errorDetail"] = json!(detail);
                    }
                    snap
                }
            };
            *task_snapshot.lock().await = final_snapshot.clone();
            let mut guard = manager.inner.lock().await;
            if guard
                .active
                .as_ref()
                .is_some_and(|active| active.flow_id == task_flow_id)
            {
                guard.active = None;
            }
            guard.last_snapshot = Some(final_snapshot);
        });

        let flow = ActiveLoginFlow {
            flow_id: flow_id.clone(),
            generation,
            snapshot: snapshot.clone(),
            cancel_token,
            input_tx,
            task,
        };
        {
            let mut guard = self.inner.lock().await;
            guard.active = Some(flow);
            guard.last_snapshot = Some(initial_snapshot);
        }

        // 短暂等待 CLI 输出授权 URL，让首包尽量直接返回 waiting_authorization + authUrl。
        let _ = tokio::time::timeout(Duration::from_secs(AUTH_URL_WAIT_SECS.min(6)), ready_rx).await;
        Ok(self.state(Some(&flow_id)).await)
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_login_flow(
    app: tauri::AppHandle,
    paths: AppPaths,
    cli_path: std::path::PathBuf,
    configured_cli_path: String,
    cli_version: String,
    auth_mode: AuthMode,
    flow_id: String,
    generation: u64,
    target: String,
    expected_email: Option<String>,
    expected_subject: Option<String>,
    proxy_url: String,
    service_mode: bool,
    mode_generation: i64,
    snapshot: Arc<Mutex<Value>>,
    cancel_token: CancellationToken,
    mut input_rx: mpsc::Receiver<String>,
    ready_tx: tokio::sync::oneshot::Sender<()>,
) -> Result<Value, ManagerError> {
    let profile = IsolatedProfile::create()?;
    let mut command = Command::new(&cli_path);
    command
        .args(["login", "--no-browser"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    profile.apply_env(&mut command, auth_mode, &proxy_url);
    configure_background_command(&mut command);

    let mut child = command
        .spawn()
        .map_err(|error| coded(AGY_NOT_FOUND, format!("无法启动 Antigravity CLI：{error}")))?;
    let mut stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (line_tx, mut line_rx) = mpsc::channel::<String>(64);
    if let Some(stdout) = stdout {
        spawn_bounded_line_reader(stdout, line_tx.clone());
    }
    if let Some(stderr) = stderr {
        spawn_bounded_line_reader(stderr, line_tx.clone());
    }
    drop(line_tx);

    let mut ready_tx = Some(ready_tx);
    let mut auth_url_opened = false;
    let mut recent_lines: Vec<String> = Vec::new();
    let mut recent_bytes: usize = 0;
    let deadline = tokio::time::sleep(Duration::from_secs(LOGIN_TIMEOUT_SECS));
    tokio::pin!(deadline);

    let exit_status = loop {
        tokio::select! {
            _ = cancel_token.cancelled() => {
                let _ = child.kill().await;
                return Err(coded(AGY_LOGIN_CANCELLED, "已取消 Google 登录"));
            }
            _ = &mut deadline => {
                let _ = child.kill().await;
                return Err(coded(AGY_LOGIN_TIMEOUT, "Google 授权已超时，请重新发起登录"));
            }
            Some(user_input) = input_rx.recv() => {
                if let Some(ref mut child_stdin) = stdin {
                    let payload = format!("{user_input}\n");
                    child_stdin.write_all(payload.as_bytes()).await.map_err(|_| {
                        coded(AGY_LOGIN_REQUIRED, "向官方 CLI 提交授权结果失败，进程可能已退出")
                    })?;
                    let _ = child_stdin.flush().await;
                }
            }
            maybe_line = line_rx.recv() => {
                if let Some(line) = maybe_line {
                    if !auth_url_opened {
                        if let Some(url) = extract_auth_url(&line) {
                            auth_url_opened = true;
                            let browser_opened = app.opener().open_url(&url, None::<&str>).is_ok();
                            let mut snap = snapshot.lock().await;
                            snap["status"] = json!("waiting_authorization");
                            snap["authUrl"] = json!(url);
                            snap["message"] = json!(if browser_opened {
                                "请在浏览器中完成 Google 授权，然后粘贴返回的授权码或回调地址"
                            } else {
                                "浏览器未能自动打开，请复制授权链接完成授权，再粘贴返回结果"
                            });
                            drop(snap);
                            if let Some(tx) = ready_tx.take() {
                                let _ = tx.send(());
                            }
                        }
                    }
                    push_recent_line(&mut recent_lines, &mut recent_bytes, line);
                }
            }
            status = child.wait() => {
                break status.map_err(|error| coded(AGY_LOGIN_REQUIRED, format!("等待官方 CLI 退出失败：{error}")))?;
            }
        }
    };

    if let Some(tx) = ready_tx.take() {
        let _ = tx.send(());
    }

    if cancel_token.is_cancelled() {
        return Err(coded(AGY_LOGIN_CANCELLED, "已取消 Google 登录"));
    }

    // 排空少量残留输出用于错误判断（不记录任何授权 URL/Token）。
    while let Ok(line) = line_rx.try_recv() {
        push_recent_line(&mut recent_lines, &mut recent_bytes, line);
    }

    if !exit_status.success() {
        let combined = recent_lines.join("\n");
        let sanitized_detail = sanitize_cli_error_detail(&combined);
        let proxy_label = effective_proxy_label(&proxy_url);
        let redacted_proxy = proxy_label.map(|(url, src)| format!("{src} {}", redact_proxy_url(&url)));
        let detail = match (sanitized_detail, redacted_proxy) {
            (Some(cli_detail), Some(p)) => Some(format!("{cli_detail}（{p}）")),
            (Some(cli_detail), None) => Some(format!("{cli_detail}（未使用代理/直连）")),
            (None, Some(p)) => Some(format!("退出码 {:?}（{p}）", exit_status.code())),
            (None, None) => Some(format!("退出码 {:?}（未使用代理/直连）", exit_status.code())),
        };
        if let Some(ref detail_text) = detail {
            let mut snap = snapshot.lock().await;
            snap["errorDetail"] = json!(detail_text);
        }
        if let Some((code, msg)) = classify_cli_auth_error(&combined) {
            return Err(coded(code, msg));
        }
        return Err(coded(
            AGY_LOGIN_REQUIRED,
            "官方 Antigravity CLI 登录未完成，请检查授权结果和网络代理后重试",
        ));
    }

    {
        let mut snap = snapshot.lock().await;
        snap["status"] = json!("verifying");
        snap["message"] = json!("正在验证 Google 账号身份…");
    }

    let (detected_mode, mut tokens) = profile
        .read_normalized_token(auth_mode)?
        .ok_or_else(|| {
            coded(
                AGY_LOGIN_REQUIRED,
                "Antigravity CLI 未生成本地 Token 文件，请确认当前版本支持文件 Token 存储",
            )
        })?;
    if tokens["access_token"].as_str().unwrap_or("").is_empty()
        || tokens["refresh_token"].as_str().unwrap_or("").is_empty()
    {
        return Err(coded(
            AGY_LOGIN_REQUIRED,
            "Antigravity CLI 生成的凭据不完整，请重新授权",
        ));
    }

    if detected_mode != auth_mode || tokens.get("unified").and_then(Value::as_bool) == Some(false)
    {
        return Err(coded(
            AGY_LOGIN_REQUIRED,
            "Antigravity CLI 未生成统一登录凭据，请升级 CLI 后重新授权",
        ));
    }
    let now_secs = chrono::Utc::now().timestamp();
    if let Some(exp) = tokens.get("expires_at").and_then(Value::as_i64) {
        if exp <= now_secs {
            return Err(coded(
                super::error::AGY_AUTH_EXPIRED,
                "Antigravity CLI 生成的凭据已过期，请重新授权",
            ));
        }
    }

    let jwt = tokens["id_token"]
        .as_str()
        .map(decode_id_token)
        .unwrap_or_default();
    let id_token_email = tokens["id_token_email"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let candidate_email = jwt.email.or(id_token_email);
    let status_email = check_login_status(&cli_path, &profile, detected_mode, &proxy_url).await?;
    verify_identity_match(
        Some(&status_email),
        candidate_email.as_deref(),
        expected_email.as_deref(),
    )?;

    // 优先使用 id_token 中的稳定 Google subject；若缺失则补充查询一次 userinfo，确保唯一索引稳定。
    let (mut subject, mut email, mut name, mut picture) = (
        jwt.subject,
        candidate_email.or_else(|| Some(status_email.clone())),
        jwt.name,
        jwt.picture,
    );
    if subject.is_none() || email.is_none() {
        let client = proxy::http_client(&proxy_url)?;
        let response = client
            .get("https://www.googleapis.com/oauth2/v2/userinfo")
            .bearer_auth(tokens["access_token"].as_str().unwrap_or(""))
            .send()
            .await
            .map_err(|_| coded(AGY_NETWORK_ERROR, "验证 Google 账号身份时网络连接失败"))?;
        if response.status().is_success() {
            if let Ok(info) = response.json::<Value>().await {
                if subject.is_none() {
                    subject = info["id"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                }
                if email.is_none() {
                    email = info["email"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                }
                if name.is_none() {
                    name = info["name"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                }
                if picture.is_none() {
                    picture = info["picture"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                }
            }
        }
    }
    let subject = subject
        .filter(|s| !s.is_empty())
        .ok_or_else(|| coded(AGY_LOGIN_REQUIRED, "无法获取稳定的 Google 账号标识（subject）"))?;
    if let Some(expected_sub) = expected_subject.as_deref().filter(|s| !s.is_empty()) {
        if expected_sub != subject {
            return Err(coded(
                AGY_ACCOUNT_MISMATCH,
                "登录账号与待更新的 Google 账号不一致，已拒绝覆盖原有账号",
            ));
        }
    }
    verify_identity_match(
        Some(&status_email),
        email.as_deref(),
        expected_email.as_deref(),
    )?;

    if tokens["expires_at"].as_i64().unwrap_or(0) <= 0 {
        tokens["expires_at"] = json!(chrono::Utc::now().timestamp() + 3600);
    }
    tokens["auth_provider"] = json!("agy_cli");
    tokens["auth_mode"] = json!(detected_mode.as_str());
    tokens["auth_version"] = json!(1);
    if !cli_version.is_empty() {
        tokens["cli_version"] = json!(cli_version);
    }

    if cancel_token.is_cancelled() {
        return Err(coded(AGY_LOGIN_CANCELLED, "已取消 Google 登录"));
    }

    {
        let mut snap = snapshot.lock().await;
        snap["status"] = json!("saving");
        snap["message"] = json!("正在安全保存 Google 账号…");
    }

    let now_ms = chrono::Utc::now().timestamp_millis();
    let email_str = email.unwrap_or_default();
    let name_str = name.unwrap_or_else(|| email_str.clone());
    let provider_id = google_account::save_agy_login(
        &paths,
        &target,
        &subject,
        &email_str,
        &name_str,
        picture.as_deref().unwrap_or(""),
        &proxy_url,
        detected_mode.as_str(),
        &cli_version,
        now_ms,
        &tokens,
        mode_generation,
        service_mode,
    )?;

    // 额度刷新失败不回滚已成功的登录。
    let quota_warning = if service_mode {
        google_account::refresh_account_quota(&paths, &provider_id, &configured_cli_path)
            .await
            .err()
            .map(|error| strip_code_prefix(&error.to_string()).to_string())
    } else {
        None
    };

    Ok(json!({
        "flowId": flow_id,
        "generation": generation,
        "providerId": provider_id,
        "email": email_str,
        "authProvider": "agy_cli",
        "authMode": detected_mode.as_str(),
        "cliVersion": cli_version,
        "quotaRefreshed": quota_warning.is_none(),
        "quotaWarning": quota_warning,
        "status": "success",
        "message": if quota_warning.is_some() {
            "账号已保存，额度暂时获取失败，可稍后重新刷新"
        } else {
            "Google 登录完成，额度已刷新"
        }
    }))
}

const MAX_OUTPUT_LINE_BYTES: usize = 16 * 1024;
const MAX_RECENT_OUTPUT_LINES: usize = 40;
const MAX_RECENT_OUTPUT_BYTES: usize = 64 * 1024;
const MAX_TOTAL_STREAM_BYTES: usize = 4 * 1024 * 1024;

pub(crate) fn validate_authorization_input(input: &str) -> Result<String, ManagerError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ManagerError::System("请先粘贴官方返回的授权码或回调地址".into()));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(coded(
            super::error::AGY_CODE_REJECTED,
            "授权结果包含非法换行或控制字符，请仅粘贴单行授权码或回调地址",
        ));
    }
    Ok(trimmed.to_owned())
}

fn spawn_bounded_line_reader<R>(reader: R, tx: mpsc::Sender<String>)
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        let mut total_bytes: usize = 0;
        while let Ok(Some(line)) = lines.next_line().await {
            if total_bytes >= MAX_TOTAL_STREAM_BYTES {
                // 持续排空输出但不再保留，避免子进程阻塞在管道写端。
                continue;
            }
            total_bytes = total_bytes.saturating_add(line.len().saturating_add(1));
            let bounded = truncate_utf8_bytes(&line, MAX_OUTPUT_LINE_BYTES);
            if tx.send(bounded).await.is_err() {
                break;
            }
        }
    });
}

fn push_recent_line(recent_lines: &mut Vec<String>, recent_bytes: &mut usize, line: String) {
    let line = truncate_utf8_bytes(&line, MAX_OUTPUT_LINE_BYTES);
    *recent_bytes = recent_bytes.saturating_add(line.len());
    recent_lines.push(line);
    while recent_lines.len() > MAX_RECENT_OUTPUT_LINES || *recent_bytes > MAX_RECENT_OUTPUT_BYTES {
        if recent_lines.len() <= 1 {
            break;
        }
        let removed = recent_lines.remove(0);
        *recent_bytes = recent_bytes.saturating_sub(removed.len());
    }
}

pub(crate) fn truncate_utf8_bytes(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    input[..end].to_owned()
}

pub(crate) fn extract_auth_url(line: &str) -> Option<String> {
    static URL_RE: OnceLock<Regex> = OnceLock::new();
    let re = URL_RE
        .get_or_init(|| Regex::new(r#"https://accounts\.google\.com/[^\s"'<>]+"#).unwrap());
    for m in re.find_iter(line) {
        let candidate = m.as_str().trim_end_matches(&[')', ']', '.', ',', ';'][..]);
        let Ok(parsed) = url::Url::parse(candidate) else {
            continue;
        };
        if parsed.scheme() != "https" {
            continue;
        }
        if parsed.host_str() != Some("accounts.google.com") {
            continue;
        }
        if !parsed.username().is_empty() || parsed.password().is_some() {
            continue;
        }
        if !matches!(parsed.path(), "/o/oauth2/auth" | "/o/oauth2/v2/auth") {
            continue;
        }
        let has_sensitive_param = parsed.query_pairs().any(|(k, _)| {
            matches!(
                k.to_ascii_lowercase().as_str(),
                "access_token" | "refresh_token" | "id_token" | "client_secret"
            )
        });
        if has_sensitive_param {
            continue;
        }
        return Some(candidate.to_string());
    }
    None
}
