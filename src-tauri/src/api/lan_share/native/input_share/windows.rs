use super::{error, ClipboardItem, Edge, Input, ManagerError, Routes, MAX_CLIPBOARD_IMAGE};
use crate::api::screenshot::windows::{clipboard_bitmap, clipboard_dib};
use futures_util::FutureExt;
use std::{
    cell::RefCell,
    collections::{HashSet, VecDeque},
    io::Cursor,
    mem::size_of,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::Instant,
};
use tokio::sync::{broadcast, oneshot, Notify};
use tokio::time::{sleep_until, Instant as TokioInstant};
use tokio_util::sync::CancellationToken;
use windows_sys::Win32::{
    Foundation::{GlobalFree, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    System::{
        DataExchange::{
            AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
            GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
            RegisterClipboardFormatW, RemoveClipboardFormatListener, SetClipboardData,
        },
        LibraryLoader::GetModuleHandleW,
        Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
    },
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const EDGE_INSET: i32 = 24;
const CLIPBOARD_TEXT: u32 = 13;
const CLIPBOARD_DIB_V5: u32 = 17;
const SHARED_KEY_TAG: usize = 0x4149_4d4b;

#[derive(Clone, Copy)]
struct Desktop {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

impl Desktop {
    fn read() -> Self {
        unsafe {
            Self {
                left: GetSystemMetrics(SM_XVIRTUALSCREEN),
                top: GetSystemMetrics(SM_YVIRTUALSCREEN),
                width: GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
                height: GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
            }
        }
    }

    fn clamp(self, point: POINT) -> POINT {
        POINT {
            x: point.x.clamp(self.left, self.left + self.width - 1),
            y: point.y.clamp(self.top, self.top + self.height - 1),
        }
    }

    fn crossing(self, edge: Edge, point: POINT, dx: i32, dy: i32) -> bool {
        match edge {
            Edge::Left => dx < 0 && point.x <= self.left + 1,
            Edge::Right => dx > 0 && point.x >= self.left + self.width - 2,
            Edge::Top => dy < 0 && point.y <= self.top + 1,
            Edge::Bottom => dy > 0 && point.y >= self.top + self.height - 2,
        }
    }

    fn leaving(self, edge: Edge, current: POINT, next: POINT, dx: i32, dy: i32) -> bool {
        // 让光标先到达底边，给任务栏（包括自动隐藏的任务栏）留出交互机会。
        if edge == Edge::Bottom
            && (current.y < self.top + self.height - 1 || dy <= dx.saturating_abs())
        {
            return false;
        }
        self.crossing(edge, next, dx, dy)
    }

    fn offset(self, edge: Edge, point: POINT) -> u16 {
        let (position, length) = match edge {
            Edge::Left | Edge::Right => (point.y - self.top, self.height),
            Edge::Top | Edge::Bottom => (point.x - self.left, self.width),
        };
        (10_000 * position.clamp(0, length - 1) / (length - 1).max(1)) as u16
    }

    fn entry(self, edge: Edge, offset: u16) -> POINT {
        let offset = i32::from(offset);
        let x = self.left + (self.width - 1) * offset / 10_000;
        let y = self.top + (self.height - 1) * offset / 10_000;
        self.clamp(match edge {
            Edge::Left => POINT {
                x: self.left + EDGE_INSET,
                y,
            },
            Edge::Right => POINT {
                x: self.left + self.width - EDGE_INSET - 1,
                y,
            },
            Edge::Top => POINT {
                x,
                y: self.top + EDGE_INSET,
            },
            Edge::Bottom => POINT {
                x,
                y: self.top + self.height - EDGE_INSET - 1,
            },
        })
    }
}

fn cursor() -> Option<POINT> {
    let mut point = POINT::default();
    (unsafe { GetCursorPos(&mut point) } != 0).then_some(point)
}

pub(super) fn place_cursor(edge: Edge, offset: u16) -> Option<()> {
    let point = Desktop::read().entry(edge, offset);
    (unsafe { SetCursorPos(point.x, point.y) } != 0).then_some(())
}

fn screen_center(bounds: RECT) -> POINT {
    POINT {
        x: bounds.left + (bounds.right - bounds.left) / 2,
        y: bounds.top + (bounds.bottom - bounds.top) / 2,
    }
}

fn center_cursor(current: POINT) {
    unsafe {
        let monitor = MonitorFromPoint(current, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let bounds = if !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0 {
            info.rcMonitor
        } else {
            RECT {
                left: 0,
                top: 0,
                right: GetSystemMetrics(SM_CXSCREEN).max(1),
                bottom: GetSystemMetrics(SM_CYSCREEN).max(1),
            }
        };
        let center = screen_center(bounds);
        SetCursorPos(center.x, center.y);
    }
}

#[derive(Default)]
pub(super) struct Capture {
    pub(super) cancel: CancellationToken,
    started: AtomicBool,
    user_stopped: AtomicBool,
    routes: Mutex<Routes>,
    away: Mutex<Option<(Edge, u16, String)>>,
    events: Mutex<VecDeque<Input>>,
    events_ready: Notify,
}

impl Capture {
    pub(super) fn edge(&self) -> Option<Edge> {
        self.away.lock().unwrap().as_ref().map(|(edge, _, _)| *edge)
    }

    pub(super) fn set_routes(&self, routes: Routes) {
        *self.routes.lock().unwrap() = routes;
    }

    pub(super) fn target(&self) -> Option<String> {
        self.away
            .lock()
            .unwrap()
            .as_ref()
            .map(|(_, _, peer)| peer.clone())
    }

    pub(super) fn exits(&self, peer: &str) -> Vec<Edge> {
        self.routes
            .lock()
            .unwrap()
            .get(peer)
            .into_iter()
            .flatten()
            .map(|(edge, _)| *edge)
            .collect()
    }

    pub(super) fn started(&self) -> bool {
        self.started.load(Ordering::Relaxed)
    }

    pub(super) fn user_stopped(&self) -> bool {
        self.user_stopped.load(Ordering::Relaxed)
    }

    pub(super) fn active(&self) -> bool {
        self.away.lock().unwrap().is_some()
    }

    pub(super) fn return_from(&self, peer: &str) {
        let mut away = self.away.lock().unwrap();
        if away.as_ref().is_some_and(|(_, _, target)| target == peer) {
            let (edge, offset, _) = away.take().unwrap();
            self.events.lock().unwrap().clear();
            drop(away);
            place_cursor(edge, offset);
        }
    }

    pub(super) fn redirect(&self, peer: &str, exit: Edge, offset: u16) {
        let mut away = self.away.lock().unwrap();
        let Some((home_edge, home_offset, current)) = away.as_mut() else {
            return;
        };
        if current != peer {
            return;
        }
        let next = self
            .routes
            .lock()
            .unwrap()
            .get(peer)
            .into_iter()
            .flatten()
            .find(|(edge, _)| *edge == exit)
            .map(|(_, next)| next.clone());
        let mut events = self.events.lock().unwrap();
        events.clear();
        if let Some(next) = next.as_ref().filter(|next| next.as_str() != "local") {
            *current = next.clone();
            events.push_back(Input::Enter {
                offset,
                edge: Some(exit),
            });
            drop(events);
            drop(away);
            self.events_ready.notify_waiters();
        } else {
            let (edge, position) = if next.is_some() {
                (exit.opposite(), offset)
            } else {
                (*home_edge, *home_offset)
            };
            *away = None;
            drop(events);
            drop(away);
            place_cursor(edge, position);
        }
    }

    fn enter(&self, edge: Edge, offset: u16, target: String) -> bool {
        let mut away = self.away.lock().unwrap();
        if away.is_some()
            || !self.push(Input::Enter {
                offset,
                edge: Some(edge),
            })
        {
            return false;
        }
        *away = Some((edge, offset, target));
        true
    }

    pub(super) fn drain_for(
        &self,
        peer: &str,
        events: &mut Vec<Input>,
        limit: usize,
        motion_at: TokioInstant,
    ) {
        let away = self.away.lock().unwrap();
        if away.as_ref().is_some_and(|(_, _, target)| target == peer) {
            let mut pending = self.events.lock().unwrap();
            if !Self::only_motion(&pending) || TokioInstant::now() >= motion_at {
                let count = pending.len().min(limit);
                events.extend(pending.drain(..count));
            }
        }
    }

    pub(super) async fn wait_for_events(&self, peer: &str, motion_at: TokioInstant) {
        loop {
            // 先创建通知，再检查队列，避免事件刚好在检查和等待之间入队。
            let ready = self.events_ready.notified();
            let motion_waiting = {
                let away = self.away.lock().unwrap();
                if away.as_ref().is_some_and(|(_, _, target)| target == peer) {
                    let pending = self.events.lock().unwrap();
                    let motion_waiting =
                        Self::only_motion(&pending) && TokioInstant::now() < motion_at;
                    if !pending.is_empty() && !motion_waiting {
                        return;
                    }
                    motion_waiting
                } else {
                    false
                }
            };
            if motion_waiting {
                futures_util::select! {
                    _ = ready.fuse() => {},
                    _ = sleep_until(motion_at).fuse() => {},
                }
            } else {
                ready.await;
            }
        }
    }

    fn only_motion(pending: &VecDeque<Input>) -> bool {
        // 相邻的位移已经合并，因此队列里最多只有一个纯位移事件。
        pending.len() == 1 && matches!(pending.front(), Some(Input::Move { .. }))
    }

    fn push_active(&self, input: Input) -> bool {
        let away = self.away.lock().unwrap();
        away.is_some() && self.push(input)
    }

    fn push(&self, input: Input) -> bool {
        let mut events = self.events.lock().unwrap();
        // 合并相邻的高频位移，保留按键与点击前后的事件顺序。
        if let (Some(Input::Move { dx, dy }), Input::Move { dx: x, dy: y }) =
            (events.back_mut(), input)
        {
            *dx = (*dx + x).clamp(-32767, 32767);
            *dy = (*dy + y).clamp(-32767, 32767);
            return true;
        }
        if events.len() >= super::MAX_EVENTS * 2 {
            self.cancel.cancel();
            return false;
        }
        let wake = events.is_empty() || !matches!(input, Input::Move { .. });
        events.push_back(input);
        drop(events);
        if wake {
            self.events_ready.notify_waiters();
        }
        true
    }
}

struct Hooks {
    capture: Arc<Capture>,
    // 被转发的实体按键在返回本机后放行时，只吞掉之前未投递给本机的抬起事件。
    intercepted_keys: HashSet<(u16, bool)>,
    intercepted_buttons: HashSet<u8>,
}

thread_local! {
    static HOOKS: RefCell<Option<Hooks>> = const { RefCell::new(None) };
}

impl Hooks {
    fn key(&mut self, input: &KBDLLHOOKSTRUCT) -> bool {
        // 本端回放的事件不能再次转发，人工操作产生的普通重映射键仍可共享。
        if input.flags & LLKHF_LOWER_IL_INJECTED != 0
            || (input.flags & LLKHF_INJECTED != 0 && input.dwExtraInfo == SHARED_KEY_TAG)
            || input.vkCode == u32::from(VK_PACKET)
        {
            return false;
        }
        let down = input.flags & LLKHF_UP == 0;
        if down && input.vkCode == u32::from(VK_ESCAPE) {
            let control = self.intercepted_keys.iter().any(|(scan, _)| *scan == 0x1d)
                || key_down(VK_CONTROL);
            let alt = self.intercepted_keys.iter().any(|(scan, _)| *scan == 0x38)
                || input.flags & LLKHF_ALTDOWN != 0
                || key_down(VK_MENU);
            if control && alt {
                self.capture.user_stopped.store(true, Ordering::Relaxed);
                self.capture.cancel.cancel();
                return true;
            }
        }
        let scan_missing = input.scanCode == 0;
        let scan = if scan_missing {
            unsafe { MapVirtualKeyW(input.vkCode, MAPVK_VK_TO_VSC_EX) }
        } else {
            input.scanCode
        };
        // 保留 E0 扩展键，现有协议的扩展标记只能表示 E0。
        let prefix = scan >> 8;
        if !matches!(prefix, 0 | 0xe0) || scan & 0xff == 0 {
            return false;
        }
        // Windows 映射方向键和导航键时可能省略 E0，不能把它们回放成数字小键盘。
        let extended = input.flags & LLKHF_EXTENDED != 0
            || prefix == 0xe0
            || (scan_missing
                && matches!(
                    input.vkCode as u16,
                    VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT
                        | VK_INSERT | VK_DELETE
                ));
        let scan = (scan & 0xff) as u16;
        let held = (scan, extended);
        if !self.capture.push_active(Input::Key {
            scan,
            extended,
            down,
        }) {
            return !down && self.intercepted_keys.remove(&held);
        }
        if down {
            self.intercepted_keys.insert(held);
        } else {
            self.intercepted_keys.remove(&held);
        }
        true
    }

    fn mouse(&mut self, message: u32, input: &MSLLHOOKSTRUCT) -> bool {
        if message == WM_MOUSEMOVE {
            let Some(current) = cursor() else {
                return false;
            };
            let dx = input.pt.x - current.x;
            let dy = input.pt.y - current.y;
            if self.capture.active() {
                return (dx == 0 && dy == 0)
                    || self.capture.push_active(Input::Move {
                        dx: dx.clamp(-32767, 32767),
                        dy: dy.clamp(-32767, 32767),
                    });
            }
            let desktop = Desktop::read();
            let target = self
                .capture
                .routes
                .lock()
                .unwrap()
                .get("local")
                .into_iter()
                .flatten()
                .find(|(edge, _)| desktop.crossing(*edge, input.pt, dx, dy))
                .cloned();
            if let Some((edge, target)) = target.filter(|_| {
                ![
                    VK_CONTROL,
                    VK_MENU,
                    VK_SHIFT,
                    VK_LWIN,
                    VK_RWIN,
                    VK_LBUTTON,
                    VK_RBUTTON,
                    VK_MBUTTON,
                    VK_XBUTTON1,
                    VK_XBUTTON2,
                ]
                .into_iter()
                .any(key_down)
            }) {
                let offset = desktop.offset(edge, input.pt);
                if !self.capture.enter(edge, offset, target) {
                    return false;
                }
                center_cursor(current);
                return true;
            }
            return false;
        }
        let upper = (input.mouseData >> 16) as u16;
        let event = match message {
            WM_LBUTTONDOWN | WM_LBUTTONUP => Some((1, message == WM_LBUTTONDOWN)),
            WM_RBUTTONDOWN | WM_RBUTTONUP => Some((2, message == WM_RBUTTONDOWN)),
            WM_MBUTTONDOWN | WM_MBUTTONUP => Some((3, message == WM_MBUTTONDOWN)),
            WM_XBUTTONDOWN | WM_XBUTTONUP => {
                Some((if upper == 1 { 4 } else { 5 }, message == WM_XBUTTONDOWN))
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                return self.capture.push_active(Input::Wheel {
                    delta: upper as i16,
                    horizontal: message == WM_MOUSEHWHEEL,
                });
            }
            _ => None,
        };
        let Some((button, down)) = event else {
            return false;
        };
        if !self.capture.push_active(Input::Button { button, down }) {
            return !down && self.intercepted_buttons.remove(&button);
        }
        if down {
            self.intercepted_buttons.insert(button);
        } else {
            self.intercepted_buttons.remove(&button);
        }
        true
    }
}

fn key_down(key: u16) -> bool {
    (unsafe { GetAsyncKeyState(i32::from(key)) }) < 0
}

unsafe extern "system" fn mouse_hook(code: i32, message: WPARAM, value: LPARAM) -> LRESULT {
    if code >= 0 {
        let input = unsafe { &*(value as *const MSLLHOOKSTRUCT) };
        if input.flags & LLMHF_INJECTED == 0
            && HOOKS.with(|slot| {
                slot.try_borrow_mut()
                    .ok()
                    .and_then(|mut slot| {
                        slot.as_mut()
                            .filter(|hooks| !hooks.capture.cancel.is_cancelled())
                            .map(|hooks| hooks.mouse(message as u32, input))
                    })
                    .unwrap_or(false)
            })
        {
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, message, value) }
}

unsafe extern "system" fn keyboard_hook(code: i32, message: WPARAM, value: LPARAM) -> LRESULT {
    if code >= 0 {
        let input = unsafe { &*(value as *const KBDLLHOOKSTRUCT) };
        if HOOKS.with(|slot| {
            slot.try_borrow_mut()
                .ok()
                .and_then(|mut slot| {
                    slot.as_mut()
                        .filter(|hooks| !hooks.capture.cancel.is_cancelled())
                        .map(|hooks| hooks.key(input))
                })
                .unwrap_or(false)
        }) {
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, message, value) }
}

pub(super) async fn start_capture(capture: Arc<Capture>) -> Result<(), ManagerError> {
    let (ready, result) = oneshot::channel();
    std::thread::Builder::new()
        .name("keyboard-mouse-share".into())
        .spawn(move || unsafe {
            let instance = GetModuleHandleW(null());
            let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), instance, 0);
            let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), instance, 0);
            if !mouse.is_null() && !keyboard.is_null() {
                HOOKS.with(|slot| {
                    *slot.borrow_mut() = Some(Hooks {
                        capture: capture.clone(),
                        intercepted_keys: HashSet::new(),
                        intercepted_buttons: HashSet::new(),
                    })
                });
                capture.started.store(true, Ordering::Relaxed);
                let _ = ready.send(Ok(()));
                let mut message = MSG::default();
                while !capture.cancel.is_cancelled() {
                    MsgWaitForMultipleObjects(0, null(), 0, 20, QS_ALLINPUT);
                    while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        if message.message == WM_QUIT {
                            capture.cancel.cancel();
                            break;
                        }
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
            } else {
                let _ = ready.send(Err(error("无法启用 Windows 键鼠捕获")));
            }
            if !mouse.is_null() {
                UnhookWindowsHookEx(mouse);
            }
            if !keyboard.is_null() {
                UnhookWindowsHookEx(keyboard);
            }
        })?;
    result
        .await
        .map_err(|_| error("无法启动 Windows 键鼠捕获"))?
}

fn send(input: INPUT) -> Result<(), ManagerError> {
    if unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) } == 1 {
        Ok(())
    } else {
        Err(error("Windows 拒绝了目标窗口的键鼠输入"))
    }
}

