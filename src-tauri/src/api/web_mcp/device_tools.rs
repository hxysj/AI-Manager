use super::{
    shell_tools,
    tools::{number, Arguments, ToolResult, INVALID},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::{
    net::{Ipv4Addr, SocketAddr, TcpListener},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
    time::Duration,
};
use tokio_tungstenite::tungstenite::Message;

#[derive(Default)]
pub(super) struct BrowserManager {
    state: Mutex<Option<ManagedBrowser>>,
}

struct ManagedBrowser {
    port: u16,
    child: Option<Child>,
}

impl BrowserManager {
    pub(super) fn shutdown_all(&self) {
        if let Some(mut b) = self.state.lock().unwrap().take() {
            if let Some(mut child) = b.child.take() {
                let pid = child.id();
                shell_tools::kill_process_tree(pid, &mut child);
                let _ = child.wait();
            }
        }
    }

    fn ensure_port(&self, requested_port: Option<u16>, headless: bool) -> Result<u16, (&'static str, &'static str)> {
        if let Some(port) = requested_port {
            return Ok(port);
        }
        let mut g = self.state.lock().unwrap();
        if let Some(existing) = g.as_ref() {
            if cdp_get_json(existing.port, "/json/version").is_ok() {
                return Ok(existing.port);
            }
        }
        // 先检查常见本机调试端口
        for port in [9222u16, 9223] {
            if cdp_get_json(port, "/json/version").is_ok() {
                *g = Some(ManagedBrowser { port, child: None });
                return Ok(port);
            }
        }
        let exe = find_chromium_browser().ok_or(("unavailable", "未找到 Chrome 或 Edge 浏览器"))?;
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .map_err(|_| ("failed", "无法分配浏览器调试端口"))?;
        let port = listener.local_addr().map_err(|_| ("failed", "无法读取端口"))?.port();
        drop(listener);

        let user_dir = std::env::temp_dir().join(format!("ai-manager-web-mcp-browser-{port}"));
        let _ = std::fs::create_dir_all(&user_dir);
        let mut cmd = Command::new(exe);
        cmd.arg(format!("--remote-debugging-port={port}"))
            .arg(format!("--user-data-dir={}", user_dir.display()))
            .args(["--no-first-run", "--no-default-browser-check"]);
        if headless {
            cmd.arg("--headless=new");
        }
        cmd.arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        shell_tools::apply_no_window(&mut cmd);
        let child = cmd.spawn().map_err(|_| ("failed", "启动浏览器失败"))?;
        for _ in 0..30 {
            if cdp_get_json(port, "/json/version").is_ok() {
                *g = Some(ManagedBrowser { port, child: Some(child) });
                return Ok(port);
            }
            thread::sleep(Duration::from_millis(200));
        }
        Err(("failed", "浏览器远程调试端口启动超时"))
    }
}

impl Drop for BrowserManager {
    fn drop(&mut self) {
        self.shutdown_all();
    }
}

fn find_chromium_browser() -> Option<PathBuf> {
    #[cfg(windows)]
    let candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ];
    #[cfg(not(windows))]
    let candidates = [
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    ];
    for p in candidates {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

fn cdp_http_url(port: u16, path: &str) -> String {
    format!("http://{}:{port}{path}", Ipv4Addr::LOCALHOST)
}

fn run_async<F, T>(fut: F) -> Result<T, (&'static str, &'static str)>
where
    F: std::future::Future<Output = Result<T, (&'static str, &'static str)>>,
{
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| ("failed", "无法创建异步运行时"))?;
    rt.block_on(fut)
}

fn cdp_get_json(port: u16, path: &str) -> Result<Value, (&'static str, &'static str)> {
    let url = cdp_http_url(port, path);
    run_async(async move {
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| ("failed", "创建 HTTP 客户端失败"))?;
        let resp = client.get(&url).send().await.map_err(|_| ("failed", "连接浏览器调试端口失败"))?;
        resp.json::<Value>().await.map_err(|_| ("failed", "解析浏览器响应失败"))
    })
}

