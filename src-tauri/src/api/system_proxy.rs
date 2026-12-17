use crate::core::error::ManagerError;
use url::Url;
#[cfg(windows)]
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct SystemProxy {
    http: Option<String>,
    pub(super) https: Option<String>,
    pub(super) no_proxy: Option<String>,
}

#[cfg(windows)]
pub(super) fn detect_system_proxy() -> Result<Option<SystemProxy>, ManagerError> {
    let internet_settings = match RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings")
    {
        Ok(settings) => settings,
        Err(_) => return Ok(None),
    };
    let enabled = internet_settings
        .get_value::<u32, _>("ProxyEnable")
        .unwrap_or(0)
        != 0;
    if !enabled {
        return Ok(None);
    }
    let proxy_server = internet_settings
        .get_value::<String, _>("ProxyServer")
        .map_err(|_| {
            ManagerError::System("系统代理已开启，但没有读取到代理服务器地址".to_string())
        })?;
    let proxy_override = internet_settings
        .get_value::<String, _>("ProxyOverride")
        .unwrap_or_default();
    parse_system_proxy(&proxy_server, &proxy_override).map(Some)
}

#[cfg(not(windows))]
pub(super) fn detect_system_proxy() -> Result<Option<SystemProxy>, ManagerError> {
    Ok(None)
}

fn parse_system_proxy(
    proxy_server: &str,
    proxy_override: &str,
) -> Result<SystemProxy, ManagerError> {
    let proxy_server = proxy_server.trim();
    if proxy_server.is_empty() {
        return Err(ManagerError::System(
            "系统代理已开启，但代理服务器地址为空".to_string(),
        ));
    }

    let mut http = None;
    let mut https = None;
    let mut socks = None;
    if proxy_server.contains('=') {
        for entry in proxy_server
            .split(';')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
        {
            let Some((protocol, address)) = entry.split_once('=') else {
                continue;
            };
            match protocol.trim().to_ascii_lowercase().as_str() {
                "http" => http = Some(normalize_proxy_url(address, "http")?),
                "https" => https = Some(normalize_proxy_url(address, "http")?),
                "socks" => socks = Some(normalize_proxy_url(address, "socks5h")?),
                _ => {}
            }
        }
    } else {
        let proxy = normalize_proxy_url(proxy_server, "http")?;
        http = Some(proxy.clone());
        https = Some(proxy);
    }

    if http.is_none() && https.is_none() {
        let Some(socks) = socks else {
            return Err(ManagerError::System(
                "系统代理配置中没有可用的 HTTP、HTTPS 或 SOCKS 地址".to_string(),
            ));
        };
        http = Some(socks.clone());
        https = Some(socks);
    }

    Ok(SystemProxy {
        http,
        https,
        no_proxy: normalize_proxy_override(proxy_override),
    })
}

fn normalize_proxy_url(value: &str, default_scheme: &str) -> Result<String, ManagerError> {
    let value = value.trim();
    let candidate = if value.contains("://") {
        value.to_string()
    } else {
        format!("{default_scheme}://{value}")
    };
    let url = Url::parse(&candidate)
        .map_err(|_| ManagerError::System(format!("系统代理地址无效：{value}")))?;
    if url.host_str().is_none() {
        return Err(ManagerError::System(format!("系统代理地址无效：{value}")));
    }
    Ok(url.to_string())
}

fn normalize_proxy_override(value: &str) -> Option<String> {
    let value = value
        .split(';')
        .map(str::trim)
        .filter(|entry| !entry.is_empty() && !entry.eq_ignore_ascii_case("<local>"))
        .map(|entry| entry.strip_prefix("*.").unwrap_or(entry))
        .collect::<Vec<_>>()
        .join(",");
    (!value.is_empty()).then_some(value)
}
