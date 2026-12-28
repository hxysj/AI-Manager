use super::cli::{
    configure_background_command, executable_name, inspect_cli, parse_cli_version,
    set_configured_path,
};
use crate::core::error::ManagerError;
use flate2::read::GzDecoder;
use futures_util::StreamExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha512};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::{Duration, SystemTime},
};
use tokio::{
    process::Command,
    sync::Mutex,
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

const MANIFEST_BASE_URL: &str =
    "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests";
const ALLOWED_DOWNLOAD_HOST: &str = "storage.googleapis.com";
const ALLOWED_DOWNLOAD_PREFIX: &str = "/antigravity-public/antigravity-cli/";
const LOCK_STALE_SECS: u64 = 15 * 60;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
const MANIFEST_TIMEOUT: Duration = Duration::from_secs(20);
const VERIFY_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReleaseManifest {
    pub(crate) version: String,
    pub(crate) parsed_version: (u64, u64, u64),
    pub(crate) url: String,
    pub(crate) sha512: String,
}

struct ActiveInstall {
    task_id: String,
    snapshot: Arc<Mutex<Value>>,
    cancel_token: CancellationToken,
    task: JoinHandle<()>,
}

impl Drop for ActiveInstall {
    fn drop(&mut self) {
        self.cancel_token.cancel();
        self.task.abort();
    }
}

#[derive(Clone, Default)]
pub struct AgyInstaller {
    inner: Arc<Mutex<InstallerState>>,
}

#[derive(Default)]
struct InstallerState {
    active: Option<ActiveInstall>,
    last_snapshot: Option<Value>,
}

struct ProcessInstallLock {
    path: PathBuf,
}

impl ProcessInstallLock {
    fn acquire(dir: &Path) -> Result<Self, ManagerError> {
        fs::create_dir_all(dir)
            .map_err(|error| ManagerError::System(format!("无法创建安装目录：{error}")))?;
        let path = dir.join(".monkey-thief-install.lock");
        for _ in 0..2 {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    let _ = writeln!(file, "{}", std::process::id());
                    return Ok(Self { path });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let stale = fs::metadata(&path)
                        .and_then(|meta| meta.modified())
                        .ok()
                        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
                        .is_some_and(|age| age.as_secs() > LOCK_STALE_SECS);
                    if stale {
                        let _ = fs::remove_file(&path);
                        continue;
                    }
                    return Err(ManagerError::System(
                        "另一个进程正在安装或升级 Antigravity CLI，请稍后再试".into(),
                    ));
                }
                Err(error) => {
                    return Err(ManagerError::System(format!("无法获取安装锁：{error}")));
                }
            }
        }
        Err(ManagerError::System(
            "另一个进程正在安装或升级 Antigravity CLI，请稍后再试".into(),
        ))
    }
}

impl Drop for ProcessInstallLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(crate) fn manifest_url_for_current_platform() -> Result<String, ManagerError> {
    let os = match env::consts::OS {
        "windows" => "windows",
        "macos" => "darwin",
        "linux" => "linux",
        other => {
            return Err(ManagerError::System(format!(
                "当前操作系统（{other}）暂不支持自动安装 Antigravity CLI"
            )))
        }
    };
    let arch = match env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => {
            return Err(ManagerError::System(format!(
                "当前处理器架构（{other}）暂不支持自动安装 Antigravity CLI"
            )))
        }
    };
    Ok(format!("{MANIFEST_BASE_URL}/{os}_{arch}.json"))
}

pub(crate) fn target_install_path() -> Result<PathBuf, ManagerError> {
    #[cfg(windows)]
    {
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            return Ok(PathBuf::from(local).join("agy").join("bin").join("agy.exe"));
        }
        if let Some(profile) = env::var_os("USERPROFILE") {
            return Ok(PathBuf::from(profile)
                .join("AppData")
                .join("Local")
                .join("agy")
                .join("bin")
                .join("agy.exe"));
        }
        return Err(ManagerError::System("无法定位 Windows LOCALAPPDATA 目录".into()));
    }
    #[cfg(not(windows))]
    {
        let home = env::var_os("HOME")
            .ok_or_else(|| ManagerError::System("无法定位用户 HOME 目录".into()))?;
        Ok(PathBuf::from(home).join(".local").join("bin").join("agy"))
    }
}

