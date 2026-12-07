use super::proxy_check::{is_host, Protocol};
use crate::core::error::ManagerError;
use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashSet, net::IpAddr, path::Path};

const MAX_PROFILE_BYTES: usize = 256 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Config {
    proxies: Vec<Proxy>,
    rules: Vec<Rule>,
    default_action: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Proxy {
    id: String,
    address: String,
    port: u16,
    #[serde(default)]
    protocol: Protocol,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    id: String,
    name: String,
    enabled: bool,
    applications: String,
    hosts: String,
    ports: String,
    action: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveInput {
    expected_revision: u64,
    config: Config,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PreviewInput {
    config: Config,
    application: String,
    target_host: String,
    target_port: u16,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            proxies: Vec::new(),
            rules: Vec::new(),
            default_action: "direct".into(),
        }
    }
}

fn invalid(message: impl Into<String>) -> ManagerError {
    ManagerError::System(message.into())
}

fn read_profile(connection: &Connection) -> Result<(u64, Config), ManagerError> {
    let stored = connection
        .query_row(
            "SELECT revision, config FROM profile WHERE id = 1",
            [],
            |row| Ok((row.get::<_, u64>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()?;
    match stored {
        Some((revision, config)) => Ok((revision, serde_json::from_str(&config)?)),
        None => Ok((0, Config::default())),
    }
}

pub async fn get_profile(root: &Path) -> Result<Value, ManagerError> {
    let path = root.join("traffic-profile.sqlite");
    tokio::task::spawn_blocking(move || {
        if !path.try_exists()? {
            return Ok(json!({"revision": 0, "config": Config::default()}));
        }
        let connection =
            Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let initialized = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'profile')",
            [],
            |row| row.get::<_, bool>(0),
        )?;
        if !initialized {
            return Ok(json!({"revision": 0, "config": Config::default()}));
        }
        let (revision, config) = read_profile(&connection)?;
        Ok(json!({"revision": revision, "config": config}))
    })
    .await
    .map_err(|error| invalid(error.to_string()))?
}

pub async fn save_profile(root: &Path, payload: Value) -> Result<Value, ManagerError> {
    let input: SaveInput = serde_json::from_value(payload)?;
    compile(&input.config)?;
    let body = serde_json::to_string(&input.config)?;
    let path = root.join("traffic-profile.sqlite");
    tokio::task::spawn_blocking(move || {
        let mut connection = Connection::open(path)?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS profile (
            id INTEGER PRIMARY KEY CHECK(id = 1), revision INTEGER NOT NULL, config TEXT NOT NULL
        );",
        )?;
        let (revision, _) = read_profile(&tx)?;
        if revision != input.expected_revision {
            return Err(invalid(
                "E_REVISION_CONFLICT：配置已在其他窗口保存，请重新打开后再编辑",
            ));
        }
        let next = revision + 1;
        tx.execute(
            "INSERT INTO profile(id, revision, config) VALUES(1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET revision = excluded.revision, config = excluded.config",
            params![next, body],
        )?;
        tx.commit()?;
        Ok(json!({"revision": next}))
    })
    .await
    .map_err(|error| invalid(error.to_string()))?
}

enum Target {
    Ip(IpAddr, u8),
    Name(Regex),
}

struct CompiledRule<'a> {
    rule: &'a Rule,
    applications: Vec<(bool, Regex)>,
    targets: Vec<Target>,
    ports: Vec<(u16, u16)>,
}

fn items(value: &str) -> impl Iterator<Item = &str> {
    value
        .split([';', ','])
        .map(str::trim)
        .filter(|item| !item.is_empty())
}

