use super::{error, AppPaths, ManagerError, Provider, Url, Uuid};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub(super) struct Profile {
    pub revision: u64,
    pub tunnel_id: String,
    pub encrypted_key: Vec<u8>,
}

impl Profile {
    pub(super) fn api_key(&self) -> Result<String, ManagerError> {
        String::from_utf8(protect(&self.encrypted_key, false)?)
            .map_err(|_| error("Runtime API Key 无法读取，请重新保存"))
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Backup {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) chatgpt: Option<ChatgptBackup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) gemini_mcp_url: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatgptBackup {
    pub(crate) tunnel_id: String,
    pub(crate) api_key: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Configuration {
    expected_revision: u64,
    tunnel_id: String,
    api_key: Option<String>,
}

pub(super) fn directory(paths: &AppPaths) -> PathBuf {
    Path::new(&paths.storage_dir).join("web-mcp")
}

pub(super) struct GeminiProfile {
    pub revision: u64,
    pub dcr: bool,
    pub named: Option<NamedTunnel>,
    pub pages: Option<PagesBridge>,
}

pub(super) struct NamedTunnel {
    pub id: String,
    pub origin: Url,
    pub port: u16,
    pub encrypted_token: Vec<u8>,
}

// 固定的 Pages 公网入口：不申请临时地址，只用出站 WSS 连接 Relay。
pub(super) struct PagesBridge {
    pub id: String,
    pub origin: Url,
    pub relay: Url,
    pub port: u16,
    pub encrypted_token: Vec<u8>,
    pub proxy: Option<String>,
}

impl PagesBridge {
    pub(super) fn token(&self) -> Result<String, ManagerError> {
        String::from_utf8(protect(&self.encrypted_token, false)?)
            .map_err(|_| error("Bridge Token 无法读取，请重新保存"))
    }

    // 复用命名隧道的 OAuth 绑定结构，让授权记录按入口 identity/origin 持久化。
    pub(super) fn oauth_binding(&self) -> NamedTunnel {
        NamedTunnel {
            id: self.id.clone(),
            origin: self.origin.clone(),
            port: self.port,
            encrypted_token: self.encrypted_token.clone(),
        }
    }
}

impl Default for GeminiProfile {
    fn default() -> Self {
        Self {
            revision: 0,
            dcr: true,
            named: None,
            pages: None,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct GeminiConfiguration {
    expected_revision: u64,
    mode: String,
    dcr: bool,
    origin: String,
    port: u16,
    token: String,
    #[serde(default)]
    relay_url: String,
    #[serde(default)]
    proxy: String,
}

pub(super) fn gemini_file(paths: &AppPaths) -> PathBuf {
    directory(paths).join("gemini.sqlite")
}

pub(super) fn read_gemini(paths: &AppPaths) -> Result<GeminiProfile, ManagerError> {
    let file = gemini_file(paths);
    if !file.try_exists()? {
        return Ok(GeminiProfile::default());
    }
    let db = Connection::open(file)?;
    ensure_gemini_columns(&db)?;
    query_gemini(&db)
}

// 旧版本只有 quick/named 模式，新增列按需补齐，避免已有配置和 OAuth 记录丢失。
fn ensure_gemini_columns(db: &Connection) -> Result<(), ManagerError> {
    let mut statement = db.prepare("PRAGMA table_info(gemini)")?;
    let columns: Vec<String> = statement
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<_, _>>()?;
    drop(statement);
    for column in ["mode", "relay", "proxy"] {
        if !columns.iter().any(|item| item == column) {
            db.execute_batch(&format!("ALTER TABLE gemini ADD COLUMN {column} TEXT;"))?;
        }
    }
    Ok(())
}

fn query_gemini(db: &Connection) -> Result<GeminiProfile, ManagerError> {
    let row = db
        .query_row(
            "SELECT revision,dcr,identity,origin,port,token,mode,relay,proxy FROM gemini WHERE id=1",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, u16>(4)?,
                    row.get::<_, Option<Vec<u8>>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<String>>(8)?,
                ))
            },
        )
        .optional()?;
    let Some((revision, dcr, identity, origin, port, token, mode, relay, proxy)) = row else {
        return Ok(GeminiProfile::default());
    };
    let is_pages = mode.as_deref() == Some("pages");
    let entry = match (identity, origin, token) {
        (Some(id), Some(origin), Some(encrypted_token)) => {
            let origin = if is_pages {
                pages_origin(&origin)?
            } else {
                public_origin(&origin)?
            };
            Some((id, origin, encrypted_token))
        }
        (None, None, None) => None,
        _ => return Err(error("Gemini 命名隧道配置不完整")),
    };
    if is_pages {
        let (id, origin, encrypted_token) =
            entry.ok_or_else(|| error("Pages Bridge 配置不完整"))?;
        let relay = relay_socket(
            relay
                .as_deref()
                .ok_or_else(|| error("Pages Bridge 缺少 Relay 地址"))?,
            device_id(origin.path()),
        )?;
        return Ok(GeminiProfile {
            revision,
            dcr,
            named: None,
            pages: Some(PagesBridge {
                id,
                origin,
                relay,
                port,
                encrypted_token,
                proxy: proxy.filter(|value| !value.is_empty()),
            }),
        });
    }
    Ok(GeminiProfile {
        revision,
        dcr,
        named: entry.map(|(id, origin, encrypted_token)| NamedTunnel {
            id,
            origin,
            port,
            encrypted_token,
        }),
        pages: None,
    })
}

// 单域名多设备使用路径前缀 /d/<device>，与网关 parseDeviceRoute 保持一致；mcp 为保留词。
pub(super) fn device_id(path: &str) -> Option<&str> {
    let id = path.strip_prefix("/d/")?;
    if id.is_empty() || id.len() > 32 || id == "mcp" {
        return None;
    }
    let mut bytes = id.bytes();
    let first = bytes.next()?;
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return None;
    }
    if !bytes.all(|byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
    }) {
        return None;
    }
    Some(id)
}

