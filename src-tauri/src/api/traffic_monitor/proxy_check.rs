use crate::core::error::ManagerError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::IpAddr;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Protocol {
    #[default]
    Socks5,
    HttpConnect,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckInput {
    address: String,
    port: u16,
    protocol: Protocol,
    target_host: String,
    target_port: u16,
}

pub(super) fn is_host(value: &str) -> bool {
    if value.parse::<IpAddr>().is_ok() {
        return true;
    }
    let labels = value.strip_suffix('.').unwrap_or(value);
    !labels.is_empty()
        && labels.len() <= 253
        && labels.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

pub async fn check_proxy(payload: Value) -> Result<Value, ManagerError> {
    let input: CheckInput = serde_json::from_value(payload)?;
    let address = input.address.trim();
    let target = input.target_host.trim();
    if !is_host(address) || !is_host(target) || input.port == 0 || input.target_port == 0 {
        return Err(ManagerError::System(
            "代理和测试目标应填写有效的 IP 地址或域名，以及 1–65535 范围内的端口".into(),
        ));
    }

    let limit = Duration::from_secs(10);
    let mut stream = match timeout(limit, TcpStream::connect((address, input.port))).await {
        Ok(Ok(stream)) => stream,
        Ok(Err(error)) => return Ok(result(false, "tcp", format!("连接代理失败：{error}"), None)),
        Err(_) => return Ok(result(false, "tcp", "连接代理超时", None)),
    };

    let started = Instant::now();
    let handshake = async {
        match input.protocol {
            Protocol::Socks5 => socks5_connect(&mut stream, target, input.target_port).await,
            Protocol::HttpConnect => http_connect(&mut stream, target, input.target_port).await,
        }
    };
    match timeout(limit, handshake).await {
        Ok(Ok(())) => Ok(result(
            true,
            "established",
            "代理已向测试目标建立 TCP 隧道",
            Some(started.elapsed().as_millis()),
        )),
        Ok(Err((phase, error))) => Ok(result(true, phase, error, None)),
        Err(_) => Ok(result(true, "handshake", "等待代理握手超时", None)),
    }
}

fn result(
    tcp_connected: bool,
    phase: &str,
    message: impl Into<String>,
    handshake_ms: Option<u128>,
) -> Value {
    json!({
        "tcpConnected": tcp_connected,
        "phase": phase,
        "message": message.into(),
        "handshakeMs": handshake_ms
    })
}

type HandshakeError = (&'static str, String);

fn protocol_io(error: std::io::Error) -> HandshakeError {
    ("handshake", format!("代理握手读写失败：{error}"))
}

async fn socks5_connect(
    stream: &mut TcpStream,
    host: &str,
    port: u16,
) -> Result<(), HandshakeError> {
    stream.write_all(&[5, 1, 0]).await.map_err(protocol_io)?;
    let mut greeting = [0; 2];
    stream
        .read_exact(&mut greeting)
        .await
        .map_err(protocol_io)?;
    match greeting {
        [5, 0] => {}
        [5, 2 | 255] => return Err(("authentication", "代理拒绝无认证握手".into())),
        _ => return Err(("handshake", "代理返回了无效的 SOCKS5 握手".into())),
    }

    let mut request = vec![5, 1, 0];
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            request.push(1);
            request.extend(ip.octets());
        }
        Ok(IpAddr::V6(ip)) => {
            request.push(4);
            request.extend(ip.octets());
        }
        Err(_) => {
            request.extend([3, host.len() as u8]);
            request.extend(host.as_bytes());
        }
    }
    request.extend(port.to_be_bytes());
    stream.write_all(&request).await.map_err(protocol_io)?;

    let mut reply = [0; 4];
    stream.read_exact(&mut reply).await.map_err(protocol_io)?;
    if reply[0] != 5 || reply[2] != 0 {
        return Err(("handshake", "SOCKS5 CONNECT 响应格式无效".into()));
    }
    let address_bytes = match reply[3] {
        1 => 4,
        3 => {
            let length = stream.read_u8().await.map_err(protocol_io)?;
            if length == 0 {
                return Err(("handshake", "SOCKS5 响应中的域名为空".into()));
            }
            usize::from(length)
        }
        4 => 16,
        _ => return Err(("handshake", "SOCKS5 响应中的地址类型无效".into())),
    };
    let mut address_and_port = [0; 257];
    stream
        .read_exact(&mut address_and_port[..address_bytes + 2])
        .await
        .map_err(protocol_io)?;
    if reply[1] != 0 {
        return Err((
            "target",
            format!("SOCKS5 代理未能连接测试目标（响应码 0x{:02X}）", reply[1]),
        ));
    }
    Ok(())
}

async fn http_connect(stream: &mut TcpStream, host: &str, port: u16) -> Result<(), HandshakeError> {
    let authority = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    stream
        .write_all(format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n\r\n").as_bytes())
        .await
        .map_err(protocol_io)?;

    let mut buffer = Vec::new();
    for _ in 0..16 * 1024 {
        buffer.push(stream.read_u8().await.map_err(protocol_io)?);
        if !buffer.ends_with(b"\r\n\r\n") {
            continue;
        }
        let line = buffer
            .split(|&byte| byte == b'\n')
            .next()
            .unwrap_or_default();
        let mut parts = line
            .strip_suffix(b"\r")
            .unwrap_or(line)
            .split(|&byte| byte == b' ');
        let version = parts.next();
        let status = parts
            .next()
            .filter(|code| code.len() == 3)
            .and_then(|code| std::str::from_utf8(code).ok())
            .and_then(|code| code.parse::<u16>().ok());
        if !matches!(version, Some(b"HTTP/1.0" | b"HTTP/1.1"))
            || !status.is_some_and(|code| (100..600).contains(&code))
        {
            return Err(("handshake", "HTTP CONNECT 响应格式无效".into()));
        }
        match status.unwrap_or_default() {
            100..=199 => buffer.clear(),
            200..=299 => return Ok(()),
            407 => return Err(("authentication", "HTTP 代理要求认证（407）".into())),
            code => {
                return Err((
                    "target",
                    format!("HTTP 代理未能建立目标隧道（HTTP {code}）"),
                ))
            }
        }
    }
    Err(("handshake", "HTTP CONNECT 响应头超过大小限制".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn socks5_requires_a_complete_reply_and_preserves_the_domain() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let server = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let port = server.local_addr().unwrap().port();
            let fixture = tokio::spawn(async move {
                let (mut stream, _) = server.accept().await.unwrap();
                let mut greeting = [0; 3];
                stream.read_exact(&mut greeting).await.unwrap();
                assert_eq!(greeting, [5, 1, 0]);
                stream.write_all(&[5]).await.unwrap();
                stream.write_all(&[0]).await.unwrap();
                let mut request = [0; 18];
                stream.read_exact(&mut request).await.unwrap();
                assert_eq!(&request, b"\x05\x01\x00\x03\x0blabnet.test\x01\xbb");
                for byte in [5, 0, 0, 1, 127, 0, 0, 1, 0, 1] {
                    stream.write_u8(byte).await.unwrap();
                }
            });
            let result = check_proxy(json!({
                "address": "127.0.0.1", "port": port, "protocol": "socks5",
                "targetHost": "labnet.test", "targetPort": 443
            }))
            .await
            .unwrap();
            fixture.await.unwrap();
            assert_eq!(result["phase"], "established");
            assert!(result["handshakeMs"].is_number());
        });
    }

    #[test]
    fn http_connect_distinguishes_target_reachability_and_authentication() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let target = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let target_port = target.local_addr().unwrap().port();
            let server = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let proxy_port = server.local_addr().unwrap().port();
            let fixture = tokio::spawn(async move {
                for allowed in [true, false] {
                    let (mut stream, _) = server.accept().await.unwrap();
                    let request = format!("CONNECT 127.0.0.1:{target_port} HTTP/1.1\r\nHost: 127.0.0.1:{target_port}\r\n\r\n");
                    let mut received = vec![0; request.len()];
                    stream.read_exact(&mut received).await.unwrap();
                    assert_eq!(received, request.as_bytes());
                    if allowed {
                        let _upstream = TcpStream::connect(("127.0.0.1", target_port)).await.unwrap();
                        stream.write_all(b"HTTP/1.1 200 Connection Established\r\n").await.unwrap();
                        stream.write_all(b"\r\n").await.unwrap();
                    } else {
                        stream.write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\n\r\n").await.unwrap();
                    }
                }
            });
            let input = json!({
                "address": "127.0.0.1", "port": proxy_port, "protocol": "http-connect",
                "targetHost": "127.0.0.1", "targetPort": target_port
            });
            let success = check_proxy(input.clone()).await.unwrap();
            assert_eq!(success["phase"], "established");
            let (_, _) = target.accept().await.unwrap();
            let failure = check_proxy(input).await.unwrap();
            assert_eq!(failure["tcpConnected"], true);
            assert_eq!(failure["phase"], "authentication");
            fixture.await.unwrap();
        });
    }
}
