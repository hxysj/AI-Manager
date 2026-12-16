mod api;
mod core;

use crate::api::{app, app_logs, assistant, plugins, screenshot, translation};
use crate::core::error::ManagerError;
use crate::core::state::{AppState, ManagerState};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, TrayIconBuilder, TrayIconEvent},
};
use tauri::{Emitter, Manager};

#[cfg(windows)]
pub use assistant::browser::run_browser_host;

static CLOSE_DIALOG_OPEN: AtomicBool = AtomicBool::new(false);

#[tauri::command]
async fn lan_share_upload_chunk(
    state: tauri::State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<Value, String> {
    let metadata = request
        .headers()
        .get("x-lan-share-upload")
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| "缺少附件分块信息。".to_string())?
        .to_string();
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => bytes.clone(),
        _ => return Err("附件分块必须使用二进制数据。".into()),
    };
    state
        .upload_lan_share_chunk(metadata, bytes)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn dispatch_api(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, AppState>,
    channel: String,
    payload: Option<Value>,
    context: Option<Value>,
) -> Result<Value, String> {
    // 界面回执绑定实际调用窗口，页面不能冒领其他窗口的操作请求。
    let payload = if matches!(channel.as_str(), "assistant:ui-pending" | "assistant:ui-claim" | "assistant:ui-result") {
        let mut payload = payload.filter(Value::is_object).unwrap_or_else(|| serde_json::json!({}));
        payload["windowLabel"] = serde_json::json!(window.label());
        Some(payload)
    } else {
        payload
    };
    if let Some(action) = channel.strip_prefix("browser-guide:") {
        return app.state::<assistant::browser::BrowserGuide>()
            .dispatch(&app, action, payload.as_ref()).await.map_err(|error| error.to_string());
    }
    if let Some(action) = channel.strip_prefix("zhishu:") {
        return app.state::<assistant::browser::ZhishuBrowser>().0
            .dispatch(&app, action, payload.as_ref()).await.map_err(|error| error.to_string());
    }
    if let Some(action) = channel.strip_prefix("plugins:") {
        return plugins::dispatch(&app, state.user_data_path(), action, payload)
            .await
            .map_err(|error| error.to_string());
    }
    // 日志读写自身不再生成调用日志，前端错误也由同一开关和保留策略管理。
    if channel == "app-log:record" {
        let path = state.user_data_path();
        return app_logs::record_renderer(path, window.label(), payload.unwrap_or(Value::Null))
            .await
            .map_err(|error| error.to_string());
    }
    // MCP 配置、短时授权码和流量观测数据只经过本地 IPC，不写应用诊断日志。
    if channel.starts_with("app-log:") || channel.starts_with("web-mcp:")
        || channel == "input-share:action"
        || matches!(
            channel.as_str(),
            "traffic-monitor:snapshot"
                | "traffic-monitor:installed-apps"
                | "traffic-monitor:app-icons"
                | "traffic-monitor:check-proxy"
                | "traffic-monitor:get-profile"
                | "traffic-monitor:save-profile"
                | "traffic-monitor:preview-rule"
        )
    {
        return state
            .dispatch(app, &channel, payload)
            .await
            .map_err(|error| error.to_string());
    }
    let record_call = app_logs::should_record_call(&channel, payload.as_ref());
    // 助手正文保存在会话库，诊断日志只记录方法、耗时和错误。
    let started = app_logs::begin_call(
        if channel.starts_with("assistant:") { None } else { payload.as_ref() },
        window.label(), context,
    );
    let path = if record_call {
        let path = state.user_data_path();
        if let Err(error) = app_logs::record_start(path, &channel, &started).await {
            eprintln!("[日志错误] 无法记录操作开始：{error}");
        }
        Some(path)
    } else {
        None
    };
    let result = dispatch_command(app, &state, &channel, payload).await;
    if record_call || result.is_err() {
        let path = match path {
            Some(path) => path,
            None => state.user_data_path(),
        };
        let assistant_result = channel.starts_with("assistant:").then(|| result.as_ref()
            .map(|_| serde_json::json!({"completed": true}))
            .map_err(|error| ManagerError::System(error.to_string())));
        if let Err(error) = app_logs::record_finish(
            path, &channel, &started, assistant_result.as_ref().unwrap_or(&result),
        ).await {
            eprintln!("[日志错误] 无法记录操作结束：{error}");
        }
    }
    result.map_err(|error| error.to_string())
}