fn normalize_path(path: &str) -> String {
    let path = path.replace('/', "\\");
    path.strip_prefix(r"\\?\").unwrap_or(&path).to_lowercase()
}

fn glob(pattern: &str) -> Result<Regex, ManagerError> {
    let pattern = regex::escape(pattern)
        .replace(r"\*", ".*")
        .replace(r"\?", ".");
    Regex::new(&format!(r"\A{pattern}\z")).map_err(|_| invalid("通配符格式无效"))
}

fn parse_target(text: &str) -> Result<Target, ManagerError> {
    if let Some((address, prefix)) = text.split_once('/') {
        let ip: IpAddr = address.parse().map_err(|_| invalid("CIDR 地址无效"))?;
        let prefix: u8 = prefix.parse().map_err(|_| invalid("CIDR 前缀无效"))?;
        if prefix > if ip.is_ipv4() { 32 } else { 128 } {
            return Err(invalid("CIDR 前缀超出地址族范围"));
        }
        return Ok(Target::Ip(ip, prefix));
    }
    if let Ok(ip) = text.parse::<IpAddr>() {
        return Ok(Target::Ip(ip, if ip.is_ipv4() { 32 } else { 128 }));
    }
    let name = text.trim_end_matches('.').to_ascii_lowercase();
    if !is_host(&name.replace(['*', '?'], "x")) {
        return Err(invalid("目标应为域名、IP、CIDR 或域名通配符"));
    }
    Ok(Target::Name(glob(&name)?))
}

fn parse_port(text: &str) -> Result<(u16, u16), ManagerError> {
    let (start, end) = text.split_once('-').unwrap_or((text, text));
    let parse = |part: &str| {
        part.trim()
            .parse::<u16>()
            .map_err(|_| invalid("端口须为 1–65535 或闭区间"))
    };
    let start = parse(start)?;
    let end = parse(end)?;
    if start == 0 || end < start {
        return Err(invalid("端口范围须在 1–65535 内且起点不大于终点"));
    }
    Ok((start, end))
}

fn compile(config: &Config) -> Result<Vec<CompiledRule<'_>>, ManagerError> {
    if config.rules.len() > 256
        || config.proxies.len() > 128
        || serde_json::to_vec(config)?.len() > MAX_PROFILE_BYTES
    {
        return Err(invalid("配置超过大小或项目数量限制"));
    }
    let mut actions = HashSet::from(["direct", "block"]);
    for (index, proxy) in config.proxies.iter().enumerate() {
        if proxy.id.trim().is_empty()
            || !actions.insert(proxy.id.as_str())
            || !is_host(&proxy.address)
            || proxy.port == 0
        {
            return Err(invalid(format!(
                "第 {} 个代理的标识、地址或端口无效",
                index + 1
            )));
        }
    }
    if !actions.contains(config.default_action.as_str()) {
        return Err(invalid("默认规则引用了不存在的代理"));
    }

    let mut ids = HashSet::new();
    config
        .rules
        .iter()
        .enumerate()
        .map(|(index, rule)| {
            let mut checked = || {
                if rule.id.trim().is_empty()
                    || rule.id == "default"
                    || !ids.insert(rule.id.as_str())
                    || rule.name.trim().is_empty()
                    || !actions.contains(rule.action.as_str())
                {
                    return Err(invalid("标识、名称或代理引用无效"));
                }
                if [&rule.applications, &rule.hosts, &rule.ports]
                    .into_iter()
                    .any(|field| {
                        field.len() > 4096
                            || items(field).count() > 32
                            || (!field.trim().is_empty() && items(field).next().is_none())
                    })
                {
                    return Err(invalid("匹配条件为空或长度超限"));
                }
                let applications = items(&rule.applications)
                    .map(|entry| {
                        let pattern = normalize_path(entry);
                        let is_path = pattern.contains('\\');
                        if is_path
                            && !(pattern.starts_with(r"\\")
                                || pattern.as_bytes().get(1..3) == Some(b":\\"))
                        {
                            return Err(invalid("应用路径应填写 Windows 绝对路径"));
                        }
                        Ok((is_path, glob(&pattern)?))
                    })
                    .collect::<Result<_, ManagerError>>()?;
                Ok(CompiledRule {
                    rule,
                    applications,
                    targets: items(&rule.hosts)
                        .map(parse_target)
                        .collect::<Result<_, _>>()?,
                    ports: items(&rule.ports)
                        .map(parse_port)
                        .collect::<Result<_, _>>()?,
                })
            };
            checked()
                .map_err(|error| invalid(format!("规则 {}（{}）：{error}", index + 1, rule.name)))
        })
        .collect()
}

impl Target {
    fn matches(&self, host: &str, ip: Option<IpAddr>) -> Option<bool> {
        match (self, ip) {
            (Target::Name(pattern), None) => Some(pattern.is_match(host)),
            (Target::Name(_), Some(_)) => None,
            (Target::Ip(network, prefix), Some(address)) => {
                let shift = (if network.is_ipv4() { 32 } else { 128 }) - u32::from(*prefix);
                Some(match (*network, address) {
                    (IpAddr::V4(left), IpAddr::V4(right)) => {
                        *prefix == 0 || (u32::from(left) >> shift) == (u32::from(right) >> shift)
                    }
                    (IpAddr::V6(left), IpAddr::V6(right)) => {
                        *prefix == 0 || (u128::from(left) >> shift) == (u128::from(right) >> shift)
                    }
                    _ => false,
                })
            }
            (Target::Ip(..), None) => None,
        }
    }
}

