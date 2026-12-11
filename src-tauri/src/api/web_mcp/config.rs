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
}

pub(super) struct NamedTunnel {
    pub id: String,
    pub origin: Url,
    pub port: u16,
    pub encrypted_token: Vec<u8>,
}

impl Default for GeminiProfile {
    fn default() -> Self {
        Self {
            revision: 0,
            dcr: true,
            named: None,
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
}

pub(super) fn gemini_file(paths: &AppPaths) -> PathBuf {
    directory(paths).join("gemini.sqlite")
}

pub(super) fn read_gemini(paths: &AppPaths) -> Result<GeminiProfile, ManagerError> {
    let file = gemini_file(paths);
    if !file.try_exists()? {
        return Ok(GeminiProfile::default());
    }
    query_gemini(&Connection::open(file)?)
}

fn query_gemini(db: &Connection) -> Result<GeminiProfile, ManagerError> {
    let row = db
        .query_row(
            "SELECT revision,dcr,identity,origin,port,token FROM gemini WHERE id=1",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, u16>(4)?,
                    row.get::<_, Option<Vec<u8>>>(5)?,
                ))
            },
        )
        .optional()?;
    let Some((revision, dcr, identity, origin, port, token)) = row else {
        return Ok(GeminiProfile::default());
    };
    let named = match (identity, origin, token) {
        (Some(id), Some(origin), Some(encrypted_token)) => Some(NamedTunnel {
            id,
            origin: public_origin(&origin)?,
            port,
            encrypted_token,
        }),
        (None, None, None) => None,
        _ => return Err(error("Gemini 命名隧道配置不完整")),
    };
    Ok(GeminiProfile {
        revision,
        dcr,
        named,
    })
}

fn public_origin(value: &str) -> Result<Url, ManagerError> {
    let invalid = || error("请输入命名隧道的 HTTPS 域名，不含端口和路径");
    let origin = Url::parse(value.trim()).map_err(|_| invalid())?;
    if origin.scheme() != "https"
        || origin.port().is_some()
        || origin.path() != "/"
        || origin.query().is_some()
        || origin.fragment().is_some()
        || !origin.username().is_empty()
        || origin.password().is_some()
        || !matches!(origin.host(), Some(url::Host::Domain(host))
            if host.contains('.') && !host.ends_with('.') && !host.ends_with(".localhost"))
    {
        return Err(invalid());
    }
    Ok(origin)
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
        identity TEXT, origin TEXT, port INTEGER NOT NULL, token BLOB, generation TEXT, oauth BLOB
    );",
    )?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let saved = query_gemini(&tx)?;
    if saved.revision != input.expected_revision {
        return Err(error("Gemini 配置已更新，请刷新后重新保存"));
    }
    let named = match input.mode.as_str() {
        "quick" => None,
        "named" => {
            let origin = public_origin(&input.origin)?;
            if input.port == 0 {
                return Err(error("请输入 1–65535 之间的本机转发端口"));
            }
            let token = input.token.trim();
            let previous = saved.named.as_ref();
            let reused = if token.is_empty() {
                Some(previous.ok_or_else(|| error("请输入 Cloudflare Tunnel Token"))?)
            } else {
                if token.len() > 4096 || !token.bytes().all(|byte| byte.is_ascii_graphic()) {
                    return Err(error("Cloudflare Tunnel Token 格式无效"));
                }
                previous.filter(|item| {
                    protect(&item.encrypted_token, false)
                        .is_ok_and(|bytes| bytes == token.as_bytes())
                })
            };
            let id = reused
                .filter(|item| item.origin == origin)
                .map_or_else(|| Uuid::new_v4().to_string(), |item| item.id.clone());
            let encrypted_token = match reused {
                Some(item) => {
                    protect(&item.encrypted_token, false)?;
                    item.encrypted_token.clone()
                }
                None => protect(token.as_bytes(), true)?,
            };
            Some(NamedTunnel {
                id,
                origin,
                port: input.port,
                encrypted_token,
            })
        }
        _ => return Err(error("Gemini 连接模式无效")),
    };
    tx.execute(
        "INSERT INTO gemini (id,revision,dcr,identity,origin,port,token) VALUES (1,?1,?2,?3,?4,?5,?6)
         ON CONFLICT(id) DO UPDATE SET revision=excluded.revision,dcr=excluded.dcr,
         oauth=CASE WHEN identity=excluded.identity AND origin=excluded.origin THEN oauth END,
         generation=NULL,identity=excluded.identity,origin=excluded.origin,port=excluded.port,token=excluded.token",
        params![saved.revision + 1, input.dcr, named.as_ref().map(|item| &item.id),
            named.as_ref().map(|item| item.origin.as_str()), named.as_ref().map_or(8788, |item| item.port),
            named.as_ref().map(|item| &item.encrypted_token)],
    )?;
    tx.commit()?;
    Ok(())
}