fn public_origin(value: &str) -> Result<Url, ManagerError> {
    host_origin(value, false)
}

fn pages_origin(value: &str) -> Result<Url, ManagerError> {
    host_origin(value, true)
}

fn host_origin(value: &str, allow_device_path: bool) -> Result<Url, ManagerError> {
    let invalid = || {
        error(if allow_device_path {
            "请输入 HTTPS 公网域名，可带 /d/<设备> 路径，不含端口和查询参数"
        } else {
            "请输入 HTTPS 公网域名，不含端口和路径"
        })
    };
    let mut origin = Url::parse(value.trim()).map_err(|_| invalid())?;
    let device = if origin.path() == "/" {
        None
    } else {
        Some(device_id(origin.path().trim_end_matches('/')).ok_or_else(|| invalid())?)
    };
    if origin.scheme() != "https"
        || origin.port().is_some()
        || (!allow_device_path && device.is_some())
        || origin.query().is_some()
        || origin.fragment().is_some()
        || !origin.username().is_empty()
        || origin.password().is_some()
        || !matches!(origin.host(), Some(url::Host::Domain(host))
            if host.contains('.') && !host.ends_with('.') && !host.ends_with(".localhost"))
    {
        return Err(invalid());
    }
    if let Some(id) = device {
        // 规范化去掉多余的尾部斜杠，保持 identity/relay 比较稳定。
        origin.set_path(&format!("/d/{id}"));
    }
    Ok(origin)
}

fn relay_socket(value: &str, device: Option<&str>) -> Result<Url, ManagerError> {
    let invalid = || {
        error(if device.is_some() {
            "请输入 wss:// 开头的 Relay 地址，路径为 /d/<设备>/bridge/connect"
        } else {
            "请输入 wss:// 开头的 Relay 地址，路径为 /bridge/connect"
        })
    };
    let relay = Url::parse(value.trim()).map_err(|_| invalid())?;
    let loopback = matches!(relay.host(), Some(url::Host::Ipv4(ip)) if ip.is_loopback());
    let expected = match device {
        Some(id) => format!("/d/{id}/bridge/connect"),
        None => "/bridge/connect".to_owned(),
    };
    if !matches!(relay.scheme(), "wss" | "ws")
        || (relay.scheme() == "ws" && !loopback)
        || relay.path() != expected
        || relay.query().is_some()
        || relay.fragment().is_some()
        || !relay.username().is_empty()
        || relay.password().is_some()
        || relay.host().is_none()
    {
        return Err(invalid());
    }
    Ok(relay)
}

fn proxy_origin(value: &str) -> Result<Option<String>, ManagerError> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let invalid = || error("出站代理格式无效，请输入 http://host:port");
    let proxy = Url::parse(value).map_err(|_| invalid())?;
    if !matches!(proxy.scheme(), "http" | "https")
        || proxy.host().is_none()
        || proxy.port().is_none()
        || proxy.path() != "/"
        || proxy.query().is_some()
        || proxy.fragment().is_some()
        || !proxy.username().is_empty()
        || proxy.password().is_some()
    {
        return Err(invalid());
    }
    Ok(Some(proxy.as_str().trim_end_matches('/').to_owned()))
}