pub(crate) fn validate_download_url(raw: &str) -> Result<url::Url, ManagerError> {
    let parsed = url::Url::parse(raw.trim())
        .map_err(|_| ManagerError::System("官方发布清单中的下载地址无效".into()))?;
    if parsed.scheme() != "https" {
        return Err(ManagerError::System("拒绝从非 HTTPS 来源下载 Antigravity CLI".into()));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ManagerError::System("下载地址不允许包含凭据信息".into()));
    }
    if parsed.host_str() != Some(ALLOWED_DOWNLOAD_HOST) {
        return Err(ManagerError::System(
            "拒绝从非官方白名单域名下载 Antigravity CLI".into(),
        ));
    }
    if !parsed.path().starts_with(ALLOWED_DOWNLOAD_PREFIX) {
        return Err(ManagerError::System(
            "拒绝从非官方 Antigravity CLI 发布路径下载".into(),
        ));
    }
    Ok(parsed)
}

pub(crate) fn parse_manifest(value: &Value) -> Result<ReleaseManifest, ManagerError> {
    let version = value["version"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ManagerError::System("发布清单缺少版本号".into()))?
        .to_string();
    let parsed_version = parse_cli_version(&version)
        .ok_or_else(|| ManagerError::System("发布清单版本号格式无效".into()))?;
    let url = value["url"]
        .as_str()
        .ok_or_else(|| ManagerError::System("发布清单缺少下载地址".into()))?;
    let validated_url = validate_download_url(url)?;
    let sha512 = value["sha512"]
        .as_str()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| s.len() == 128 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| ManagerError::System("发布清单缺少有效的 SHA-512 摘要".into()))?;
    Ok(ReleaseManifest {
        version,
        parsed_version,
        url: validated_url.to_string(),
        sha512,
    })
}

pub(crate) fn format_sha512_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

impl AgyInstaller {
    pub async fn status(&self, task_id: Option<&str>) -> Value {
        let (snapshot_arc, fallback) = {
            let guard = self.inner.lock().await;
            if let Some(active) = &guard.active {
                if task_id.is_none_or(|id| id == active.task_id) {
                    (Some(active.snapshot.clone()), None)
                } else {
                    (None, guard.last_snapshot.clone())
                }
            } else {
                (None, guard.last_snapshot.clone())
            }
        };
        if let Some(arc) = snapshot_arc {
            return arc.lock().await.clone();
        }
        fallback.unwrap_or_else(|| {
            json!({
                "status": "idle",
                "message": "",
                "progress": 0,
            })
        })
    }

    pub async fn cancel(&self, task_id: Option<&str>) -> Value {
        let cancelled = {
            let mut guard = self.inner.lock().await;
            let matches = guard
                .active
                .as_ref()
                .is_some_and(|active| task_id.is_none_or(|id| id == active.task_id));
            if !matches {
                return guard
                    .last_snapshot
                    .clone()
                    .unwrap_or_else(|| json!({ "status": "cancelled", "message": "已取消安装" }));
            }
            guard.active.take()
        };
        if let Some(active) = cancelled {
            active.cancel_token.cancel();
            active.task.abort();
            let mut snap = active.snapshot.lock().await.clone();
            snap["status"] = json!("cancelled");
            snap["message"] = json!("已取消 Antigravity CLI 安装");
            *active.snapshot.lock().await = snap.clone();
            self.inner.lock().await.last_snapshot = Some(snap.clone());
            return snap;
        }
        json!({ "status": "cancelled", "message": "已取消安装" })
    }