fn keyboard(scan: u16, extended: bool, down: bool) -> Result<(), ManagerError> {
    let mut flags = KEYEVENTF_SCANCODE;
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    send(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wScan: scan,
                dwFlags: flags,
                dwExtraInfo: SHARED_KEY_TAG,
                ..Default::default()
            },
        },
    })
    .map_err(|_| error("Windows 拒绝了目标窗口的键盘输入，请检查目标窗口权限"))
}

fn mouse(flags: u32, data: u32) -> Result<(), ManagerError> {
    send(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                mouseData: data,
                ..Default::default()
            },
        },
    })
}

fn button_event(button: u8, down: bool) -> Result<(), ManagerError> {
    let (pressed, released, data) = match button {
        1 => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        2 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        3 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        4 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
        5 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
        _ => return Err(error("鼠标按键无效")),
    };
    mouse(if down { pressed } else { released }, data)
}

#[derive(Default)]
pub(super) struct HeldInput {
    buttons: HashSet<u8>,
    keys: HashSet<(u16, bool)>,
}

impl HeldInput {
    pub(super) fn apply(
        &mut self,
        input: Input,
        exits: &[Edge],
    ) -> Result<Option<(Edge, u16)>, ManagerError> {
        match input {
            Input::Enter { .. } => {}
            Input::Move { dx, dy } => {
                let current = cursor().ok_or_else(|| error("无法读取目标设备光标"))?;
                let desktop = Desktop::read();
                let next = desktop.clamp(POINT {
                    x: current.x + dx,
                    y: current.y + dy,
                });
                if self.buttons.is_empty() && self.keys.is_empty() {
                    if let Some(&edge) = exits
                        .iter()
                        .find(|&&edge| desktop.leaving(edge, current, next, dx, dy))
                    {
                        let offset = desktop.offset(edge, next);
                        center_cursor(current);
                        return Ok(Some((edge, offset)));
                    }
                }
                if unsafe { SetCursorPos(next.x, next.y) } == 0 {
                    return Err(error("无法移动目标设备光标"));
                }
            }
            Input::Button { button, down } => {
                if down {
                    button_event(button, true)?;
                    self.buttons.insert(button);
                } else if self.buttons.contains(&button) {
                    button_event(button, false)?;
                    self.buttons.remove(&button);
                }
            }
            Input::Key {
                scan,
                extended,
                down,
            } => {
                if down {
                    keyboard(scan, extended, true)?;
                    self.keys.insert((scan, extended));
                } else if self.keys.contains(&(scan, extended)) {
                    keyboard(scan, extended, false)?;
                    self.keys.remove(&(scan, extended));
                }
            }
            Input::Wheel { delta, horizontal } => {
                mouse(
                    if horizontal {
                        MOUSEEVENTF_HWHEEL
                    } else {
                        MOUSEEVENTF_WHEEL
                    },
                    i32::from(delta) as u32,
                )?;
            }
        }
        Ok(None)
    }

