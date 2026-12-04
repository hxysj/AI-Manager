use super::{
    peer_origin, secure_call, AppPaths, Config, InputEdge as Edge, InputLayout, InputPreference,
    InputRole, LanShareRuntime, LanShareServerRegistry, ManagerError, Peer, TransportAuth,
    INPUT_PREFIX,
};
use futures_util::FutureExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::oneshot;
use uuid::Uuid;

mod windows;
use windows::{Capture, ClipboardSync, HeldInput};

const LEASE: Duration = Duration::from_secs(2);
const INVITE: Duration = Duration::from_secs(120);
const PANEL_LEASE: Duration = Duration::from_secs(8);
const MAX_EVENTS: usize = 128;
const MAX_CLIPBOARD: usize = 64 * 1024;
const PORT: u16 = super::INPUT_PORT;

async fn bind_listener(
    ports: impl IntoIterator<Item = u16>,
) -> Result<tokio::net::TcpListener, ManagerError> {
    for port in ports {
        match tokio::net::TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, port)).await {
            Ok(listener) => return Ok(listener),
            Err(cause) if cause.kind() == std::io::ErrorKind::AddrInUse => continue,
            Err(cause) => return Err(error(&format!("键鼠共享无法监听端口 {port}：{cause}"))),
        }
    }
    Err(error("键鼠共享的监听端口均已被占用"))
}

pub(super) async fn start_service(
    registry: &LanShareServerRegistry,
    paths: &AppPaths,
) -> Result<(), ManagerError> {
    let mut runtime = registry.inner.lock().await;
    if runtime
        .handle
        .as_ref()
        .is_some_and(|task| !task.inner().is_finished())
    {
        return Ok(());
    }
    let path = registry.config_file(paths);
    let mut config: Config = match tokio::fs::read(&path).await {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Config::default(),
        Err(error) => return Err(error.into()),
    };
    let preferred = config.input_port.filter(|port| super::is_input_port(*port));
    let candidates = preferred.into_iter().chain(
        std::iter::once(PORT)
            .chain(super::INPUT_ALTERNATE_PORTS)
            .filter(|port| Some(*port) != preferred),
    );
    let listener = bind_listener(candidates).await?;
    let port = listener.local_addr()?.port();
    let new_identity = config.id.is_empty();
    if new_identity {
        config.id = format!("{INPUT_PREFIX}{}", Uuid::new_v4());
        config.name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "本机".into());
    }
    if new_identity || config.input_port != Some(port) {
        config.input_port = Some(port);
        super::write_json(&path, &json!(config)).await?;
    }
    runtime.native.config = config;
    runtime.port = port;
    runtime.lan_ip = super::available_lan_ips()?
        .into_iter()
        .next()
        .unwrap_or_default();
    let service_registry = registry.clone();
    let service_paths = paths.clone();
    runtime.handle = Some(tauri::async_runtime::spawn(async move {
        let mut connections = tokio::task::JoinSet::new();
        let mut requests = tokio::time::interval(Duration::from_secs(3));
        let mut last_probe = None;
        loop {
            futures_util::select! {
                incoming = listener.accept().fuse() => {
                    let Ok((stream, address)) = incoming else { break };
                    while connections.try_join_next().is_some() {}
                    if connections.len() >= 64
                        || !matches!(address.ip(), std::net::IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() || ip.is_loopback())
                    {
                        continue;
                    }
                    let _ = stream.set_nodelay(true);
                    let registry = service_registry.clone();
                    let paths = service_paths.clone();
                    connections.spawn(async move {
                        let handler = hyper::service::service_fn(move |request| {
                            let registry = registry.clone();
                            let paths = paths.clone();
                            async move {
                                super::handle_secure_request(request, &registry, &paths, None, address).await
                            }
                        });
                        let _ = hyper::server::conn::http1::Builder::new()
                            .serve_connection(hyper_util::rt::TokioIo::new(stream), handler)
                            .await;
                    });
                },
                _ = requests.tick().fuse() => {
                    if last_probe.is_none_or(|time: Instant| time.elapsed() >= Duration::from_secs(9)) {
                        super::probe_known_peers(&service_registry, &service_paths, None).await;
                        last_probe = Some(Instant::now());
                        if let Ok(ips) = super::available_lan_ips() {
                            service_registry.inner.lock().await.lan_ip = ips.into_iter().next().unwrap_or_default();
                        }
                    }
                    auto_connect(&service_registry).await;
                },
            }
        }
    }));
    Ok(())
}