fn cdp_call(ws_url: &str, method: &str, params: Value) -> Result<Value, (&'static str, &'static str)> {
    let ws_url = ws_url.to_owned();
    let method = method.to_owned();
    run_async(async move {
        let (mut ws, _) = tokio::time::timeout(
            Duration::from_secs(10),
            tokio_tungstenite::connect_async(&ws_url),
        )
        .await
        .map_err(|_| ("failed", "连接浏览器 CDP WebSocket 超时"))?
        .map_err(|_| ("failed", "连接浏览器 CDP WebSocket 失败"))?;
        let req = json!({ "id": 1, "method": method, "params": params });
        ws.send(Message::Text(req.to_string().into()))
            .await
            .map_err(|_| ("failed", "发送 CDP 指令失败"))?;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
        while let Ok(Some(Ok(msg))) = tokio::time::timeout_at(deadline, ws.next()).await {
            if let Message::Text(text) = msg {
                if let Ok(v) = serde_json::from_str::<Value>(text.as_str()) {
                    if v.get("id") == Some(&json!(1)) {
                        let _ = ws.close(None).await;
                        if v.get("error").is_some() {
                            return Err(("failed", "CDP 指令执行出错"));
                        }
                        return Ok(v.get("result").cloned().unwrap_or(Value::Null));
                    }
                }
            }
        }
        Err(("failed", "等待 CDP 响应超时"))
    })
}

fn resolve_tab_ws(mgr: &BrowserManager, args: &Arguments) -> Result<(u16, String, Value), (&'static str, &'static str)> {
    let port_arg = args.get("port").and_then(Value::as_u64).map(|p| p as u16);
    let headless = args.get("headless") == Some(&Value::Bool(true));
    let port = mgr.ensure_port(port_arg, headless)?;
    let list = cdp_get_json(port, "/json/list")?;
    let tabs = list.as_array().ok_or(("failed", "无法获取浏览器标签页列表"))?;
    let target_id = args.get("tab_id").and_then(Value::as_str);
    let tab = tabs
        .iter()
        .find(|t| {
            t["type"] == "page"
                && target_id.is_none_or(|id| t["id"].as_str() == Some(id))
        })
        .ok_or(("failed", "未找到可用的浏览器页面标签"))?;
    let ws = tab["webSocketDebuggerUrl"]
        .as_str()
        .ok_or(("failed", "标签页缺少 CDP WebSocket 地址"))?
        .to_owned();
    Ok((port, ws, tab.clone()))
}

pub(super) fn browser_open(mgr: &BrowserManager, args: &Arguments) -> ToolResult {
    let url = args.get("url").and_then(Value::as_str).unwrap_or("about:blank");
    let (port, ws, tab) = resolve_tab_ws(mgr, args)?;
    let _ = cdp_call(&ws, "Page.enable", json!({}));
    let nav = cdp_call(&ws, "Page.navigate", json!({ "url": url }))?;
    Ok(json!({ "port": port, "tab_id": tab["id"], "url": url, "navigation": nav }))
}

pub(super) fn browser_list_tabs(mgr: &BrowserManager, args: &Arguments) -> ToolResult {
    let port_arg = args.get("port").and_then(Value::as_u64).map(|p| p as u16);
    let port = mgr.ensure_port(port_arg, false)?;
    let list = cdp_get_json(port, "/json/list")?;
    let tabs: Vec<Value> = list
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|t| t["type"] == "page")
        .map(|t| json!({ "tab_id": t["id"], "title": t["title"], "url": t["url"] }))
        .collect();
    Ok(json!({ "port": port, "tabs": tabs, "count": tabs.len() }))
}

pub(super) fn browser_navigate(mgr: &BrowserManager, args: &Arguments) -> ToolResult {
    let url = args.get("url").and_then(Value::as_str).ok_or(INVALID)?;
    let (port, ws, tab) = resolve_tab_ws(mgr, args)?;
    let nav = cdp_call(&ws, "Page.navigate", json!({ "url": url }))?;
    Ok(json!({ "port": port, "tab_id": tab["id"], "url": url, "result": nav }))
}

pub(super) fn browser_eval(mgr: &BrowserManager, args: &Arguments) -> ToolResult {
    let expression = args.get("expression").and_then(Value::as_str).ok_or(INVALID)?;
    let (_, ws, tab) = resolve_tab_ws(mgr, args)?;
    let res = cdp_call(
        &ws,
        "Runtime.evaluate",
        json!({ "expression": expression, "returnByValue": true, "awaitPromise": true }),
    )?;
    Ok(json!({ "tab_id": tab["id"], "result": res }))
}