    pub async fn start(&self, configured_cli_path: &str) -> Result<Value, ManagerError> {
        // 同进程并发请求复用同一个进行中的安装任务。
        {
            let mut guard = self.inner.lock().await;
            if let Some(active) = &guard.active {
                if !active.task.is_finished() {
                    return Ok(active.snapshot.lock().await.clone());
                }
                guard.active = None;
            }
        }

        let target_path = target_install_path()?;
        let task_id = format!("agy-install-{}", uuid::Uuid::new_v4());
        let cancel_token = CancellationToken::new();
        let initial = json!({
            "taskId": task_id,
            "status": "checking",
            "version": Value::Null,
            "installedPath": target_path.to_string_lossy().to_string(),
            "updatedConfiguredPath": Value::Null,
            "downloadedBytes": 0,
            "totalBytes": 0,
            "progress": 0,
            "skipped": false,
            "message": "正在获取官方发布清单…",
        });
        let snapshot = Arc::new(Mutex::new(initial.clone()));
        let installer = self.clone();
        let task_snapshot = snapshot.clone();
        let task_cancel = cancel_token.clone();
        let task_id_clone = task_id.clone();
        let configured = configured_cli_path.to_string();

        let task = tokio::spawn(async move {
            let outcome = run_install(
                &task_id_clone,
                &configured,
                target_path,
                task_snapshot.clone(),
                task_cancel.clone(),
            )
            .await;
            if task_cancel.is_cancelled() {
                return;
            }
            let final_snapshot = match outcome {
                Ok(value) => value,
                Err(error) => {
                    let mut snap = task_snapshot.lock().await.clone();
                    snap["status"] = json!("failed");
                    snap["message"] = json!(error.to_string());
                    snap
                }
            };
            *task_snapshot.lock().await = final_snapshot.clone();
            let mut guard = installer.inner.lock().await;
            if guard
                .active
                .as_ref()
                .is_some_and(|active| active.task_id == task_id_clone)
            {
                guard.active = None;
            }
            guard.last_snapshot = Some(final_snapshot);
        });

        let mut guard = self.inner.lock().await;
        guard.active = Some(ActiveInstall {
            task_id: task_id.clone(),
            snapshot,
            cancel_token,
            task,
        });
        guard.last_snapshot = Some(initial.clone());
        Ok(initial)
    }
}