async fn dispatch_command(
    app: tauri::AppHandle,
    state: &AppState,
    channel: &str,
    payload: Option<Value>,
) -> Result<Value, ManagerError> {
    // 取词窗口的高频操作不扫描业务数据，失败时由入口记录错误。
    if let Some(action) = channel.strip_prefix("translation:desktop-") {
        return translation::desktop::dispatch(&app, action, payload);
    }
    if let Some(action @ ("status" | "open" | "ready" | "close" | "drag" | "resize")) = channel.strip_prefix("assistant:desktop-") {
        return assistant::desktop::dispatch(&app, action, payload);
    }
    if channel.starts_with("translation:") || channel.starts_with("assistant:") || channel == "screenshot:ocr" {
        return state.dispatch(app, channel, payload).await;
    }
    // 截图数据走独立服务，业务调用由入口记录脱敏摘要，不重建 Provider 托盘。
    if let Some(action) = channel.strip_prefix("screenshot:") {
        let result = screenshot::dispatch(
            app.clone(),
            action.to_string(),
            payload.unwrap_or_else(|| serde_json::json!({})),
        )
        .await;
        // 设置或启停截图时同步托盘入口，截图首帧和逐帧操作不重建菜单。
        if matches!(action, "settings" | "set-enabled") && result.is_ok() {
            let snapshot = state.state_snapshot().await;
            if let Err(error) = update_tray_menu(&app, &snapshot) {
                eprintln!("更新截图托盘快捷键失败：{error}");
            }
        }
        return result;
    }
    // 悬浮窗复用内存状态，初始化不扫描业务数据，也不更新托盘。
    if matches!(channel, "quick-switch:bootstrap" | "tool-window:bootstrap") {
        return Ok(state.state_snapshot().await);
    }
    // 拖动和悬浮尺寸调整不改变业务状态，不逐帧写日志和重建托盘菜单。
    if matches!(
        channel,
        "quick-switch:move-by"
            | "quick-switch:set-collapsed"
            | "quick-switch:save-position"
            | "quick-switch:ready"
            | "tool-window:open"
            | "tool-window:ready"
            | "quick-switch:show-main"
    ) {
        return state.dispatch(app, channel, payload).await;
    }
    if channel.starts_with("app-log:") || channel.starts_with("network-quality:")
        || channel.starts_with("quick-notes:")
        || matches!(channel, "data:cloud-preview" | "data:cloud-preview-cancel")
    {
        return state.dispatch(app.clone(), channel, payload).await;
    }

    let result = state.dispatch(app.clone(), channel, payload).await;

    if result.is_ok() {
        let snapshot = state.state_snapshot().await;
        if let Err(error) = update_tray_menu(&app, &snapshot) {
            eprintln!("{error}");
        }
    }

    result
}