pub(super) fn browser_screenshot(mgr: &BrowserManager, args: &Arguments) -> ToolResult {
    let (_, ws, tab) = resolve_tab_ws(mgr, args)?;
    let res = cdp_call(&ws, "Page.captureScreenshot", json!({ "format": "png" }))?;
    Ok(json!({
        "tab_id": tab["id"],
        "url": tab["url"],
        "mimeType": "image/png",
        "image_base64": res["data"]
    }))
}

pub(super) fn browser_click(mgr: &BrowserManager, args: &Arguments) -> ToolResult {
    let selector = args.get("selector").and_then(Value::as_str).ok_or(INVALID)?;
    let (_, ws, tab) = resolve_tab_ws(mgr, args)?;
    let sel_json = serde_json::to_string(selector).unwrap_or_default();
    let expr = format!(
        "(() => {{ const el = document.querySelector({sel_json}); if (!el) return {{ ok: false, error: 'not_found' }}; el.click(); return {{ ok: true, tag: el.tagName }}; }})()"
    );
    let res = cdp_call(&ws, "Runtime.evaluate", json!({ "expression": expr, "returnByValue": true }))?;
    Ok(json!({ "tab_id": tab["id"], "selector": selector, "result": res.pointer("/result/value").cloned().unwrap_or(res) }))
}

pub(super) fn browser_type(mgr: &BrowserManager, args: &Arguments) -> ToolResult {
    let selector = args.get("selector").and_then(Value::as_str).ok_or(INVALID)?;
    let text = args.get("text").and_then(Value::as_str).ok_or(INVALID)?;
    let (_, ws, tab) = resolve_tab_ws(mgr, args)?;
    let sel_json = serde_json::to_string(selector).unwrap_or_default();
    let txt_json = serde_json::to_string(text).unwrap_or_default();
    let expr = format!(
        "(() => {{ const el = document.querySelector({sel_json}); if (!el) return {{ ok: false, error: 'not_found' }}; el.focus(); el.value = {txt_json}; el.dispatchEvent(new Event('input', {{ bubbles: true }})); el.dispatchEvent(new Event('change', {{ bubbles: true }})); return {{ ok: true }}; }})()"
    );
    let res = cdp_call(&ws, "Runtime.evaluate", json!({ "expression": expr, "returnByValue": true }))?;
    Ok(json!({ "tab_id": tab["id"], "selector": selector, "result": res.pointer("/result/value").cloned().unwrap_or(res) }))
}

pub(super) fn browser_fetch_text(mgr: &BrowserManager, args: &Arguments) -> ToolResult {
    let max_chars = number(args.get("max_chars"), 20000).clamp(500, 100000);
    let (_, ws, tab) = resolve_tab_ws(mgr, args)?;
    let expr = format!(
        "(() => ({{ title: document.title, url: location.href, text: (document.body?.innerText || '').slice(0, {max_chars}) }}))()"
    );
    let res = cdp_call(&ws, "Runtime.evaluate", json!({ "expression": expr, "returnByValue": true }))?;
    Ok(json!({ "tab_id": tab["id"], "page": res.pointer("/result/value").cloned().unwrap_or(res) }))
}

pub(super) fn observe_computer(args: &Arguments) -> ToolResult {
    #[cfg(windows)]
    {
        windows_desktop::observe(args)
    }
    #[cfg(not(windows))]
    {
        let _ = args;
        Err(("unavailable", "桌面控制目前仅支持 Windows"))
    }
}

pub(super) fn computer_action(args: &Arguments) -> ToolResult {
    #[cfg(windows)]
    {
        windows_desktop::act(args)
    }
    #[cfg(not(windows))]
    {
        let _ = args;
        Err(("unavailable", "桌面控制目前仅支持 Windows"))
    }
}

