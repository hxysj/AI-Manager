use super::{error, ClipboardItem, Edge, Input, ManagerError, Routes, MAX_CLIPBOARD_IMAGE};
use crate::api::screenshot::windows::{clipboard_bitmap, clipboard_dib};
use std::{
    cell::RefCell,
    collections::{HashSet, VecDeque},
    io::Cursor,
    mem::size_of,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use windows_sys::Win32::{
    Foundation::{GlobalFree, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
            IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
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

#[derive(Default)]
pub(super) struct Capture {
    pub(super) cancel: CancellationToken,
    started: AtomicBool,
    user_stopped: AtomicBool,
    routes: Mutex<Routes>,
    away: Mutex<Option<(Edge, u16, String)>>,
    events: Mutex<VecDeque<Input>>,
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

    pub(super) fn drain_for(&self, peer: &str, events: &mut Vec<Input>, limit: usize) {
        let away = self.away.lock().unwrap();
        if away.as_ref().is_some_and(|(_, _, target)| target == peer) {
            self.drain(events, limit);
        }
    }

    pub(super) fn drain(&self, events: &mut Vec<Input>, limit: usize) {
        let mut pending = self.events.lock().unwrap();
        let count = pending.len().min(limit);
        events.extend(pending.drain(..count));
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
        events.push_back(input);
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
        let control =
            self.intercepted_keys.iter().any(|(scan, _)| *scan == 0x1d) || key_down(VK_CONTROL);
        let alt = self.intercepted_keys.iter().any(|(scan, _)| *scan == 0x38)
            || input.flags & LLKHF_ALTDOWN != 0
            || key_down(VK_MENU);
        if down && input.vkCode == u32::from(VK_ESCAPE) && control && alt {
            self.capture.user_stopped.store(true, Ordering::Relaxed);
            self.capture.cancel.cancel();
            return true;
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
        if !self.capture.active() {
            return !down && self.intercepted_keys.remove(&held);
        }
        if !self.capture.push(Input::Key {
            scan,
            extended,
            down,
        }) {
            return false;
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
                    || self.capture.push(Input::Move {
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
                // 光标停在本机内部，避免边缘钳位使外向的移动量被截断。
                place_cursor(edge, offset);
                return true;
            }
            return false;
        }
        let upper = (input.mouseData >> 16) as u16;
        let active = self.capture.active();
        let event = match message {
            WM_LBUTTONDOWN | WM_LBUTTONUP => Some((1, message == WM_LBUTTONDOWN)),
            WM_RBUTTONDOWN | WM_RBUTTONUP => Some((2, message == WM_RBUTTONDOWN)),
            WM_MBUTTONDOWN | WM_MBUTTONUP => Some((3, message == WM_MBUTTONDOWN)),
            WM_XBUTTONDOWN | WM_XBUTTONUP => {
                Some((if upper == 1 { 4 } else { 5 }, message == WM_XBUTTONDOWN))
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                return active
                    && self.capture.push(Input::Wheel {
                        delta: upper as i16,
                        horizontal: message == WM_MOUSEHWHEEL,
                    });
            }
            _ => None,
        };
        let Some((button, down)) = event else {
            return false;
        };
        if !active {
            return !down && self.intercepted_buttons.remove(&button);
        }
        if down {
            self.intercepted_buttons.insert(button);
        } else {
            self.intercepted_buttons.remove(&button);
        }
        self.capture.push(Input::Button { button, down })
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
                        .find(|&&edge| desktop.crossing(edge, next, dx, dy))
                    {
                        return Ok(Some((edge, desktop.offset(edge, next))));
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
    seen: u32,
    active: bool,
    pending: Option<ClipboardUpdate>,
}

struct ClipboardUpdate {
    item: ClipboardItem,
    dib: Option<Vec<u8>>,
    sequence: u32,
}

impl ClipboardSync {
    pub(super) fn new() -> Self {
        Self {
            seen: unsafe { GetClipboardSequenceNumber() },
            active: true,
            pending: None,
        }
    }

    pub(super) fn apply(&mut self, item: ClipboardItem) {
        let sequence = unsafe { GetClipboardSequenceNumber() };
        let dib = match &item {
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
            if let Ok(sequence) = write_clipboard(update) {
                if let Some(sequence) = sequence {
                    self.seen = sequence;
                }
                self.pending = None;
            }
        }
    }

    pub(super) fn exchange(
        &mut self,
        incoming: Option<ClipboardItem>,
        images: bool,
        active: bool,
    ) -> Option<ClipboardItem> {
        if self.active != active {
            // 切换设备时从当前序列号开始，只有之后的复制才会发给新目标。
            self.active = active;
            self.seen = unsafe { GetClipboardSequenceNumber() };
            self.pending = None;
        }
        if !active {
            return None;
        }
        if let Some(item) = incoming {
            self.apply(item);
            return None;
        }
        self.flush();
        let sequence = unsafe { GetClipboardSequenceNumber() };
        if self.pending.is_some() || self.seen == sequence {
            return None;
        }
        // 读取失败时等待下一帧。同步写入产生的序列号已记录，避免双端回传。
        let (item, read_sequence) = read_clipboard(images).ok()?;
        self.seen = read_sequence;
        item
    }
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

fn read_clipboard(images: bool) -> Result<(Option<ClipboardItem>, u32), ManagerError> {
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
        if images {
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

fn write_clipboard(update: &ClipboardUpdate) -> Result<Option<u32>, ManagerError> {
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
            return Ok(None);
        }
        let png_format = RegisterClipboardFormatW(windows_sys::w!("PNG"));
        let duplicate = match &update.item {
            ClipboardItem::Text(text) => {
                IsClipboardFormatAvailable(CLIPBOARD_DIB_V5) == 0
                    && IsClipboardFormatAvailable(png_format) == 0
                    && read_text().as_ref() == Some(text)
            }
            ClipboardItem::Png(bytes) => read_png(png_format).as_ref() == Some(bytes),
        };
        if duplicate {
            return Ok(Some(GetClipboardSequenceNumber()));
        }
        if EmptyClipboard() == 0 {
            return Err(error("无法写入剪贴板"));
        }
        // 所有连接都能识别同步写入，避免切换设备时再次转发。
        let synced = RegisterClipboardFormatW(windows_sys::w!("MonkeyThief.InputShare"));
        let history = RegisterClipboardFormatW(windows_sys::w!("CanIncludeInClipboardHistory"));
        set_bytes(synced, &1u32.to_le_bytes())?;
        set_bytes(history, &1u32.to_le_bytes())?;
        match &update.item {
            ClipboardItem::Text(text) => {
                let data: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
                set_bytes(CLIPBOARD_TEXT, &data)?;
            }
            ClipboardItem::Png(bytes) => {
                let dib = update.dib.as_deref().expect("图片位图已生成");
                set_bytes(png_format, bytes)?;
                set_bytes(CLIPBOARD_DIB_V5, dib)?;
            }
        }
        Ok(Some(GetClipboardSequenceNumber()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(capture.enter(Edge::Right, 4_000, "second".into()));
        let mut events = Vec::new();
        capture.drain_for("third", &mut events, 128);
        assert!(events.is_empty());
        capture.drain_for("second", &mut events, 128);
        assert!(matches!(
            events.as_slice(),
            [Input::Enter { offset: 4_000, .. }]
        ));
        events.clear();
        capture.redirect("second", Edge::Right, 5_000);
        capture.drain_for("second", &mut events, 128);
        assert!(events.is_empty());
        capture.drain_for("third", &mut events, 128);
        assert!(matches!(
            events.as_slice(),
            [Input::Enter {
                offset: 5_000,
                edge: Some(Edge::Right)
            }]
        ));
        events.clear();
        capture.redirect("third", Edge::Left, 6_000);
        capture.drain_for("second", &mut events, 128);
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
        capture.drain(&mut events, 128);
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
        assert!(capture.push(Input::Enter {
            offset: 5000,
            edge: Some(Edge::Left)
        }));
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
        capture.drain(&mut events, 128);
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