pub fn run() {
    tauri::Builder::default()
        .register_uri_scheme_protocol("mt-plugin", |ctx, request| {
            let Some(state) = ctx.app_handle().try_state::<AppState>() else {
                return tauri::http::Response::builder()
                    .status(tauri::http::StatusCode::SERVICE_UNAVAILABLE)
                    .body(b"app state not ready".to_vec())
                    .unwrap_or_default();
            };
            plugins::handle_protocol(state.user_data_path(), request)
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_window_event(|window, event| {
            translation::desktop::window_event(window.app_handle(), window.label(), event);
            assistant::desktop::window_event(window.app_handle(), window.label(), event);
            screenshot::window_event(window.app_handle(), window.label(), event);
            if window.label() != "main" {
                return;
            }

            if matches!(
                event,
                tauri::WindowEvent::Focused(_) | tauri::WindowEvent::Resized(_)
            ) {
                sync_quick_switch_from_window_event(window.app_handle().clone());
            }

            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let app_handle = window.app_handle().clone();
                let window = window.clone();

                tauri::async_runtime::spawn(async move {
                    let Some(state) = app_handle.try_state::<AppState>() else {
                        return;
                    };
                    let close_action = state.close_action().await;

                    if close_action == "minimize" {
                        if let Err(error) = window.hide() {
                            eprintln!("{error}");
                        }
                        let sync_handle = app_handle.clone();

                        tauri::async_runtime::spawn(async move {
                            let Some(state) = sync_handle.try_state::<AppState>() else {
                                return;
                            };
                            let (app_settings, quick_switch_collapsed) =
                                state.quick_switch_settings().await;

                            if let Err(error) = app::sync_quick_switch_window(
                                &sync_handle,
                                &app_settings,
                                quick_switch_collapsed,
                            ) {
                                eprintln!("{error}");
                            }
                        });
                        return;
                    }

                    if close_action == "quit" {
                        app_handle.exit(0);
                        return;
                    }

                    if CLOSE_DIALOG_OPEN.swap(true, Ordering::SeqCst) {
                        return;
                    }

                    if let Err(error) = app_handle.emit("app:close-requested", Value::Bool(true)) {
                        CLOSE_DIALOG_OPEN.store(false, Ordering::SeqCst);
                        eprintln!("{error}");
                    }
                });
            }
        })
        .setup(|app| {
            app.handle().plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                None,
            ))?;
            let manager_state = ManagerState::new(app.handle())?;
            app::apply_auto_launch_setting(app.handle(), manager_state.app_settings())?;
            let app_settings = manager_state.app_settings().clone();
            let quick_switch_collapsed = manager_state.quick_switch_collapsed();
            // 预热窗口会立即调用 IPC，先注册共享状态。
            app.manage(assistant::desktop::DesktopAssistant::default());
            app.manage(AppState::new(manager_state));
            app.manage(assistant::browser::BrowserGuide::default());
            app.manage(assistant::browser::ZhishuBrowser::default());
            #[cfg(windows)]
            {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    handle.state::<assistant::browser::BrowserGuide>().restore(&handle).await;
                    handle.state::<assistant::browser::ZhishuBrowser>().0.restore(&handle).await;
                });
            }
            // 托盘运行时继续提醒，重启恢复由持久化事件去重。
            let notes_handle=app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    if let Err(error)=notes_handle.state::<AppState>().tick_quick_note_reminders(&notes_handle).await {
                        eprintln!("速记提醒调度失败：{error}");
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                }
            });
            // 助手随应用预热会话库，未发送消息时不会请求模型服务。
            let assistant_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                assistant_handle.state::<AppState>().sync_assistant(assistant_handle.clone()).await;
            });
            // 启动即清理，运行中每分钟复查；即使关闭记录或没有新操作也会删除过期文件。
            let log_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    if let Some(state) = log_handle.try_state::<AppState>() {
                        let path = state.user_data_path();
                        if let Err(error) = app_logs::cleanup(path).await {
                            eprintln!("[日志错误] 清理过期日志失败：{error}");
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                }
            });
            app.manage(translation::desktop::DesktopTranslator::default());
            translation::desktop::sync(app.handle(), &app_settings.agents.translation);
            let state = app.state::<AppState>();
            let data_root = state.user_data_path();
            match screenshot::ScreenshotService::new(data_root) {
                Ok(service) => {
                    app.manage(service);
                    let handle = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        screenshot::start(handle);
                    });
                }
                Err(error) => {
                    eprintln!("截图贴图数据加载失败，原数据保留：{error}");
                    let root = data_root.to_path_buf();
                    tauri::async_runtime::spawn(async move {
                        if let Err(error) =
                            app_logs::record_background_error(&root, "screenshot:startup", error)
                                .await
                        {
                            eprintln!("[日志错误] {error}");
                        }
                    });
                }
            }
            app::sync_quick_switch_window(app.handle(), &app_settings, quick_switch_collapsed)?;
            create_tray(app.handle())?;
            app::start_update_checker(app.handle().clone());
            if let Some(state) = app.handle().try_state::<AppState>() {
                let snapshot = tauri::async_runtime::block_on(async {
                    state.restore_web_mcp().await;
                    state.state_snapshot().await
                });
                update_tray_menu(app.handle(), &snapshot)?;
            }
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    if let Err(error) = state.restore_input_share_service().await {
                        eprintln!("键鼠共享后台服务启动失败：{error}");
                    }
                    if let Err(error) = state.start_lan_share_service(app_handle.clone()).await {
                        eprintln!("设备快传后台服务启动失败：{error}");
                        let root = state.user_data_path();
                        if let Err(error) =
                            app_logs::record_background_error(root, "lan-share:startup", error)
                                .await
                        {
                            eprintln!("[日志错误] {error}");
                        }
                    }
                }
            });
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    if let Err(error) = state.start_enabled_proxy_servers().await {
                        eprintln!("{error}");
                        let root = state.user_data_path();
                        if let Err(error) =
                            app_logs::record_background_error(root, "proxy:startup", error).await
                        {
                            eprintln!("[日志错误] {error}");
                        }
                    }
                }
            });
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    if let Some(state) = app_handle.try_state::<AppState>() {
                        match state.create_local_backup_if_due().await {
                            Ok(true) => {
                                if let Err(error) =
                                    app_handle.emit("state:changed", state.state_snapshot().await)
                                {
                                    eprintln!("{error}");
                                }
                            }
                            Ok(false) => {}
                            Err(error) => eprintln!("{error}"),
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            dispatch_api,
            lan_share_upload_chunk,
            screenshot::screenshot_frame,
            screenshot::screenshot_region_frame,
            screenshot::screenshot_image
        ])
        .build(tauri::generate_context!())
        .expect("启动 Monkey Thief 失败")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::ExitRequested { .. }) {
                screenshot::flush(app);
            }
            if matches!(event, tauri::RunEvent::Exit) {
                tauri::async_runtime::block_on(async {
                    let state = app.state::<AppState>();
                    state.shutdown_web_mcp().await;
                    state.shutdown_assistant().await;
                    app.state::<assistant::browser::BrowserGuide>().shutdown().await;
                    app.state::<assistant::browser::ZhishuBrowser>().0.shutdown().await;
                });
            }
        })
}

