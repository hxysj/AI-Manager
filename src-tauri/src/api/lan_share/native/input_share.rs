use super::{
    peer_origin, secure_call, AppPaths, Config, InputEdge as Edge, InputLayout, InputPreference,
    InputRole, LanShareRuntime, LanShareServerRegistry, ManagerError, Peer, TransportAuth,
    INPUT_PREFIX,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use bytes::Bytes;
use futures_util::FutureExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::broadcast;
use uuid::Uuid;

mod windows;
use windows::{Capture, ClipboardSync, HeldInput};

const LEASE: Duration = Duration::from_secs(2);
const MAX_EVENTS: usize = 128;
const MOTION_INTERVAL: Duration = Duration::from_millis(4);
const MAX_CLIPBOARD: usize = 64 * 1024;
const MAX_CLIPBOARD_IMAGE: usize = 3 * 1024 * 1024;
const PORT: u16 = super::INPUT_PORT;

#[derive(Debug, PartialEq, Eq)]
enum ClipboardItem {
    Text(String),
    Png(Vec<u8>),
}

impl ClipboardItem {
    fn valid_text(text: &str) -> bool {
        text.len() <= MAX_CLIPBOARD
            && !text.contains('\0')
            && serde_json::to_string(text).is_ok_and(|json| json.len() <= 128 * 1024)
    }

    fn valid_png(bytes: &[u8]) -> bool {
        bytes.len() <= MAX_CLIPBOARD_IMAGE && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
    }

    fn from_response(response: &Value, images: bool) -> Option<Self> {
        if let Some(text) = response["clipboard"]
            .as_str()
            .filter(|text| !text.is_empty() && Self::valid_text(text))
        {
            return Some(Self::Text(text.to_owned()));
        }
        if !images {
            return None;
        }
        response["clipboardPng"]
            .as_str()
            .filter(|data| data.len() <= MAX_CLIPBOARD_IMAGE.div_ceil(3) * 4)
            .and_then(|data| STANDARD.decode(data).ok())
            .filter(|bytes| Self::valid_png(bytes))
            .map(Self::Png)
    }
}

#[derive(Clone, Debug)]
struct ClipboardDelivery {
    from: String,
    item: Arc<ClipboardItem>,
    joined_through: u64,
}

fn next_delivery(
    receiver: &mut broadcast::Receiver<ClipboardDelivery>,
    peer: &str,
    images: bool,
    joined: u64,
) -> Option<Arc<ClipboardItem>> {
    loop {
        match receiver.try_recv() {
            Ok(delivery) if delivery.from != peer && joined <= delivery.joined_through
                && (images || matches!(delivery.item.as_ref(), ClipboardItem::Text(_))) =>
            {
                return Some(delivery.item);
            }
            Ok(_) | Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
            Err(_) => return None,
        }
    }
}

#[derive(Default)]
struct ClipboardMembership(VecDeque<(Instant, u64)>);

impl ClipboardMembership {
    fn observe(&mut self, generation: Option<u64>, observed_at: Instant) {
        if let Some(generation) = generation.filter(|new| {
            self.0.back().is_none_or(|(_, previous)| new > previous)
        }) {
            self.0.push_back((observed_at, generation));
            if self.0.len() > 16 {
                self.0.pop_front();
            }
        }
    }

    fn at(&self, captured_at: Instant) -> Option<u64> {
        self.0.iter().rev()
            .find(|(observed_at, _)| *observed_at <= captured_at)
            .map(|(_, generation)| *generation)
            .or_else(|| (!self.0.is_empty()).then_some(0))
    }
}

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
    pub(super) fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
        }
    }
}

const DIRECTIONS: [Edge; 4] = [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom];
pub(super) type Routes = BTreeMap<String, Vec<(Edge, String)>>;

impl InputLayout {
    fn neighbor(&self, from: &str, edge: Edge, available: &HashSet<&str>) -> Option<&str> {
        let index = self.slots.iter().position(|slot| slot == from)?;
        let columns = if self.two_rows { 2 } else { 4 };
        let row = index / columns;
        let column = index % columns;
        self.slots
            .iter()
            .enumerate()
            .filter(|(other, slot)| {
                available.contains(slot.as_str())
                    && match edge {
                        Edge::Left => other / columns == row && other % columns < column,
                        Edge::Right => other / columns == row && other % columns > column,
                        Edge::Top => other % columns == column && other / columns < row,
                        Edge::Bottom => other % columns == column && other / columns > row,
                    }
            })
            .min_by_key(|(other, _)| index.abs_diff(*other))
            .map(|(_, slot)| slot.as_str())
    }

    fn routes(&self, available: HashSet<&str>) -> Routes {
        self.slots
            .iter()
            .filter(|slot| available.contains(slot.as_str()))
            .map(|slot| {
                let exits = DIRECTIONS
                    .iter()
                    .filter_map(|&edge| {
                        self.neighbor(slot, edge, &available)
                            .map(|next| (edge, next.to_owned()))
                    })
                    .collect();
                (slot.clone(), exits)
            })
            .collect()
    }

    fn members(&self) -> HashSet<&str> {
        let all = self
            .slots
            .iter()
            .map(String::as_str)
            .filter(|id| !id.is_empty())
            .collect();
        let routes = self.routes(all);
        let mut members = HashSet::from(["local"]);
        let mut visit = vec!["local"];
        while let Some(id) = visit.pop() {
            for (_, next) in routes.get(id).into_iter().flatten() {
                if members.insert(next) {
                    visit.push(next);
                }
            }
        }
        self.slots
            .iter()
            .map(String::as_str)
            .filter(|id| members.contains(id))
            .collect()
    }