    pub(super) fn release(&mut self) {
        for (scan, extended) in self.keys.drain() {
            let _ = keyboard(scan, extended, false);
        }
        for button in self.buttons.drain() {
            let _ = button_event(button, false);
        }
    }
}

impl Drop for HeldInput {
    fn drop(&mut self) {
        self.release();
    }
}

struct Clipboard(HWND);

impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
            if !self.0.is_null() {
                DestroyWindow(self.0);
            }
        }
    }
}

pub(super) struct ClipboardSync {
    events: broadcast::Receiver<ClipboardEvent>,
    baseline: u32,
    active: bool,
    pending: Option<ClipboardUpdate>,
}

#[derive(Clone)]
pub(super) struct ClipboardEvent {
    sequence: u32,
    pub(super) captured_at: Instant,
    pub(super) item: Arc<ClipboardItem>,
}

struct ClipboardUpdate {
    item: Arc<ClipboardItem>,
    dib: Option<Vec<u8>>,
    sequence: u32,
}

impl ClipboardSync {
    pub(super) fn new() -> Option<Self> {
        let events = clipboard_events()?.subscribe();
        Some(Self {
            events,
            baseline: unsafe { GetClipboardSequenceNumber() },
            active: true,
            pending: None,
        })
    }

    pub(super) fn apply(&mut self, item: Arc<ClipboardItem>) {
        let sequence = unsafe { GetClipboardSequenceNumber() };
        let dib = match item.as_ref() {
            ClipboardItem::Text(_) => None,
            ClipboardItem::Png(bytes) => {
                let mut reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
                let mut limits = image::Limits::default();
                limits.max_image_width = Some(8192);
                limits.max_image_height = Some(8192);
                limits.max_alloc = Some(64 * 1024 * 1024);
                reader.limits(limits);
                let Ok(image) = reader.decode() else { return };
                Some(clipboard_dib(&image.to_rgba8()))
            }
        };
        self.pending = Some(ClipboardUpdate { item, dib, sequence });
        self.flush();
    }