fn create_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    let menu = build_tray_menu(app, &Value::Null)?;

    TrayIconBuilder::with_id("main")
        .tooltip("Monkey Thief")
        .icon(app.default_window_icon().cloned().unwrap())
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let item_id = event.id().as_ref().to_string();

            match item_id.as_str() {
                "show-main" => show_main_from_tray(app),
                "quit" => app.exit(0),
                "screenshot:capture-auto-copy"
                | "screenshot:capture"
                | "screenshot:clipboard"
                | "screenshot:toggle"
                | "screenshot:switch-group"
                | "screenshot:reset-input" => {
                    let action = item_id.trim_start_matches("screenshot:").to_string();
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Err(error) =
                            screenshot::dispatch(handle.clone(), action, serde_json::json!({}))
                                .await
                        {
                            let _ = handle.emit("screenshot:error", error.to_string());
                        }
                    });
                }
                _ if item_id.starts_with("tray:") => run_tray_action(app, item_id),
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = event
            {
                show_main_from_tray(&tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

fn update_tray_menu(app: &tauri::AppHandle, state: &Value) -> tauri::Result<()> {
    let Some(tray) = app.tray_by_id("main") else {
        return Ok(());
    };

    tray.set_menu(Some(build_tray_menu(app, state)?))?;
    tray.set_tooltip(Some(build_tray_tooltip(state)))?;
    Ok(())
}

fn build_tray_menu(app: &tauri::AppHandle, state: &Value) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;
    let show_item = MenuItem::with_id(app, "show-main", "打开主面板", true, None::<&str>)?;
    let switch_menu = Submenu::new(app, "Provider 快速切换", true)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;

    append_quick_switch_tray_items(app, &switch_menu, state)?;
    menu.append(&show_item)?;
    let settings = app
        .try_state::<screenshot::ScreenshotService>()
        .map(|service| service.settings())
        .unwrap_or_default();
    for (_, name, shortcut) in settings
        .shortcut_bindings()
        .into_iter()
        .filter(|_| settings.enabled)
    {
        let (id, label) = match name {
            "captureAutoCopy" => ("capture-auto-copy", "截屏并自动复制"),
            "capture" => ("capture", "自定义截屏"),
            "clipboard" => ("clipboard", "贴图"),
            "toggle" => ("toggle", "隐藏 / 显示所有贴图"),
            "switchGroup" => ("switch-group", "切换到另一贴图组"),
            "resetInput" => ("reset-input", "取消鼠标穿透"),
            _ => continue,
        };
        // Tab 将组合键排在右侧；只显示文字，避免菜单再次注册同一全局快捷键。
        menu.append(&MenuItem::with_id(
            app,
            format!("screenshot:{id}"),
            format!("{label}\t{shortcut}"),
            true,
            None::<&str>,
        )?)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&switch_menu)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&quit_item)?;
    Ok(menu)
}