pub(super) fn read(paths: &AppPaths) -> Result<Option<Profile>, ManagerError> {
    let file = directory(paths).join("connections.sqlite");
    if !file.try_exists()? {
        return Ok(None);
    }
    query(&Connection::open(file)?)
}

#[derive(Clone, Debug)]
pub(super) struct RuntimeEngineConfig {
    pub revision: u64,
    pub mode: String,
    pub runtime_dir: String,
}

impl Default for RuntimeEngineConfig {
    fn default() -> Self {
        Self {
            revision: 0,
            mode: "builtin".to_owned(),
            runtime_dir: String::new(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RuntimeEngineInput {
    expected_revision: u64,
    mode: String,
    #[serde(default)]
    runtime_dir: String,
}

pub(super) fn read_runtime_engine(paths: &AppPaths) -> Result<RuntimeEngineConfig, ManagerError> {
    if !directory(paths).join("connections.sqlite").try_exists()? {
        return Ok(RuntimeEngineConfig::default());
    }
    let db = open_connections(paths)?;
    query_runtime_engine(&db)
}

fn query_runtime_engine(db: &Connection) -> Result<RuntimeEngineConfig, ManagerError> {
    let row = db
        .query_row(
            "SELECT revision, mode, runtime_dir FROM runtime_engine WHERE id = 1",
            [],
            |row| {
                Ok(RuntimeEngineConfig {
                    revision: row.get(0)?,
                    mode: row.get(1)?,
                    runtime_dir: row.get(2)?,
                })
            },
        )
        .optional()?;
    Ok(row.unwrap_or_default())
}

pub(super) fn save_runtime_engine(
    paths: &AppPaths,
    input: RuntimeEngineInput,
) -> Result<(), ManagerError> {
    let mode = input.mode.trim();
    if !matches!(mode, "builtin" | "full") {
        return Err(error("运行引擎模式无效，仅支持 builtin 或 full"));
    }
    let runtime_dir = input.runtime_dir.trim();
    if runtime_dir.chars().count() > 1024
        || runtime_dir.chars().any(char::is_control)
        || (!runtime_dir.is_empty() && !Path::new(runtime_dir).is_absolute())
    {
        return Err(error("完整引擎组件目录必须为空（自动探测）或本机绝对路径"));
    }
    let mut db = open_connections(paths)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let saved = query_runtime_engine(&tx)?;
    if saved.revision != input.expected_revision {
        return Err(error("运行引擎配置已更新，请刷新后重试"));
    }
    tx.execute(
        "INSERT INTO runtime_engine (id, revision, mode, runtime_dir) VALUES (1, ?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET revision=excluded.revision, mode=excluded.mode, runtime_dir=excluded.runtime_dir",
        params![saved.revision + 1, mode, runtime_dir],
    )?;
    tx.commit()?;
    Ok(())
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
        );
        CREATE TABLE IF NOT EXISTS runtime_engine (
            id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, mode TEXT NOT NULL, runtime_dir TEXT NOT NULL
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
    let parsed = Url::parse(url).map_err(|_| error("Gemini MCP 地址格式无效"))?;
    let mut origin = parsed.clone();
    origin.set_path("/");
    if parsed.path() != "/mcp" || parsed.as_str() != url || public_origin(origin.as_str()).is_err()
    {
        return Err(error("Gemini MCP 地址格式无效"));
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