    fn flush(&mut self) {
        if let Some(update) = self.pending.as_ref() {
            if write_clipboard(update).is_ok() {
                self.pending = None;
            }
        }
    }

    pub(super) fn exchange(
        &mut self,
        incoming: Option<ClipboardItem>,
        images: bool,
        active: bool,
    ) -> Option<ClipboardEvent> {
        if self.active != active {
            self.active = active;
            self.baseline = unsafe { GetClipboardSequenceNumber() };
            self.events = self.events.resubscribe();
            self.pending = None;
        }
        if !active {
            return None;
        }
        if let Some(item) = incoming {
            self.apply(Arc::new(item));
            return None;
        }
        self.flush();
        loop {
            match self.events.try_recv() {
                Ok(event) => {
                    // 跳过连接建立或切换前已经发生的复制，并允许序列号回绕。
                    if (1..=i32::MAX as u32).contains(&event.sequence.wrapping_sub(self.baseline))
                        && (images || matches!(event.item.as_ref(), ClipboardItem::Text(_)))
                    {
                        return Some(event);
                    }
                }
                Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                Err(_) => return None,
            }
        }
    }
}

fn clipboard_events() -> Option<&'static broadcast::Sender<ClipboardEvent>> {
    static EVENTS: OnceLock<Option<broadcast::Sender<ClipboardEvent>>> = OnceLock::new();
    EVENTS
        .get_or_init(|| {
            let (events, _) = broadcast::channel(16);
            let sender = events.clone();
            let (ready, result) = std::sync::mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name("input-share-clipboard".into())
                .spawn(move || unsafe {
                    let instance = GetModuleHandleW(null());
                    let class = windows_sys::w!("MonkeyThiefInputShareClipboard");
                    let mut config: WNDCLASSW = std::mem::zeroed();
                    config.lpfnWndProc = Some(DefWindowProcW);
                    config.hInstance = instance;
                    config.lpszClassName = class;
                    if RegisterClassW(&config) == 0 {
                        return;
                    }
                    let window = CreateWindowExW(
                        0, class, null(), 0, 0, 0, 0, 0, HWND_MESSAGE,
                        null_mut(), instance, null(),
                    );
                    if window.is_null() {
                        return;
                    }
                    if AddClipboardFormatListener(window) == 0 {
                        DestroyWindow(window);
                        return;
                    }
                    let mut seen = GetClipboardSequenceNumber();
                    let mut retries = 0;
                    let mut captured_at = Instant::now();
                    let mut message = MSG::default();
                    let _ = ready.send(());
                    while GetMessageW(&mut message, window, 0, 0) > 0 {
                        if message.message == WM_CLIPBOARDUPDATE {
                            captured_at = Instant::now();
                            retries = 6;
                        } else if message.message != WM_TIMER {
                            DispatchMessageW(&message);
                            continue;
                        }
                        KillTimer(window, 1);
                        if sender.receiver_count() == 0 {
                            seen = GetClipboardSequenceNumber();
                            continue;
                        }
                        match read_clipboard() {
                            Ok((item, sequence)) if sequence != seen => {
                                seen = sequence;
                                if let Some(item) = item {
                                    let _ = sender.send(ClipboardEvent {
                                        sequence,
                                        captured_at,
                                        item: Arc::new(item),
                                    });
                                }
                            }
                            Err(_) if retries > 0 => {
                                // 仅在复制事件到达后，短暂重试被应用占用的剪贴板。
                                retries -= 1;
                                SetTimer(window, 1, 25, None);
                            }
                            _ => {}
                        }
                    }
                    RemoveClipboardFormatListener(window);
                    DestroyWindow(window);
                })
                .ok()?;
            result.recv().ok()?;
            Some(events)
        })
        .as_ref()
}

