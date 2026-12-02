use crate::core::{error::ManagerError, state::AppState};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use super::super::skill_library;

// 软件技能按软件中的名称读取，助手技能只允许加载自身已启用的正文。
pub(super) async fn execute(app: &AppHandle, args: &Value, name: &str) -> Result<Value, ManagerError> {
    let state = app.state::<AppState>();
    let snapshot = state.state_snapshot().await;
    let context = state.assistant_context().await;
    if name == "read_assistant_skills" {
        if let Some(id) = args["id"].as_str() {
            return skill_library::read(&context, &snapshot, "assistant", id, args);
        }
        let mut skills = skill_library::builtin_catalog(&context)?;
        skills.extend(context.settings.skills.iter().map(|skill| json!({
            "id":skill.id,"name":skill.name,"description":skill.description,"enabled":skill.enabled
        })));
        return Ok(json!(skills));
    }
    if args["id"].is_string() || args["skillName"].is_string() {
        return skill_library::read(&context, &snapshot, "software", args["id"].as_str().unwrap_or(""), args);
    }
    Ok(json!({"skills":skill_library::software_catalog(&snapshot)}))
}