async fn run_install(
    task_id: &str,
    configured_cli_path: &str,
    target_path: PathBuf,
    snapshot: Arc<Mutex<Value>>,
    cancel: CancellationToken,
) -> Result<Value, ManagerError> {
    let install_dir = target_path
        .parent()
        .ok_or_else(|| ManagerError::System("无效的安装目标路径".into()))?;
    let _process_lock = ProcessInstallLock::acquire(install_dir)?;

    let manifest_url = manifest_url_for_current_platform()?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(MANIFEST_TIMEOUT)
        .build()
        .map_err(|error| ManagerError::System(format!("无法创建下载客户端：{error}")))?;
    let manifest_response = tokio::select! {
        _ = cancel.cancelled() => return Err(ManagerError::System("已取消安装".into())),
        res = client.get(&manifest_url).send() => res,
    }
    .map_err(|error| ManagerError::System(format!("获取官方发布清单失败：{error}")))?;
    if !manifest_response.status().is_success() {
        return Err(ManagerError::System(format!(
            "获取官方发布清单失败（HTTP {}）",
            manifest_response.status().as_u16()
        )));
    }
    let manifest_json: Value = manifest_response
        .json()
        .await
        .map_err(|_| ManagerError::System("官方发布清单不是有效的 JSON".into()))?;
    let manifest = parse_manifest(&manifest_json)?;

    // 拿到进程锁后再检测一次，防止其他进程刚装好又重复下载。
    let current = inspect_cli(configured_cli_path).await;
    let current_ver = current.version.as_deref().and_then(parse_cli_version);
    if current.installed
        && current.supports_unified_login()
        && current_ver.is_some_and(|v| v >= manifest.parsed_version)
    {
        return Ok(json!({
            "taskId": task_id,
            "status": "installed",
            "version": current.version,
            "installedPath": current.path.map(|p| p.to_string_lossy().to_string()),
            "updatedConfiguredPath": Value::Null,
            "downloadedBytes": 0,
            "totalBytes": 0,
            "progress": 100,
            "skipped": true,
            "message": format!("当前已是最新版本 v{}", current.version.as_deref().unwrap_or(&manifest.version)),
        }));
    }

    {
        let mut snap = snapshot.lock().await;
        snap["status"] = json!("downloading");
        snap["version"] = json!(manifest.version);
        snap["message"] = json!(format!("正在下载 Antigravity CLI v{}…", manifest.version));
    }

    let dl_client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 3 {
                return attempt.stop();
            }
            if validate_download_url(attempt.url().as_str()).is_ok() {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .timeout(DOWNLOAD_TIMEOUT)
        .build()
        .map_err(|error| ManagerError::System(format!("无法创建下载客户端：{error}")))?;
    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(ManagerError::System("已取消安装".into())),
        res = dl_client.get(&manifest.url).send() => res,
    }
    .map_err(|error| ManagerError::System(format!("下载 Antigravity CLI 失败：{error}")))?;
    if !response.status().is_success() {
        return Err(ManagerError::System(format!(
            "下载 Antigravity CLI 失败（HTTP {}）",
            response.status().as_u16()
        )));
    }
    let total_bytes = response.content_length().unwrap_or(0);
    {
        let mut snap = snapshot.lock().await;
        snap["totalBytes"] = json!(total_bytes);
    }

    let tmp_download = install_dir.join(format!(".agy-download-{}.tmp", uuid::Uuid::new_v4()));
    let tmp_candidate = install_dir.join(format!(
        ".agy-candidate-{}{}",
        uuid::Uuid::new_v4(),
        if cfg!(windows) { ".exe" } else { "" }
    ));
    let _cleanup = TempCleanup(vec![tmp_download.clone(), tmp_candidate.clone()]);

    let mut file = fs::File::create(&tmp_download)
        .map_err(|error| ManagerError::System(format!("创建临时下载文件失败：{error}")))?;
    let mut hasher = Sha512::new();
    let mut downloaded: u64 = 0;
    let mut last_reported_pct: u64 = 0;
    let mut stream = response.bytes_stream();
    while let Some(chunk_res) = tokio::select! {
        _ = cancel.cancelled() => return Err(ManagerError::System("已取消安装".into())),
        next = stream.next() => next,
    } {
        let chunk = chunk_res
            .map_err(|error| ManagerError::System(format!("下载中断：{error}")))?;
        hasher.update(&chunk);
        file.write_all(&chunk)
            .map_err(|error| ManagerError::System(format!("写入临时文件失败：{error}")))?;
        downloaded += chunk.len() as u64;
        if total_bytes > 0 {
            let pct = ((downloaded.saturating_mul(100)) / total_bytes).min(99);
            if pct != last_reported_pct {
                last_reported_pct = pct;
                let mut snap = snapshot.lock().await;
                snap["downloadedBytes"] = json!(downloaded);
                snap["progress"] = json!(pct);
            }
        } else if downloaded.saturating_sub(last_reported_pct) >= 512 * 1024 {
            last_reported_pct = downloaded;
            let mut snap = snapshot.lock().await;
            snap["downloadedBytes"] = json!(downloaded);
        }
    }
    file.flush()
        .map_err(|error| ManagerError::System(format!("刷新临时文件失败：{error}")))?;
    drop(file);

    {
        let mut snap = snapshot.lock().await;
        snap["status"] = json!("verifying");
        snap["downloadedBytes"] = json!(downloaded);
        snap["progress"] = json!(100);
        snap["message"] = json!("正在校验 SHA-512 摘要…");
    }

    let actual_sha512 = format_sha512_hex(&hasher.finalize());
    if actual_sha512 != manifest.sha512 {
        return Err(ManagerError::System(
            "下载文件的 SHA-512 校验不通过，已中止安装并保留原有版本".into(),
        ));
    }

    // 解包或直接准备候选二进制
    let candidate_path = prepare_candidate(&tmp_download, &tmp_candidate, &manifest.url)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&candidate_path, fs::Permissions::from_mode(0o755))
            .map_err(|error| ManagerError::System(format!("设置可执行权限失败：{error}")))?;
    }

    {
        let mut snap = snapshot.lock().await;
        snap["message"] = json!("正在验证候选二进制版本…");
    }
    verify_candidate_binary(&candidate_path, manifest.parsed_version).await?;

    {
        let mut snap = snapshot.lock().await;
        snap["status"] = json!("replacing");
        snap["message"] = json!("正在安装 Antigravity CLI…");
    }
    replace_target_atomic(&candidate_path, &target_path)?;

    // 检查实际生效路径；若 PATH 中旧版本遮蔽了新版本，则自动切换配置路径到新安装位置。
    let target_str = target_path.to_string_lossy().to_string();
    let effective = inspect_cli(configured_cli_path).await;
    let effective_ver = effective.version.as_deref().and_then(parse_cli_version);
    let shadowed = !effective.installed
        || effective_ver.is_none_or(|v| v < manifest.parsed_version)
        || effective
            .path
            .as_ref()
            .is_some_and(|p| p != &target_path && effective_ver != Some(manifest.parsed_version));
    let updated_configured_path = if shadowed {
        set_configured_path(&target_str);
        let recheck = inspect_cli(&target_str).await;
        if !recheck.installed {
            return Err(ManagerError::System("安装完成后检测新 CLI 失败，请检查文件权限或杀毒软件拦截".into()));
        }
        Some(target_str.clone())
    } else {
        None
    };

    Ok(json!({
        "taskId": task_id,
        "status": "installed",
        "version": manifest.version,
        "installedPath": target_str,
        "updatedConfiguredPath": updated_configured_path,
        "downloadedBytes": downloaded,
        "totalBytes": total_bytes,
        "progress": 100,
        "skipped": false,
        "message": format!("Antigravity CLI v{} 已安装就绪", manifest.version),
    }))
}