fn append_quick_switch_tray_items(
    app: &tauri::AppHandle,
    menu: &Submenu<tauri::Wry>,
    state: &Value,
) -> tauri::Result<()> {
    if state["serviceProviders"]["backend"]=="service" {
        let service=&state["serviceProviders"];
        // 新配置中心独立授权 Agent，Desktop 不依赖旧 Provider 的 CLI 配置模板。
        for cli in state_array(state, "cliTargets").into_iter().filter(|v|matches!(v["id"].as_str(),Some("codex"|"claude"|"claude-desktop"))) {
            let agent=cli["id"].as_str().unwrap_or("");
            let cli_menu=Submenu::new(app,string_value(cli.get("name")),true)?;
            for instance in state_array(service,"instances").into_iter().filter(|v|v["agentType"]==agent && v["status"]!="detached"
                && !v["configPath"].as_str().unwrap_or("").starts_with("internal:") && !v["configPath"].as_str().unwrap_or("").starts_with("test:")) {
                cli_menu.append(&MenuItem::with_id(app,format!("tray:service:detach:{}",string_value(instance.get("id"))),
                    format!("解除接管：{}",string_value(instance.get("name"))),true,None::<&str>)?)?;
            }
            for provider in state_array(service,"providers").into_iter().filter(|p|p["enabled"]==1 && p["hasCredential"]==1
                && state_array(service,"bindings").iter().any(|b|b["providerId"]==p["id"] && b["agentType"]==agent && b["enabled"]==1)) {
                let usable=provider["kind"]=="api" || state_array(service,"models").iter()
                    .any(|m|m["providerId"]==provider["id"] && m["enabled"]==1);
                cli_menu.append(&MenuItem::with_id(app,format!("tray:service:switch:{agent}:{}",string_value(provider.get("id"))),
                    format!("切换默认实例：{}",string_value(provider.get("name"))),usable,None::<&str>)?)?;
            }
            menu.append(&cli_menu)?;
        }
        return Ok(());
    }
    let cli_targets = visible_cli_targets(state);

    if cli_targets.is_empty() {
        menu.append(&MenuItem::with_id(
            app,
            "tray:none",
            "暂无可用 CLI",
            false,
            None::<&str>,
        )?)?;
        return Ok(());
    }

    for cli in cli_targets {
        let cli_id = string_value(cli.get("id"));
        let cli_name = string_value(cli.get("name"));
        let cli_menu = Submenu::new(
            app,
            format!("{}：{}", cli_name, active_cli_name(state, &cli_id)),
            true,
        )?;

        cli_menu.append(&MenuItem::with_id(
            app,
            format!("tray:{}:current", cli_id),
            format!("当前应用：{}", cli_name),
            false,
            None::<&str>,
        )?)?;
        cli_menu.append(&PredefinedMenuItem::separator(app)?)?;

        if cli_id == "codex" {
            append_codex_tray_items(app, &cli_menu, state)?;
        } else {
            append_provider_tray_items(app, &cli_menu, state, &cli_id)?;
        }

        menu.append(&cli_menu)?;
    }

    Ok(())
}

fn append_provider_tray_items(
    app: &tauri::AppHandle,
    menu: &Submenu<tauri::Wry>,
    state: &Value,
    cli_id: &str,
) -> tauri::Result<()> {
    let providers = state_array(state, "providers")
        .into_iter()
        .filter(|provider| {
            string_value(provider.get("cli")) == cli_id
                && provider.get("enabled").and_then(Value::as_bool) != Some(false)
        })
        .collect::<Vec<_>>();

    if providers.is_empty() {
        menu.append(&MenuItem::with_id(
            app,
            format!("tray:{}:empty", cli_id),
            "暂无可用 Provider",
            false,
            None::<&str>,
        )?)?;
        return Ok(());
    }

    let active_provider_id = active_provider_id(state, cli_id);

    for provider in providers {
        let provider_id = string_value(provider.get("id"));
        let provider_name = string_value(provider.get("name"));
        let model = runtime_model(state, provider, cli_id);
        let active = provider_id == active_provider_id;
        let label = if active {
            format!("{}（已启用）", provider_name)
        } else if model.is_empty() {
            format!("{}（缺少模型）", provider_name)
        } else {
            provider_name
        };
        let item_id = if active {
            format!("tray:runtime:clear:{}", cli_id)
        } else {
            format!("tray:runtime:switch:{}:{}", cli_id, provider_id)
        };

        menu.append(&MenuItem::with_id(
            app,
            item_id,
            label,
            active || !model.is_empty(),
            None::<&str>,
        )?)?;
    }

    Ok(())
}