pub(super) fn save_gemini(
    paths: &AppPaths,
    input: GeminiConfiguration,
) -> Result<(), ManagerError> {
    std::fs::create_dir_all(directory(paths))?;
    let mut db = Connection::open(gemini_file(paths))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS gemini (
        id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, dcr INTEGER NOT NULL,
        identity TEXT, origin TEXT, port INTEGER NOT NULL, token BLOB, generation TEXT, oauth BLOB,
        mode TEXT, relay TEXT, proxy TEXT
    );",
    )?;
    ensure_gemini_columns(&db)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let saved = query_gemini(&tx)?;
    if saved.revision != input.expected_revision {
        return Err(error("Gemini 配置已更新，请刷新后重新保存"));
    }
    let (mode, identity, origin, port, encrypted, relay, proxy) = match input.mode.as_str() {
        "quick" => (
            "quick",
            None,
            None,
            8788u16,
            None,
            None,
            None,
        ),
        "named" | "pages" => {
            let pages = input.mode == "pages";
            let origin = if pages {
                pages_origin(&input.origin)?
            } else {
                public_origin(&input.origin)?
            };
            if input.port == 0 {
                return Err(error("请输入 1–65535 之间的本机转发端口"));
            }
            let device = if pages { device_id(origin.path()) } else { None };
            let previous = if pages {
                saved.pages.as_ref().map(|item| &item.encrypted_token)
            } else {
                saved.named.as_ref().map(|item| &item.encrypted_token)
            };
            let label = if pages {
                "Bridge Token"
            } else {
                "Cloudflare Tunnel Token"
            };
            let (encrypted, same_credential) = credential(
                previous,
                &input.token,
                label,
                if pages { 32 } else { 1 },
            )?;
            let previous_identity = if pages {
                saved.pages.as_ref().map(|item| item.id.as_str())
            } else {
                saved.named.as_ref().map(|item| item.id.as_str())
            };
            let relay = if pages {
                Some(relay_socket(&input.relay_url, device)?)
            } else {
                None
            };
            let keep_identity = same_credential
                && if pages {
                    saved.pages.as_ref().is_some_and(|item| {
                        item.origin == origin && Some(&item.relay) == relay.as_ref()
                    })
                } else {
                    saved.named.as_ref().is_some_and(|item| item.origin == origin)
                };
            let id = previous_identity
                .filter(|_| keep_identity)
                .map(str::to_owned)
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let proxy = if pages { proxy_origin(&input.proxy)? } else { None };
            let mode = if pages { "pages" } else { "named" };
            (
                mode,
                Some(id),
                Some(origin.as_str().to_owned()),
                input.port,
                Some(encrypted),
                relay.map(|item| item.as_str().to_owned()),
                proxy,
            )
        }
        _ => return Err(error("Gemini 连接模式无效")),
    };
    tx.execute(
        "INSERT INTO gemini (id,revision,dcr,identity,origin,port,token,mode,relay,proxy)
         VALUES (1,?1,?2,?3,?4,?5,?6,?7,?8,?9)
         ON CONFLICT(id) DO UPDATE SET revision=excluded.revision,dcr=excluded.dcr,
         oauth=CASE WHEN identity=excluded.identity AND origin=excluded.origin THEN oauth END,
         generation=NULL,identity=excluded.identity,origin=excluded.origin,port=excluded.port,
         token=excluded.token,mode=excluded.mode,relay=excluded.relay,proxy=excluded.proxy",
        params![saved.revision + 1, input.dcr, identity, origin, port, encrypted, mode, relay, proxy],
    )?;
    tx.commit()?;
    Ok(())
}

// 留空表示沿用已保存的凭据；只有凭据和入口都未变时才保留原 OAuth identity。
fn credential(
    previous: Option<&Vec<u8>>,
    token: &str,
    label: &str,
    min_length: usize,
) -> Result<(Vec<u8>, bool), ManagerError> {
    let token = token.trim();
    if token.is_empty() {
        let previous = previous.ok_or_else(|| error(format!("请输入{label}")))?;
        protect(previous, false)?;
        return Ok((previous.clone(), true));
    }
    if token.len() < min_length || token.len() > 4096 || !token.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(error(format!("{label} 格式无效")));
    }
    if let Some(previous) = previous {
        if protect(previous, false).is_ok_and(|bytes| bytes == token.as_bytes()) {
            return Ok((previous.clone(), true));
        }
    }
    Ok((protect(token.as_bytes(), true)?, false))
}

pub(super) fn read(paths: &AppPaths) -> Result<Option<Profile>, ManagerError> {
    let file = directory(paths).join("connections.sqlite");
    if !file.try_exists()? {
        return Ok(None);
    }
    query(&Connection::open(file)?)
}