fn prepare_candidate(
    downloaded: &Path,
    candidate_out: &Path,
    url: &str,
) -> Result<PathBuf, ManagerError> {
    let lower = url.to_ascii_lowercase();
    let target_exe = executable_name();
    if lower.ends_with(".zip") {
        let file = fs::File::open(downloaded)
            .map_err(|error| ManagerError::System(format!("无法打开压缩包：{error}")))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|error| ManagerError::System(format!("无效的 zip 压缩包：{error}")))?;
        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|error| ManagerError::System(format!("读取压缩包失败：{error}")))?;
            let name = Path::new(entry.name())
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if name.eq_ignore_ascii_case(target_exe) {
                let mut out = fs::File::create(candidate_out)
                    .map_err(|error| ManagerError::System(format!("创建候选文件失败：{error}")))?;
                io::copy(&mut entry, &mut out)
                    .map_err(|error| ManagerError::System(format!("解压二进制失败：{error}")))?;
                return Ok(candidate_out.to_path_buf());
            }
        }
        return Err(ManagerError::System("压缩包中未找到 agy 可执行文件".into()));
    }
    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        let file = fs::File::open(downloaded)
            .map_err(|error| ManagerError::System(format!("无法打开 tar.gz 包：{error}")))?;
        let mut decoder = GzDecoder::new(file);
        let mut tar_bytes = Vec::new();
        decoder
            .read_to_end(&mut tar_bytes)
            .map_err(|error| ManagerError::System(format!("解压 gzip 失败：{error}")))?;
        let extracted = extract_file_from_tar(&tar_bytes, target_exe)
            .ok_or_else(|| ManagerError::System("归档中未找到 agy 可执行文件".into()))?;
        fs::write(candidate_out, extracted)
            .map_err(|error| ManagerError::System(format!("写入候选文件失败：{error}")))?;
        return Ok(candidate_out.to_path_buf());
    }
    // Windows 官方发布直接为原始 exe 文件，重命名为带 .exe 的候选文件以便运行 --version 预检。
    fs::rename(downloaded, candidate_out)
        .map_err(|error| ManagerError::System(format!("准备候选二进制失败：{error}")))?;
    Ok(candidate_out.to_path_buf())
}