impl Edge {
    fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
        }
    }
}

impl InputLayout {
    fn edge_to(&self, peer_id: &str) -> Option<Edge> {
        let local = self.slots.iter().position(|id| id == "local")?;
        let peer = self.slots.iter().position(|id| id == peer_id)?;
        let columns = if self.two_rows { 2 } else { 4 };
        if peer / columns == local / columns {
            return match peer.cmp(&local) {
                std::cmp::Ordering::Less => Some(Edge::Left),
                std::cmp::Ordering::Greater => Some(Edge::Right),
                std::cmp::Ordering::Equal => None,
            };
        }
        (peer % columns == local % columns).then_some(if peer < local {
            Edge::Top
        } else {
            Edge::Bottom
        })
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn input_share_listener_skips_busy_port() {
        tauri::async_runtime::block_on(async {
            let occupied = tokio::net::TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, 0))
                .await
                .unwrap();
            let busy_port = occupied.local_addr().unwrap().port();
            let listener = bind_listener([busy_port, 0]).await.unwrap();
            assert_ne!(listener.local_addr().unwrap().port(), busy_port);
        });
    }

    #[test]
    fn input_share_layout_uses_grid_direction_after_cards_move() {
        let layout = |two_rows, slots: [&str; 4]| InputLayout {
            two_rows,
            slots: slots.map(str::to_owned),
        };
        assert_eq!(
            layout(false, ["local", "", "peer", ""]).edge_to("peer"),
            Some(Edge::Right)
        );
        assert_eq!(
            layout(false, ["peer", "", "local", ""]).edge_to("peer"),
            Some(Edge::Left)
        );
        assert_eq!(
            layout(true, ["peer", "", "local", ""]).edge_to("peer"),
            Some(Edge::Top)
        );
        assert_eq!(
            layout(true, ["local", "", "peer", ""]).edge_to("peer"),
            Some(Edge::Bottom)
        );
        assert_eq!(
            layout(true, ["local", "", "", "peer"]).edge_to("peer"),
            None
        );
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Input {
    Enter {
        offset: u16,
        edge: Option<Edge>,
    },
    Move {
        dx: i32,
        dy: i32,
    },
    Button {
        button: u8,
        down: bool,
    },
    Wheel {
        delta: i16,
        horizontal: bool,
    },
    Key {
        scan: u16,
        extended: bool,
        down: bool,
    },
}

impl Input {
    fn valid(self) -> bool {
        match self {
            Self::Enter { offset, .. } => offset <= 10_000,
            Self::Move { dx, dy } => dx.unsigned_abs() <= 32767 && dy.unsigned_abs() <= 32767,
            Self::Button { button, .. } => (1..=5).contains(&button),
            Self::Wheel { .. } => true,
            Self::Key { scan, .. } => (1..=255).contains(&scan),
        }
    }
}

#[derive(Deserialize)]
struct Frame {
    sequence: u64,
    events: Vec<Input>,
    clipboard: Option<String>,
    edge: Option<Edge>,
}

#[derive(Clone)]
struct Link {
    peer: Peer,
    auth: TransportAuth,
    client: reqwest::Client,
}

impl Link {
    async fn call(&self, operation: &str, payload: Value) -> Result<Value, ManagerError> {
        // 控制链路失联时要及时恢复本机输入。
        tokio::time::timeout(
            LEASE,
            secure_call(
                &self.client,
                &self.peer,
                &self.auth,
                operation,
                payload,
                &[][..],
                None,
            ),
        )
        .await
        .map_err(|_| error("键鼠连接超时，控制已结束"))?
    }
}

struct Outbound {
    id: Uuid,
    link: Link,
    capture: Arc<Capture>,
}

struct Inbound {
    peer_id: String,
    id: Uuid,
    edge: Edge,
    clipboard: Option<ClipboardSync>,
    remembered: bool,
    sequence: u64,
    touched: Instant,
    active: bool,
    held: HeldInput,
}

#[derive(Default)]
pub(super) struct Sessions {
    allowed: Option<(String, bool, Instant)>,
    outbound: Option<Outbound>,
    inbound: Option<Inbound>,
    panel_seen: Option<Instant>,
    paused: bool,
    error: String,
}

impl Sessions {
    pub(super) fn stop(&mut self) {
        self.allowed = None;
        self.inbound = None;
        if let Some(session) = self.outbound.take() {
            session.capture.cancel.cancel();
        }
    }

    fn snapshot(&mut self) -> Value {
        if self
            .allowed
            .as_ref()
            .is_some_and(|(_, _, time)| time.elapsed() >= INVITE)
        {
            self.allowed = None;
        }
        if let Some(session) = &self.outbound {
            json!({
                "mode": if session.capture.active() { "controlling" } else if session.capture.started() { "ready" } else { "connecting" },
                "peerId": session.link.peer.id,
                "edge": session.capture.edge(),
                "error": self.error
            })
        } else if let Some(session) = &self.inbound {
            json!({
                "mode": if session.active { "receiving" } else { "connected" },
                "peerId": session.peer_id,
                "edge": session.edge.opposite(),
                "error": self.error
            })
        } else if let Some((peer, _, time)) = &self.allowed {
            json!({
                "mode": "allowed",
                "peerId": peer,
                "expiresIn": INVITE.saturating_sub(time.elapsed()).as_secs(),
                "error": self.error
            })
        } else {
            json!({"mode":"idle","error":self.error})
        }
    }

    fn panel_open(&self) -> bool {
        self.panel_seen
            .is_some_and(|time| time.elapsed() < PANEL_LEASE)
    }
}

fn error(message: &str) -> ManagerError {
    ManagerError::System(message.into())
}

pub(super) async fn action(
    registry: &LanShareServerRegistry,
    paths: &AppPaths,
    payload: Value,
) -> Result<Value, ManagerError> {
    let method = super::string_value(payload.get("action"));
    let peer_id = super::string_value(payload.get("peerId"));
    let _storage = if matches!(
        method.as_str(),
        "stop" | "allow" | "start" | "save-layout" | "unpair"
    ) {
        Some(registry.storage.lock().await)
    } else {
        None
    };
    let mut runtime = registry.inner.lock().await;
    match method.as_str() {
        "status" => {
            let online = runtime.handle.is_some();
            let local = runtime.native.config.name.clone();
            let address = (!runtime.lan_ip.is_empty())
                .then(|| format!("{}:{}", runtime.lan_ip, runtime.port));
            let native = runtime.native.snapshot();
            let preference = runtime.native.config.input_preference.clone();
            let layout = runtime.native.config.input_layout.clone();
            let sessions = &mut runtime.native.input_share;
            sessions.panel_seen = Some(Instant::now());
            let mut snapshot = sessions.snapshot();
            snapshot["supported"] = json!(true);
            snapshot["running"] = json!(online);
            snapshot["localName"] = json!(local);
            snapshot["address"] = json!(address);
            snapshot["pairingRequests"] = native["pairingRequests"].clone();
            snapshot["automatic"] = json!(preference);
            snapshot["layout"] = json!(layout);
            snapshot["paused"] = json!(sessions.paused);
            snapshot["peers"] = json!(native["peers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|peer| peer["paired"] == true || peer["pairingCode"].is_string())
                .collect::<Vec<_>>());
            Ok(snapshot)
        }
        "unpair" => {
            if runtime.native.authenticate(&peer_id).is_none() {
                return Err(error("这台设备已经解除配对"));
            }
            let mut config = runtime.native.config.clone();
            if let Some(index) = config
                .peers
                .iter()
                .position(|trusted| trusted.peer.id == peer_id)
            {
                let removed = config.peers.remove(index);
                config
                    .revoked_peers
                    .retain(|trusted| trusted.peer.id != peer_id);
                if config.revoked_peers.len() >= 100 {
                    config.revoked_peers.remove(0);
                }
                config.revoked_peers.push(removed);
            }
            if config
                .input_preference
                .as_ref()
                .is_some_and(|pref| pref.peer_id == peer_id)
            {
                config.input_preference = None;
            }
            if let Some(layout) = &mut config.input_layout {
                for slot in &mut layout.slots {
                    if *slot == peer_id {
                        slot.clear();
                    }
                }
            }
            super::write_json(&registry.config_file(paths), &json!(config)).await?;
            runtime.native.config = config;
            runtime.native.nearby.remove(&peer_id);
            runtime.native.input_share.stop();
            Ok(json!(true))
        }
        "save-layout" => {
            if runtime.native.config.id.is_empty() {
                return Err(error("请先启动设备快传服务"));
            }
            let layout: InputLayout = serde_json::from_value(payload["layout"].clone())?;
            let mut seen = std::collections::HashSet::new();
            if !layout.slots.iter().any(|id| id == "local")
                || layout.slots.iter().filter(|id| !id.is_empty()).any(|id| {
                    !seen.insert(id) || id != "local" && runtime.native.authenticate(id).is_none()
                })
            {
                return Err(error("设备布局包含重复或未配对的设备"));
            }
            let mut config = runtime.native.config.clone();
            if let Some(preference) = config.input_preference.as_mut() {
                if let Some(edge) = layout.edge_to(&preference.peer_id) {
                    preference.edge = edge;
                }
            }
            config.input_layout = Some(layout);
            super::write_json(&registry.config_file(paths), &json!(config)).await?;
            runtime.native.config = config;
            if let Some(session) = &runtime.native.input_share.outbound {
                let edge = runtime
                    .native
                    .config
                    .input_layout
                    .as_ref()
                    .and_then(|layout| layout.edge_to(&session.link.peer.id));
                session.capture.set_edge(edge);
            }
            Ok(json!(true))
        }
        "stop" => {
            runtime.native.input_share.stop();
            runtime.native.input_share.paused = true;
            runtime.native.input_share.error.clear();
            save_preference(&mut runtime, registry, paths, None).await?;
            Ok(json!(true))
        }
        "allow" | "start" => {
            if runtime.handle.is_none() {
                return Err(error("请先启动设备快传服务"));
            }
            runtime
                .native
                .authenticate(&peer_id)
                .ok_or_else(|| error("请先在键鼠共享中配对这台设备"))?;
            let remember = payload["remember"] == true;
            if !remember && !runtime.native.online(&peer_id) {
                return Err(error("所选设备当前离线"));
            }
            let sessions = &runtime.native.input_share;
            if sessions.outbound.is_some() || sessions.inbound.is_some() {
                return Err(error("请先结束当前键鼠连接"));
            }
            let edge = if method == "start" {
                match runtime.native.config.input_layout.as_ref() {
                    Some(layout) => layout
                        .edge_to(&peer_id)
                        .ok_or_else(|| error("请先将两台电脑放在同一行或同一列"))?,
                    None => serde_json::from_value(payload["edge"].clone())?,
                }
            } else {
                serde_json::from_value(payload["edge"].clone())?
            };
            let preference = InputPreference {
                peer_id,
                role: if method == "start" {
                    InputRole::Source
                } else {
                    InputRole::Receiver
                },
                edge,
                clipboard: payload["clipboard"] == true,
            };
            save_preference(
                &mut runtime,
                registry,
                paths,
                remember.then(|| preference.clone()),
            )
            .await?;
            let sessions = &mut runtime.native.input_share;
            sessions.paused = false;
            sessions.error.clear();
            sessions.allowed = None;
            if method == "allow" {
                if !remember {
                    sessions.allowed =
                        Some((preference.peer_id, preference.clipboard, Instant::now()));
                }
                return Ok(json!(true));
            }
            if remember && !runtime.native.online(&preference.peer_id) {
                return Ok(json!(true));
            }
            let result = begin_source(&mut runtime, registry, preference, remember)?;
            drop(runtime);
            drop(_storage);
            if !remember {
                result.await.map_err(|_| error("键鼠连接启动失败"))??;
            }
            Ok(json!(true))
        }
        _ => Err(error("未知键鼠共享操作")),
    }
}

async fn save_preference(
    runtime: &mut LanShareRuntime,
    registry: &LanShareServerRegistry,
    paths: &AppPaths,
    preference: Option<InputPreference>,
) -> Result<(), ManagerError> {
    if preference.is_none() && runtime.native.config.input_preference.is_none() {
        return Ok(());
    }
    let mut config = runtime.native.config.clone();
    config.input_preference = preference;
    super::write_json(&registry.config_file(paths), &json!(config)).await?;
    runtime.native.config = config;
    Ok(())
}

fn begin_source(
    runtime: &mut LanShareRuntime,
    registry: &LanShareServerRegistry,
    preference: InputPreference,
    remembered: bool,
) -> Result<oneshot::Receiver<Result<(), ManagerError>>, ManagerError> {
    let mut trusted = runtime
        .native
        .authenticate(&preference.peer_id)
        .ok_or_else(|| error("设备配对已失效"))?;
    if let Some(peer) = runtime.native.nearby.get(&preference.peer_id) {
        trusted.peer = peer.clone();
    }
    peer_origin(&trusted.peer)?;
    let link = Link {
        auth: TransportAuth {
            sender: runtime.native.config.id.clone(),
            receiver: trusted.peer.id.clone(),
            secret: trusted.secret,
            pairing_id: String::new(),
        },
        peer: trusted.peer,
        client: reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .http1_only()
            .tcp_nodelay(true)
            .build()
            .map_err(super::network_error)?,
    };
    let id = Uuid::new_v4();
    let capture = Arc::new(Capture::default());
    let edge = match runtime.native.config.input_layout.as_ref() {
        Some(layout) => layout.edge_to(&preference.peer_id),
        None => Some(preference.edge),
    };
    capture.set_edge(edge);
    runtime.native.input_share.outbound = Some(Outbound {
        id,
        link: link.clone(),
        capture: capture.clone(),
    });
    let (ready, result) = oneshot::channel();
    let registry = registry.clone();
    tauri::async_runtime::spawn(async move {
        run_source(registry, link, id, preference, remembered, capture, ready).await;
    });
    Ok(result)
}

pub(super) async fn auto_connect(registry: &LanShareServerRegistry) {
    let mut runtime = registry.inner.lock().await;
    let Some(preference) = runtime.native.config.input_preference.clone() else {
        return;
    };
    let sessions = &runtime.native.input_share;
    if runtime.handle.is_none()
        || preference.role != InputRole::Source
        || sessions.paused
        || sessions.outbound.is_some()
        || sessions.inbound.is_some()
        || !runtime.native.online(&preference.peer_id)
    {
        return;
    }
    if let Err(error) = begin_source(&mut runtime, registry, preference, true) {
        runtime.native.input_share.error = error.to_string();
    }
}

pub(super) async fn remote(
    registry: &LanShareServerRegistry,
    peer: &Peer,
    operation: &str,
    payload: Value,
) -> Result<Value, ManagerError> {
    let id: Uuid = serde_json::from_value(payload["id"].clone())?;
    let mut runtime = registry.inner.lock().await;
    // 在落地输入前再次校验，配对撤销可能发生在请求解密之后。
    if runtime.handle.is_none() || runtime.native.authenticate(&peer.id).is_none() {
        return Err(error("设备配对已失效"));
    }
    let remembered = runtime
        .native
        .config
        .input_preference
        .as_ref()
        .filter(|pref| {
            pref.role == InputRole::Receiver
                && pref.peer_id == peer.id
                && !runtime.native.input_share.paused
        })
        .map(|pref| pref.clipboard);
    let sessions = &mut runtime.native.input_share;
    if operation == "input-open" {
        let edge: Edge = serde_json::from_value(payload["edge"].clone())?;
        if sessions.inbound.is_some() || sessions.outbound.is_some() {
            return Err(error("目标设备正在共享键鼠"));
        }
        let temporary = sessions
            .allowed
            .as_ref()
            .filter(|(allowed, _, time)| {
                allowed == &peer.id && sessions.panel_open() && time.elapsed() < INVITE
            })
            .map(|(_, clipboard, _)| *clipboard);
        let clipboard = remembered
            .or(temporary)
            .ok_or_else(|| error("请在目标设备选择本机，再点击「允许控制」"))?
            && payload["clipboard"] == true;
        sessions.inbound = Some(Inbound {
            peer_id: peer.id.clone(),
            id,
            edge,
            clipboard: clipboard.then(ClipboardSync::new),
            remembered: remembered.is_some(),
            sequence: 0,
            touched: Instant::now(),
            active: false,
            held: HeldInput::default(),
        });
        sessions.allowed = None;
        sessions.error.clear();
        let registry = registry.clone();
        tauri::async_runtime::spawn(async move { watch_receiver(registry, id).await });
        return Ok(json!({"clipboard":clipboard}));
    }

    let panel_open = sessions.panel_open();
    let inbound = sessions
        .inbound
        .as_mut()
        .filter(|session| session.id == id && session.peer_id == peer.id)
        .ok_or_else(|| error("目标设备已结束键鼠连接"))?;
    if inbound.touched.elapsed() >= LEASE || !inbound.remembered && !panel_open {
        sessions.inbound = None;
        return Err(error("键鼠连接已过期"));
    }
    match operation {
        "input-close" => {
            sessions.inbound = None;
            Ok(json!({}))
        }
        "input-frame" => {
            let frame: Frame = serde_json::from_value(payload)?;
            if inbound.sequence.checked_add(1) != Some(frame.sequence)
                || frame.events.len() > MAX_EVENTS
                || frame.events.iter().any(|event| !event.valid())
                || frame.clipboard.as_ref().is_some_and(|text| {
                    inbound.clipboard.is_none() || text.len() > MAX_CLIPBOARD || text.contains('\0')
                })
            {
                return Err(error("键鼠数据帧无效"));
            }
            inbound.sequence = frame.sequence;
            inbound.touched = Instant::now();
            if !inbound.active {
                if let Some(edge) = frame.edge {
                    inbound.edge = edge;
                }
            }
            let clipboard = inbound
                .clipboard
                .as_mut()
                .and_then(|clipboard| clipboard.exchange(frame.clipboard));
            let mut offset_to_return = None;
            for event in frame.events {
                if let Input::Enter { offset, edge } = event {
                    if let Some(edge) = edge {
                        inbound.edge = edge;
                    }
                    inbound.held.release();
                    windows::place_cursor(inbound.edge.opposite(), offset)
                        .ok_or_else(|| error("无法移动目标设备光标"))?;
                    inbound.active = true;
                } else if inbound.active {
                    if let Some(offset) = inbound.held.apply(event, inbound.edge.opposite())? {
                        inbound.held.release();
                        inbound.active = false;
                        offset_to_return = Some(offset);
                        break;
                    }
                }
            }
            Ok(json!({"returnOffset":offset_to_return,"clipboard":clipboard}))
        }
        _ => Err(error("未知键鼠共享操作")),
    }
}

async fn watch_receiver(registry: LanShareServerRegistry, id: Uuid) {
    loop {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let mut runtime = registry.inner.lock().await;
        let Some(session) = runtime
            .native
            .input_share
            .inbound
            .as_ref()
            .filter(|item| item.id == id)
        else {
            return;
        };
        if session.touched.elapsed() >= LEASE
            || !session.remembered && !runtime.native.input_share.panel_open()
            || runtime.native.authenticate(&session.peer_id).is_none()
        {
            runtime.native.input_share.inbound = None;
            runtime.native.input_share.error = "键鼠连接已中断".into();
            return;
        }
    }
}

async fn run_source(
    registry: LanShareServerRegistry,
    link: Link,
    id: Uuid,
    preference: InputPreference,
    remembered: bool,
    capture: Arc<Capture>,
    ready: oneshot::Sender<Result<(), ManagerError>>,
) {
    let mut opened = false;
    let mut ready = Some(ready);
    let result = async {
        let handshake = futures_util::select! {
            _ = capture.cancel.cancelled().fuse() => return Ok(()),
            result = link.call("input-open", json!({
                "id":id,"edge":preference.edge,"clipboard":preference.clipboard
            })).fuse() => result?,
        };
        opened = true;
        let mut clipboard =
            (handshake["clipboard"] == true && preference.clipboard).then(ClipboardSync::new);
        windows::start_capture(capture.clone()).await?;
        {
            let mut runtime = registry.inner.lock().await;
            let sessions = &mut runtime.native.input_share;
            if sessions
                .outbound
                .as_ref()
                .is_some_and(|session| session.id == id)
            {
                sessions.error.clear();
            }
        }
        let _ = ready.take().unwrap().send(Ok(()));
        let mut timer = tokio::time::interval(Duration::from_millis(20));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut sent = Instant::now();
        let mut sequence = 0u64;
        let mut events = Vec::with_capacity(MAX_EVENTS);
        loop {
            futures_util::select! {
                _ = capture.cancel.cancelled().fuse() => return Ok(()),
                _ = timer.tick().fuse() => {}
            }
            {
                let runtime = registry.inner.lock().await;
                if !remembered && !runtime.native.input_share.panel_open() {
                    return Err(error("本机键鼠共享页面已关闭"));
                }
                if runtime.native.authenticate(&link.peer.id).is_none() {
                    return Err(error("设备配对已失效"));
                }
            }
            events.clear();
            capture.drain(&mut events, MAX_EVENTS);
            let copied = clipboard
                .as_mut()
                .and_then(|clipboard| clipboard.exchange(None));
            let heartbeat = if clipboard.is_some() { 150 } else { 500 };
            if events.is_empty()
                && copied.is_none()
                && sent.elapsed() < Duration::from_millis(heartbeat)
            {
                continue;
            }
            sequence += 1;
            let response = futures_util::select! {
                _ = capture.cancel.cancelled().fuse() => return Ok(()),
                result = link.call("input-frame", json!({
                    "id":id,"sequence":sequence,"events":events,"clipboard":copied,
                    "edge":capture.edge()
                })).fuse() => result?,
            };
            sent = Instant::now();
            if let Some(clipboard) = &mut clipboard {
                if let Some(text) = response["clipboard"]
                    .as_str()
                    .filter(|text| text.len() <= MAX_CLIPBOARD && !text.contains('\0'))
                {
                    clipboard.apply(text.to_owned());
                }
            }
            if let Some(offset) = response["returnOffset"]
                .as_u64()
                .filter(|value| *value <= 10_000)
            {
                capture.return_local(Some(offset as u16));
            }
        }
    }
    .await;
    capture.cancel.cancel();
    capture.return_local(None);
    let message = result
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default();
    {
        let mut runtime = registry.inner.lock().await;
        let sessions = &mut runtime.native.input_share;
        if sessions
            .outbound
            .as_ref()
            .is_some_and(|session| session.id == id)
        {
            sessions.outbound = None;
            if capture.user_stopped() {
                sessions.paused = true;
                if remembered {
                    sessions.error = "自动连接已暂停，可在键鼠共享中恢复".into();
                }
            } else {
                sessions.error = message;
            }
        }
    }
    if let Some(ready) = ready {
        let _ = ready.send(result);
    }
    if opened {
        let _ = link.call("input-close", json!({"id":id})).await;
    }
}