fn open_connections(paths: &AppPaths) -> Result<Connection, ManagerError> {
    let dir = directory(paths);
    std::fs::create_dir_all(&dir)?;
    let db = Connection::open(dir.join("connections.sqlite"))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS chatgpt (
            id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, tunnel_id TEXT NOT NULL, api_key BLOB NOT NULL
        );
        CREATE TABLE IF NOT EXISTS gemini_endpoint (
            id INTEGER PRIMARY KEY CHECK(id=1), mcp_url TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS connection_start (
            provider TEXT PRIMARY KEY NOT NULL, revision INTEGER NOT NULL
        );",
    )?;
    Ok(db)
}

pub(super) fn saved_start_revision(
    paths: &AppPaths,
    provider: Provider,
) -> Result<Option<u64>, ManagerError> {
    if !directory(paths).join("connections.sqlite").try_exists()? {
        return Ok(None);
    }
    let revision: Option<u64> = open_connections(paths)?
        .query_row(
            "SELECT revision FROM connection_start WHERE provider=?1",
            [provider.name()],
            |row| row.get(0),
        )
        .optional()?;
    let Some(revision) = revision else {
        return Ok(None);
    };
    // 只恢复上次启动时确认过的配置，备份替换配置后需手动开启。
    let current = match provider {
        Provider::Chatgpt => read(paths)?.map(|profile| profile.revision),
        Provider::Gemini => Some(read_gemini(paths)?.revision),
    };
    Ok((current == Some(revision)).then_some(revision))
}

pub(super) fn set_start_revision(
    paths: &AppPaths,
    provider: Provider,
    revision: Option<u64>,
) -> Result<(), ManagerError> {
    let db = open_connections(paths)?;
    if let Some(revision) = revision {
        db.execute(
            "INSERT INTO connection_start (provider, revision) VALUES (?1, ?2)
             ON CONFLICT(provider) DO UPDATE SET revision=excluded.revision",
            params![provider.name(), revision],
        )?;
    } else {
        db.execute("DELETE FROM connection_start WHERE provider=?1", [provider.name()])?;
    }
    Ok(())
}

fn query_gemini_url(db: &Connection) -> Result<Option<String>, ManagerError> {
    let exists: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='gemini_endpoint')",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(None);
    }
    Ok(db
        .query_row(
            "SELECT mcp_url FROM gemini_endpoint WHERE id=1",
            [],
            |row| row.get(0),
        )
        .optional()?)
}

pub(super) fn saved_gemini_url(paths: &AppPaths) -> Result<Option<String>, ManagerError> {
    let file = directory(paths).join("connections.sqlite");
    if !file.try_exists()? {
        return Ok(None);
    }
    query_gemini_url(&Connection::open(file)?)
}

pub(super) fn remember_gemini_url(paths: &AppPaths, url: &str) -> Result<(), ManagerError> {
    write_gemini_url(&open_connections(paths)?, url)
}

fn write_gemini_url(db: &Connection, url: &str) -> Result<(), ManagerError> {
    let invalid = || error("Gemini MCP 地址格式无效");
    let parsed = Url::parse(url).map_err(|_| invalid())?;
    let Some(base) = parsed.path().strip_suffix("/mcp") else {
        return Err(invalid());
    };
    let candidate = format!(
        "{}{}{}",
        parsed.origin().ascii_serialization(),
        base,
        if base.is_empty() { "/" } else { "" }
    );
    let valid_origin = if base.is_empty() {
        public_origin(&candidate).is_ok()
    } else {
        pages_origin(&candidate).is_ok()
    };
    if !valid_origin
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || format!("{}/mcp", candidate.trim_end_matches('/')) != url
    {
        return Err(invalid());
    }
    db.execute(
        "INSERT INTO gemini_endpoint (id, mcp_url) VALUES (1, ?1)
         ON CONFLICT(id) DO UPDATE SET mcp_url=excluded.mcp_url WHERE mcp_url<>excluded.mcp_url",
        [url],
    )?;
    Ok(())
}

pub(crate) fn collect_backup(paths: &AppPaths) -> Result<Backup, ManagerError> {
    let file = directory(paths).join("connections.sqlite");
    if !file.try_exists()? {
        return Ok(Backup::default());
    }
    let mut db = Connection::open(file)?;
    let tx = db.transaction()?;
    let chatgpt = if let Some(profile) = query(&tx)? {
        Some(ChatgptBackup {
            api_key: profile.api_key()?,
            tunnel_id: profile.tunnel_id,
        })
    } else {
        None
    };
    Ok(Backup {
        chatgpt,
        gemini_mcp_url: query_gemini_url(&tx)?,
    })
}

