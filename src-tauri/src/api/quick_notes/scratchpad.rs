use crate::core::error::ManagerError;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

pub const WINDOW_LABEL: &str = "quick-note-scratchpad";
pub const DEFAULT_SHORTCUT: &str = "Alt+Shift+N";
const DEFAULT_WIDTH: f64 = 460.0;
const DEFAULT_HEIGHT: f64 = 420.0;
const MIN_WIDTH: f64 = 340.0;
const MIN_HEIGHT: f64 = 280.0;
const ORB_SIZE: f64 = 52.0;

#[derive(Clone)]
pub struct ScratchpadService {
    inner: Arc<Mutex<ScratchpadState>>,
}

struct ScratchpadState {
    pinned: bool,
    collapsed: bool,
    shortcut: String,
    hotkey_error: String,
}

impl Default for ScratchpadService {
    fn default() -> Self {
        Self {
            inner: Arc::new(Mutex::new(ScratchpadState {
                pinned: true,
                collapsed: false,
                shortcut: DEFAULT_SHORTCUT.into(),
                hotkey_error: String::new(),
            })),
        }
    }
}

fn failure(error: impl std::fmt::Display) -> ManagerError {
    ManagerError::System(error.to_string())
}

pub fn status(app: &AppHandle) -> Value {
    if let Some(service) = app.try_state::<ScratchpadService>() {
        let state = service.inner.lock().unwrap();
        return json!({
            "pinned": state.pinned,
            "collapsed": state.collapsed,
            "shortcut": state.shortcut,
            "hotkeyError": state.hotkey_error,
        });
    }
    json!({
        "pinned": true,
        "collapsed": false,
        "shortcut": DEFAULT_SHORTCUT,
        "hotkeyError": "",
    })
}

fn apply_layout(
    window: &WebviewWindow,
    collapsed: bool,
    pinned: bool,
) -> Result<(), ManagerError> {
    let size = if collapsed {
        LogicalSize::new(ORB_SIZE, ORB_SIZE)
    } else {
        LogicalSize::new(DEFAULT_WIDTH, DEFAULT_HEIGHT)
    };

    // 先放开尺寸限制，才能在正常窗口与 52px 悬浮球之间平滑切换。
    window.set_resizable(true).map_err(failure)?;
    window.set_min_size(None::<LogicalSize<f64>>).map_err(failure)?;
    window.set_max_size(None::<LogicalSize<f64>>).map_err(failure)?;

    // 以窗口中心为锚点调整位置，避免收起/展开时悬浮球跑到左上角。
    let scale = window.scale_factor().map_err(failure)?;
    let target = size.to_physical::<u32>(scale);
    let current = window.inner_size().map_err(failure)?;
    if let Ok(position) = window.outer_position() {
        let mut x = position.x + (current.width as i32 - target.width as i32) / 2;
        let mut y = position.y + (current.height as i32 - target.height as i32) / 2;
        if let Ok(Some(monitor)) = window.current_monitor() {
            let area = monitor.work_area();
            let min_x = i64::from(area.position.x);
            let min_y = i64::from(area.position.y);
            let max_x = min_x + i64::from(area.size.width.saturating_sub(target.width));
            let max_y = min_y + i64::from(area.size.height.saturating_sub(target.height));
            x = i64::from(x).clamp(min_x, max_x.max(min_x)) as i32;
            y = i64::from(y).clamp(min_y, max_y.max(min_y)) as i32;
        }
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }

    window.set_size(size).map_err(failure)?;
    if collapsed {
        window
            .set_min_size(Some(LogicalSize::new(ORB_SIZE, ORB_SIZE)))
            .map_err(failure)?;
    } else {
        window
            .set_min_size(Some(LogicalSize::new(MIN_WIDTH, MIN_HEIGHT)))
            .map_err(failure)?;
    }
    window.set_resizable(!collapsed).map_err(failure)?;
    window.set_minimizable(!collapsed).map_err(failure)?;
    window.set_skip_taskbar(collapsed).map_err(failure)?;
    window.set_always_on_top(pinned).map_err(failure)?;
    Ok(())
}

pub fn set_collapsed(app: &AppHandle, collapsed: bool) -> Result<Value, ManagerError> {
    let (pinned, previous) = app
        .try_state::<ScratchpadService>()
        .map(|service| {
            let mut state = service.inner.lock().unwrap();
            let previous = state.collapsed;
            state.collapsed = collapsed;
            (state.pinned, previous)
        })
        .unwrap_or((true, false));

    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        if collapsed != previous || collapsed {
            apply_layout(&window, collapsed, pinned)?;
        }
    }
    Ok(status(app))
}