pub fn preview_rule(payload: Value) -> Result<Value, ManagerError> {
    let input: PreviewInput = serde_json::from_value(payload)?;
    let host = input.target_host.trim_end_matches('.').to_ascii_lowercase();
    let application = normalize_path(input.application.trim());
    if application.is_empty()
        || application.len() > 4096
        || !is_host(&host)
        || input.target_port == 0
    {
        return Err(invalid("请填写应用程序、有效的测试目标和端口"));
    }
    let basename = application.rsplit('\\').next().unwrap_or(&application);
    let ip = host.parse().ok();
    for compiled in compile(&input.config)? {
        let rule = compiled.rule;
        if !rule.enabled
            || (!compiled.ports.is_empty()
                && !compiled
                    .ports
                    .iter()
                    .any(|(low, high)| (*low..=*high).contains(&input.target_port)))
        {
            continue;
        }
        if !compiled.applications.is_empty()
            && !compiled.applications.iter().any(|(is_path, pattern)| {
                pattern.is_match(if *is_path { &application } else { basename })
            })
        {
            if !application.contains('\\')
                && compiled.applications.iter().any(|(is_path, _)| *is_path)
            {
                return Ok(
                    json!({"status": "indeterminate", "ruleName": rule.name, "reason": "需要应用程序完整路径"}),
                );
            }
            continue;
        }
        if !compiled.targets.is_empty() {
            let mut unknown = false;
            let matched = compiled
                .targets
                .iter()
                .any(|target| match target.matches(&host, ip) {
                    Some(value) => value,
                    None => {
                        unknown = true;
                        false
                    }
                });
            if !matched {
                if unknown {
                    return Ok(
                        json!({"status": "indeterminate", "ruleName": rule.name, "reason": "目标缺少与规则对应的域名或 IP"}),
                    );
                }
                continue;
            }
        }
        return Ok(json!({"status": "matched", "ruleName": rule.name, "action": rule.action}));
    }
    Ok(json!({"status": "matched", "ruleName": "默认", "action": input.config.default_action}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Value {
        json!({
            "proxies": [{"id": "p1", "address": "127.0.0.1", "port": 1080}],
            "rules": [
                {"id": "r1", "name": "跳过", "enabled": false, "applications": "",
                    "hosts": "", "ports": "", "action": "direct"},
                {"id": "r2", "name": "代理", "enabled": true, "applications": "curl.exe; D:\\Tools\\*.exe",
                    "hosts": "192.0.2.0/24; 2001:db8::/32", "ports": "443; 8000-8010", "action": "p1"},
                {"id": "r3", "name": "阻断", "enabled": true, "applications": "curl.exe",
                    "hosts": "*.example.test", "ports": "443", "action": "block"}
            ],
            "defaultAction": "direct"
        })
    }

    #[test]
    fn rule_preview_preserves_order_and_unknown_names() {
        let preview = |application: &str, target_host: &str, target_port: u16| {
            preview_rule(json!({
                "config": fixture(), "application": application,
                "targetHost": target_host, "targetPort": target_port
            }))
            .unwrap()
        };
        assert_eq!(preview("C:/Bin/CURL.EXE", "192.0.2.5", 443)["action"], "p1");
        assert_eq!(
            preview("D:/Tools/demo.exe", "2001:db8::1", 8005)["action"],
            "p1"
        );
        assert_eq!(
            preview("C:/Bin/curl.exe", "203.0.113.1", 443)["status"],
            "indeterminate"
        );
        assert_eq!(
            preview("C:/Bin/curl.exe", "example.test", 80)["action"],
            "direct"
        );
    }

    #[test]
    fn profile_save_rejects_stale_revisions_and_invalid_references() {
        let path =
            std::env::temp_dir().join(format!("traffic-profile-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            assert_eq!(get_profile(&path).await.unwrap()["revision"], 0);
            assert!(!path.join("traffic-profile.sqlite").exists());
            let save = json!({"expectedRevision": 0, "config": fixture()});
            assert_eq!(
                save_profile(&path, save.clone()).await.unwrap()["revision"],
                1
            );
            assert!(save_profile(&path, save)
                .await
                .unwrap_err()
                .to_string()
                .contains("E_REVISION_CONFLICT"));
            let mut invalid = fixture();
            invalid["rules"][1]["action"] = json!("missing");
            assert!(
                save_profile(&path, json!({"expectedRevision": 1, "config": invalid}))
                    .await
                    .is_err()
            );
            let saved = get_profile(&path).await.unwrap();
            assert_eq!(saved["revision"], 1);
            assert_eq!(saved["config"]["proxies"][0]["protocol"], "socks5");
        });
        std::fs::remove_file(path.join("traffic-profile.sqlite")).unwrap();
        std::fs::remove_dir(path).unwrap();
    }
}