unsafe fn read_text() -> Option<String> {
    let limit = super::MAX_CLIPBOARD;
    let handle = GetClipboardData(CLIPBOARD_TEXT);
    if handle.is_null() {
        return None;
    }
    let size = GlobalSize(handle) / 2;
    let bytes = GlobalLock(handle);
    if bytes.is_null() {
        return None;
    }
    let units = std::slice::from_raw_parts(bytes.cast::<u16>(), size.min(limit + 1));
    let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
    let text = String::from_utf16_lossy(&units[..end]);
    GlobalUnlock(handle);
    (end <= limit && !text.is_empty() && ClipboardItem::valid_text(&text)).then_some(text)
}

unsafe fn read_png(format: u32) -> Option<Vec<u8>> {
    let handle = GetClipboardData(format);
    if handle.is_null() {
        return None;
    }
    let size = GlobalSize(handle);
    if size > MAX_CLIPBOARD_IMAGE || size == 0 {
        return None;
    }
    let bytes = GlobalLock(handle);
    if bytes.is_null() {
        return None;
    }
    let bytes = std::slice::from_raw_parts(bytes.cast::<u8>(), size);
    let png = ClipboardItem::valid_png(bytes).then(|| bytes.to_vec());
    GlobalUnlock(handle);
    png
}

