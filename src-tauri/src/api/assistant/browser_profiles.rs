use super::{Target, error};
use crate::core::error::ManagerError;
use bytes::Bytes;
use futures_util::future::select;
use http_body_util::Full;
use hyper::{Method, Response, StatusCode, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use std::{collections::HashMap, convert::Infallible, fs, path::Path, time::{Duration, Instant}};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Pairing {
    tickets: HashMap<String, (String, Instant)>,
}

impl Pairing {
    pub(super) fn issue(&mut self, profile: &str) -> String {
        self.tickets.retain(|_, (_, expires)| *expires > Instant::now());
        let ticket = Uuid::new_v4().to_string();
        self.tickets.insert(ticket.clone(), (profile.to_owned(), Instant::now() + Duration::from_secs(120)));
        ticket
    }

    pub(super) fn accept(&mut self, storage: &Path, ticket: &str, target: Target) -> Result<(String, String), ManagerError> {
        let (profile, _) = self.tickets.remove(ticket)
            .filter(|(_, expires)| *expires > Instant::now())
            .ok_or_else(|| error(&format!("连接链接已失效，请回到{}重新连接", target.name())))?;
        let mut keys = read_keys(storage, target)?;
        let key = keys.entry(profile.clone()).or_insert_with(|| Uuid::new_v4().to_string()).clone();
        fs::write(storage.join(target.storage()).join("profile-keys.json"), serde_json::to_vec(&keys)?)?;
        Ok((profile, key))
    }
}

fn read_keys(storage: &Path, target: Target) -> Result<HashMap<String, String>, ManagerError> {
    match fs::read(storage.join(target.storage()).join("profile-keys.json")) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => Ok(HashMap::new()),
        Err(cause) => Err(cause.into()),
    }
}

pub(super) fn profile_by_key(storage: &Path, key: &str, target: Target) -> Result<Option<String>, ManagerError> {
    if Uuid::parse_str(key).is_err() { return Ok(None); }
    Ok(read_keys(storage, target)?.into_iter().find_map(|(profile, candidate)| (key == candidate).then_some(profile)))
}

pub(super) fn extension_installed(profile: &Path, target: Target) -> Option<bool> {
    let id = target.extension_id();
    let mut detected = Some(false);
    for name in ["Secure Preferences", "Preferences"] {
        let content = match fs::read(profile.join(name)) {
            Ok(content) => content,
            Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                detected = None;
                continue;
            }
        };
        let preferences: serde_json::Value = match serde_json::from_slice(&content) {
            Ok(value) => value,
            Err(_) => {
                detected = None;
                continue;
            }
        };
        for extension_id in [Some(id), target.store_id()].into_iter().flatten() {
            let entry = &preferences["extensions"]["settings"][extension_id];
            // Chrome 可能只保留权限等偏好，真正的安装记录带有位置和目录。
            let Some(path) = entry["path"].as_str().filter(|path| !path.is_empty()) else { continue };
            if !entry["location"].as_u64().is_some_and(|location| location > 0) {
                continue;
            }
            let path = Path::new(path);
            let directory = if path.is_absolute() { path.into() } else { profile.join("Extensions").join(path) };
            match fs::metadata(directory.join("manifest.json")) {
                Ok(info) if info.is_file() => return Some(true),
                Err(cause) if cause.kind() != std::io::ErrorKind::NotFound => detected = None,
                _ => {}
            }
        }
    }
    detected
}

pub(super) async fn open_pairing(chrome: &Path, profile: &str, ticket: String, stop: CancellationToken, target: Target) -> Result<(), ManagerError> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let extension = target.extension_id();
    let name = target.name();
    let path = match target { Target::Simo => "/browser-guide", Target::Zhishu => "/zhishu" };
    let html = format!(r#"<!doctype html><meta charset="utf-8"><title>连接{name}</title>
        <p id="result">正在连接{name}…</p><script>
        const result = document.getElementById('result')
        const ticket = location.hash.slice(1)
        history.replaceState(null, '', location.pathname)
        if (!ticket || !chrome.runtime?.sendMessage) {{
            result.textContent = '请确认此配置已启用{name}扩展，然后在桌面应用中重新连接。'
        }} else {{
            chrome.runtime.sendMessage('{extension}', {{type:'pair-profile', ticket}}, response => {{
                result.textContent = response?.connected ? '{name}已连接，可以关闭此页。'
                    : response?.error || chrome.runtime.lastError?.message || '连接失败，请重试。'
            }})
        }}
        </script>"#);
    let html = Bytes::from(html);
    std::process::Command::new(chrome)
        .arg(format!("--profile-directory={profile}"))
        .arg(format!("http://{address}{path}#{ticket}"))
        .spawn()?;
    tauri::async_runtime::spawn(async move {
        let serve = async {
            while let Ok((stream, _)) = listener.accept().await {
                let html = html.clone();
                tauri::async_runtime::spawn(async move {
                    let service = service_fn(move |request: hyper::Request<hyper::body::Incoming>| {
                        let ok = request.method() == Method::GET && request.uri().path() == path;
                        let response = Response::builder()
                            .status(if ok { StatusCode::OK } else { StatusCode::NOT_FOUND })
                            .header("content-type", "text/html; charset=utf-8")
                            .header("cache-control", "no-store")
                            .header("referrer-policy", "no-referrer")
                            .header("content-security-policy", "default-src 'none'; script-src 'unsafe-inline'; frame-ancestors 'none'")
                            .body(Full::new(if ok { html.clone() } else { Bytes::new() }))
                            .expect("固定连接页面响应");
                        async move { Ok::<_, Infallible>(response) }
                    });
                    let _ = tokio::time::timeout(Duration::from_secs(8),
                        http1::Builder::new().keep_alive(false).serve_connection(TokioIo::new(stream), service)
                    ).await;
                });
            }
        };
        let _ = select(Box::pin(stop.cancelled()), Box::pin(tokio::time::timeout(Duration::from_secs(120), serve))).await;
    });
    Ok(())
}
