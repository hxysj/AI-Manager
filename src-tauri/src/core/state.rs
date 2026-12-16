use crate::api::{
    app, app_logs, assistant, claude_desktop, codex_account, data, git_tool, google_account, image_workbench,
    lan_share, local_models, multi_protocol_gateway, network_quality, proxy, repos, rules,
    runtime_provider, service_provider, screenshot, sessions, settings, skills, system, tools, translation, usage,
};
use crate::core::error::ManagerError;
use crate::core::paths::{
    ensure_app_directories, resolve_app_paths, AppPaths, DEFAULT_USER_DATA_PATH,
};
use crate::core::provider_store;
use crate::core::settings::{load_app_settings, AppSettings};
use crate::core::storage_state::{create_initial_state, refresh_runtime_provider_state};
use futures_util::future::{select, Either};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{Mutex, RwLock};
use tokio_util::sync::CancellationToken;

pub struct ManagerState {
    user_data_path: PathBuf,
    workspace_root: PathBuf,
    resource_dir: PathBuf,
    paths: AppPaths,
    app_settings: AppSettings,
    quick_switch_collapsed: bool,
    data_backup_cache: data::DataBackupCache,
    codex_login_cache: codex_account::CodexLoginCache,
    google_login: google_account::GoogleLogin,
    proxy_server_registry: proxy::ProxyServerRegistry,
    gateway_server_registry: multi_protocol_gateway::GatewayServerRegistry,
    service_gateway_registry: multi_protocol_gateway::GatewayServerRegistry,
    desktop_manager: claude_desktop::DesktopManager,
    lan_share_registry: lan_share::LanShareServerRegistry,
    state: Value,
}

pub struct AppState {
    manager: Mutex<ManagerState>,
    input_share: lan_share::LanShareServerRegistry,
    user_data_path: PathBuf,
    close_action: RwLock<String>,
    git_tool_lock: Mutex<()>,
    local_models: local_models::LocalModelService,
    assistant: assistant::AssistantService,
    assistant_sync: Mutex<()>,
    quick_notes: crate::api::quick_notes::QuickNotesService,
    web_mcp: crate::api::web_mcp::WebMcp,
    cloud_preview: Mutex<Option<(String, CancellationToken)>>,
}

fn simo_skill_bundle(workspace_root: &Path, resource_dir: &Path) -> PathBuf {
    if cfg!(debug_assertions) {
        workspace_root.join("src-tauri/resources/simo-browser-control")
    } else {
        resource_dir.join("assets/simo-browser-control")
    }
}

impl AppState {
    pub async fn show_assistant_reply(&self, app: &AppHandle, visible: bool) -> Result<bool, ManagerError> {
        let settings = self.manager.lock().await.app_settings.clone();
        app::show_assistant_reply(app, &settings, visible)
    }

    pub async fn shutdown_assistant(&self) {
        let _guard = self.assistant_sync.lock().await;
        self.assistant.shutdown().await;
    }

    pub async fn restore_web_mcp(&self) {
        let paths = self.manager.lock().await.paths.clone();
        self.web_mcp.restore(&paths).await;
    }

    pub async fn shutdown_web_mcp(&self) {
        self.web_mcp.shutdown().await;
    }

    pub async fn tick_quick_note_reminders(&self,app: &AppHandle) -> Result<(),ManagerError> {
        let paths=self.manager.lock().await.paths.clone();
        crate::api::quick_notes::reminders::tick(app,&paths)
    }

    pub(crate) async fn assistant_context(&self) -> assistant::AssistantContext {
        let manager = self.manager.lock().await;
        assistant::AssistantContext {
            paths: manager.paths.clone(),
            workspace_root: manager.workspace_root.clone(),
            resource_dir: manager.resource_dir.clone(),
            cli_targets: manager.state["cliTargets"].clone(),
            settings: manager.app_settings.agents.assistant.clone(),
            local_models: self.local_models.clone(),
        }
    }

    pub(crate) async fn install_simo_bundled_skill(
        &self,
        app: &AppHandle,
    ) -> Result<Value, ManagerError> {
        let mut manager = self.manager.lock().await;
        let manager = &mut *manager;
        let bundle = simo_skill_bundle(&manager.workspace_root, &manager.resource_dir);
        let result = skills::import_simo_bundled_skill(
            &manager.paths,
            &mut manager.state,
            &bundle,
        )
        .await?;
        manager.emit_state_changed(app)?;
        Ok(result)
    }

    pub(crate) async fn simo_bundled_skill_status(&self) -> Result<Value, ManagerError> {
        let manager = self.manager.lock().await;
        skills::simo_bundled_skill_status(&manager.paths, &manager.state)
    }

    pub(crate) async fn simo_skill_bundle(&self) -> PathBuf {
        let manager = self.manager.lock().await;
        simo_skill_bundle(&manager.workspace_root, &manager.resource_dir)
    }

    pub async fn sync_assistant(&self, app: AppHandle) {
        // 启停串行后再读取最新配置，快速切换开关不会用旧配置重启后台。
        let _guard = self.assistant_sync.lock().await;
        let context = self.assistant_context().await;
        assistant::desktop::sync(&app, &context.settings);
        if !context.settings.enabled {
            self.show_assistant_reply(&app, false).await.ok();
        }
        if let Err(error) = self.assistant.sync(&app, &context).await {
            let _ = app_logs::record_background_error(self.user_data_path(), "assistant:startup", error).await;
        }
    }

    pub fn new(manager: ManagerState) -> Self {
        let close_action = manager.app_settings.system.close_action.clone();

        Self {
            user_data_path: manager.user_data_path.clone(),
            manager: Mutex::new(manager),
            input_share: lan_share::LanShareServerRegistry::for_input_share(),
            close_action: RwLock::new(close_action),
            git_tool_lock: Mutex::new(()),
            local_models: local_models::LocalModelService::default(),
            assistant: assistant::AssistantService::default(),
            assistant_sync: Mutex::new(()),
            quick_notes: Default::default(),
            web_mcp: Default::default(),
            cloud_preview: Mutex::new(None),
        }
    }