fn append_codex_tray_items(
    app: &tauri::AppHandle,
    menu: &Submenu<tauri::Wry>,
    state: &Value,
) -> tauri::Result<()> {
    let active_account = active_codex_account(state);
    let proxy_enabled = state
        .get("codexProxyState")
        .and_then(|proxy| proxy.get("enabled"))
        .and_then(Value::as_bool)
        == Some(true);

    menu.append(&MenuItem::with_id(
        app,
        "tray:codex:current",
        format!("当前启用：{}", active_cli_name(state, "codex")),
        false,
        None::<&str>,
    )?)?;

    if proxy_enabled {
        menu.append(&MenuItem::with_id(
            app,
            "tray:codex:proxy:disable",
            "关闭 Proxy 接管",
            true,
            None::<&str>,
        )?)?;
    }

    if let Some(account) = active_account {
        let account_id = string_value(account.get("id"));

        menu.append(&MenuItem::with_id(
            app,
            format!("tray:codex:account:refresh:{}", account_id),
            "刷新当前账号额度",
            true,
            None::<&str>,
        )?)?;
        menu.append(&MenuItem::with_id(
            app,
            "tray:codex:account:clear",
            "取消启用",
            true,
            None::<&str>,
        )?)?;
    } else if !active_provider_id(state, "codex").is_empty() {
        menu.append(&MenuItem::with_id(
            app,
            "tray:runtime:clear:codex",
            "取消启用",
            true,
            None::<&str>,
        )?)?;
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;
    append_provider_tray_items(app, menu, state, "codex")?;

    let accounts = state_array(state, "codexAccounts");
    if !accounts.is_empty() {
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }

    for account in accounts {
        let account_id = string_value(account.get("id"));
        let active = account.get("active").and_then(Value::as_bool) == Some(true);
        let disabled = account.get("disabled").and_then(Value::as_bool) == Some(true);
        let label = if active {
            format!("{}（已启用）", account_label(account))
        } else {
            account_label(account)
        };

        menu.append(&MenuItem::with_id(
            app,
            format!("tray:codex:account:enable:{}", account_id),
            label,
            !active && !disabled,
            None::<&str>,
        )?)?;
    }

    Ok(())
}

fn run_tray_action(app: &tauri::AppHandle, item_id: String) {
    let app_handle = app.clone();

    tauri::async_runtime::spawn(async move {
        let Some(state) = app_handle.try_state::<AppState>() else {
            return;
        };

        match state.handle_tray_action(app_handle.clone(), &item_id).await {
            Ok(next_state) => {
                if let Err(error) = update_tray_menu(&app_handle, &next_state) {
                    eprintln!("{error}");
                }
            }
            Err(error) => eprintln!("{error}"),
        }
    });
}

fn show_main_from_tray(app: &tauri::AppHandle) {
    let app_handle = app.clone();

    tauri::async_runtime::spawn(async move {
        if let Err(error) = app::show_main_panel(&app_handle, None) {
            eprintln!("{error}");
        }
    });
}

fn sync_quick_switch_from_window_event(app_handle: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        let Some(state) = app_handle.try_state::<AppState>() else {
            return;
        };
        let (app_settings, quick_switch_collapsed) = state.quick_switch_settings().await;
        if let Err(error) =
            app::sync_quick_switch_window(&app_handle, &app_settings, quick_switch_collapsed)
        {
            eprintln!("{error}");
        }
    });
}

fn build_tray_tooltip(state: &Value) -> String {
    let mut lines = vec!["Monkey Thief".to_string()];

    for cli in visible_cli_targets(state) {
        let cli_id = string_value(cli.get("id"));
        let cli_name = string_value(cli.get("name"));

        lines.push(format!("{}: {}", cli_name, active_cli_name(state, &cli_id)));
    }

    lines.join("\n")
}