#[cfg(windows)]
mod windows_desktop {
    use super::*;
    use std::{
        io::Cursor,
        mem::{size_of, zeroed},
        ptr::null_mut,
    };
    use windows_sys::core::BOOL;
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::{
            BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
            GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
            DIB_RGB_COLORS, HGDIOBJ, SRCCOPY,
        },
        UI::{
            Input::KeyboardAndMouse::{
                SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
                KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
                MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, VK_BACK,
                VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_LWIN,
                VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
            },
            WindowsAndMessaging::{
                EnumWindows, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowRect,
                GetWindowTextLengthW, GetWindowTextW, IsWindowVisible, SetCursorPos,
                SetForegroundWindow, ShowWindow, SM_CXSCREEN, SM_CYSCREEN, SW_RESTORE,
            },
        },
    };

    pub(super) fn observe(args: &Arguments) -> ToolResult {
        let include_image = args.get("include_image") != Some(&Value::Bool(false));
        let max_width = number(args.get("max_width"), 1280).clamp(320, 3840) as u32;
        let width = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1) as u32;
        let height = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1) as u32;
        let mut pt = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut pt) };
        let windows = list_visible_windows();
        let mut out = json!({
            "screen_width": width,
            "screen_height": height,
            "cursor": { "x": pt.x, "y": pt.y },
            "windows": windows
        });
        if include_image {
            let (png, out_w, out_h) = capture_primary_png(width, height, max_width)?;
            out["width"] = json!(out_w);
            out["height"] = json!(out_h);
            out["mimeType"] = json!("image/png");
            out["image_base64"] = json!(STANDARD.encode(&png));
        }
        Ok(out)
    }

    fn capture_primary_png(w: u32, h: u32, max_w: u32) -> Result<(Vec<u8>, u32, u32), (&'static str, &'static str)> {
        unsafe {
            let screen = GetDC(null_mut());
            if screen.is_null() {
                return Err(("failed", "无法访问桌面画面"));
            }
            let mem = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, w as i32, h as i32);
            if mem.is_null() || bmp.is_null() {
                if !bmp.is_null() { DeleteObject(bmp); }
                if !mem.is_null() { DeleteDC(mem); }
                ReleaseDC(null_mut(), screen);
                return Err(("failed", "创建桌面截图缓冲失败"));
            }
            let prev = SelectObject(mem, bmp);
            let ok = BitBlt(mem, 0, 0, w as i32, h as i32, screen, 0, 0, SRCCOPY) != 0;
            SelectObject(mem, prev as HGDIOBJ);
            if !ok {
                DeleteObject(bmp);
                DeleteDC(mem);
                ReleaseDC(null_mut(), screen);
                return Err(("failed", "桌面画面捕获失败"));
            }
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w as i32;
            info.bmiHeader.biHeight = -(h as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
            let lines = GetDIBits(screen, bmp, 0, h, bgra.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
            DeleteObject(bmp);
            DeleteDC(mem);
            ReleaseDC(null_mut(), screen);
            if lines == 0 {
                return Err(("failed", "读取桌面像素失败"));
            }
            for px in bgra.chunks_exact_mut(4) {
                px.swap(0, 2);
                px[3] = 255;
            }
            let img = image::RgbaImage::from_raw(w, h, bgra).ok_or(("failed", "构建截图图像失败"))?;
            let dyn_img = if w > max_w {
                let target_h = ((h as f64) * (max_w as f64) / (w as f64)).round().max(1.0) as u32;
                image::DynamicImage::ImageRgba8(img).resize(max_w, target_h, image::imageops::FilterType::Triangle)
            } else {
                image::DynamicImage::ImageRgba8(img)
            };
            let (out_w, out_h) = (dyn_img.width(), dyn_img.height());
            let mut png = Vec::new();
            dyn_img
                .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
                .map_err(|_| ("failed", "编码 PNG 截图失败"))?;
            Ok((png, out_w, out_h))
        }
    }

    fn list_visible_windows() -> Vec<Value> {
        let fg = unsafe { GetForegroundWindow() };
        let mut collected: Vec<(isize, String, RECT)> = Vec::new();
        unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return 1;
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let written = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if written <= 0 {
                return 1;
            }
            let title = String::from_utf16_lossy(&buf[..written as usize]);
            let mut rect: RECT = zeroed();
            let _ = GetWindowRect(hwnd, &mut rect);
            let list = &mut *(lparam as *mut Vec<(isize, String, RECT)>);
            if list.len() < 40 {
                list.push((hwnd as isize, title, rect));
            }
            1
        }
        unsafe {
            EnumWindows(Some(cb), (&mut collected as *mut Vec<(isize, String, RECT)>) as LPARAM);
        }
        collected
            .into_iter()
            .map(|(h, title, r)| {
                json!({
                    "hwnd": h,
                    "title": title,
                    "foreground": h == fg as isize,
                    "rect": { "left": r.left, "top": r.top, "right": r.right, "bottom": r.bottom }
                })
            })
            .collect()
    }

    fn send_mouse(flags: u32, data: i32) {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    mouseData: data as u32,
                    dwFlags: flags,
                    ..unsafe { zeroed() }
                },
            },
        };
        unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
    }

    fn send_vk(vk: u16, up: bool) {
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                    ..unsafe { zeroed() }
                },
            },
        };
        unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
    }

    fn parse_vk(name: &str) -> Option<u16> {
        match name.to_ascii_lowercase().as_str() {
            "enter" | "return" => Some(VK_RETURN),
            "esc" | "escape" => Some(VK_ESCAPE),
            "tab" => Some(VK_TAB),
            "backspace" | "back" => Some(VK_BACK),
            "delete" | "del" => Some(VK_DELETE),
            "space" => Some(VK_SPACE),
            "ctrl" | "control" => Some(VK_CONTROL),
            "alt" => Some(VK_MENU),
            "shift" => Some(VK_SHIFT),
            "win" | "meta" | "super" => Some(VK_LWIN),
            "up" => Some(VK_UP),
            "down" => Some(VK_DOWN),
            "left" => Some(VK_LEFT),
            "right" => Some(VK_RIGHT),
            "home" => Some(VK_HOME),
            "end" => Some(VK_END),
            "pageup" => Some(VK_PRIOR),
            "pagedown" => Some(VK_NEXT),
            s if s.len() == 1 => {
                let ch = s.as_bytes()[0].to_ascii_uppercase();
                if ch.is_ascii_alphanumeric() { Some(ch as u16) } else { None }
            }
            _ => None,
        }
    }

    pub(super) fn act(args: &Arguments) -> ToolResult {
        let action = args.get("action").and_then(Value::as_str).ok_or(INVALID)?;
        let x = args.get("x").and_then(Value::as_i64).map(|v| v as i32);
        let y = args.get("y").and_then(Value::as_i64).map(|v| v as i32);
        match action {
            "move" => {
                let (x, y) = (x.ok_or(INVALID)?, y.ok_or(INVALID)?);
                unsafe { SetCursorPos(x, y) };
            }
            "click" => {
                if let (Some(x), Some(y)) = (x, y) { unsafe { SetCursorPos(x, y) }; }
                send_mouse(MOUSEEVENTF_LEFTDOWN, 0);
                send_mouse(MOUSEEVENTF_LEFTUP, 0);
            }
            "double_click" => {
                if let (Some(x), Some(y)) = (x, y) { unsafe { SetCursorPos(x, y) }; }
                for _ in 0..2 {
                    send_mouse(MOUSEEVENTF_LEFTDOWN, 0);
                    send_mouse(MOUSEEVENTF_LEFTUP, 0);
                    thread::sleep(Duration::from_millis(40));
                }
            }
            "right_click" => {
                if let (Some(x), Some(y)) = (x, y) { unsafe { SetCursorPos(x, y) }; }
                send_mouse(MOUSEEVENTF_RIGHTDOWN, 0);
                send_mouse(MOUSEEVENTF_RIGHTUP, 0);
            }
            "scroll" => {
                if let (Some(x), Some(y)) = (x, y) { unsafe { SetCursorPos(x, y) }; }
                let delta = args.get("delta").and_then(Value::as_i64).unwrap_or(-120) as i32;
                send_mouse(MOUSEEVENTF_WHEEL, delta);
            }
            "type_text" => {
                let text = args.get("text").and_then(Value::as_str).ok_or(INVALID)?;
                for unit in text.encode_utf16() {
                    let down = INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT { wScan: unit, dwFlags: KEYEVENTF_UNICODE, ..unsafe { zeroed() } },
                        },
                    };
                    let up = INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT { wScan: unit, dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP, ..unsafe { zeroed() } },
                        },
                    };
                    unsafe { SendInput(2, [down, up].as_ptr(), size_of::<INPUT>() as i32) };
                }
            }
            "press_key" => {
                let key = args.get("key").and_then(Value::as_str).ok_or(INVALID)?;
                let parts: Vec<u16> = key
                    .split('+')
                    .map(|p| parse_vk(p.trim()))
                    .collect::<Option<Vec<_>>>()
                    .ok_or(("invalid", "不支持的按键名称"))?;
                for &vk in &parts { send_vk(vk, false); }
                for &vk in parts.iter().rev() { send_vk(vk, true); }
            }
            "focus_window" => {
                let hwnd = args.get("hwnd").and_then(Value::as_i64).ok_or(INVALID)? as HWND;
                unsafe {
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                }
            }
            _ => return Err(INVALID),
        }
        Ok(json!({ "ok": true, "action": action }))
    }
}