    pub fn dispatch<'a>(
        &'a self,
        app: AppHandle,
        channel: &'a str,
        payload: Option<Value>,
    ) -> futures_util::future::BoxFuture<'a, Result<Value, ManagerError>> {
        // 恢复链路独立进入备份处理，避免通用分发的异步状态叠加到 IPC 调用栈。
        match channel {
            "data:preview-restore" | "data:restore" | "data:local-backup-preview"
            | "data:local-backup-restore" | "data:cloud-pull" => {
                Box::pin(self.dispatch_restore(app, channel, payload))
            }
            "data:cloud-preview" => Box::pin(self.preview_cloud_backup(app, payload.unwrap_or(Value::Null))),
            "data:cloud-preview-cancel" => Box::pin(async move {
                let pending = self.cloud_preview.lock().await;
                if let Some((id, token)) = pending.as_ref() {
                    if payload.as_ref().and_then(|value| value["previewId"].as_str()) == Some(id.as_str()) {
                        token.cancel();
                    }
                }
                Ok(Value::Null)
            }),
            _ => Box::pin(self.dispatch_general(app, channel, payload)),
        }
    }

    async fn preview_cloud_backup(&self, app: AppHandle, payload: Value) -> Result<Value, ManagerError> {
        let preview_id = payload["previewId"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let cancel = CancellationToken::new();
        {
            let mut pending = self.cloud_preview.lock().await;
            if pending.is_some() {
                return Err(ManagerError::System("已有云端备份预览正在进行".into()));
            }
            *pending = Some((preview_id.clone(), cancel.clone()));
        }

        let emit = |stage: &str, received: u64, total: Option<u64>| {
            let _ = app.emit("data:cloud-preview-progress", json!({
                "previewId": preview_id, "stage": stage, "received": received, "total": total
            }));
        };
        emit("reading", 0, None);
        let result = match select(
            Box::pin(cancel.cancelled()),
            Box::pin(async {
                // 下载和重试期间释放应用状态锁，取得备份后再与最新本地数据比对。
                let mut last_progress = None::<Instant>;
                let (config, content) = data::read_cloud_restore_backup(payload, |received, total| {
                    if received == 0 || total == Some(received)
                        || last_progress.is_none_or(|time| time.elapsed() >= Duration::from_millis(150))
                    {
                        last_progress = Some(Instant::now());
                        emit("downloading", received, total);
                    }
                }).await?;
                let downloaded = content.len() as u64;
                emit("comparing", downloaded, Some(downloaded));
                let mut manager = self.manager.lock().await;
                let manager = &mut *manager;
                data::preview_cloud_backup_restore(
                    &manager.paths, &manager.app_settings, &mut manager.data_backup_cache,
                    config, content,
                ).await
            }),
        ).await {
            Either::Left(_) => Ok(json!({"canceled": true})),
            Either::Right((result, _)) => result,
        };
        *self.cloud_preview.lock().await = None;
        result
    }

    async fn dispatch_restore(
        &self,
        app: AppHandle,
        channel: &str,
        payload: Option<Value>,
    ) -> Result<Value, ManagerError> {
        let mut guard = self.manager.lock().await;
        let manager = &mut *guard;
        let restoring = matches!(channel, "data:restore" | "data:local-backup-restore" | "data:cloud-pull");
        if restoring {
            manager.preserve_pending_usage_provider_bindings().await?;
        }
        let payload = payload.unwrap_or_else(|| json!({}));
        let result = match channel {
            "data:preview-restore" => data::preview_data_backup_restore(
                &app, &manager.paths, &manager.app_settings, &mut manager.data_backup_cache,
            ).await,
            "data:restore" => data::restore_data_backup(
                &manager.paths, &mut manager.app_settings, &mut manager.state,
                &mut manager.data_backup_cache, payload,
            ).await,
            "data:local-backup-preview" => data::preview_local_backup_restore(
                &manager.user_data_path, &manager.paths, &manager.app_settings,
                &mut manager.data_backup_cache, payload,
            ).await,
            "data:local-backup-restore" => data::restore_local_backup(
                &manager.user_data_path, &manager.paths, &mut manager.app_settings, &mut manager.state,
                &mut manager.data_backup_cache, payload,
            ).await,
            "data:cloud-pull" => data::pull_cloud_backup(
                &manager.paths, &mut manager.app_settings, &mut manager.state,
                &mut manager.data_backup_cache, payload,
            ).await,
            _ => return Err(ManagerError::UnknownChannel(channel.into())),
        };
        if restoring {
            self.web_mcp.reconcile_chatgpt(&manager.paths).await?;
            if result.is_ok() {
                runtime_provider::capture_key_bindings(&manager.paths)?;
                app_logs::configure(manager.app_settings.system.log_enabled).await;
            }
        }
        result
    }

    async fn dispatch_general(
        &self,
        app: AppHandle,
        channel: &str,
        payload: Option<Value>,
    ) -> Result<Value, ManagerError> {
        if channel == "input-share:action" {
            let paths = self.manager.lock().await.paths.clone();
            return lan_share::input_share_command(
                app, &self.input_share, &paths, payload.unwrap_or_else(|| json!({})),
            ).await;
        }
        if let Some(action) = channel.strip_prefix("web-mcp:") {
            let paths = self.manager.lock().await.paths.clone();
            return self.web_mcp.dispatch(&paths, action, payload.unwrap_or(Value::Null)).await;
        }
        // 上传独立进入备份流程，避开通用业务分发的深调用栈。
        if channel == "data:cloud-push" {
            let mut manager = self.manager.lock().await;
            let manager = &mut *manager;
            return data::push_cloud_backup(
                &manager.paths,
                &mut manager.app_settings,
                &mut manager.state,
                &mut manager.data_backup_cache,
                payload.unwrap_or_else(|| json!({})),
            )
            .await;
        }
        let calendar_usage = channel == "usage:stats"
            && payload.as_ref().is_some_and(|value| value["statsScope"] == "calendar");
        if calendar_usage || channel == "quick-notes:calendar-entries" {
            // 日历查询只读取本地数据库，获取路径后释放应用状态锁。
            let paths = self.manager.lock().await.paths.clone();
            let input = payload.unwrap_or_else(|| json!({}));
            return tauri::async_runtime::spawn_blocking(move || {
                if calendar_usage {
                    usage::stats_response(&paths, input)
                } else if input.is_object() {
                    crate::core::quick_notes_store::dispatch(&paths, "calendar-entries", &input)
                } else {
                    Err(crate::core::quick_notes_store::fail("速记参数必须为对象"))
                }
            })
            .await
            .map_err(|error| ManagerError::System(error.to_string()))?;
        }
        if let Some(action)=channel.strip_prefix("quick-notes:") {
            let context=self.assistant_context().await;
            return self.quick_notes.dispatch(app,context,action,payload.unwrap_or_else(||json!({}))).await;
        }
        // 模型运行与工具回调不持有全局业务锁，窗口和设置仍可独立响应。
        if let Some(action) = channel.strip_prefix("assistant:") {
            let context = self.assistant_context().await;
            if action == "register-model" {
                let paths = context.paths.clone();
                let result = self.assistant.dispatch(app.clone(), context, action, payload.unwrap_or_else(|| json!({}))).await?;
                let mut manager = self.manager.lock().await;
                if manager.paths.storage_files.database == paths.storage_files.database
                    && crate::core::service_provider_store::active(&paths)?
                {
                    refresh_runtime_provider_state(&paths, &mut manager.state)?;
                    manager.emit_state_changed(&app)?;
                }
                return Ok(result);
            }
            return self.assistant.dispatch(app, context, action, payload.unwrap_or_else(|| json!({}))).await;
        }
        if channel == "settings:save" && payload.as_ref().is_some_and(|item| item["agents"].get("assistant").is_some()) {
            let mut manager = self.manager.lock().await;
            let result = manager.dispatch(app.clone(), channel, payload).await?;
            let close_action = manager.app_settings.system.close_action.clone();
            drop(manager);
            *self.close_action.write().await = close_action;
            self.sync_assistant(app).await;
            return Ok(result);
        }
        // 模型下载只使用目录快照，不持有全局应用状态锁。
        if let Some(action) = channel.strip_prefix("local-models:") {
            let paths = self.manager.lock().await.paths.clone();
            return self
                .local_models
                .dispatch(&app, &paths, action, payload.unwrap_or_else(|| json!({})))
                .await;
        }
        // Git 写操作串行执行；远程同步仅持有路径快照，不阻塞应用状态。
        if channel.starts_with("git-tool:") {
            let _git_guard = self.git_tool_lock.lock().await;
            if matches!(
                channel,
                "git-tool:status"
                    | "git-tool:worktree-diff"
                    | "git-tool:branch-diff"
                    | "git-tool:commit-authors"
                    | "git-tool:revision-preview"
                    | "git-tool:operation"
            ) {
                let manager = self.manager.lock().await;
                let paths = manager.paths.clone();
                let repos = manager.state["repos"].clone();
                drop(manager);
                let payload = payload.unwrap_or_else(|| json!({}));
                return match channel {
                    "git-tool:status" => git_tool::get_status(&paths, &repos, payload).await,
                    "git-tool:worktree-diff" => {
                        git_tool::get_worktree_diff(&paths, &repos, payload).await
                    }
                    "git-tool:branch-diff" => {
                        git_tool::get_branch_diff(&paths, &repos, payload).await
                    }
                    "git-tool:commit-authors" => {
                        git_tool::list_commit_authors(&paths, &repos, payload).await
                    }
                    "git-tool:revision-preview" => {
                        git_tool::preview_revision(&paths, &repos, payload).await
                    }
                    _ => git_tool::execute_operation(&paths, &repos, payload).await,
                };
            }
            return self
                .manager
                .lock()
                .await
                .dispatch(app, channel, payload)
                .await;
        }
        // 文件传输仅持有快照，限速等待期间不阻塞其他页面。
        if matches!(
            channel,
            "lan-share:send-message"
                | "lan-share:retry-message"
                | "lan-share:add-files"
                | "lan-share:file-info"
        ) {
            let (registry, paths) = {
                let manager = self.manager.lock().await;
                (manager.lan_share_registry.clone(), manager.paths.clone())
            };
            let payload = payload.unwrap_or_else(|| json!({}));
            return match channel {
                "lan-share:send-message" => {
                    lan_share::send_message(app, &registry, &paths, payload).await
                }
                "lan-share:retry-message" => {
                    lan_share::retry_message(app, &registry, &paths, payload).await
                }
                "lan-share:file-info" => lan_share::file_info(payload).await,
                _ => {
                    let result = lan_share::add_files(&registry, &paths, payload).await?;
                    lan_share::broadcast_files_changed(&registry).await?;
                    self.manager.lock().await.emit_state_changed(&app)?;
                    Ok(result)
                }
            };
        }
        // 网络诊断不持有应用状态锁，避免慢端点阻塞其他页面。
        if let Some(action) = channel.strip_prefix("network-quality:") {
            return network_quality::dispatch(&app, action, payload.unwrap_or_else(|| json!({})))
                .await;
        }
        if channel == "traffic-monitor:snapshot" {
            return crate::api::traffic_monitor::snapshot().await;
        }
        if channel == "traffic-monitor:installed-apps" {
            return crate::api::traffic_monitor::installed_apps().await;
        }
        if channel == "traffic-monitor:app-icons" {
            return crate::api::traffic_monitor::app_icons(payload.unwrap_or_default()).await;
        }
        if channel == "traffic-monitor:check-proxy" {
            return crate::api::traffic_monitor::check_proxy(payload.unwrap_or_default()).await;
        }
        if channel == "traffic-monitor:get-profile" {
            return crate::api::traffic_monitor::get_profile(self.user_data_path()).await;
        }
        if channel == "traffic-monitor:save-profile" {
            return crate::api::traffic_monitor::save_profile(self.user_data_path(), payload.unwrap_or_default()).await;
        }
        if channel == "traffic-monitor:preview-rule" {
            return crate::api::traffic_monitor::preview_rule(payload.unwrap_or_default());
        }
        // 各官方账号独立查询额度，在网络请求期间不持有应用状态锁。
        if channel == "service-provider:refresh-quota" {
            let paths = self.manager.lock().await.paths.clone();
            let payload = payload.unwrap_or_else(|| json!({}));
            let result = service_provider::refresh_quota(
                &paths,
                payload["providerId"].as_str().unwrap_or(""),
            )
            .await;
            let mut manager = self.manager.lock().await;
            if manager.paths.storage_files.database == paths.storage_files.database
                && crate::core::service_provider_store::active(&paths)?
            {
                refresh_runtime_provider_state(&paths, &mut manager.state)?;
                manager.emit_state_changed(&app)?;
            }
            return result;
        }
        // Google 额度刷新释放应用锁，外部接口较慢时不阻塞其他页面。
        if channel == "google-account:refresh" {
            let paths = self.manager.lock().await.paths.clone();
            if crate::core::service_provider_store::active(&paths)? {
                return Err(ManagerError::System("共享网关模式已停用旧 Google 来源".into()));
            }
            let payload = payload.unwrap_or_else(|| json!({}));
            let result =
                google_account::refresh(&paths, payload["providerId"].as_str().unwrap_or("")).await;
            let mut manager = self.manager.lock().await;
            manager.refresh_state().await?;
            manager.emit_state_changed(&app)?;
            return result;
        }
        // 大型 JSON 词库展开和搜索在阻塞线程执行，不占用应用状态锁。
        if channel.starts_with("tools:image-prompts-") {
            let manager = self.manager.lock().await;
            let paths = manager.paths.clone();
            let seed_path = if cfg!(debug_assertions) {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../assets/image-prompts/gpt-image-2-prompts.json")
            } else {
                manager
                    .resource_dir
                    .join("assets/image-prompts/gpt-image-2-prompts.json")
            };
            drop(manager);
            let channel = channel.to_string();
            return tauri::async_runtime::spawn_blocking(move || {
                crate::core::image_prompt_store::dispatch(
                    &paths,
                    &seed_path,
                    &channel,
                    payload.unwrap_or_else(|| json!({})),
                )
            })
            .await
            .map_err(|error| ManagerError::System(error.to_string()))?;
        }
        // 图片读取与导出只需路径快照，不占用整个应用的状态锁。
        if matches!(
            channel,
            "tools:image-clear-results"
                | "tools:image-history"
                | "tools:image-list"
                | "tools:image-wait"
                | "tools:image-previews"
                | "tools:image-detail"
                | "tools:image-inputs"
                | "tools:image-delete"
                | "tools:image-cancel"
                | "tools:image-export"
                | "tools:image-task-export"
                | "tools:image-task-import"
                | "tools:image-web-conversations"
        ) {
            let paths = self.manager.lock().await.paths.clone();
            let payload = payload.unwrap_or_else(|| json!({}));
            return match channel {
                "tools:image-history" => crate::core::image_store::history(&paths),
                "tools:image-web-conversations" => {
                    crate::core::image_store::list_web_conversations(&paths)
                }
                "tools:image-list" => tauri::async_runtime::spawn_blocking(move || {
                    crate::core::image_store::list(&paths, &payload)
                })
                .await
                .map_err(|error| ManagerError::System(error.to_string()))?,
                "tools:image-wait" => image_workbench::wait_tasks(&paths, payload).await,
                "tools:image-previews" => tauri::async_runtime::spawn_blocking(move || {
                    crate::core::image_store::previews(
                        &paths,
                        &serde_json::from_value::<Vec<String>>(payload["ids"].clone())?,
                    )
                })
                .await
                .map_err(|error| ManagerError::System(error.to_string()))?,
                "tools:image-detail" => {
                    crate::core::image_store::detail(&paths, payload["id"].as_str().unwrap_or(""))
                }
                "tools:image-inputs" => {
                    crate::core::image_store::inputs(&paths, payload["id"].as_str().unwrap_or(""))
                }
                "tools:image-clear-results" => crate::core::image_store::clear_results(
                    &paths,
                    &serde_json::from_value::<Vec<String>>(payload["ids"].clone())?,
                ),
                "tools:image-delete" => {
                    let ids = serde_json::from_value::<Vec<String>>(payload["ids"].clone())?;
                    let result = crate::core::image_store::delete(&paths, &ids)?;
                    image_workbench::notify_deleted_tasks(&ids);
                    Ok(result)
                }
                "tools:image-cancel" => {
                    let ids = serde_json::from_value::<Vec<String>>(payload["ids"].clone())?;
                    let recoverable = payload["recoverable"] == true;
                    let result = crate::core::image_store::cancel(&paths, &ids, recoverable)?;
                    for task in result["items"].as_array().unwrap() {
                        image_workbench::publish_task(&app, task);
                    }
                    Ok(result)
                }
                "tools:image-task-export" => {
                    image_workbench::export_task_bundle(&paths, payload).await
                }
                "tools:image-task-import" => {
                    image_workbench::import_task_bundle(&paths, payload).await
                }
                _ => image_workbench::export(&app, &paths, payload).await,
            };
        }
        if matches!(
            channel,
            "tools:image-task-cloud-push" | "tools:image-task-cloud-pull"
        ) {
            let manager = self.manager.lock().await;
            let paths = manager.paths.clone();
            let koofr_sync = manager.app_settings.koofr_sync.clone();
            drop(manager);
            let payload = payload.unwrap_or_else(|| json!({}));
            return match channel {
                "tools:image-task-cloud-push" => {
                    image_workbench::push_task_bundle_to_koofr(&paths, &koofr_sync, payload).await
                }
                _ => {
                    image_workbench::pull_task_bundle_from_koofr(&paths, &koofr_sync, payload).await
                }
            };
        }
        // 模型请求可能持续较久，快照后释放状态锁，让其他页面和设置保持可用。
        if matches!(
            channel,
            "tools:image-models"
                | "tools:image-quota"
                | "tools:image-submit"
                | "tools:image-submit-batch"
                | "tools:image-resume"
                | "tools:image-web-conversations-delete"
        ) {
            let manager = self.manager.lock().await;
            let paths = manager.paths.clone();
            let cli_targets = manager.state["cliTargets"].clone();
            drop(manager);
            let payload = payload.unwrap_or_else(|| json!({}));
            return match channel {
                "tools:image-submit" => {
                    image_workbench::submit(&app, &paths, &cli_targets, payload).await
                }
                "tools:image-submit-batch" => {
                    image_workbench::submit_batch(&app, &paths, &cli_targets, payload).await
                }
                "tools:image-resume" => {
                    image_workbench::resume(&app, &paths, &cli_targets, payload).await
                }
                "tools:image-quota" => image_workbench::quota(&paths, &cli_targets, payload).await,
                "tools:image-web-conversations-delete" => {
                    image_workbench::delete_web_conversations(&paths, &cli_targets, payload).await
                }
                _ => image_workbench::models(&paths, payload).await,
            };
        }
        if channel == "screenshot:ocr" {
            let manager = self.manager.lock().await;
            let paths = manager.paths.clone();
            let cli_targets = manager.state["cliTargets"].clone();
            drop(manager);
            return screenshot::ocr::recognize(
                &app,
                &paths,
                &cli_targets,
                &self.local_models,
                payload.unwrap_or_else(|| json!({})),
            )
            .await;
        }
        if channel == "translation:translate" {
            let manager = self.manager.lock().await;
            let paths = manager.paths.clone();
            let workspace_root = manager.workspace_root.clone();
            let resource_dir = manager.resource_dir.clone();
            let cli_targets = manager.state["cliTargets"].clone();
            let settings = manager.app_settings.agents.translation.clone();
            drop(manager);
            let result = translation::translate_text(
                &paths,
                &workspace_root,
                &resource_dir,
                &cli_targets,
                &settings,
                &self.local_models,
                payload.unwrap_or_else(|| json!({})),
            )
            .await;
            let _ = app.emit("translation:changed", json!({}));
            return result;
        }
        let mut manager = self.manager.lock().await;
        let result = manager.dispatch(app, channel, payload).await;
        if result.is_ok()
            && matches!(
                channel,
                "provider:save"
                    | "provider:delete"
                    | "claude-desktop:save"
                    | "claude-desktop:delete"
                    | "claude-desktop:import"
            )
        {
            runtime_provider::capture_key_bindings(&manager.paths)?;
        }
        let close_action = matches!(channel, "settings:save" | "app:close-action")
            .then(|| manager.app_settings.system.close_action.clone());
        drop(manager);

        if result.is_ok() {
            if let Some(close_action) = close_action {
                *self.close_action.write().await = close_action;
            }
        }

        result
    }

    pub fn user_data_path(&self) -> &Path {
        // 数据根目录在启动时确定，截图等独立服务记日志时不必等待业务锁。
        &self.user_data_path
    }

    pub async fn close_action(&self) -> String {
        self.close_action.read().await.clone()
    }

    pub async fn quick_switch_settings(&self) -> (AppSettings, bool) {
        let manager = self.manager.lock().await;

        (manager.app_settings.clone(), manager.quick_switch_collapsed)
    }

    pub async fn create_local_backup_if_due(&self) -> Result<bool, ManagerError> {
        let (user_data_path, paths, app_settings) = {
            let mut manager = self.manager.lock().await;
            let backup = &manager.app_settings.local_backup;
            if !backup.enabled
                || runtime_provider::now_millis().saturating_sub(backup.last_backup_at)
                    < backup.interval_minutes * 60 * 1000
                || !manager.data_backup_cache.begin_local_backup()
            {
                return Ok(false);
            }
            (
                manager.user_data_path.clone(),
                manager.paths.clone(),
                manager.app_settings.clone(),
            )
        };
        let backup_data_path = paths.user_data_path.clone();
        let backup_result = tauri::async_runtime::spawn_blocking(move || {
            tauri::async_runtime::block_on(data::create_local_backup_snapshot(
                &user_data_path,
                &paths,
                &app_settings,
            ))
        })
        .await
        .map_err(|error| ManagerError::System(error.to_string()));
        let mut manager = self.manager.lock().await;
        manager.data_backup_cache.finish_local_backup();
        let backup = backup_result??;
        if manager.paths.user_data_path != backup_data_path {
            return Ok(false);
        }
        let mut app_settings = manager.app_settings.clone();
        app_settings.local_backup.last_backup_at = app_settings
            .local_backup
            .last_backup_at
            .max(backup["createdAt"].as_u64().unwrap_or(0));
        crate::core::settings::write_json_file(
            Path::new(&app_settings.settings_file_path),
            &crate::core::settings::serialize_app_settings(&app_settings),
        )
        .await?;
        manager.app_settings = app_settings;
        manager.state["appSettings"] = serde_json::to_value(&manager.app_settings)?;
        Ok(true)
    }

    pub async fn start_enabled_proxy_servers(&self) -> Result<(), ManagerError> {
        let manager = self.manager.lock().await;

        if crate::core::service_provider_store::active(&manager.paths)? {
            multi_protocol_gateway::service::start(&manager.service_gateway_registry, &manager.paths).await?;
            return multi_protocol_gateway::start_enabled(
                &manager.gateway_server_registry,
                &manager.paths,
                &manager.state["cliTargets"],
            ).await;
        }
        let google_result = google_account::start_enabled(&manager.paths).await;
        let desktop_result = manager.desktop_manager.start_enabled(&manager.paths).await;
        let gateway_result = multi_protocol_gateway::start_enabled(
            &manager.gateway_server_registry,
            &manager.paths,
            &manager.state["cliTargets"],
        )
        .await;

        proxy::start_enabled_servers(
            &manager.proxy_server_registry,
            &manager.paths,
            &manager.state["cliTargets"],
        )
        .await?;
        desktop_result?;
        google_result?;
        gateway_result
    }

    pub async fn upload_lan_share_chunk(
        &self,
        metadata: String,
        bytes: Vec<u8>,
    ) -> Result<Value, ManagerError> {
        let (registry, paths) = {
            let manager = self.manager.lock().await;
            (manager.lan_share_registry.clone(), manager.paths.clone())
        };
        lan_share::upload_local_chunk(&registry, &paths, &metadata, bytes).await
    }

    pub async fn start_lan_share_service(&self, app: AppHandle) -> Result<(), ManagerError> {
        let (registry, paths) = {
            let manager = self.manager.lock().await;
            (manager.lan_share_registry.clone(), manager.paths.clone())
        };
        let _ = lan_share::start_service(app, &registry, &paths, Value::Null).await?;
        Ok(())
    }

    pub async fn restore_input_share_service(&self) -> Result<(), ManagerError> {
        let paths = self.manager.lock().await.paths.clone();
        lan_share::restore_input_share(&self.input_share, &paths).await
    }

    pub async fn state_snapshot(&self) -> Value {
        let manager = self.manager.lock().await;

        manager.state.clone()
    }

    pub async fn handle_tray_action(
        &self,
        app: AppHandle,
        item_id: &str,
    ) -> Result<Value, ManagerError> {
        let mut manager = self.manager.lock().await;

        manager.handle_tray_action(app, item_id).await
    }
}