    fn for_preference(pref: &InputPreference) -> Self {
        let mut slots = std::array::from_fn(|_| String::new());
        let (local, peer) = match pref.edge {
            Edge::Left => (1, 0),
            Edge::Right => (0, 1),
            Edge::Top => (2, 0),
            Edge::Bottom => (0, 2),
        };
        slots[local] = "local".into();
        slots[peer] = pref.peer_id.clone();
        Self {
            slots,
            two_rows: matches!(pref.edge, Edge::Top | Edge::Bottom),
        }
    }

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
    fn input_share_clipboard_fans_out_to_current_peers_without_replay() {
        let before_join = Instant::now();
        let after_join = before_join + Duration::from_millis(50);
        let mut membership = ClipboardMembership::default();
        membership.observe(Some(3), before_join);
        membership.observe(Some(4), after_join);
        // 即使旧复制从对端队列延迟取出，也只覆盖当时已加入的链路。
        assert_eq!(membership.at(before_join + Duration::from_millis(20)), Some(3));
        assert_eq!(membership.at(after_join), Some(4));

        let (deliveries, mut author) = broadcast::channel(16);
        let mut first = deliveries.subscribe();
        let mut second = deliveries.subscribe();
        let text = Arc::new(ClipboardItem::Text("同一条复制记录".into()));
        let image = Arc::new(ClipboardItem::Png(vec![1, 2, 3]));
        let deliver = |item, joined_through| {
            deliveries.send(ClipboardDelivery {
                from: "author".into(),
                item,
                joined_through,
            }).unwrap();
        };
        deliver(text.clone(), 3);
        let mut newcomer = deliveries.subscribe();
        // 旧响应可能在新设备握手后才到达，仍以请求发出时的成员范围分发。
        deliver(text.clone(), 3);
        deliver(image.clone(), 4);
        assert_eq!(next_delivery(&mut author, "author", true, 1), None);
        assert_eq!(next_delivery(&mut first, "first", true, 2), Some(text.clone()));
        assert_eq!(next_delivery(&mut first, "first", true, 2), Some(text.clone()));
        assert_eq!(next_delivery(&mut first, "first", true, 2), Some(image.clone()));
        assert_eq!(next_delivery(&mut second, "second", false, 3), Some(text.clone()));
        assert_eq!(next_delivery(&mut second, "second", false, 3), Some(text));
        assert_eq!(next_delivery(&mut second, "second", false, 3), None);
        assert_eq!(next_delivery(&mut newcomer, "new", true, 4), Some(image));
        assert_eq!(next_delivery(&mut newcomer, "new", true, 4), None);
    }

    #[test]
    fn input_share_member_exit_closes_group_only_after_the_last_member() {
        tauri::async_runtime::block_on(async {
            let registry = LanShareServerRegistry::for_input_share();
            let root = std::env::temp_dir().join(format!("input-share-{}", Uuid::new_v4()));
            let paths = crate::core::paths::resolve_app_paths(&root);
            let first = Peer { id: "native-input-first".into(), ..Peer::default() };
            let second = Peer { id: "native-input-second".into(), ..Peer::default() };
            let first_id = Uuid::new_v4();
            let second_id = Uuid::new_v4();
            let capture = Arc::new(Capture::default());
            {
                let mut runtime = registry.inner.lock().await;
                runtime.handle = Some(tauri::async_runtime::spawn(std::future::pending::<()>()));
                runtime.native.config.id = "native-input-host".into();
                runtime.native.config.peers = [first.clone(), second.clone()].into_iter()
                    .map(|peer| super::super::TrustedPeer { peer, secret: "test".into(), secure: true })
                    .collect();
                runtime.native.config.input_preference = Some(InputPreference {
                    role: InputRole::Source, edge: Edge::Right, peer_id: first.id.clone(),
                });
                runtime.native.config.input_layout = Some(InputLayout {
                    two_rows: false,
                    slots: ["local".into(), first.id.clone(), second.id.clone(), String::new()],
                });
                runtime.native.input_share.outbound = Some(Outbound {
                    id: Uuid::new_v4(),
                    capture: capture.clone(),
                    links: BTreeMap::from([
                        (first.id.clone(), (first_id, true)),
                        (second.id.clone(), (second_id, true)),
                    ]),
                    departed: HashSet::new(),
                    clipboard: broadcast::channel(16).0,
                    clipboard_generation: 2,
                });
            }
            assert!(remote(&registry, &paths, &first, "input-close", json!({"id":second_id}), Bytes::new()).await.is_err());
            remote(&registry, &paths, &first, "input-close", json!({"id":first_id}), Bytes::new()).await.unwrap();
            {
                let runtime = registry.inner.lock().await;
                let source = runtime.native.input_share.outbound.as_ref().unwrap();
                assert!(source.departed.contains(&first.id));
                assert_eq!(source.links.len(), 1);
                assert!(runtime.native.config.input_preference.is_some());
                assert!(!capture.cancel.is_cancelled());
            }
            let status = action(&registry, &paths, json!({"action":"status"})).await.unwrap();
            assert_eq!(status["departedPeerIds"], json!([first.id]));
            action(&registry, &paths, json!({"action":"reconnect","peerId":first.id})).await.unwrap();
            let status = action(&registry, &paths, json!({"action":"status"})).await.unwrap();
            assert_eq!(status["departedPeerIds"], json!([]));
            assert_eq!(status["connectedPeerIds"], json!([second.id]));
            remote(&registry, &paths, &second, "input-close", json!({"id":second_id}), Bytes::new()).await.unwrap();
            let mut runtime = registry.inner.lock().await;
            assert!(runtime.native.input_share.outbound.is_none());
            assert!(runtime.native.config.input_preference.is_none());
            assert!(capture.cancel.is_cancelled());
            runtime.handle.take().unwrap().abort();
            drop(runtime);
            let saved: Config = serde_json::from_slice(
                &std::fs::read(registry.config_file(&paths)).unwrap(),
            ).unwrap();
            assert!(saved.input_preference.is_none());
            assert_eq!(saved.peers.len(), 2);
            let root = root.canonicalize().unwrap();
            let temp = std::env::temp_dir().canonicalize().unwrap();
            assert_eq!(root.parent(), Some(temp.as_path()));
            std::fs::remove_dir_all(root).unwrap();
        });
    }