fn extract_file_from_tar(bytes: &[u8], target_name: &str) -> Option<Vec<u8>> {
    let mut offset = 0usize;
    while offset + 512 <= bytes.len() {
        let header = &bytes[offset..offset + 512];
        if header.iter().all(|&b| b == 0) {
            break;
        }
        let name_end = header[..100].iter().position(|&b| b == 0).unwrap_or(100);
        let name = std::str::from_utf8(&header[..name_end]).ok()?;
        let size_end = header[124..136].iter().position(|&b| b == 0 || b == b' ').unwrap_or(12);
        let size_str = std::str::from_utf8(&header[124..124 + size_end]).ok()?.trim();
        let size = usize::from_str_radix(size_str, 8).ok()?;
        let data_start = offset + 512;
        let data_end = data_start.checked_add(size)?;
        if data_end > bytes.len() {
            return None;
        }
        let file_name = Path::new(name).file_name().and_then(|s| s.to_str()).unwrap_or("");
        if file_name.eq_ignore_ascii_case(target_name) {
            return Some(bytes[data_start..data_end].to_vec());
        }
        let padded = (size + 511) / 512 * 512;
        offset = data_start + padded;
    }
    None
}

async fn verify_candidate_binary(
    candidate_path: &Path,
    expected_version: (u64, u64, u64),
) -> Result<(), ManagerError> {
    let mut command = Command::new(candidate_path);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .env("NO_BROWSER", "1")
        .kill_on_drop(true);
    configure_background_command(&mut command);

    let output = tokio::time::timeout(VERIFY_TIMEOUT, command.output())
        .await
        .map_err(|_| ManagerError::System("运行候选 agy --version 超时，已中止替换".into()))?
        .map_err(|error| ManagerError::System(format!("无法运行候选 agy：{error}")))?;
    if !output.status.success() {
        return Err(ManagerError::System(
            "候选 agy --version 返回异常状态，已中止替换".into(),
        ));
    }
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let actual = parse_cli_version(&text)
        .ok_or_else(|| ManagerError::System("无法解析候选 agy 的版本号，已中止替换".into()))?;
    if actual != expected_version {
        return Err(ManagerError::System(format!(
            "候选 agy 版本（{}.{}.{}）与发布清单（{}.{}.{}）不符，已中止替换",
            actual.0,
            actual.1,
            actual.2,
            expected_version.0,
            expected_version.1,
            expected_version.2
        )));
    }
    Ok(())
}

fn replace_target_atomic(candidate: &Path, target: &Path) -> Result<(), ManagerError> {
    let backup = target.with_extension(format!(
        "bak.{}",
        uuid::Uuid::new_v4().simple()
    ));
    let had_existing = target.exists();
    if had_existing {
        fs::rename(target, &backup).map_err(|error| {
            ManagerError::System(format!("无法备份旧版 agy 文件（可能正在运行中）：{error}"))
        })?;
    }
    if let Err(error) = fs::rename(candidate, target) {
        if had_existing {
            let _ = fs::rename(&backup, target);
        }
        return Err(ManagerError::System(format!("替换 agy 可执行文件失败：{error}")));
    }
    if had_existing {
        let _ = fs::remove_file(&backup);
    }
    Ok(())
}

struct TempCleanup(Vec<PathBuf>);

impl Drop for TempCleanup {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}