fn read_clipboard() -> Result<(Option<ClipboardItem>, u32), ManagerError> {
    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return Err(error("剪贴板正在使用，请重试"));
        }
        let clipboard = Clipboard(null_mut());
        let synced = RegisterClipboardFormatW(windows_sys::w!("MonkeyThief.InputShare"));
        let excluded = RegisterClipboardFormatW(windows_sys::w!("ExcludeClipboardContentFromMonitorProcessing"));
        if IsClipboardFormatAvailable(synced) != 0 || IsClipboardFormatAvailable(excluded) != 0 {
            return Ok((None, GetClipboardSequenceNumber()));
        }
        let format = RegisterClipboardFormatW(windows_sys::w!("PNG"));
        if let Some(bytes) = read_png(format) {
            return Ok((Some(ClipboardItem::Png(bytes)), GetClipboardSequenceNumber()));
        }
        if let Some(bitmap) = clipboard_bitmap()? {
            let sequence = GetClipboardSequenceNumber();
            drop(clipboard);
            use image::ImageEncoder;
            let mut bytes = Vec::new();
            image::codecs::png::PngEncoder::new(&mut bytes)
                .write_image(bitmap.as_raw(), bitmap.width(), bitmap.height(), image::ExtendedColorType::Rgba8)
                .map_err(|_| error("无法编码剪贴板图片"))?;
            return Ok((ClipboardItem::valid_png(&bytes).then_some(ClipboardItem::Png(bytes)), sequence));
        }
        let item = read_text().map(ClipboardItem::Text);
        Ok((item, GetClipboardSequenceNumber()))
    }
}

unsafe fn set_bytes(format: u32, data: &[u8]) -> Result<(), ManagerError> {
    let handle: HANDLE = GlobalAlloc(GMEM_MOVEABLE, data.len());
    if handle.is_null() {
        return Err(error("无法分配剪贴板数据"));
    }
    let storage = GlobalLock(handle);
    if storage.is_null() {
        GlobalFree(handle);
        return Err(error("无法写入剪贴板"));
    }
    std::ptr::copy_nonoverlapping(data.as_ptr(), storage.cast::<u8>(), data.len());
    GlobalUnlock(handle);
    if SetClipboardData(format, handle).is_null() {
        GlobalFree(handle);
        return Err(error("无法写入剪贴板"));
    }
    Ok(())
}