impl ManagerState {
    pub fn new(app: &AppHandle) -> Result<Self, ManagerError> {
        let tauri_app_data_path = app
            .path()
            .app_data_dir()
            .map_err(|error| ManagerError::Path(error.to_string()))?;
        let settings_file_path = PathBuf::from(DEFAULT_USER_DATA_PATH).join("app-settings.json");
        let mut app_settings = load_app_settings(settings_file_path.clone())?;
        if app_settings.desktop.initialize_care()? {
            // 老版本已经启用的桌宠在第一次启动新版时补齐存档。
            let saved = crate::core::settings::serialize_app_settings(&app_settings);
            std::fs::write(&settings_file_path, format!("{}\n", serde_json::to_string_pretty(&saved)?))?;
        }
        app_logs::set_enabled(app_settings.system.log_enabled);
        let user_data_path = PathBuf::from(&app_settings.data_path);
        migrate_tauri_app_data(&tauri_app_data_path, &user_data_path)?;
        let paths = resolve_app_paths(&user_data_path);
        crate::core::translation_store::initialize(&paths)?;
        crate::core::quick_notes_store::initialize(&paths)?;
        crate::core::image_prompt_store::initialize(&paths)?;
        crate::core::image_store::initialize(&paths)?;
        service_provider::recover(&paths)?;
        let state = create_initial_state(&paths, &app_settings)?;
        let workspace_root = translation::workspace_root_from_current_dir()?;
        let resource_dir = app
            .path()
            .resource_dir()
            .map_err(|error| ManagerError::Path(error.to_string()))?;

        std::fs::create_dir_all(&user_data_path)?;
        runtime_provider::capture_key_bindings(&paths)?;

        Ok(Self {
            user_data_path,
            workspace_root,
            resource_dir,
            paths,
            app_settings,
            quick_switch_collapsed: true,
            data_backup_cache: data::DataBackupCache::new(),
            codex_login_cache: codex_account::CodexLoginCache::new(),
            google_login: google_account::GoogleLogin::default(),
            proxy_server_registry: proxy::ProxyServerRegistry::new(),
            gateway_server_registry: multi_protocol_gateway::GatewayServerRegistry::new(),
            service_gateway_registry: multi_protocol_gateway::GatewayServerRegistry::new(),
            desktop_manager: claude_desktop::DesktopManager::new(),
            lan_share_registry: lan_share::LanShareServerRegistry::new(),
            state,
        })
    }

    pub fn app_settings(&self) -> &AppSettings {
        &self.app_settings
    }

    pub fn quick_switch_collapsed(&self) -> bool {
        self.quick_switch_collapsed
    }