pub(crate) fn restore_backup(
    paths: &AppPaths,
    backup: Backup,
    replace_chatgpt: bool,
    replace_gemini: bool,
) -> Result<(), ManagerError> {
    if backup.chatgpt.is_none() && backup.gemini_mcp_url.is_none() {
        return Ok(());
    }
    let mut db = open_connections(paths)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if let Some(chatgpt) = backup.chatgpt {
        let current = query(&tx)?;
        if current.is_none() || replace_chatgpt {
            let same = current.as_ref().is_some_and(|item| {
                item.tunnel_id == chatgpt.tunnel_id
                    && item.api_key().is_ok_and(|key| key == chatgpt.api_key)
            });
            if !same {
                if chatgpt.api_key.trim().is_empty() {
                    return Err(error("备份缺少 ChatGPT Runtime API Key"));
                }
                write_chatgpt(
                    &tx,
                    Configuration {
                        expected_revision: current.as_ref().map_or(0, |item| item.revision),
                        tunnel_id: chatgpt.tunnel_id,
                        api_key: Some(chatgpt.api_key),
                    },
                    current,
                )?;
            }
        }
    }
    if let Some(url) = backup.gemini_mcp_url {
        if replace_gemini || query_gemini_url(&tx)?.is_none() {
            write_gemini_url(&tx, &url)?;
        }
    }
    tx.commit()?;
    Ok(())
}

fn query(connection: &Connection) -> Result<Option<Profile>, ManagerError> {
    Ok(connection
        .query_row(
            "SELECT revision, tunnel_id, api_key FROM chatgpt WHERE id = 1",
            [],
            |row| {
                Ok(Profile {
                    revision: row.get(0)?,
                    tunnel_id: row.get(1)?,
                    encrypted_key: row.get(2)?,
                })
            },
        )
        .optional()?)
}

pub(super) fn save(paths: &AppPaths, input: Configuration) -> Result<(), ManagerError> {
    let mut db = open_connections(paths)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let saved = query(&tx)?;
    if saved.as_ref().map_or(0, |item| item.revision) != input.expected_revision {
        return Err(error("ChatGPT 配置已更新，请刷新后重新保存"));
    }
    write_chatgpt(&tx, input, saved)?;
    tx.commit()?;
    Ok(())
}

fn write_chatgpt(
    db: &Connection,
    input: Configuration,
    saved: Option<Profile>,
) -> Result<(), ManagerError> {
    let id = input.tunnel_id.trim();
    let valid = |part: &str, size| {
        part.len() == size
            && part
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    };
    let suffix = id
        .strip_prefix("tunnel_")
        .ok_or_else(|| error("Tunnel ID 格式无效"))?;
    if !valid(suffix, 32)
        && !suffix
            .split_once('_')
            .is_some_and(|(namespace, tail)| valid(namespace, 4) && valid(tail, 32))
    {
        return Err(error("Tunnel ID 格式无效"));
    }
    let encrypted_key = match input
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
    {
        Some(key) if key.len() <= 512 && key.bytes().all(|byte| byte.is_ascii_graphic()) => {
            protect(key.as_bytes(), true)?
        }
        Some(_) => return Err(error("Runtime API Key 格式无效")),
        None => {
            saved
                .filter(|item| item.tunnel_id == id)
                .ok_or_else(|| error("请为该 Tunnel ID 输入 Runtime API Key"))?
                .encrypted_key
        }
    };
    db.execute("INSERT INTO chatgpt (id, revision, tunnel_id, api_key) VALUES (1, ?1, ?2, ?3)
        ON CONFLICT(id) DO UPDATE SET revision=excluded.revision, tunnel_id=excluded.tunnel_id, api_key=excluded.api_key",
        params![input.expected_revision + 1, id, encrypted_key])?;
    Ok(())
}

#[cfg(windows)]
pub(super) fn protect(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>, ManagerError> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };

    // 凭据跟随当前 Windows 用户，数据库复制到别的账号后无法直接使用。
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let result = unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if result == 0 {
        return Err(error("Windows 凭据加解密失败，请在当前系统账号下重新保存"));
    }
    let slice = unsafe { std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize) };
    let result = slice.to_vec();
    slice.fill(0);
    unsafe { LocalFree(output.pbData.cast()) };
    Ok(result)
}

#[cfg(not(windows))]
pub(super) fn protect(_bytes: &[u8], _encrypt: bool) -> Result<Vec<u8>, ManagerError> {
    Err(error("ChatGPT 凭据持久化目前支持 Windows"))
}