    #[test]
    fn input_share_allows_reverse_link_while_receiving() {
        tauri::async_runtime::block_on(async {
            let registry = LanShareServerRegistry::for_input_share();
            let root = std::env::temp_dir().join(format!("input-share-reverse-{}", Uuid::new_v4()));
            let paths = crate::core::paths::resolve_app_paths(&root);
            let peer = Peer {
                id: "native-input-reverse-peer".into(),
                ip: "127.0.0.1".into(),
                port: PORT,
                ..Peer::default()
            };
            let outbound_id = Uuid::new_v4();
            let inbound_id = Uuid::new_v4();
            {
                let mut runtime = registry.inner.lock().await;
                runtime.handle = Some(tauri::async_runtime::spawn(std::future::pending::<()>()));
                runtime.native.config.id = "native-input-reverse-local".into();
                runtime.native.config.peers.push(super::super::TrustedPeer {
                    peer: peer.clone(),
                    secret: "reverse-secret".into(),
                    secure: true,
                });
                runtime.native.input_share.outbound = Some(Outbound {
                    id: Uuid::new_v4(),
                    capture: Arc::new(Capture::default()),
                    links: BTreeMap::from([(peer.id.clone(), (outbound_id, true))]),
                    departed: HashSet::new(),
                    clipboard: broadcast::channel(16).0,
                    clipboard_generation: 1,
                });
            }

            remote(
                &registry,
                &paths,
                &peer,
                "input-open",
                json!({"id": inbound_id, "edge": "left", "clipboard": false}),
                Bytes::new(),
            )
            .await
            .unwrap();
            {
                let runtime = registry.inner.lock().await;
                assert!(runtime.native.input_share.outbound.is_some());
                assert!(runtime.native.input_share.inbound.is_some());
            }

            remote(
                &registry,
                &paths,
                &peer,
                "input-close",
                json!({"id": inbound_id}),
                Bytes::new(),
            )
            .await
            .unwrap();
            let mut runtime = registry.inner.lock().await;
            assert!(runtime.native.input_share.outbound.is_some());
            assert!(runtime.native.input_share.inbound.is_none());
            runtime.native.stop();
            runtime.handle.take().unwrap().abort();
            drop(runtime);
            if root.is_dir() {
                std::fs::remove_dir_all(root).unwrap();
            }
        });
    }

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

    #[test]
    fn input_share_layout_routes_through_each_screen_in_order() {
        let layout = InputLayout {
            two_rows: false,
            slots: ["local", "second", "third", ""].map(str::to_owned),
        };
        let online = HashSet::from(["local", "second", "third"]);
        assert_eq!(layout.members(), online);
        assert_eq!(
            layout.neighbor("local", Edge::Right, &online),
            Some("second")
        );
        assert_eq!(
            layout.neighbor("second", Edge::Right, &online),
            Some("third")
        );
        assert_eq!(
            layout.neighbor("third", Edge::Left, &online),
            Some("second")
        );
        assert_eq!(
            layout.neighbor("second", Edge::Left, &online),
            Some("local")
        );
        assert_eq!(layout.neighbor("third", Edge::Right, &online), None);
        let offline_second = HashSet::from(["local", "third"]);
        assert_eq!(
            layout.neighbor("local", Edge::Right, &offline_second),
            Some("third")
        );
        let grid = InputLayout {
            two_rows: true,
            slots: ["local", "second", "", "third"].map(str::to_owned),
        };
        assert_eq!(grid.members(), online);
        assert_eq!(
            grid.neighbor("second", Edge::Bottom, &online),
            Some("third")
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
    #[serde(default, rename = "clipboardImage")]
    clipboard_image: bool,
    edge: Option<Edge>,
    #[serde(rename = "exitEdges")]
    exit_edges: Option<Vec<Edge>>,
    #[serde(rename = "clipboardActive")]
    clipboard_active: Option<bool>,
    #[serde(rename = "clipboardGeneration")]
    clipboard_generation: Option<u64>,
    topology: Option<Topology>,
}

#[derive(Clone, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Topology {
    host_id: String,
    two_rows: bool,
    slots: [String; 4],
    names: BTreeMap<String, String>,
    connected_ids: Vec<String>,
    active_id: String,
}

impl Topology {
    fn valid(&self, host: &str, local: &str) -> bool {
        let members: Vec<_> = self.slots.iter().filter(|id| !id.is_empty()).collect();
        self.host_id == host
            && self.slots.iter().any(|id| id == host)
            && self.slots.iter().any(|id| id == local)
            && members.iter().collect::<HashSet<_>>().len() == members.len()
            && self.names.len() == members.len()
            && self.connected_ids.len() <= members.len()
            && self
                .connected_ids
                .iter()
                .all(|id| self.names.contains_key(id))
            && self.names.contains_key(&self.active_id)
            && members
                .iter()
                .all(|id| self.names.get(*id).is_some_and(|name| name.len() <= 512))
    }
}

#[derive(Clone)]
struct Link {
    peer: Peer,
    auth: TransportAuth,
    client: reqwest::Client,
}

impl Link {
    fn new(sender: &str, trusted: super::TrustedPeer) -> Result<Self, ManagerError> {
        peer_origin(&trusted.peer)?;
        Ok(Self {
            auth: TransportAuth {
                sender: sender.to_owned(),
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
        })
    }

    async fn call(&self, operation: &str, payload: Value) -> Result<Value, ManagerError> {
        self.call_with_bytes(operation, payload, Vec::new()).await
    }

    async fn call_with_bytes(
        &self,
        operation: &str,
        payload: Value,
        bytes: Vec<u8>,
    ) -> Result<Value, ManagerError> {
        // 控制链路失联时要及时恢复本机输入。
        tokio::time::timeout(
            LEASE,
            secure_call(
                &self.client,
                &self.peer,
                &self.auth,
                operation,
                payload,
                bytes,
                None,
            ),
        )
        .await
        .map_err(|_| error("键鼠连接超时，控制已结束"))?
    }
}

struct Outbound {
    id: Uuid,
    capture: Arc<Capture>,
    links: BTreeMap<String, (Uuid, bool)>,
    departed: HashSet<String>,
    clipboard: broadcast::Sender<ClipboardDelivery>,
    clipboard_generation: u64,
}

struct Inbound {
    peer_id: String,
    id: Uuid,
    edge: Edge,
    clipboard: Option<ClipboardSync>,
    clipboard_images: bool,
    clipboard_membership: ClipboardMembership,
    sequence: u64,
    touched: Instant,
    active: bool,
    closing: bool,
    held: HeldInput,
    topology: Option<Topology>,
}

#[derive(Default)]
pub(super) struct Sessions {
    outbound: Option<Outbound>,
    inbound: Option<Inbound>,
    paused: bool,
    error: String,
}

impl Sessions {
    fn stop_outbound(&mut self) {
        if let Some(session) = self.outbound.take() {
            session.capture.cancel.cancel();
            if let Some(peer) = session.capture.target() {
                session.capture.return_from(&peer);
            }
        }
    }