fn active_cli_name(state: &Value, cli_id: &str) -> String {
    if cli_id == "codex" {
        if state
            .get("codexProxyState")
            .and_then(|proxy| proxy.get("enabled"))
            .and_then(Value::as_bool)
            == Some(true)
        {
            let target_id = state
                .get("codexProxyState")
                .and_then(|proxy| proxy.get("activeProviderId"))
                .and_then(Value::as_str)
                .unwrap_or("");

            if let Some(account_id) = target_id.strip_prefix("account:") {
                if let Some(account) = state_array(state, "codexAccounts")
                    .into_iter()
                    .find(|account| string_value(account.get("id")) == account_id)
                {
                    return format!("Proxy 接管中：{}", account_label(account));
                }
            }

            if let Some(provider) = state_array(state, "providers")
                .into_iter()
                .find(|provider| string_value(provider.get("id")) == target_id)
            {
                return format!("Proxy 接管中：{}", string_value(provider.get("name")));
            }

            return "Proxy 接管中".to_string();
        }

        if let Some(account) = active_codex_account(state) {
            return account_label(account);
        }
    }

    let provider_id = active_provider_id(state, cli_id);

    if provider_id.is_empty() {
        return "未启用".to_string();
    }

    state_array(state, "providers")
        .into_iter()
        .find(|provider| string_value(provider.get("id")) == provider_id)
        .map(|provider| string_value(provider.get("name")))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "未启用".to_string())
}

fn active_provider_id(state: &Value, cli_id: &str) -> String {
    state_array(state, "runtimeProfiles")
        .into_iter()
        .find(|profile| string_value(profile.get("cli")) == cli_id)
        .map(|profile| string_value(profile.get("providerId")))
        .unwrap_or_default()
}

fn active_codex_account(state: &Value) -> Option<&Value> {
    state_array(state, "codexAccounts")
        .into_iter()
        .find(|account| account.get("active").and_then(Value::as_bool) == Some(true))
}

fn runtime_model(state: &Value, provider: &Value, cli_id: &str) -> String {
    let runtime_config_model = provider
        .get("runtimeConfig")
        .and_then(|runtime_config| runtime_config.get("mainModel"))
        .and_then(Value::as_str)
        .unwrap_or("");

    if !runtime_config_model.is_empty() {
        return runtime_config_model.to_string();
    }

    let profile_model = state_array(state, "runtimeProfiles")
        .into_iter()
        .find(|profile| string_value(profile.get("cli")) == cli_id)
        .and_then(|profile| profile.get("model"))
        .and_then(Value::as_str)
        .unwrap_or("");

    if !profile_model.is_empty() {
        return profile_model.to_string();
    }

    let provider_id = string_value(provider.get("id"));

    state_array(state, "runtimeModels")
        .into_iter()
        .find(|model| string_value(model.get("providerId")) == provider_id)
        .and_then(|model| model.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn visible_cli_targets(state: &Value) -> Vec<&Value> {
    state_array(state, "cliTargets")
        .into_iter()
        .filter(|cli| {
            let cli_id = string_value(cli.get("id"));

            state
                .get("runtimeConfigSchemas")
                .and_then(|schemas| schemas.get(&cli_id))
                .and_then(|schema| schema.get("enabled"))
                .and_then(Value::as_bool)
                == Some(true)
        })
        .collect()
}

fn account_label(account: &Value) -> String {
    let name = first_text(account.get("email"), account.get("accountId"), "Codex 账号");
    let plan = first_text(account.get("plan"), None, "未知套餐");

    format!("{} · {}", name, plan)
}

fn first_text(first: Option<&Value>, second: Option<&Value>, fallback: &str) -> String {
    let first_text = string_value(first);

    if !first_text.is_empty() {
        return first_text;
    }

    let second_text = string_value(second);

    if !second_text.is_empty() {
        return second_text;
    }

    fallback.to_string()
}

fn state_array<'a>(state: &'a Value, key: &str) -> Vec<&'a Value> {
    state
        .get(key)
        .and_then(Value::as_array)
        .map(|items| items.iter().collect())
        .unwrap_or_default()
}

fn string_value(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

pub fn reset_close_dialog_open() {
    CLOSE_DIALOG_OPEN.store(false, Ordering::SeqCst);
}
