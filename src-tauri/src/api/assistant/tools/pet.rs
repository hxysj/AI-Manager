use super::super::AssistantService;
use serde_json::{json, Value};
use crate::core::{error::ManagerError, state::AppState};
use tauri::{AppHandle, Manager};

// 此模块只处理对应能力，任务身份和工具开关由统一入口校验。
pub(super) async fn execute(service: &AssistantService, app: &AppHandle, args: &Value) -> Result<Value, ManagerError> {
    let state = app.state::<AppState>();
    let action = args["action"].as_str().unwrap_or("").trim();
    if action.is_empty()
        || action.len() > 64
        || !action
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(ManagerError::System("桌宠动作标识不合法".into()));
    }
    let snapshot = state.state_snapshot().await;
    if snapshot["appSettings"]["desktop"]["enabled"] != true {
        return Err(ManagerError::System("桌宠未启用，请先在桌宠设置中启用".into()));
    }
    let message = args["message"].as_str().unwrap_or("");
    if message.chars().count() > 160 {
        return Err(ManagerError::System("桌宠气泡最多 160 个字符".into()));
    }
    let mut current = service.state.lock().await;
    current["petAction"] = json!(if action == "auto" { "" } else { action });
    current["petMessage"] = json!(message);
    drop(current);
    service.emit_state(app).await;
    Ok(json!({"action": action, "message": message}))
}