    pub(super) fn stop(&mut self) {
        self.inbound = None;
        self.stop_outbound();
    }

    fn snapshot(&self) -> Value {
        let outbound = self.outbound.as_ref();
        let inbound = self.inbound.as_ref();
        let outbound_ready = outbound.is_some_and(|session| {
            session.capture.started() && session.links.values().any(|(_, ready)| *ready)
        });
        let outbound_active = outbound.is_some_and(|session| session.capture.active());
        let mode = if outbound_active {
            "controlling"
        } else if inbound.is_some_and(|session| session.active) {
            "receiving"
        } else if outbound_ready {
            "ready"
        } else if inbound.is_some() {
            "connected"
        } else if outbound.is_some() {
            "connecting"
        } else {
            "idle"
        };
        let outbound_peer_id = outbound.and_then(|session| session.capture.target());
        let inbound_peer_id = inbound.map(|session| session.peer_id.clone());
        let peer_id = outbound_peer_id
            .clone()
            .or_else(|| inbound_peer_id.clone());
        let edge = outbound
            .and_then(|session| session.capture.edge())
            .or_else(|| inbound.map(|session| session.edge.opposite()));
        let connected_peer_ids = outbound
            .map(|session| {
                session
                    .links
                    .iter()
                    .filter_map(|(peer, (_, ready))| ready.then_some(peer))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let departed_peer_ids = outbound
            .map(|session| session.departed.clone())
            .unwrap_or_default();
        json!({
            "mode": mode,
            "peerId": peer_id,
            "outboundPeerId": outbound_peer_id,
            "inboundPeerId": inbound_peer_id,
            "connectedPeerIds": connected_peer_ids,
            "departedPeerIds": departed_peer_ids,
            "hosting": outbound.is_some(),
            "sharing": outbound.is_some(),
            "receiving": inbound.is_some(),
            "edge": edge,
            "sharedLayout": inbound.and_then(|session| session.topology.clone()),
            "error": self.error
        })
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
    let _storage = if matches!(method.as_str(), "stop" | "start" | "save-layout" | "unpair") {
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
            let layout = runtime.native.config.input_layout.clone();
            let sessions = &runtime.native.input_share;
            let mut snapshot = sessions.snapshot();
            snapshot["supported"] = json!(true);
            snapshot["running"] = json!(online);
            snapshot["localName"] = json!(local);
            snapshot["localId"] = json!(runtime.native.config.id);
            snapshot["address"] = json!(address);
            snapshot["pairingRequests"] = native["pairingRequests"].clone();
            snapshot["pairingError"] = native["error"].clone();
            snapshot["automatic"] = json!(runtime.native.config.input_preference.as_ref()
                .filter(|pref| pref.role == InputRole::Source));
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
            if let Some(layout) = &mut config.input_layout {
                for slot in &mut layout.slots {
                    if *slot == peer_id {
                        slot.clear();
                    }
                }
            }
            if config.input_preference.as_ref().is_some_and(|pref| {
                pref.peer_id == peer_id
                    && (pref.role == InputRole::Receiver
                        || config.input_layout.is_none()
                        || config.peers.is_empty())
            }) {
                config.input_preference = None;
            }
            super::write_json(&registry.config_file(paths), &json!(config)).await?;
            runtime.native.config = config;
            runtime.native.nearby.remove(&peer_id);
            let sessions = &mut runtime.native.input_share;
            if sessions
                .inbound
                .as_ref()
                .is_some_and(|item| item.peer_id == peer_id)
            {
                sessions.inbound = None;
            }
            if let Some(source) = &mut sessions.outbound {
                source.links.remove(&peer_id);
                source.capture.return_from(&peer_id);
            }
            reconcile_source(&mut runtime, registry);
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
            reconcile_source(&mut runtime, registry);
            Ok(json!(true))
        }
        "reconnect" => {
            if let Some(source) = runtime.native.input_share.outbound.as_mut() {
                if source.departed.remove(&peer_id) {
                    reconcile_source(&mut runtime, registry);
                }
            }
            Ok(json!(true))
        }
        "stop" => {
            let mut config = runtime.native.config.clone();
            let sessions = &runtime.native.input_share;
            if sessions.inbound.as_ref().is_some_and(|session| session.closing) {
                return Ok(json!(true));
            }
            let leaving = sessions.inbound.as_ref().map(|session| {
                let link = runtime.native.authenticate(&session.peer_id)
                    .ok_or_else(|| error("对端的配对已失效"))
                    .and_then(|trusted| Link::new(&config.id, trusted));
                (session.id, link)
            });
            let target = sessions
                .inbound
                .as_ref()
                .map(|session| session.peer_id.as_str())
                .unwrap_or(&peer_id);
            let clear_preference = config.input_preference.as_ref().is_some_and(|pref| {
                sessions.outbound.is_some() || pref.peer_id == target
            });
            if clear_preference {
                config.input_preference = None;
                super::write_json(&registry.config_file(paths), &json!(config)).await?;
                runtime.native.config = config;
            }
            let sessions = &mut runtime.native.input_share;
            if let Some(inbound) = sessions.inbound.as_mut() {
                // 等对端确认退出，避免在途帧先报错并触发自动重连。
                inbound.closing = true;
                inbound.active = false;
                inbound.held.release();
                inbound.touched = Instant::now();
            }
            sessions.stop_outbound();
            if sessions.inbound.is_none() {
                sessions.stop();
            }
            sessions.paused = true;
            sessions.error.clear();
            drop(runtime);
            drop(_storage);
            if let Some((id, link)) = leaving {
                let result = match link {
                    Ok(link) => link.call("input-close", json!({"id":id})).await.map_err(|cause| {
                        error(&format!("本机已退出共享，对端未确认退出：{cause}"))
                    }),
                    Err(cause) => Err(cause),
                };
                let mut runtime = registry.inner.lock().await;
                let sessions = &mut runtime.native.input_share;
                if sessions.inbound.as_ref().is_some_and(|session| session.id == id) {
                    sessions.inbound = None;
                }
                result?;
            }
            Ok(json!(true))
        }
        "start" => {
            if runtime.handle.is_none() {
                return Err(error("请先启动设备快传服务"));
            }
            let sessions = &runtime.native.input_share;
            if sessions.outbound.is_some() {
                runtime.native.input_share.paused = false;
                runtime.native.input_share.error.clear();
                reconcile_source(&mut runtime, registry);
                return Ok(json!(true));
            }
            let (peer_id, edge) = if let Some(layout) = runtime.native.config.input_layout.as_ref() {
                layout
                    .slots
                    .iter()
                    .filter_map(|id| layout.edge_to(id).map(|edge| (id, edge)))
                    .find(|(id, _)| runtime.native.authenticate(id).is_some())
                    .map(|(id, edge)| (id.clone(), edge))
                    .ok_or_else(|| error("请先在设备布局中摆放已配对设备"))?
            } else {
                (peer_id, serde_json::from_value(payload["edge"].clone())?)
            };
            runtime
                .native
                .authenticate(&peer_id)
                .ok_or_else(|| error("请先在键鼠共享中配对这台设备"))?;
            let mut config = runtime.native.config.clone();
            config.input_preference = Some(InputPreference {
                peer_id,
                role: InputRole::Source,
                edge,
            });
            super::write_json(&registry.config_file(paths), &json!(config)).await?;
            runtime.native.config = config;
            let sessions = &mut runtime.native.input_share;
            sessions.paused = false;
            sessions.error.clear();
            reconcile_source(&mut runtime, registry);
            Ok(json!(true))
        }
        _ => Err(error("未知键鼠共享操作")),
    }
}

fn source_layout(runtime: &LanShareRuntime) -> Option<InputLayout> {
    let pref = runtime.native.config.input_preference.as_ref()?;
    (pref.role == InputRole::Source).then(|| {
        runtime
            .native
            .config
            .input_layout
            .clone()
            .unwrap_or_else(|| InputLayout::for_preference(pref))
    })
}

fn reconcile_source(runtime: &mut LanShareRuntime, registry: &LanShareServerRegistry) {
    let Some(layout) = source_layout(runtime) else {
        if runtime.native.input_share.outbound.is_some() {
            runtime.native.input_share.stop();
        }
        return;
    };
    let sessions = &runtime.native.input_share;
    if runtime.handle.is_none() || sessions.paused {
        return;
    }
    let members = layout.members();
    let peers: Vec<_> = layout
        .slots
        .iter()
        .filter(|id| members.contains(id.as_str()))
        .filter_map(|id| {
            let mut trusted = runtime.native.authenticate(id)?;
            if let Some(discovered) = runtime.native.nearby.get(id) {
                trusted.peer = discovered.clone();
            }
            let online = runtime.native.online(id);
            Some((trusted, online))
        })
        .collect();
    if sessions.outbound.is_none() {
        if !peers.iter().any(|(_, online)| *online) {
            return;
        }
        let id = Uuid::new_v4();
        let capture = Arc::new(Capture::default());
        runtime.native.input_share.outbound = Some(Outbound {
            id,
            capture: capture.clone(),
            links: BTreeMap::new(),
            departed: HashSet::new(),
            clipboard: broadcast::channel(16).0,
            clipboard_generation: 0,
        });
        let registry = registry.clone();
        tauri::async_runtime::spawn(async move {
            let started = windows::start_capture(capture.clone()).await;
            if started.is_ok() {
                capture.cancel.cancelled().await;
            }
            let mut runtime = registry.inner.lock().await;
            let sessions = &mut runtime.native.input_share;
            if sessions
                .outbound
                .as_ref()
                .is_some_and(|source| source.id == id)
            {
                sessions.stop();
                if capture.user_stopped() {
                    sessions.paused = true;
                    sessions.error = "自动连接已暂停，可在键鼠共享中恢复".into();
                } else if let Err(cause) = started {
                    sessions.error = cause.to_string();
                }
            }
        });
    }
    let source = runtime.native.input_share.outbound.as_mut().unwrap();
    source.links.retain(|peer, _| {
        let keep = peers.iter().any(|(trusted, _)| trusted.peer.id == *peer);
        if !keep {
            source.capture.return_from(peer);
        }
        keep
    });
    let available = std::iter::once("local")
        .chain(
            source
                .links
                .iter()
                .filter_map(|(peer, (_, ready))| ready.then_some(peer.as_str())),
        )
        .collect();
    source.capture.set_routes(layout.routes(available));
    let layout_routes = layout.routes(members);
    for (trusted, online) in peers {
        let peer = &trusted.peer.id;
        let Some(edge) = layout.edge_to(peer).or_else(|| {
            layout_routes
                .get(peer)?
                .first()
                .map(|(edge, _)| edge.opposite())
        }) else {
            continue;
        };
        if source.links.contains_key(peer) || source.departed.contains(peer) || !online {
            continue;
        }
        let result = begin_link(registry, source, &runtime.native.config.id, trusted, edge);
        if let Err(cause) = result {
            runtime.native.input_share.error = cause.to_string();
        }
    }
}

fn begin_link(
    registry: &LanShareServerRegistry,
    source: &mut Outbound,
    sender: &str,
    trusted: super::TrustedPeer,
    edge: Edge,
) -> Result<(), ManagerError> {
    let link = Link::new(sender, trusted)?;
    let id = Uuid::new_v4();
    source.links.insert(link.peer.id.clone(), (id, false));
    let capture = source.capture.clone();
    let clipboard = source.clipboard.clone();
    let generation = source.clipboard_generation;
    let group_id = source.id;
    let registry = registry.clone();
    tauri::async_runtime::spawn(async move {
        run_source(registry, link, group_id, id, edge, capture, clipboard, generation).await;
    });
    Ok(())
}

pub(super) async fn auto_connect(registry: &LanShareServerRegistry) {
    let mut runtime = registry.inner.lock().await;
    reconcile_source(&mut runtime, registry);
}

pub(super) async fn remote(
    registry: &LanShareServerRegistry,
    paths: &AppPaths,
    peer: &Peer,
    operation: &str,
    payload: Value,
    bytes: Bytes,
) -> Result<Value, ManagerError> {
    if operation != "input-frame" && !bytes.is_empty() {
        return Err(error("键鼠数据帧无效"));
    }
    let _storage = if matches!(operation, "input-open" | "input-close") {
        Some(registry.storage.lock().await)
    } else {
        None
    };
    let mut runtime = registry.inner.lock().await;
    // 键鼠共享以有效配对为准。请求解密后，配对仍可能被撤销。
    if runtime.handle.is_none() || runtime.native.authenticate(&peer.id).is_none() {
        return Err(error("设备配对已失效"));
    }
    if operation == "input-rejoin" {
        // 兼容旧版成员主动重新加入正在运行的共享。
        if let Some(source) = runtime.native.input_share.outbound.as_mut() {
            if source.departed.remove(&peer.id) {
                reconcile_source(&mut runtime, registry);
            }
        }
        return Ok(json!({}));
    }
    let id: Uuid = serde_json::from_value(payload["id"].clone())?;
    if operation == "input-close" {
        let closes_outbound = runtime
            .native
            .input_share
            .outbound
            .as_ref()
            .and_then(|source| source.links.get(&peer.id))
            .is_some_and(|(link_id, _)| *link_id == id);
        if closes_outbound {
            let source = runtime.native.input_share.outbound.as_mut().unwrap();
            if source.links.iter().any(|(peer_id, (_, ready))| peer_id != &peer.id && *ready) {
                source.links.remove(&peer.id);
                source.departed.insert(peer.id.clone());
                source.capture.return_from(&peer.id);
                reconcile_source(&mut runtime, registry);
            } else {
                // 最后一台成员主动退出时，同时关闭对端的自动连接。
                let mut config = runtime.native.config.clone();
                config.input_preference = None;
                super::write_json(&registry.config_file(paths), &json!(config)).await?;
                runtime.native.config = config;
                runtime.native.input_share.stop_outbound();
                runtime.native.input_share.error.clear();
            }
            return Ok(json!({}));
        }
    }
    let local_id = runtime.native.config.id.clone();
    if operation == "input-open" {
        let edge: Edge = serde_json::from_value(payload["edge"].clone())?;
        if runtime.native.input_share.inbound.is_some() {
            return Err(error("目标设备已连接另一台控制设备"));
        }
        // 当前客户端总是请求同步，握手字段允许旧版对端保留原选择。
        let clipboard = (payload["clipboard"] == true).then(ClipboardSync::new).flatten();
        let clipboard_images = clipboard.is_some() && payload["clipboardImages"] == true;
        let clipboard_enabled = clipboard.is_some();
        let has_reverse_link = runtime
            .native
            .input_share
            .outbound
            .as_ref()
            .is_some_and(|source| source.links.contains_key(&peer.id));
        let reverse_edge = edge.opposite();
        let should_start_reverse = !has_reverse_link;
        if should_start_reverse {
            let mut discovered = peer.clone();
            discovered.last_seen_at = super::now_millis();
            runtime
                .native
                .nearby
                .insert(peer.id.clone(), discovered);
            let mut config = runtime.native.config.clone();
            config.input_preference = Some(InputPreference {
                peer_id: peer.id.clone(),
                role: InputRole::Source,
                edge: reverse_edge,
            });
            super::write_json(&registry.config_file(paths), &json!(config)).await?;
            runtime.native.config = config;
        }
        let mut clipboard_membership = ClipboardMembership::default();
        clipboard_membership.observe(payload["clipboardGeneration"].as_u64(), Instant::now());
        let sessions = &mut runtime.native.input_share;
        sessions.inbound = Some(Inbound {
            peer_id: peer.id.clone(),
            id,
            edge,
            clipboard,
            clipboard_images,
            clipboard_membership,
            sequence: 0,
            touched: Instant::now(),
            active: false,
            closing: false,
            held: HeldInput::default(),
            topology: None,
        });
        sessions.error.clear();
        sessions.paused = false;
        let registry = registry.clone();
        if should_start_reverse {
            reconcile_source(&mut runtime, &registry);
        }
        tauri::async_runtime::spawn(async move { watch_receiver(registry, id).await });
        return Ok(json!({"clipboard":clipboard_enabled,"clipboardImages":clipboard_images}));
    }

    let sessions = &mut runtime.native.input_share;
    let reverse_capture = sessions
        .outbound
        .as_ref()
        .map(|source| source.capture.clone());
    let inbound = sessions
        .inbound
        .as_mut()
        .filter(|session| session.id == id && session.peer_id == peer.id)
        .ok_or_else(|| error("目标设备已结束键鼠连接"))?;
    if inbound.touched.elapsed() >= LEASE {
        sessions.inbound = None;
        return Err(error("键鼠连接已过期"));
    }
    match operation {
        "input-close" => {
            sessions.inbound = None;
            Ok(json!({}))
        }
        "input-frame" => {
            if inbound.closing {
                return Ok(json!({}));
            }
            let frame: Frame = serde_json::from_value(payload)?;
            if inbound.sequence.checked_add(1) != Some(frame.sequence)
                || frame
                    .exit_edges
                    .as_ref()
                    .is_some_and(|exits| exits.len() > DIRECTIONS.len())
                || frame
                    .topology
                    .as_ref()
                    .is_some_and(|topology| !topology.valid(&peer.id, &local_id))
                || frame.events.len() > MAX_EVENTS
                || frame.events.iter().any(|event| !event.valid())
                || frame.clipboard.as_ref().is_some_and(|text| {
                    inbound.clipboard.is_none() || !ClipboardItem::valid_text(text)
                })
                || frame.clipboard_image != !bytes.is_empty()
                || (frame.clipboard_image && (!inbound.clipboard_images
                    || frame.clipboard.is_some() || !ClipboardItem::valid_png(&bytes)))
            {
                return Err(error("键鼠数据帧无效"));
            }
            inbound.sequence = frame.sequence;
            inbound.touched = Instant::now();
            if let Some(topology) = frame.topology {
                inbound.topology = Some(topology);
            }
            if !inbound.active {
                if let Some(edge) = frame.edge {
                    inbound.edge = edge;
                }
            }
            let incoming = if frame.clipboard_image {
                Some(ClipboardItem::Png(bytes.to_vec()))
            } else {
                frame.clipboard.filter(|text| !text.is_empty()).map(ClipboardItem::Text)
            };
            inbound.clipboard_membership.observe(frame.clipboard_generation, Instant::now());
            let clipboard = inbound
                .clipboard
                .as_mut()
                .and_then(|clipboard| {
                    clipboard.exchange(
                        incoming,
                        inbound.clipboard_images,
                        frame.clipboard_active != Some(false),
                    )
                });
            let mut exit = None;
            for event in frame.events {
                if let Input::Enter { offset, edge } = event {
                    if let Some(edge) = edge {
                        inbound.edge = edge;
                    }
                    if let Some(capture) = reverse_capture.as_ref() {
                        capture.return_from(&peer.id);
                    }
                    inbound.held.release();
                    windows::place_cursor(inbound.edge.opposite(), offset)
                        .ok_or_else(|| error("无法移动目标设备光标"))?;
                    inbound.active = true;
                } else if inbound.active {
                    let default_exit = [inbound.edge.opposite()];
                    let exits = frame
                        .exit_edges
                        .as_deref()
                        .filter(|exits| !exits.is_empty())
                        .unwrap_or(&default_exit);
                    if let Some(crossing) = inbound.held.apply(event, exits)? {
                        inbound.held.release();
                        inbound.active = false;
                        exit = Some(crossing);
                        break;
                    }
                }
            }
            let mut response = json!({
                "returnOffset":exit.map(|(_, offset)| offset),
                "exitEdge":exit.map(|(edge, _)| edge),
                "clipboard":null
            });
            if let Some(event) = clipboard {
                match event.item.as_ref() {
                    ClipboardItem::Text(text) => response["clipboard"] = json!(text),
                    ClipboardItem::Png(bytes) => response["clipboardPng"] = json!(STANDARD.encode(bytes)),
                }
                // 按复制发生时已知的连接范围分发，即使事件在队列里等过一轮。
                if let Some(generation) = inbound.clipboard_membership.at(event.captured_at) {
                    response["clipboardGeneration"] = json!(generation);
                }
            }
            Ok(response)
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
    group_id: Uuid,
    id: Uuid,
    mut entry: Edge,
    capture: Arc<Capture>,
    deliveries: broadcast::Sender<ClipboardDelivery>,
    initial_generation: u64,
) {
    let mut opened = false;
    let result = async {
        let handshake = futures_util::select! {
            _ = capture.cancel.cancelled().fuse() => return Ok(()),
            result = link.call("input-open", json!({
                "id":id,"edge":entry,"clipboard":true,"clipboardImages":true,
                "clipboardGeneration":initial_generation
            })).fuse() => result?,
        };
        opened = true;
        let mut clipboard = (handshake["clipboard"] == true)
            .then(ClipboardSync::new)
            .flatten();
        let clipboard_images = clipboard.is_some() && handshake["clipboardImages"] == true;
        let (mut relay, joined) = {
            let mut runtime = registry.inner.lock().await;
            let sessions = &mut runtime.native.input_share;
            let Some(source) = sessions
                .outbound
                .as_mut()
                .filter(|source| source.id == group_id)
            else {
                return Ok(());
            };
            let Some((_, ready)) = source.links.get_mut(&link.peer.id)
                .filter(|(link_id, _)| *link_id == id)
            else {
                return Ok(());
            };
            *ready = true;
            source.clipboard_generation += 1;
            let joined = source.clipboard_generation;
            // 链路就绪时订阅后续复制事件，连接成功之前的事件不会进入本链路。
            let relay = deliveries.subscribe();
            sessions.error.clear();
            reconcile_source(&mut runtime, &registry);
            (relay, joined)
        };
        let mut timer = tokio::time::interval(Duration::from_millis(20));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut sent = Instant::now();
        let mut sequence = 0u64;
        let mut sent_generation = None;
        let mut sent_topology = None;
        let mut motion_at = tokio::time::Instant::now();
        let mut events = Vec::with_capacity(MAX_EVENTS);
        loop {
            futures_util::select! {
                _ = capture.cancel.cancelled().fuse() => return Ok(()),
                _ = capture.wait_for_events(&link.peer.id, motion_at).fuse() => {},
                _ = timer.tick().fuse() => {}
            }
            let (topology, joined_through) = {
                let runtime = registry.inner.lock().await;
                if runtime.native.authenticate(&link.peer.id).is_none() {
                    return Err(error("设备配对已失效"));
                }
                let Some(source) = runtime
                    .native
                    .input_share
                    .outbound
                    .as_ref()
                    .filter(|source| {
                        source.id == group_id
                            && source
                                .links
                                .get(&link.peer.id)
                                .is_some_and(|(link_id, _)| *link_id == id)
                    })
                else {
                    return Ok(());
                };
                let topology = source_layout(&runtime).map(|layout| {
                    let config = &runtime.native.config;
                    let mut names = BTreeMap::new();
                    let slots = layout.slots.map(|slot| {
                        if slot == "local" {
                            names.insert(config.id.clone(), config.name.clone());
                            config.id.clone()
                        } else if let Some(peer) = runtime.native.authenticate(&slot) {
                            names.insert(slot.clone(), peer.peer.name);
                            slot
                        } else {
                            String::new()
                        }
                    });
                    let connected_ids = std::iter::once(config.id.clone())
                        .chain(source.links.iter().filter_map(|(id, (_, ready))| {
                            (*ready && names.contains_key(id)).then(|| id.clone())
                        }))
                        .collect();
                    let active_id = capture
                        .target()
                        .filter(|id| names.contains_key(id))
                        .unwrap_or_else(|| config.id.clone());
                    Topology {
                        host_id: config.id.clone(),
                        two_rows: layout.two_rows,
                        slots,
                        names,
                        connected_ids,
                        active_id,
                    }
                });
                (topology, source.clipboard_generation)
            };
            events.clear();
            capture.drain_for(&link.peer.id, &mut events, MAX_EVENTS, motion_at);
            if let Some(edge) = events.iter().find_map(|event| match event {
                Input::Enter { edge, .. } => *edge,
                _ => None,
            }) {
                entry = edge;
            }
            if events
                .iter()
                .any(|event| matches!(event, Input::Enter { .. }))
            {
                let mut runtime = registry.inner.lock().await;
                if let Some(inbound) = runtime
                    .native
                    .input_share
                    .inbound
                    .as_mut()
                    .filter(|inbound| inbound.peer_id == link.peer.id)
                {
                    inbound.held.release();
                    inbound.active = false;
                }
            }
            let copied = clipboard.as_mut().and_then(|clipboard| {
                clipboard
                    .exchange(None, clipboard_images, true)
                    .map(|event| event.item)
                    .or_else(|| next_delivery(&mut relay, &link.peer.id, clipboard_images, joined))
            });
            let heartbeat = if clipboard.is_some() { 150 } else { 500 };
            if events.is_empty()
                && copied.is_none()
                && sent_generation == Some(joined_through)
                && sent.elapsed() < Duration::from_millis(heartbeat)
            {
                continue;
            }
            let (text, image) = match copied.as_deref() {
                Some(ClipboardItem::Text(text)) => (Some(text), Vec::new()),
                Some(ClipboardItem::Png(bytes)) => (None, bytes.clone()),
                None => (None, Vec::new()),
            };
            sequence += 1;
            let topology_update = if topology != sent_topology {
                topology.as_ref()
            } else {
                None
            };
            // 只给纯位移帧留出合并窗口，按键、点击、滚轮和跨屏立即发送。
            if events.iter().any(|event| matches!(event, Input::Move { .. })) {
                motion_at = tokio::time::Instant::now() + MOTION_INTERVAL;
            }
            let response = futures_util::select! {
                _ = capture.cancel.cancelled().fuse() => return Ok(()),
                result = link.call_with_bytes("input-frame", json!({
                    "id":id,"sequence":sequence,"events":events,"clipboard":text,"clipboardImage":!image.is_empty(),
                    "edge":entry,"exitEdges":capture.exits(&link.peer.id),
                    "topology":topology_update,"clipboardGeneration":joined_through
                }), image).fuse() => result?,
            };
            sent = Instant::now();
            sent_generation = Some(joined_through);
            sent_topology = topology;
            if let Some(clipboard) = clipboard.as_mut() {
                if let Some(item) = ClipboardItem::from_response(&response, clipboard_images) {
                    let item = Arc::new(item);
                    clipboard.apply(item.clone());
                    let _ = deliveries.send(ClipboardDelivery {
                        from: link.peer.id.clone(),
                        item,
                        // 刚加入的设备不接收加入前已经在途的帧。
                        joined_through: response["clipboardGeneration"]
                            .as_u64()
                            .unwrap_or(joined_through)
                            .min(joined_through),
                    });
                }
            }
            if let Some(offset) = response["returnOffset"]
                .as_u64()
                .filter(|value| *value <= 10_000)
            {
                let exit = serde_json::from_value(response["exitEdge"].clone())
                    .unwrap_or(entry.opposite());
                capture.redirect(&link.peer.id, exit, offset as u16);
            }
        }
    }
    .await;
    capture.return_from(&link.peer.id);
    let message = result
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default();
    {
        let mut runtime = registry.inner.lock().await;
        let layout = source_layout(&runtime);
        let sessions = &mut runtime.native.input_share;
        if let Some(source) = sessions.outbound.as_mut().filter(|source| {
            source.id == group_id
                && source
                    .links
                    .get(&link.peer.id)
                    .is_some_and(|(link_id, _)| *link_id == id)
        }) {
            source.links.remove(&link.peer.id);
            if let Some(layout) = layout {
                let ready = std::iter::once("local")
                    .chain(
                        source
                            .links
                            .iter()
                            .filter_map(|(peer, (_, ready))| ready.then_some(peer.as_str())),
                    )
                    .collect();
                capture.set_routes(layout.routes(ready));
            } else {
                capture.set_routes(Routes::new());
            }
            if !message.is_empty() {
                sessions.error = message;
            }
        }
    }
    if opened {
        let _ = link.call("input-close", json!({"id":id})).await;
    }
}