pub fn open(app: &AppHandle) -> Result<Value, ManagerError> {
    let (pinned, collapsed) = app
        .try_state::<ScratchpadService>()
        .map(|service| {
            let state = service.inner.lock().unwrap();
            (state.pinned, state.collapsed)
        })
        .unwrap_or((true, false));

    let window = match app.get_webview_window(WINDOW_LABEL) {
        Some(window) => window,
        None => {
            let created = WebviewWindowBuilder::new(
                app,
                WINDOW_LABEL,
                WebviewUrl::App("index.html?panel=quick-note-scratchpad".into()),
            )
            .title("临时画板")
            .inner_size(DEFAULT_WIDTH, DEFAULT_HEIGHT)
            .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
            .decorations(false)
            .transparent(true)
            .background_color(tauri::window::Color(0, 0, 0, 0))
            .shadow(false)
            .resizable(true)
            .minimizable(true)
            .skip_taskbar(false)
            .always_on_top(pinned)
            .center()
            .visible(false)
            .build()
            .map_err(failure)?;

            // 关闭小窗时仅隐藏，确保应用运行期间临时粘贴的内容不丢失。
            let hide_handle = created.clone();
            created.on_window_event(move |event| {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = hide_handle.hide();
                }
            });
            created
        }
    };

    apply_layout(&window, collapsed, pinned)?;
    let _ = window.unminimize();
    window.show().map_err(failure)?;
    window.set_focus().map_err(failure)?;
    let _ = window.emit(
        "quick-notes:scratchpad-open",
        json!({ "pinned": pinned, "collapsed": collapsed }),
    );
    Ok(status(app))
}

pub fn hide(app: &AppHandle) -> Result<Value, ManagerError> {
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        window.hide().map_err(failure)?;
    }
    Ok(json!({ "ok": true }))
}

pub fn start_dragging(app: &AppHandle) -> Result<Value, ManagerError> {
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        window.start_dragging().map_err(failure)?;
    }
    Ok(json!({ "ok": true }))
}

pub fn toggle(app: &AppHandle) -> Result<Value, ManagerError> {
    let collapsed = app
        .try_state::<ScratchpadService>()
        .map(|service| service.inner.lock().unwrap().collapsed)
        .unwrap_or(false);
    // 收起为悬浮球时，快捷键唤出直接展开并显示画板。
    if collapsed {
        set_collapsed(app, false)?;
        return open(app);
    }
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        let visible = window.is_visible().unwrap_or(false);
        let focused = window.is_focused().unwrap_or(false);
        if visible && focused {
            return hide(app);
        }
    }
    open(app)
}

pub fn set_pinned(app: &AppHandle, pinned: bool) -> Result<Value, ManagerError> {
    if let Some(service) = app.try_state::<ScratchpadService>() {
        service.inner.lock().unwrap().pinned = pinned;
    }
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        window.set_always_on_top(pinned).map_err(failure)?;
    }
    Ok(status(app))
}

#[cfg(windows)]
pub fn start_hotkey(app: AppHandle) {
    use std::{ptr::null_mut, time::Duration};
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT},
        WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY},
    };
    const HOTKEY_ID: i32 = 0x4d4e;

    let _ = std::thread::Builder::new()
        .name("临时画板快捷键".into())
        .spawn(move || {
            let shortcut = app
                .try_state::<ScratchpadService>()
                .map(|service| service.inner.lock().unwrap().shortcut.clone())
                .unwrap_or_else(|| DEFAULT_SHORTCUT.into());
            let registered = match crate::api::screenshot::parse_shortcut(&shortcut) {
                Ok((modifiers, code)) => {
                    let ok = unsafe {
                        RegisterHotKey(null_mut(), HOTKEY_ID, modifiers | MOD_NOREPEAT, code)
                    } != 0;
                    if !ok {
                        if let Some(service) = app.try_state::<ScratchpadService>() {
                            service.inner.lock().unwrap().hotkey_error =
                                format!("临时画板快捷键 {shortcut} 已被占用");
                        }
                    }
                    ok
                }
                Err(error) => {
                    if let Some(service) = app.try_state::<ScratchpadService>() {
                        service.inner.lock().unwrap().hotkey_error = error.to_string();
                    }
                    false
                }
            };
            if !registered {
                return;
            }
            let mut message: MSG = unsafe { std::mem::zeroed() };
            loop {
                std::thread::sleep(Duration::from_millis(50));
                while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                    if message.message == WM_HOTKEY && message.wParam == HOTKEY_ID as usize {
                        let _ = toggle(&app);
                    }
                }
            }
            #[allow(unreachable_code)]
            unsafe {
                UnregisterHotKey(null_mut(), HOTKEY_ID);
            }
        });
}

#[cfg(not(windows))]
pub fn start_hotkey(_app: AppHandle) {}