    pub async fn dispatch(
        &mut self,
        app: AppHandle,
        channel: &str,
        payload: Option<Value>,
    ) -> Result<Value, ManagerError> {
        if let Some(action) = channel.strip_prefix("desktop-pet:") {
            let input = payload.unwrap_or_else(|| json!({}));
            let (result, desktop) = crate::api::desktop_pet::dispatch(
                &self.paths,
                &self.app_settings.desktop,
                action,
                &input,
            ).await?;
            if let Some(desktop) = desktop {
                let mut next = self.app_settings.clone();
                next.desktop = desktop;
                crate::core::settings::write_json_file(
                    Path::new(&next.settings_file_path),
                    &crate::core::settings::serialize_app_settings(&next),
                ).await?;
                self.app_settings = next;
                self.state["appSettings"] = serde_json::to_value(&self.app_settings)?;
                app.emit("state:changed", json!({"appSettings":self.state["appSettings"]}))
                    .map_err(|error| ManagerError::System(error.to_string()))?;
            }
            return Ok(result);
        }
        if let Some(action) = channel.strip_prefix("service-provider:") {
            let payload = payload.unwrap_or_else(|| json!({}));
            if matches!(action, "antigravity-open" | "antigravity-apply") {
                return crate::api::antigravity::dispatch(&self.paths, action, &payload).await;
            }
            if action == "refresh-agents" {
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                return Ok(self.state["serviceProviders"].clone());
            }
            if action == "login" {
                return codex_account::start_login(&app, &self.paths, &self.codex_login_cache,
                    &self.state["cliTargets"], payload).await;
            }
            if action == "cancel-login" {
                let result = codex_account::cancel_login(&self.paths, &self.codex_login_cache).await?;
                app.emit("state:changed", &result)
                    .map_err(|error| ManagerError::System(error.to_string()))?;
                return Ok(result);
            }
            if matches!(action, "google-login" | "google-login-state" | "google-cancel-login") {
                if !crate::core::service_provider_store::active(&self.paths)? {
                    return Err(ManagerError::System("请先启用服务商配置中心".into()));
                }
                let result = match action {
                    "google-login" => self.google_login.start(&app, &self.paths, payload).await?,
                    "google-cancel-login" => self.google_login.cancel().await,
                    _ => self.google_login.state().await,
                };
                if result["status"] == "success" {
                    self.refresh_state().await?;
                    self.emit_state_changed(&app)?;
                }
                return Ok(result);
            }
            if action == "switch-backend" {
                if self.codex_login_cache.state().await.is_some_and(|v|v["status"]=="pending")
                    || self.google_login.state().await["status"] == "pending" {
                    return Err(ManagerError::System("官方登录尚未结束，请完成或取消登录后切换模式".into()));
                }
                let backend = payload["backend"].as_str().unwrap_or("");
                if backend == "service" && !crate::core::service_provider_store::active(&self.paths)? {
                    self.preserve_pending_usage_provider_bindings().await?;
                }
                let result = async {
                if backend == "service" {
                    multi_protocol_gateway::service::start(&self.service_gateway_registry, &self.paths).await?;
                }
                service_provider::switch_backend(&self.paths, backend)?;
                if backend == "service" {
                    self.proxy_server_registry.stop("codex").await;
                    self.proxy_server_registry.stop("claude").await;
                    self.proxy_server_registry.stop_provider_instances().await;
                    self.desktop_manager.stop().await;
                    for provider in self.state["providers"].as_array().into_iter().flatten().filter(|p|p["type"]=="google-account") {
                        crate::api::google_gateway::stop(&self.paths,provider["id"].as_str().unwrap_or("")).await;
                    }
                    multi_protocol_gateway::start_enabled(&self.gateway_server_registry,&self.paths,&self.state["cliTargets"]).await?;
                } else {
                    self.service_gateway_registry.stop().await;
                    google_account::start_enabled(&self.paths).await?;
                    multi_protocol_gateway::start_enabled(&self.gateway_server_registry,&self.paths,&self.state["cliTargets"]).await?;
                    proxy::start_enabled_servers(&self.proxy_server_registry,&self.paths,&self.state["cliTargets"]).await?;
                    self.desktop_manager.start_enabled(&self.paths).await?;
                }
                Ok::<_, ManagerError>(())
                }.await;
                if result.is_err() && backend == "service" && !crate::core::service_provider_store::active(&self.paths)? {
                    self.service_gateway_registry.stop().await;
                }
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                return result.map(|_| self.state["serviceProviders"].clone());
            } else {
                let result = service_provider::dispatch(&self.paths,&self.state["cliTargets"],action,payload).await;
                if matches!(action,"state"|"detail"|"key-editor-detail"|"file-backup"|"period-usage") { return result; }
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                return result;
            }
        }
        if crate::core::service_provider_store::active(&self.paths)?
            && ["provider:","runtime:","codex-account:","codex-models:","claude-models:","google-account:",
                "claude-proxy:","codex-proxy:","claude-desktop:"]
                .iter().any(|prefix|channel.starts_with(prefix)) {
            return Err(ManagerError::System("当前已启用服务商配置中心，请使用新配置入口；旧入口保留供回滚".into()));
        }
        if let Some(action) = channel.strip_prefix("claude-desktop:") {
            if matches!(
                action,
                "save" | "delete" | "import" | "switch" | "clear" | "set-enabled"
            ) {
                self.preserve_pending_usage_provider_bindings().await?;
            }
            return self
                .desktop_manager
                .dispatch(&self.paths, action, payload.unwrap_or_else(|| json!({})))
                .await;
        }
        if matches!(
            channel,
            "claude-proxy:activate-provider"
                | "codex-proxy:activate-provider"
                | "claude-proxy:enable"
                | "codex-proxy:enable"
                | "claude-proxy:disable"
                | "codex-proxy:disable"
                | "codex-account:enable"
                | "codex-account:clear"
                | "codex-account:disable"
                | "codex-account:delete"
                | "provider:save"
                | "codex-models:sync"
                | "provider:delete"
                | "runtime:switch"
                | "runtime:clear"
        ) {
            self.preserve_pending_usage_provider_bindings().await?;
        }

        if let Some(action) = channel.strip_prefix("google-account:") {
            let payload = payload.unwrap_or_else(|| json!({}));
            let mut result = match action {
                "login" => self.google_login.start(&app, &self.paths, payload).await?,
                "cancel" => self.google_login.cancel().await,
                "state" => self.google_login.state().await,
                "save" => {
                    google_account::save_settings(&self.paths, &self.state["cliTargets"], &payload)
                        .await?
                }
                _ => return Err(ManagerError::UnknownChannel(channel.into())),
            };
            if result["status"] == "success" {
                result["provider"] = google_account::find_account(
                    &self.paths,
                    result["providerId"].as_str().unwrap_or(""),
                )?;
            }
            if result["status"] == "success" || action == "save" {
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
            }
            return Ok(result);
        }
        match channel {
            "app:bootstrap" => {
                ensure_app_directories(&self.paths).await?;
                runtime_provider::refresh_drift(&self.paths, &self.state["cliTargets"]).await?;
                refresh_runtime_provider_state(&self.paths, &mut self.state)?;
                Ok(self.state.clone())
            }
            "app:refresh" => {
                self.refresh_state().await?;
                Ok(self.state.clone())
            }
            "app:ensure-tools-ready" => Ok(self.state.clone()),
            "app:ensure-sessions-ready" => {
                sessions::refresh_sessions_state(&self.paths, &mut self.state).await?;
                Ok(self.state.clone())
            }
            "app:ensure-skills-ready" => {
                skills::refresh_skills_state(&self.paths, &mut self.state).await?;
                Ok(self.state.clone())
            }
            "settings:save" => {
                let payload = payload.unwrap_or_else(|| json!({}));
                let directories_changed =
                    payload.get("dataPath").is_some() || payload.get("cliConfigPaths").is_some();
                if directories_changed && crate::core::service_provider_store::active(&self.paths)?
                    && crate::core::database::open(&self.paths)?.query_row("SELECT EXISTS(SELECT 1 FROM service_agent_instances WHERE status<>'detached')",[],|r|r.get::<_,bool>(0))? {
                    return Err(ManagerError::System("请先解除共享网关实例接管，再修改数据或客户端配置目录".into()));
                }
                let system = &payload["system"];
                let translation_changed = payload
                    .get("agents")
                    .and_then(|agents| agents.get("translation"))
                    .is_some();
                let quick_switch_changed = payload.get("desktop").is_some()
                    || system.get("quickSwitchVisible").is_some()
                    || system.get("quickSwitchTools").is_some();
                settings::save_settings(
                    &mut self.app_settings,
                    &mut self.paths,
                    &mut self.state,
                    payload.clone(),
                )
                .await?;
                // 每次只应用对应功能的设置，不重新初始化其他模块。
                if system.get("autoLaunchEnabled").is_some() {
                    app::apply_auto_launch_setting(&app, &self.app_settings)?;
                }
                if translation_changed {
                    translation::desktop::sync(&app, &self.app_settings.agents.translation);
                }
                let user_data_path = self.user_data_path.clone();
                let paths = self.paths.clone();
                if payload.get("localBackup").is_some()
                    && self.data_backup_cache.begin_local_backup()
                {
                    let backup_result = data::create_local_backup_if_due(
                        &user_data_path,
                        &paths,
                        &mut self.app_settings,
                    )
                    .await;
                    self.data_backup_cache.finish_local_backup();
                    backup_result?;
                }
                if directories_changed {
                    self.refresh_state().await?;
                }
                if quick_switch_changed {
                    app::sync_quick_switch_window(
                        &app,
                        &self.app_settings,
                        self.quick_switch_collapsed,
                    )?;
                }
                self.state["appSettings"] = serde_json::to_value(&self.app_settings)?;
                let changed_state = if directories_changed {
                    self.state.clone()
                } else {
                    json!({ "appSettings": self.app_settings })
                };
                app.emit("state:changed", changed_state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(changed_state)
            }
            "app:update-status" => app::update_status().await,
            "app:release-announcement" => app::release_announcement(&self.paths).await,
            "app:release-announcement-dismiss" => {
                app::dismiss_release_announcement(&self.paths).await
            }
            "app:check-updates" => app::check_updates(&app, true).await,
            "app:update-download" => app::download_update(&app).await,
            "app:update-install" => {
                app::install_update(&app, payload.unwrap_or_else(|| json!({}))).await
            }
            "app:update-dismiss" => app::dismiss_update().await,
            "app:uninstall-without-trace" => {
                app::uninstall_without_trace(&app, &self.app_settings).await
            }
            "app:close-action" => {
                crate::reset_close_dialog_open();
                let payload = payload.unwrap_or_else(|| json!({}));
                let should_emit = payload
                    .get("remember")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    && payload
                        .get("action")
                        .and_then(Value::as_str)
                        .unwrap_or("cancel")
                        != "cancel";
                let result = app::handle_close_action(
                    &app,
                    &mut self.app_settings,
                    &mut self.state,
                    payload,
                    self.quick_switch_collapsed,
                )
                .await?;
                if should_emit {
                    app.emit("state:changed", self.state.clone())
                        .map_err(|error| ManagerError::Path(error.to_string()))?;
                }
                Ok(result)
            }
            "tool-window:open" | "tool-window:ready" => {
                let tool_id = payload
                    .as_ref()
                    .and_then(|value| value.get("toolId"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if channel == "tool-window:open" {
                    app::open_tool_window(&app, tool_id)
                } else {
                    app::mark_tool_window_ready(&app, tool_id)
                }
            }
            "quick-switch:show-main" => app::show_main_panel(
                &app,
                payload
                    .as_ref()
                    .and_then(|value| value.get("toolId"))
                    .and_then(Value::as_str),
            ),
            "quick-switch:ready" => {
                app::mark_quick_switch_ready(&app, &self.app_settings, self.quick_switch_collapsed)
            }
            "quick-switch:set-collapsed" => {
                let payload = payload.unwrap_or_else(|| json!({}));
                self.quick_switch_collapsed = payload
                    .get("collapsed")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                app::set_quick_switch_collapsed(&app, payload)
            }
            "quick-switch:move-by" => {
                app::move_quick_switch_by(&app, payload.unwrap_or_else(|| json!({})))
            }
            "quick-switch:save-position" => {
                let result = app::save_quick_switch_position(&mut self.app_settings).await?;
                self.state["appSettings"] = serde_json::to_value(&self.app_settings)?;
                Ok(result)
            }
            "data:export" => data::export_data_backup(&app, &self.paths, &self.app_settings).await,
            "data:local-backups" => data::list_local_backups(&self.user_data_path).await,
            "data:local-backup-now" => {
                data::create_local_backup_now(
                    &self.user_data_path,
                    &self.paths,
                    &mut self.app_settings,
                    &mut self.state,
                    &mut self.data_backup_cache,
                )
                .await
            }
            "data:cloud-inspect" => {
                data::inspect_cloud_backup(payload.unwrap_or_else(|| json!({}))).await
            }
            "app-log:list" => {
                app_logs::list_logs(
                    &self.user_data_path,
                    payload.as_ref().and_then(|value| value["date"].as_str()),
                )
                .await
            }
            "app-log:clear" => app_logs::clear_logs(&self.user_data_path).await,
            "app-log:stats" => app_logs::stats(&self.user_data_path).await,
            "repo:add" => {
                repos::add_repo(&self.paths, payload.unwrap_or_else(|| json!({}))).await?;
                self.refresh_state().await?;
                Ok(self.state.clone())
            }
            "repo:sync" => {
                repos::sync_repo(&self.paths, payload.unwrap_or_else(|| json!({}))).await?;
                self.refresh_state().await?;
                Ok(self.state.clone())
            }
            "repo:sync-all" => {
                repos::sync_all_repos(&self.paths).await?;
                self.refresh_state().await?;
                Ok(self.state.clone())
            }
            "repo:remove" => {
                repos::remove_repo(&self.paths, payload.unwrap_or_else(|| json!({}))).await?;
                self.refresh_state().await?;
                Ok(self.state.clone())
            }
            "lan-share:state" => lan_share::get_state(&self.lan_share_registry, &self.paths).await,
            "lan-share:set-access-ip" => {
                lan_share::set_access_ip(
                    app.clone(),
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "lan-share:clipboard-files" => lan_share::clipboard_files().await,
            "lan-share:connect-peer" => {
                lan_share::connect_peer(
                    app.clone(),
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "lan-share:respond-pairing" => {
                lan_share::respond_pairing(
                    app.clone(),
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "lan-share:discard-uploads" => {
                lan_share::discard_uploads(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "lan-share:start" => {
                lan_share::start_service(
                    app.clone(),
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "lan-share:stop" => {
                lan_share::stop_service(app.clone(), &self.lan_share_registry, &self.paths).await
            }
            "lan-share:remove-file" => {
                let result = lan_share::remove_file(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                lan_share::broadcast_files_changed(&self.lan_share_registry).await?;
                self.emit_state_changed(&app)?;
                Ok(result)
            }
            "lan-share:remove-files" => {
                let result = lan_share::remove_files(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                lan_share::broadcast_files_changed(&self.lan_share_registry).await?;
                self.emit_state_changed(&app)?;
                Ok(result)
            }
            "lan-share:refresh-files" => {
                let result =
                    lan_share::refresh_files(&self.lan_share_registry, &self.paths).await?;
                lan_share::broadcast_files_changed(&self.lan_share_registry).await?;
                Ok(result)
            }
            "lan-share:list-messages" => {
                lan_share::list_messages(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "lan-share:scan-devices" => {
                lan_share::scan_devices(app.clone(), &self.lan_share_registry, &self.paths).await
            }
            "lan-share:set-hidden" => {
                lan_share::set_hidden(
                    app.clone(),
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "lan-share:create-session" => {
                lan_share::create_session(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "lan-share:activate-session" => {
                let result = lan_share::activate_session(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                // 会话清零后同步所有窗口的未读徽标。
                lan_share::emit_state_changed(&app, &self.lan_share_registry, &self.paths).await?;
                Ok(result)
            }
            "lan-share:delete-message" => {
                let result = lan_share::delete_message(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                lan_share::emit_state_changed(&app, &self.lan_share_registry, &self.paths).await?;
                Ok(result)
            }
            "lan-share:delete-messages" => {
                let result = lan_share::delete_messages(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                lan_share::emit_state_changed(&app, &self.lan_share_registry, &self.paths).await?;
                Ok(result)
            }
            "lan-share:clear-session" => {
                let result = lan_share::clear_session(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                lan_share::emit_state_changed(&app, &self.lan_share_registry, &self.paths).await?;
                Ok(result)
            }
            "lan-share:delete-session" => {
                let result = lan_share::delete_session(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                lan_share::broadcast_files_changed(&self.lan_share_registry).await?;
                lan_share::emit_state_changed(&app, &self.lan_share_registry, &self.paths).await?;
                Ok(result)
            }
            "lan-share:delete-device-history" => {
                let result = lan_share::delete_device_history(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                lan_share::emit_state_changed(&app, &self.lan_share_registry, &self.paths).await?;
                Ok(result)
            }
            "lan-share:delete-device" => {
                let result = lan_share::delete_device(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                app.emit(lan_share::EVENT_STATE_CHANGED, &result["data"])
                    .map_err(|error| ManagerError::System(error.to_string()))?;
                app.emit(lan_share::EVENT_DEVICES_CHANGED, &result["data"]["devices"])
                    .map_err(|error| ManagerError::System(error.to_string()))?;
                Ok(result)
            }
            "lan-share:delete-all-devices-and-messages" => {
                let result = lan_share::delete_all_devices_and_messages(
                    &self.lan_share_registry,
                    &self.paths,
                )
                .await?;
                app.emit(lan_share::EVENT_STATE_CHANGED, &result["data"])
                    .map_err(|error| ManagerError::System(error.to_string()))?;
                app.emit(lan_share::EVENT_DEVICES_CHANGED, &result["data"]["devices"])
                    .map_err(|error| ManagerError::System(error.to_string()))?;
                Ok(result)
            }
            "lan-share:create-group" => {
                let result = lan_share::create_group(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                lan_share::emit_state_changed(&app, &self.lan_share_registry, &self.paths).await?;
                Ok(result)
            }
            "lan-share:update-group" => {
                let result = lan_share::update_group(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                lan_share::emit_state_changed(&app, &self.lan_share_registry, &self.paths).await?;
                Ok(result)
            }
            "lan-share:remove-group-member" => {
                let result = lan_share::remove_group_member(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                lan_share::emit_state_changed(&app, &self.lan_share_registry, &self.paths).await?;
                Ok(result)
            }
            "lan-share:clear-group-messages" => {
                let result = lan_share::clear_group_messages(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                lan_share::emit_state_changed(&app, &self.lan_share_registry, &self.paths).await?;
                Ok(result)
            }
            "lan-share:delete-group" => {
                let result = lan_share::delete_group(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                lan_share::broadcast_files_changed(&self.lan_share_registry).await?;
                lan_share::emit_state_changed(&app, &self.lan_share_registry, &self.paths).await?;
                Ok(result)
            }
            "lan-share:export-files-zip" => {
                lan_share::export_files_zip(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "lan-share:save-file" => {
                lan_share::save_file(
                    &self.lan_share_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:branches" => {
                git_tool::scan_branches(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:commits" => {
                git_tool::list_commits(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:file-history" => {
                git_tool::list_file_history(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:worktree-files" => {
                git_tool::list_worktree_files(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:commit-detail" => {
                git_tool::get_commit_detail(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:update-check-branch" => {
                git_tool::update_check_branch(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:clear-check-cache" => {
                git_tool::clear_commit_check_cache(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:check-commit" => {
                git_tool::check_commit_on_branch_api(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:archive-branch" => {
                git_tool::archive_branch(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:archives" => {
                git_tool::list_archives(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:archive-commits" => {
                git_tool::list_archive_commits(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:archive-commit-detail" => {
                git_tool::get_archive_commit_detail(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:restore-archive" => {
                git_tool::restore_archive(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:delete-archive" => {
                git_tool::delete_archive(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:stashes" => {
                git_tool::list_stashes(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:stash-archives" => {
                git_tool::list_stash_archives(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:stash-detail" => {
                git_tool::get_stash_detail(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:stash-archive-detail" => {
                git_tool::get_stash_archive_detail(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:archive-stash" => {
                git_tool::archive_stash(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:restore-stash-archive" => {
                git_tool::restore_stash_archive(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "git-tool:delete-stash-archive" => {
                git_tool::delete_stash_archive(
                    &self.paths,
                    &self.state["repos"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "codex-account:login" => {
                codex_account::start_login(
                    &app,
                    &self.paths,
                    &self.codex_login_cache,
                    &self.state["cliTargets"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                self.state["codexLoginState"] =
                    codex_account::state_patch(&self.paths, &self.codex_login_cache).await?
                        ["codexLoginState"]
                        .clone();
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-account:cancel" => {
                let patch =
                    codex_account::cancel_login(&self.paths, &self.codex_login_cache).await?;
                self.refresh_state().await?;
                self.state["codexLoginState"] = patch["codexLoginState"].clone();
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-account:import-auth-json" => {
                let patch = codex_account::import_auth_json(
                    &self.paths,
                    &self.codex_login_cache,
                    &self.state["cliTargets"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                self.state["codexLoginState"] = patch["codexLoginState"].clone();
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-account:enable" => {
                if self.state["codexProxyState"]
                    .get("enabled")
                    .and_then(Value::as_bool)
                    == Some(true)
                {
                    return Err(ManagerError::System("请先关闭 Codex 代理接管".to_string()));
                }
                codex_account::enable_account(
                    &self.paths,
                    &self.state["cliTargets"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                runtime_provider::clear_runtime(
                    &self.paths,
                    json!({ "cli": "codex" }),
                    &self.state["cliTargets"],
                )
                .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-account:clear" => {
                codex_account::clear_account(&self.paths).await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-account:refresh" => {
                let result = codex_account::refresh_account(
                    &self.paths,
                    &self.state["cliTargets"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await;
                // 失败也要同步账号状态，让页面立即显示失效和刷新错误。
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                result?;
                Ok(self.state.clone())
            }
            "codex-account:disable" => {
                codex_account::disable_account(&self.paths, payload.unwrap_or_else(|| json!({})))
                    .await?;
                runtime_provider::refresh_drift(&self.paths, &self.state["cliTargets"]).await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-account:restore" => {
                codex_account::restore_account(&self.paths, payload.unwrap_or_else(|| json!({})))
                    .await?;
                runtime_provider::refresh_drift(&self.paths, &self.state["cliTargets"]).await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-account:update-proxy" => {
                codex_account::update_account_proxy(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-account:detail" => {
                codex_account::account_detail(&self.paths, payload.unwrap_or_else(|| json!({})))
                    .await
            }
            "codex-account:delete" => {
                codex_account::delete_account(
                    &self.paths,
                    &self.state["cliTargets"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "claude-proxy:add-provider" => {
                proxy::add_provider(
                    &self.paths,
                    &self.state["cliTargets"],
                    "claude",
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-proxy:add-provider" => {
                proxy::add_provider(
                    &self.paths,
                    &self.state["cliTargets"],
                    "codex",
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "claude-proxy:remove-provider" => {
                proxy::remove_provider(&self.paths, "claude", payload.unwrap_or_else(|| json!({})))
                    .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-proxy:remove-provider" => {
                proxy::remove_provider(&self.paths, "codex", payload.unwrap_or_else(|| json!({})))
                    .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "claude-proxy:activate-provider" => {
                proxy::activate_provider(
                    &self.paths,
                    &self.state["cliTargets"],
                    "claude",
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-proxy:activate-provider" => {
                proxy::activate_provider(
                    &self.paths,
                    &self.state["cliTargets"],
                    "codex",
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "claude-proxy:enable" => {
                let payload = self.build_proxy_enable_payload("claude", payload);
                proxy::enable_proxy(
                    &self.proxy_server_registry,
                    &self.paths,
                    &self.state["cliTargets"],
                    "claude",
                    payload,
                )
                .await?;
                runtime_provider::clear_runtime(
                    &self.paths,
                    json!({ "cli": "claude" }),
                    &self.state["cliTargets"],
                )
                .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-proxy:enable" => {
                let payload = self.build_proxy_enable_payload("codex", payload);
                proxy::enable_proxy(
                    &self.proxy_server_registry,
                    &self.paths,
                    &self.state["cliTargets"],
                    "codex",
                    payload,
                )
                .await?;
                runtime_provider::clear_runtime(
                    &self.paths,
                    json!({ "cli": "codex" }),
                    &self.state["cliTargets"],
                )
                .await?;
                codex_account::clear_account(&self.paths).await?;
                runtime_provider::refresh_drift(&self.paths, &self.state["cliTargets"]).await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "claude-proxy:disable" => {
                let result = proxy::disable_proxy(
                    &self.proxy_server_registry,
                    &self.paths,
                    &self.state["cliTargets"],
                    "claude",
                )
                .await?;
                self.restore_after_proxy_disabled("claude", result).await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-proxy:disable" => {
                let result = proxy::disable_proxy(
                    &self.proxy_server_registry,
                    &self.paths,
                    &self.state["cliTargets"],
                    "codex",
                )
                .await?;
                self.restore_after_proxy_disabled("codex", result).await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "codex-proxy:save-account-model" => {
                proxy::update_account_model(
                    &self.paths,
                    &self.state["cliTargets"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(self.state.clone())
            }
            "gateway:state" => multi_protocol_gateway::read_state(&self.paths),
            "gateway:ai-logs" => {
                multi_protocol_gateway::read_ai_logs(&self.gateway_server_registry, &self.paths).await
            },
            "gateway:usage" => multi_protocol_gateway::usage(&self.paths),
            "gateway:log-detail" => multi_protocol_gateway::read_log_detail(
                &self.paths,
                &payload.unwrap_or_else(|| json!({})),
            ),
            "gateway:token-value" => multi_protocol_gateway::read_token_value(
                &self.paths,
                &payload.unwrap_or_else(|| json!({})),
            ),
            "gateway:save-config" => {
                let result = multi_protocol_gateway::save_config(
                    &self.gateway_server_registry,
                    &self.paths,
                    &self.state["cliTargets"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                Ok(result)
            }
            "gateway:enable" => {
                let result = multi_protocol_gateway::enable(
                    &self.gateway_server_registry,
                    &self.paths,
                    &self.state["cliTargets"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                Ok(result)
            }
            "gateway:disable" => {
                let result =
                    multi_protocol_gateway::disable(&self.gateway_server_registry, &self.paths)
                        .await?;
                Ok(result)
            }
            "gateway:create-token" => {
                let result = multi_protocol_gateway::create_token(
                    &self.gateway_server_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                Ok(result)
            }
            "gateway:delete-token" => {
                let result = multi_protocol_gateway::delete_token(
                    &self.gateway_server_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                Ok(result)
            }
            "gateway:set-token-enabled" => {
                let result = multi_protocol_gateway::set_token_enabled(
                    &self.gateway_server_registry,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                Ok(result)
            }
            "codex:launch-provider-instance" => {
                let result = runtime_provider::launch_codex_provider_instance(
                    &self.paths,
                    &self.state["cliTargets"],
                    &self.proxy_server_registry,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(result)
            }
            "claude:launch-provider-instance" => {
                let result = runtime_provider::launch_claude_provider_instance(
                    &self.paths,
                    &self.state["cliTargets"],
                    &self.proxy_server_registry,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(result)
            }
            "provider:key-value" => runtime_provider::read_provider_key_value(
                &self.paths,
                &payload.unwrap_or_else(|| json!({})),
            ),
            "provider:key-usage" => {
                usage::sync_pending_usage(&self.paths, &self.state).await?;
                runtime_provider::read_provider_key_usage(
                    &self.paths,
                    &payload.unwrap_or_else(|| json!({})),
                )
            }
            "provider:save" => {
                let payload = payload.unwrap_or_else(|| json!({}));
                let provider_id = payload
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let should_sync_api_key = payload.get("apiKeys").is_some()
                    || payload.get("apiKey").is_some()
                    || payload.get("runtimeConfig").is_some();
                let previous_provider_bundle = if should_sync_api_key {
                    Some((
                        provider_store::read_providers(&self.paths)?,
                        provider_store::read_models(&self.paths)?,
                        provider_store::read_profiles(&self.paths)?,
                        provider_store::read_keys(&self.paths)?,
                    ))
                } else {
                    None
                };
                runtime_provider::save_provider(&self.paths, payload).await?;
                if should_sync_api_key {
                    let sync_result = runtime_provider::sync_active_provider_config(
                        &self.paths,
                        &provider_id,
                        &self.state["cliTargets"],
                    )
                    .await;

                    if let Err(sync_error) = sync_result {
                        if let Some((providers, models, profiles, keys)) = previous_provider_bundle
                        {
                            provider_store::write_provider_bundle(
                                &self.paths,
                                &providers,
                                &models,
                                &profiles,
                                &keys,
                            )?;
                            let rollback_sync_result =
                                runtime_provider::sync_active_provider_config(
                                    &self.paths,
                                    &provider_id,
                                    &self.state["cliTargets"],
                                )
                                .await;
                            self.refresh_state().await?;

                            if let Err(rollback_error) = rollback_sync_result {
                                return Err(ManagerError::System(format!(
                                    "API Key 同步失败，管理器数据已恢复，但 CLI 配置恢复失败：{}；原始错误：{}",
                                    rollback_error, sync_error
                                )));
                            }
                        }

                        return Err(sync_error);
                    }
                }
                self.refresh_state().await?;
                Ok(self.state.clone())
            }
            "provider:delete" => {
                runtime_provider::delete_provider(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                Ok(self.state.clone())
            }
            "claude-models:fetch" => {
                let catalog = runtime_provider::fetch_claude_models(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(catalog)
            }
            "codex-models:fetch" => {
                runtime_provider::fetch_codex_models(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "codex-models:sync" => {
                let synced = runtime_provider::sync_codex_provider_models(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await?;
                self.refresh_state().await?;
                self.emit_state_changed(&app)?;
                Ok(json!({ "synced": synced }))
            }
            "runtime-model:save" => {
                runtime_provider::save_runtime_model(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "runtime:switch" => {
                runtime_provider::switch_runtime(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await?;
                self.refresh_state().await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "runtime:clear" => {
                runtime_provider::clear_runtime(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await?;
                self.refresh_state().await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "runtime:compare" => {
                runtime_provider::compare_runtime(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await
            }
            "runtime:config" => {
                runtime_provider::get_runtime_config(
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await
            }
            "runtime:resolve-drift" => {
                runtime_provider::resolve_runtime_drift(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await?;
                self.refresh_state().await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "runtime:env" => runtime_provider::build_runtime_env(
                &self.paths,
                payload.unwrap_or_else(|| json!({})),
            ),
            "rule:save" => {
                rules::save_rule(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await?;
                self.refresh_state().await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "rule:delete" => {
                rules::delete_rule(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await?;
                self.refresh_state().await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "rule:toggle" => {
                rules::toggle_rule(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await?;
                self.refresh_state().await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "rule:enable" => {
                rules::enable_rule(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await?;
                self.refresh_state().await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "rule:move" => {
                rules::move_rule(&self.paths).await?;
                Ok(self.state.clone())
            }
            "rule:import-global" => {
                rules::import_global_rule(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await?;
                self.refresh_state().await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "rule:preview-import-global" => {
                rules::preview_import_global_rule(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await
            }
            "rule:resolve-import-conflict" => {
                rules::resolve_import_conflict(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await?;
                self.refresh_state().await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "rule:compare" => {
                rules::compare_rule(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await
            }
            "rule:resolve-drift" => {
                rules::resolve_rule_drift(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state["cliTargets"],
                )
                .await?;
                self.refresh_state().await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "session:search" => {
                sessions::search_sessions(&self.paths, payload.unwrap_or_else(|| json!({}))).await
            }
            "session:messages" => {
                sessions::load_session_messages(&self.paths, payload.unwrap_or_else(|| json!({})))
                    .await
            }
            "session:delete" => {
                sessions::delete_session(
                    &self.paths,
                    &self.state["cliTargets"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.refresh_state().await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "session:recycle-list" => sessions::list_recycled_sessions(&self.paths).await,
            "session:restore" => {
                sessions::restore_session(&self.paths, payload.unwrap_or_else(|| json!({})))
                    .await?;
                self.refresh_state().await?;
                sessions::refresh_sessions_state(&self.paths, &mut self.state).await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "session:purge" => {
                sessions::purge_session(&self.paths, payload.unwrap_or_else(|| json!({}))).await?;
                Ok(json!(true))
            }
            "skill:create" => {
                skills::create_skill(
                    &self.paths,
                    &mut self.state,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "skill:preview-import-from-cli" => {
                skills::preview_skills_from_cli(
                    &self.paths,
                    &self.state,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "skill:import-from-cli" => {
                skills::import_skills_from_cli(
                    &self.paths,
                    &mut self.state,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "skill:import-from-zip" => {
                let result = skills::import_skill_from_zip(
                    &self.paths,
                    &mut self.state,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(json!({
                  "state": self.state,
                  "zipImport": result
                }))
            }
            "skill:import-from-directory" => {
                let result = skills::import_skills_from_directory(
                    &self.paths,
                    &mut self.state,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(json!({
                  "state": self.state,
                  "directoryImport": result
                }))
            }
            "skill:install" => {
                skills::install_skill(&self.state, payload.unwrap_or_else(|| json!({}))).await?;
                skills::refresh_skills_state(&self.paths, &mut self.state).await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "skill:uninstall" => {
                skills::uninstall_skill(&self.state, payload.unwrap_or_else(|| json!({}))).await?;
                skills::refresh_skills_state(&self.paths, &mut self.state).await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "skill:batch-action" => {
                let result = skills::batch_skill_action(
                    &self.paths,
                    &mut self.state,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(json!({
                  "state": self.state,
                  "batch": result
                }))
            }
            "skill:delete" => {
                let result = skills::delete_skills(
                    &self.paths,
                    &mut self.state,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(json!({
                  "state": self.state,
                  "delete": result
                }))
            }
            "skill:repair" => {
                skills::repair_skill(&self.state, payload.unwrap_or_else(|| json!({}))).await?;
                skills::refresh_skills_state(&self.paths, &mut self.state).await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "skill:set-enabled" => {
                skills::set_skill_enabled(
                    &self.paths,
                    &mut self.state,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "skill:content" => skills::get_skill_content(
                &self.paths,
                &self.state,
                payload.unwrap_or_else(|| json!({})),
            ),
            "skill:files" => {
                skills::get_skill_files(&self.state, payload.unwrap_or_else(|| json!({})))
            }
            "skill-groups:list" => Ok(json!({
              "groups": skills::load_skill_groups(&self.paths)?
            })),
            "skill-groups:save" => {
                let result =
                    skills::save_skill_group(&self.paths, payload.unwrap_or_else(|| json!({})))
                        .await?;
                self.state["skillGroups"] =
                    result.get("groups").cloned().unwrap_or_else(|| json!([]));
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(json!({
                  "state": self.state,
                  "skillGroups": result
                }))
            }
            "skill-groups:remove" => {
                let result =
                    skills::remove_skill_group(&self.paths, payload.unwrap_or_else(|| json!({})))
                        .await?;
                self.state["skillGroups"] =
                    result.get("groups").cloned().unwrap_or_else(|| json!([]));
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(json!({
                  "state": self.state,
                  "skillGroups": result
                }))
            }
            "skill-groups:remove-items" => {
                let result = skills::remove_skill_group_items(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.state["skillGroups"] =
                    result.get("groups").cloned().unwrap_or_else(|| json!([]));
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(json!({
                  "state": self.state,
                  "skillGroups": result
                }))
            }
            "skill-trash:list" => skills::get_skill_trash(&self.paths).await,
            "skill-trash:restore" => {
                let result = skills::restore_skill_trash(
                    &self.paths,
                    &mut self.state,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(json!({
                  "state": self.state,
                  "trash": result
                }))
            }
            "skill-trash:purge" => {
                let result =
                    skills::purge_skill_trash(&self.paths, payload.unwrap_or_else(|| json!({})))
                        .await?;
                Ok(json!({
                  "trash": result
                }))
            }
            "skill-repository:add" => {
                let result =
                    skills::add_skill_repository(&self.paths, payload.unwrap_or_else(|| json!({})))
                        .await?;
                self.state["skillRepositories"] = result
                    .get("skillRepositories")
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                self.state["refreshedAt"] = result
                    .get("refreshedAt")
                    .cloned()
                    .unwrap_or_else(|| json!(0));
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(result)
            }
            "skill-repository:refresh" => {
                let result = skills::refresh_skill_repository(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.state["skillRepositories"] = result
                    .get("skillRepositories")
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                self.state["refreshedAt"] = result
                    .get("refreshedAt")
                    .cloned()
                    .unwrap_or_else(|| json!(0));
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(result)
            }
            "skill-repository:remove" => {
                let result = skills::remove_skill_repository(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                self.state["skillRepositories"] = result
                    .get("skillRepositories")
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                self.state["refreshedAt"] = result
                    .get("refreshedAt")
                    .cloned()
                    .unwrap_or_else(|| json!(0));
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(result)
            }
            "skill-repository:install-skill" => {
                skills::install_skill_from_repository(
                    &self.paths,
                    &mut self.state,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await?;
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(self.state.clone())
            }
            "usage:stats" => {
                usage::get_stats(&self.paths, payload.unwrap_or_else(|| json!({}))).await
            }
            "skill-usage:stats" => {
                usage::get_skill_usage_stats(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state,
                )
                .await
            }
            "usage:sync" => {
                let result = usage::sync_usage(
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                    &self.state,
                )
                .await?;
                self.state["usage"] = result.get("data").cloned().unwrap_or_else(|| json!({}));

                let mut diagnostics = self
                    .state
                    .get("diagnostics")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|item| {
                        item.get("type").and_then(Value::as_str) != Some("usage-parse-error")
                    })
                    .collect::<Vec<_>>();
                diagnostics.extend(
                    result
                        .get("diagnostics")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default(),
                );
                self.state["diagnostics"] = json!(diagnostics);
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(result)
            }
            "usage:export-image" => {
                usage::export_report_image(payload.unwrap_or_else(|| json!({}))).await
            }
            "usage:pricing" => usage::get_pricing(&self.paths).await,
            "usage:save-pricing" => {
                let result =
                    usage::save_pricing(&self.paths, payload.unwrap_or_else(|| json!({}))).await?;
                let stats = usage::get_stats(&self.paths, json!({})).await?;

                self.state["usage"] = stats.get("data").cloned().unwrap_or_else(|| json!({}));
                app.emit("state:changed", self.state.clone())
                    .map_err(|error| ManagerError::Path(error.to_string()))?;
                Ok(result)
            }
            "system:select-directory" => system::select_directory(&app, payload),
            "system:select-file" => system::select_file(&app, payload),
            "system:select-files" => system::select_files(&app, payload),
            "system:save-file" => system::save_file(&app, payload),
            "system:open-path" => system::open_path(&app, payload),
            "system:open-external" => system::open_external(&app, payload),
            "tools:image-accounts" => image_workbench::accounts(&self.paths),
            "tools:export-images" => {
                tools::export_images(payload.unwrap_or_else(|| json!({}))).await
            }
            "tools:json-agent-request" => {
                proxy::request_active_codex_provider(
                    &app,
                    &self.paths,
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "tools:list-ports" => tools::list_ports().await,
            "tools:terminate-port-process" => {
                tools::terminate_port_process(payload.unwrap_or_else(|| json!({}))).await
            }
            "tools:codex-pets" => {
                tools::list_codex_pets(&self.paths, &self.state["cliTargets"]).await
            }
            "tools:rename-codex-pet" => {
                tools::rename_codex_pet(
                    &self.paths,
                    &self.state["cliTargets"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "tools:toggle-codex-pet" => {
                tools::toggle_codex_pet(
                    &self.paths,
                    &self.state["cliTargets"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "tools:delete-codex-pet" => {
                tools::delete_codex_pet(
                    &self.paths,
                    &self.state["cliTargets"],
                    payload.unwrap_or_else(|| json!({})),
                )
                .await
            }
            "translation:list" => crate::core::translation_store::list(
                &self.paths,
                &payload.unwrap_or_else(|| json!({})),
            ),
            _ => Err(ManagerError::UnknownChannel(channel.to_string())),
        }
    }

    async fn refresh_state(&mut self) -> Result<(), ManagerError> {
        ensure_app_directories(&self.paths).await?;
        self.state = create_initial_state(&self.paths, &self.app_settings)?;
        runtime_provider::refresh_drift(&self.paths, &self.state["cliTargets"]).await?;
        refresh_runtime_provider_state(&self.paths, &mut self.state)?;
        Ok(())
    }

    async fn preserve_pending_usage_provider_bindings(&self) -> Result<(), ManagerError> {
        if crate::core::service_provider_store::active(&self.paths)? { return Ok(()); }
        // Provider 变化前固化待处理请求，避免首次同步时按新 Provider 回填历史记录。
        usage::sync_pending_usage(&self.paths, &self.state).await?;
        Ok(())
    }

    fn emit_state_changed(&self, app: &AppHandle) -> Result<(), ManagerError> {
        app.emit("state:changed", self.state.clone())
            .map_err(|error| ManagerError::Path(error.to_string()))
    }

    async fn handle_tray_action(
        &mut self,
        app: AppHandle,
        item_id: &str,
    ) -> Result<Value, ManagerError> {
        if let Some(action)=item_id.strip_prefix("tray:service:") {
            let result=if let Some(instance)=action.strip_prefix("detach:"){
                service_provider::detach(&self.paths,instance).map(|_|json!({}))
            }else if let Some((agent,provider))=action.strip_prefix("switch:").and_then(|v|v.split_once(':')){
                service_provider::start_provider(&self.paths,&self.state["cliTargets"],"quick-switch",json!({"agentType":agent,"providerId":provider})).await
            }else{return Err(ManagerError::UnknownChannel(item_id.into()));};
            self.refresh_state().await?;
            self.emit_state_changed(&app)?;
            return result;
        }
        if crate::core::service_provider_store::active(&self.paths)? && (item_id.starts_with("tray:runtime:") || item_id.starts_with("tray:codex:")) {
            return Err(ManagerError::System("请在服务商配置中心管理 Agent 实例".into()));
        }
        let parts = item_id.split(':').collect::<Vec<_>>();

        if matches!(
            parts.as_slice(),
            ["tray", "runtime", "clear", _]
                | ["tray", "runtime", "switch", _, _]
                | ["tray", "codex", "account", "enable", _]
                | ["tray", "codex", "account", "clear"]
                | ["tray", "codex", "proxy", "disable"]
        ) {
            self.preserve_pending_usage_provider_bindings().await?;
        }

        match parts.as_slice() {
            ["tray", "runtime", "clear", cli] => {
                runtime_provider::clear_runtime(
                    &self.paths,
                    json!({ "cli": *cli }),
                    &self.state["cliTargets"],
                )
                .await?;
            }
            ["tray", "runtime", "switch", cli, provider_id] => {
                if *cli == "codex" {
                    self.disable_codex_proxy_for_tray().await?;
                }
                if *cli == "codex" {
                    codex_account::clear_account(&self.paths).await?;
                }
                let model = self.tray_runtime_model(provider_id, cli);
                runtime_provider::switch_runtime(
                    &self.paths,
                    json!({
                      "cli": *cli,
                      "providerId": *provider_id,
                      "model": model
                    }),
                    &self.state["cliTargets"],
                )
                .await?;
            }
            ["tray", "codex", "account", "enable", account_id] => {
                self.disable_codex_proxy_for_tray().await?;
                runtime_provider::clear_runtime(
                    &self.paths,
                    json!({ "cli": "codex" }),
                    &self.state["cliTargets"],
                )
                .await?;
                codex_account::enable_account(
                    &self.paths,
                    &self.state["cliTargets"],
                    json!({ "accountId": *account_id }),
                )
                .await?;
            }
            ["tray", "codex", "account", "clear"] => {
                self.disable_codex_proxy_for_tray().await?;
                codex_account::clear_account(&self.paths).await?;
            }
            ["tray", "codex", "account", "refresh", account_id] => {
                let result = codex_account::refresh_account(
                    &self.paths,
                    &self.state["cliTargets"],
                    json!({ "accountId": *account_id, "syncAuth": false }),
                )
                .await;
                if let Err(error) = result {
                    self.refresh_state().await?;
                    self.emit_state_changed(&app)?;
                    return Err(error);
                }
            }
            ["tray", "codex", "proxy", "disable"] => {
                self.disable_codex_proxy_for_tray().await?;
            }
            _ => return Err(ManagerError::UnknownChannel(item_id.to_string())),
        }

        runtime_provider::refresh_drift(&self.paths, &self.state["cliTargets"]).await?;
        self.refresh_state().await?;
        self.emit_state_changed(&app)?;
        Ok(self.state.clone())
    }

    fn tray_runtime_model(&self, provider_id: &str, cli: &str) -> String {
        let provider_model = self
            .state
            .get("providers")
            .and_then(Value::as_array)
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.get("id").and_then(Value::as_str) == Some(provider_id))
            })
            .and_then(|provider| provider.get("runtimeConfig"))
            .and_then(|runtime_config| runtime_config.get("mainModel"))
            .and_then(Value::as_str)
            .unwrap_or("");

        if !provider_model.is_empty() {
            return provider_model.to_string();
        }

        let profile_model = self
            .state
            .get("runtimeProfiles")
            .and_then(Value::as_array)
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.get("cli").and_then(Value::as_str) == Some(cli))
            })
            .and_then(|profile| profile.get("model"))
            .and_then(Value::as_str)
            .unwrap_or("");

        if !profile_model.is_empty() {
            return profile_model.to_string();
        }

        self.state
            .get("runtimeModels")
            .and_then(Value::as_array)
            .and_then(|items| {
                items.iter().find(|item| {
                    item.get("providerId").and_then(Value::as_str) == Some(provider_id)
                })
            })
            .and_then(|model| model.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }

    async fn disable_codex_proxy_for_tray(&self) -> Result<(), ManagerError> {
        if self
            .state
            .get("codexProxyState")
            .and_then(|state| state.get("enabled"))
            .and_then(Value::as_bool)
            != Some(true)
        {
            return Ok(());
        }

        proxy::disable_proxy(
            &self.proxy_server_registry,
            &self.paths,
            &self.state["cliTargets"],
            "codex",
        )
        .await?;
        Ok(())
    }

    fn build_proxy_enable_payload(&self, cli: &str, payload: Option<Value>) -> Value {
        let mut payload = payload.unwrap_or_else(|| json!({}));
        let previous_profile = self
            .state
            .get("runtimeProfiles")
            .and_then(Value::as_array)
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.get("cli").and_then(Value::as_str) == Some(cli))
                    .cloned()
            })
            .unwrap_or(Value::Null);
        let previous_account_id = if cli == "codex" {
            self.state
                .get("codexAccounts")
                .and_then(Value::as_array)
                .and_then(|items| {
                    items
                        .iter()
                        .find(|item| item.get("active").and_then(Value::as_bool) == Some(true))
                        .and_then(|item| item.get("id"))
                        .and_then(Value::as_str)
                })
                .unwrap_or("")
                .to_string()
        } else {
            String::new()
        };

        payload["previousProfile"] = previous_profile;
        payload["previousAccountId"] = json!(previous_account_id);
        payload
    }

    async fn restore_after_proxy_disabled(
        &self,
        cli: &str,
        result: Value,
    ) -> Result<(), ManagerError> {
        let previous_account_id = result
            .get("previousAccountId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let previous_profile = result
            .get("previousProfile")
            .cloned()
            .unwrap_or(Value::Null);

        if cli == "codex" && !previous_account_id.is_empty() {
            codex_account::enable_account(
                &self.paths,
                &self.state["cliTargets"],
                json!({ "accountId": previous_account_id }),
            )
            .await?;
            runtime_provider::clear_runtime(
                &self.paths,
                json!({ "cli": "codex" }),
                &self.state["cliTargets"],
            )
            .await?;
        } else if !previous_profile.is_null() {
            runtime_provider::switch_runtime(
                &self.paths,
                previous_profile,
                &self.state["cliTargets"],
            )
            .await?;
        } else {
            runtime_provider::clear_runtime(
                &self.paths,
                json!({ "cli": cli }),
                &self.state["cliTargets"],
            )
            .await?;
        }

        runtime_provider::refresh_drift(&self.paths, &self.state["cliTargets"]).await
    }
}

fn migrate_tauri_app_data(
    tauri_app_data_path: &Path,
    user_data_path: &Path,
) -> Result<(), ManagerError> {
    if tauri_app_data_path == user_data_path {
        return Ok(());
    }

    std::fs::create_dir_all(user_data_path)?;
    migrate_directory_children(
        &tauri_app_data_path.join("local-backups"),
        &user_data_path.join("local-backups"),
    )?;
    migrate_json_array_file(
        &tauri_app_data_path
            .join("workspace")
            .join("logs")
            .join("app-call-logs.json"),
        &user_data_path
            .join("workspace")
            .join("logs")
            .join("app-call-logs.json"),
    )?;
    migrate_json_array_file(
        &tauri_app_data_path
            .join("workspace")
            .join("storage")
            .join("app-call-logs.json"),
        &user_data_path
            .join("workspace")
            .join("logs")
            .join("app-call-logs.json"),
    )?;
    migrate_directory_children(
        &tauri_app_data_path.join("models"),
        &user_data_path.join("models"),
    )?;
    Ok(())
}

fn migrate_directory_children(source_dir: &Path, target_dir: &Path) -> Result<(), ManagerError> {
    if !source_dir.exists() {
        return Ok(());
    }

    std::fs::create_dir_all(target_dir)?;

    for entry in std::fs::read_dir(source_dir)? {
        let entry = entry?;
        let source_path = entry.path();
        let target_path = target_dir.join(entry.file_name());
        let stat = std::fs::metadata(&source_path)?;

        if stat.is_dir() && target_path.exists() {
            migrate_directory_children(&source_path, &target_path)?;
            remove_empty_dir(&source_path)?;
            continue;
        }

        if target_path.exists() && stat.is_file() {
            std::fs::remove_file(&source_path)?;
            continue;
        }

        move_path(&source_path, &target_path)?;
    }

    remove_empty_dir(source_dir)?;
    Ok(())
}

fn migrate_json_array_file(source_path: &Path, target_path: &Path) -> Result<(), ManagerError> {
    if !source_path.exists() {
        return Ok(());
    }

    if let Some(parent) = target_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    if !target_path.exists() {
        move_path(source_path, target_path)?;
        remove_empty_parent_dirs(source_path);
        return Ok(());
    }

    let source_content = std::fs::read_to_string(source_path)?;
    let target_content = std::fs::read_to_string(target_path)?;
    let source_items = serde_json::from_str::<Value>(&source_content)
        .ok()
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default();
    let mut target_items = serde_json::from_str::<Value>(&target_content)
        .ok()
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default();

    for item in source_items {
        let id = item.get("id").and_then(Value::as_str).unwrap_or("");

        if id.is_empty()
            || !target_items
                .iter()
                .any(|target| target.get("id").and_then(Value::as_str) == Some(id))
        {
            target_items.push(item);
        }
    }

    std::fs::write(
        target_path,
        format!("{}\n", serde_json::to_string_pretty(&json!(target_items))?),
    )?;
    std::fs::remove_file(source_path)?;
    remove_empty_parent_dirs(source_path);
    Ok(())
}

fn remove_empty_parent_dirs(path: &Path) {
    let Some(parent) = path.parent() else {
        return;
    };

    remove_empty_dir(parent).ok();
}

fn move_path(source_path: &Path, target_path: &Path) -> Result<(), ManagerError> {
    let stat = std::fs::metadata(source_path)?;

    if stat.is_dir() {
        copy_directory(source_path, target_path)?;
        std::fs::remove_dir_all(source_path)?;
        return Ok(());
    }

    std::fs::copy(source_path, target_path)?;
    std::fs::remove_file(source_path)?;
    Ok(())
}

fn copy_directory(source_dir: &Path, target_dir: &Path) -> Result<(), ManagerError> {
    std::fs::create_dir_all(target_dir)?;

    for entry in std::fs::read_dir(source_dir)? {
        let entry = entry?;
        let source_path = entry.path();
        let target_path = target_dir.join(entry.file_name());
        let stat = std::fs::metadata(&source_path)?;

        if stat.is_dir() && target_path.exists() {
            migrate_directory_children(&source_path, &target_path)?;
            remove_empty_dir(&source_path)?;
            continue;
        }

        if target_path.exists() && stat.is_file() {
            std::fs::remove_file(&source_path)?;
            continue;
        }

        move_path(&source_path, &target_path)?;
    }

    Ok(())
}

fn remove_empty_dir(path: &Path) -> Result<(), ManagerError> {
    match std::fs::remove_dir(path) {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::DirectoryNotEmpty => Ok(()),
        Err(error) => Err(ManagerError::Io(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{database, settings::normalize_app_settings};
    use std::sync::Arc;
    use std::time::Duration;

    async fn backup_test_state(root: &Path) -> (AppPaths, Arc<AppState>) {
        let paths = resolve_app_paths(root);
        ensure_app_directories(&paths).await.unwrap();
        provider_store::initialize(&paths).unwrap();
        let app_settings = normalize_app_settings(root.join("app-settings.json"), Some(json!({
                "dataPath": root.to_string_lossy(), "cliConfigPaths": { "codex": root.join("codex").to_string_lossy() },
                "localBackup": { "enabled": true, "lastBackupAt": 0 }
        })));
        let state = Arc::new(AppState::new(ManagerState {
            user_data_path: root.to_path_buf(),
            workspace_root: root.to_path_buf(),
            resource_dir: root.to_path_buf(),
            paths: paths.clone(),
            app_settings,
            quick_switch_collapsed: true,
            data_backup_cache: data::DataBackupCache::new(),
            codex_login_cache: codex_account::CodexLoginCache::new(),
            google_login: google_account::GoogleLogin::default(),
            proxy_server_registry: proxy::ProxyServerRegistry::new(),
            gateway_server_registry: multi_protocol_gateway::GatewayServerRegistry::new(),
            service_gateway_registry: multi_protocol_gateway::GatewayServerRegistry::new(),
            desktop_manager: claude_desktop::DesktopManager::new(),
            lan_share_registry: lan_share::LanShareServerRegistry::new(),
            state: json!({ "ready": true }),
        }));
        (paths, state)
    }

    #[test]
    fn scheduled_backup_releases_state_lock_and_preserves_concurrent_settings() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let root = std::env::temp_dir().join(format!("ai-manager-startup-test-{}", uuid::Uuid::new_v4()));
            let (paths, state) = backup_test_state(&root).await;
            let database_guard = database::open(&paths).unwrap();
            database_guard.execute_batch("BEGIN IMMEDIATE;").unwrap();
            let backup_state = state.clone();
            let backup = tokio::spawn(async move { backup_state.create_local_backup_if_due().await });
            tokio::task::yield_now().await;
            let snapshot = tokio::time::timeout(Duration::from_secs(1), state.state_snapshot()).await.expect("备份等待磁盘时，首屏仍须能读取状态");
            assert_eq!(snapshot["ready"], true);
            {
                let mut manager = state.manager.lock().await;
                assert_eq!(state.user_data_path(), root.as_path());
                assert!(!manager.data_backup_cache.begin_local_backup());
                manager.app_settings.system.close_action = "quit".into();
                manager.app_settings.local_backup.interval_minutes = 120;
            }
            database_guard.execute_batch("ROLLBACK;").unwrap();
            drop(database_guard);
            backup.await.unwrap().unwrap();
            let settings: Value = serde_json::from_str(&std::fs::read_to_string(root.join("app-settings.json")).unwrap()).unwrap();
            assert_eq!(settings["system"]["closeAction"], "quit");
            assert_eq!(settings["localBackup"]["intervalMinutes"], 120);
            assert!(settings["localBackup"]["lastBackupAt"].as_u64().unwrap() > 0);
            assert_eq!(data::list_local_backups(&root).await.unwrap()["backups"].as_array().unwrap().len(), 1);
            state.create_local_backup_if_due().await.unwrap();
            assert_eq!(data::list_local_backups(&root).await.unwrap()["backups"].as_array().unwrap().len(), 1);
            drop(state);
            assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
            std::fs::remove_dir_all(root).unwrap();
        });
    }

    #[cfg(windows)]
    #[test]
    fn local_backup_restore_dispatch_fits_on_small_worker_stack() {
        let mut context = tauri::generate_context!();
        context.config_mut().app.windows.clear();
        let app = tauri::Builder::default().any_thread().build(context).unwrap();
        let app_handle = app.handle().clone();
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_stack_size(1024 * 1024)
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let root = std::env::temp_dir().join(format!("ai-manager-restore-test-{}", uuid::Uuid::new_v4()));
                let (paths, state) = backup_test_state(&root).await;
                let prompt = Path::new(&paths.prompts_dir).join("restore.md");
                tokio::fs::write(&prompt, "备份验证").await.unwrap();
                assert!(state.create_local_backup_if_due().await.unwrap());
                let backups = data::list_local_backups(&root).await.unwrap();
                tokio::fs::remove_file(&prompt).await.unwrap();
                tokio::spawn(async move {
                    let preview = crate::dispatch_command(
                        app_handle.clone(), &state, "data:local-backup-preview",
                        Some(json!({"backupId": backups["backups"][0]["id"]})),
                    ).await.unwrap();
                    let restored = crate::dispatch_command(
                        app_handle.clone(), &state, "data:local-backup-restore",
                        Some(json!({"restoreId": preview["restoreId"]})),
                    ).await.unwrap();
                    assert_eq!(restored["canceled"], false);
                    assert_eq!(tokio::fs::read_to_string(prompt).await.unwrap(), "备份验证");

                    // 模拟云端接收连接后不返回响应，预览不应阻塞应用状态，也应能取消。
                    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                    let preview_payload = json!({
                        "previewId": "cancel-test", "webdavUrl": format!("http://{}", listener.local_addr().unwrap()),
                        "username": "test", "password": "test", "fileName": "test.aimbackup"
                    });
                    let preview_state = state.clone();
                    let preview_app = app_handle.clone();
                    let cloud_preview = tokio::spawn(async move {
                        crate::dispatch_command(preview_app, &preview_state, "data:cloud-preview",
                            Some(preview_payload)).await
                    });
                    let (socket, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept())
                        .await.expect("预览应发起 WebDAV 连接").unwrap();
                    tokio::time::timeout(Duration::from_secs(1), state.state_snapshot())
                        .await.expect("等待云端时仍可读取应用状态");
                    crate::dispatch_command(app_handle, &state, "data:cloud-preview-cancel",
                        Some(json!({"previewId": "cancel-test"}))).await.unwrap();
                    let canceled = tokio::time::timeout(Duration::from_secs(1), cloud_preview)
                        .await.expect("取消后预览应立即返回").unwrap().unwrap();
                    assert_eq!(canceled["canceled"], true);
                    assert!(state.cloud_preview.lock().await.is_none());
                    drop(socket);
                }).await.unwrap();
                let resolved = root.canonicalize().unwrap();
                assert_eq!(resolved.parent(), Some(std::env::temp_dir().canonicalize().unwrap().as_path()));
                std::fs::remove_dir_all(resolved).unwrap();
            });
    }
}