fn write_clipboard(update: &ClipboardUpdate) -> Result<(), ManagerError> {
    unsafe {
        // 设置剪贴板所有者需要本线程的窗口句柄，使用不可见的消息窗口。
        let class = [83u16, 84, 65, 84, 73, 67, 0];
        let owner = CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        );
        if owner.is_null() {
            return Err(error("无法打开剪贴板窗口"));
        }
        if OpenClipboard(owner) == 0 {
            DestroyWindow(owner);
            return Err(error("剪贴板正在使用，请重试"));
        }
        let _clipboard = Clipboard(owner);
        // 重试时按打开剪贴板之后的序列号核对，保留用户更新的内容。
        if GetClipboardSequenceNumber() != update.sequence {
            return Ok(());
        }
        if EmptyClipboard() == 0 {
            return Err(error("无法写入剪贴板"));
        }
        // 所有连接都能识别同步写入，避免切换设备时再次转发。
        let synced = RegisterClipboardFormatW(windows_sys::w!("MonkeyThief.InputShare"));
        let history = RegisterClipboardFormatW(windows_sys::w!("CanIncludeInClipboardHistory"));
        set_bytes(synced, &1u32.to_le_bytes())?;
        set_bytes(history, &1u32.to_le_bytes())?;
        match update.item.as_ref() {
            ClipboardItem::Text(text) => {
                let data: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
                set_bytes(CLIPBOARD_TEXT, &data)?;
            }
            ClipboardItem::Png(bytes) => {
                let dib = update.dib.as_deref().expect("图片位图已生成");
                let png_format = RegisterClipboardFormatW(windows_sys::w!("PNG"));
                set_bytes(png_format, bytes)?;
                set_bytes(CLIPBOARD_DIB_V5, dib)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{future::Future, task::{Context, Wake, Waker}};

    #[test]
    fn input_share_sends_only_new_clipboard_events_in_order() {
        let (events, receiver) = broadcast::channel(8);
        let mut sync = ClipboardSync {
            events: receiver,
            baseline: u32::MAX - 1,
            active: true,
            pending: None,
        };
        let old = Arc::new(ClipboardItem::Text("连接前".into()));
        let first = Arc::new(ClipboardItem::Text("连接后的文本".into()));
        let second = Arc::new(ClipboardItem::Png(vec![1, 2, 3]));
        assert!(sync.exchange(None, true, true).is_none());
        for (sequence, item) in [
            (u32::MAX - 1, old),
            (u32::MAX, first.clone()),
            (0, first.clone()),
            (1, second.clone()),
        ] {
            events.send(ClipboardEvent { sequence, captured_at: Instant::now(), item }).ok().unwrap();
        }
        assert_eq!(sync.exchange(None, true, true).unwrap().item, first);
        assert_eq!(sync.exchange(None, true, true).unwrap().item, first);
        assert_eq!(sync.exchange(None, true, true).unwrap().item, second);
        assert!(sync.exchange(None, true, true).is_none());
    }

    #[test]
    fn input_share_hands_off_events_only_to_the_next_screen() {
        let capture = Capture::default();
        capture.set_routes(Routes::from([
            ("local".into(), vec![(Edge::Right, "second".into())]),
            (
                "second".into(),
                vec![(Edge::Left, "local".into()), (Edge::Right, "third".into())],
            ),
            ("third".into(), vec![(Edge::Left, "second".into())]),
        ]));
        let motion_at = TokioInstant::now();
        assert!(capture.enter(Edge::Right, 4_000, "second".into()));
        let mut events = Vec::new();
        capture.drain_for("third", &mut events, 128, motion_at);
        assert!(events.is_empty());
        capture.drain_for("second", &mut events, 128, motion_at);
        assert!(matches!(
            events.as_slice(),
            [Input::Enter { offset: 4_000, .. }]
        ));
        events.clear();
        assert!(capture.wait_for_events("third", motion_at).now_or_never().is_none());
        capture.redirect("second", Edge::Right, 5_000);
        assert!(capture.wait_for_events("third", motion_at).now_or_never().is_some());
        capture.drain_for("second", &mut events, 128, motion_at);
        assert!(events.is_empty());
        capture.drain_for("third", &mut events, 128, motion_at);
        assert!(matches!(
            events.as_slice(),
            [Input::Enter {
                offset: 5_000,
                edge: Some(Edge::Right)
            }]
        ));
        events.clear();
        capture.redirect("third", Edge::Left, 6_000);
        capture.drain_for("second", &mut events, 128, motion_at);
        assert!(matches!(
            events.as_slice(),
            [Input::Enter {
                offset: 6_000,
                edge: Some(Edge::Left)
            }]
        ));
        assert_eq!(capture.target().as_deref(), Some("second"));
    }

    #[test]
    fn input_share_forwards_scanless_and_remapped_keys_without_replaying_its_own() {
        let capture = Arc::new(Capture::default());
        *capture.away.lock().unwrap() = Some((Edge::Right, 5_000, "peer".into()));
        let mut hooks = Hooks {
            capture: capture.clone(),
            intercepted_keys: HashSet::new(),
            intercepted_buttons: HashSet::new(),
        };
        let mut key = KBDLLHOOKSTRUCT {
            vkCode: u32::from(VK_RIGHT),
            flags: LLKHF_INJECTED,
            ..Default::default()
        };
        assert!(hooks.key(&key));
        key.flags |= LLKHF_UP;
        assert!(hooks.key(&key));
        key.dwExtraInfo = SHARED_KEY_TAG;
        assert!(!hooks.key(&key));
        key.dwExtraInfo = 0;
        key.flags = LLKHF_INJECTED | LLKHF_LOWER_IL_INJECTED;
        assert!(!hooks.key(&key));
        key.vkCode = 0x41;
        key.scanCode = 0x1e;
        key.flags = 0;
        assert!(hooks.key(&key));
        let mut events = Vec::new();
        capture.drain_for("peer", &mut events, 128, TokioInstant::now());
        assert!(matches!(
            events.as_slice(),
            [
                Input::Key { scan: 0x4d, extended: true, down: true },
                Input::Key { scan: 0x4d, extended: true, down: false },
                Input::Key { scan: 0x1e, extended: false, down: true }
            ]
        ));
    }

    #[test]
    fn input_share_keeps_click_order_and_merges_high_rate_mouse_motion() {
        let capture = Capture::default();
        assert!(capture.enter(Edge::Left, 5000, "peer".into()));
        for _ in 0..1000 {
            assert!(capture.push(Input::Move { dx: 1, dy: -2 }));
        }
        assert!(capture.push(Input::Button {
            button: 1,
            down: true
        }));
        assert!(capture.push(Input::Move { dx: 3, dy: 4 }));
        assert!(capture.push(Input::Button {
            button: 1,
            down: false
        }));
        let mut events = Vec::new();
        capture.drain_for("peer", &mut events, 128, TokioInstant::now());
        assert!(matches!(
            events.as_slice(),
            [
                Input::Enter {
                    offset: 5000,
                    edge: Some(Edge::Left)
                },
                Input::Move {
                    dx: 1000,
                    dy: -2000
                },
                Input::Button {
                    button: 1,
                    down: true
                },
                Input::Move { dx: 3, dy: 4 },
                Input::Button {
                    button: 1,
                    down: false
                }
            ]
        ));
    }

    #[test]
    fn input_share_wakes_for_the_first_key_and_does_not_delay_clicks_behind_motion() {
        #[derive(Default)]
        struct EventWake(AtomicBool);
        impl Wake for EventWake {
            fn wake(self: Arc<Self>) {
                self.0.store(true, Ordering::Relaxed);
            }
        }

        tauri::async_runtime::block_on(async {
            let capture = Capture::default();
            let motion_at = TokioInstant::now() + std::time::Duration::from_secs(30);
            let woke = Arc::new(EventWake::default());
            let waker = Waker::from(woke.clone());
            let mut context = Context::from_waker(&waker);
            let mut ready = Box::pin(capture.wait_for_events("peer", motion_at));
            assert!(ready.as_mut().poll(&mut context).is_pending());

            assert!(capture.enter(Edge::Left, 5000, "peer".into()));
            assert!(capture.push_active(Input::Key {
                scan: 0x1e,
                extended: false,
                down: true,
            }));
            assert!(woke.0.swap(false, Ordering::Relaxed));
            assert!(ready.as_mut().poll(&mut context).is_ready());
            let mut events = Vec::new();
            capture.drain_for("peer", &mut events, 128, motion_at);
            assert!(matches!(
                events.as_slice(),
                [Input::Enter { .. }, Input::Key { scan: 0x1e, .. }]
            ));

            events.clear();
            assert!(capture.push_active(Input::Move { dx: 1, dy: 2 }));
            let mut ready = Box::pin(capture.wait_for_events("peer", motion_at));
            assert!(ready.as_mut().poll(&mut context).is_pending());
            capture.drain_for("peer", &mut events, 128, motion_at);
            assert!(events.is_empty());

            assert!(capture.push_active(Input::Button { button: 1, down: true }));
            assert!(woke.0.load(Ordering::Relaxed));
            assert!(ready.as_mut().poll(&mut context).is_ready());
            capture.drain_for("peer", &mut events, 128, motion_at);
            assert!(matches!(
                events.as_slice(),
                [Input::Move { dx: 1, dy: 2 }, Input::Button { button: 1, down: true }]
            ));
            assert!(capture.wait_for_events("other", motion_at).now_or_never().is_none());
        });
    }

    #[test]
    fn input_share_center_uses_the_display_bounds_in_desktop_coordinates() {
        let center = screen_center(RECT {
            left: -2560,
            top: -1440,
            right: 0,
            bottom: 0,
        });
        assert_eq!((center.x, center.y), (-1280, -720));
    }

    #[test]
    fn input_share_allows_the_cursor_to_reach_the_taskbar_before_leaving() {
        let desktop = Desktop {
            left: 0,
            top: 0,
            width: 1920,
            height: 1080,
        };
        let above = POINT { x: 400, y: 1060 };
        let bottom = POINT { x: 400, y: 1079 };
        assert!(!desktop.leaving(Edge::Bottom, above, bottom, 0, 30));
        assert!(!desktop.leaving(Edge::Bottom, bottom, bottom, 6, 1));
        assert!(desktop.leaving(Edge::Bottom, bottom, bottom, 0, 4));
    }

    #[test]
    fn input_share_crosses_only_the_configured_edge_in_the_outward_direction() {
        let desktop = Desktop {
            left: -1920,
            top: -1080,
            width: 3840,
            height: 2160,
        };
        let right = POINT { x: 1919, y: 0 };
        assert!(desktop.crossing(Edge::Right, right, 3, 0));
        assert!(!desktop.crossing(Edge::Right, right, -3, 0));
        assert!(!desktop.crossing(Edge::Left, right, 3, 0));
        let offset = desktop.offset(Edge::Right, right);
        let entry = desktop.entry(Edge::Right, offset);
        assert_eq!(entry.x, 1919 - EDGE_INSET);
        assert!((entry.y - right.y).abs() <= 1);
    }
}
