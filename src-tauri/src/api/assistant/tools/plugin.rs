use crate::core::{error::ManagerError, state::AppState};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

// 助手可发现并调用所有已启用插件的后端能力，无需插件额外声明专用权限。
// 插件自身的 backend.process / cli.paths 等权限仍由 plugins::dispatch 统一校验。
pub(super) async fn execute(app: &AppHandle, args: &Value, action: &str) -> Result<Value, ManagerError> {
    let state = app.state::<AppState>();
    let root = state.user_data_path();
    match action {
        "list" => {
            let response = crate::api::plugins::dispatch(app, &root, "list", None).await?;
            Ok(json!({ "plugins": project_enabled_plugins(&response) }))
        }
        "call" => {
            let (plugin_id, method) = call_target(args)?;
            let call_payload = json!({
                "pluginId": plugin_id,
                "method": method,
                "payload": args["payload"].clone()
            });
            let result = crate::api::plugins::dispatch(app, &root, "backend-call", Some(call_payload)).await?;
            Ok(super::redact_config(result))
        }
        _ => Err(ManagerError::System("不支持的插件操作。".into())),
    }
}

// 只向助手暴露已启用插件的非敏感元信息，按原注册表顺序返回。
fn project_enabled_plugins(response: &Value) -> Vec<Value> {
    response["installed"]
        .as_array()
        .map(|installed| {
            installed
                .iter()
                .filter(|plugin| plugin["enabled"] == true)
                .map(|plugin| {
                    let has_backend = plugin["backend"]["command"]
                        .as_str()
                        .is_some_and(|command| !command.trim().is_empty());
                    json!({
                        "id": plugin["id"],
                        "name": plugin["name"],
                        "description": plugin["description"],
                        "version": plugin["version"],
                        "permissions": plugin["permissions"],
                        "hasBackend": has_backend
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

// 插件 ID 与调用方法来自模型，限制长度并拒绝空值；具体 ID 合法性由 plugins 层再校验。
fn call_target(args: &Value) -> Result<(&str, &str), ManagerError> {
    let plugin_id = args["pluginId"].as_str().unwrap_or("").trim();
    let method = args["method"].as_str().unwrap_or("").trim();
    if plugin_id.is_empty()
        || plugin_id.len() > 64
        || method.is_empty()
        || method.len() > 120
    {
        return Err(ManagerError::System("调用插件需要有效的 pluginId 和 method。".into()));
    }
    Ok((plugin_id, method))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_enabled_plugins_are_exposed_without_secrets() {
        let response = json!({
            "config": {"catalogUrl": "https://secret.example.com/token", "localCatalogDir": "/private"},
            "installed": [
                {"id": "image-workbench", "name": "图片工作台", "description": "生图",
                 "version": "1.0.0", "enabled": true, "permissions": ["backend.process"],
                 "backend": {"command": "bin/backend", "mode": "background"}, "devUrl": "http://localhost:5173"},
                {"id": "network-quality", "name": "网络质量", "description": "测速",
                 "version": "1.0.0", "enabled": false, "permissions": [],
                 "backend": {"command": "bin/backend", "mode": "background"}},
                {"id": "string-diff", "name": "文本对比", "description": "对比",
                 "version": "1.0.0", "enabled": true, "permissions": [],
                 "backend": {"command": "", "mode": ""}}
            ]
        });
        let result = json!(project_enabled_plugins(&response));
        assert!(!result.to_string().contains("secret"));
        assert!(!result.to_string().contains("devUrl"));
        let plugins = result.as_array().unwrap();
        assert_eq!(plugins.len(), 2);
        assert_eq!(plugins[0]["id"], "image-workbench");
        assert_eq!(plugins[0]["hasBackend"], true);
        assert_eq!(plugins[1]["id"], "string-diff");
        assert_eq!(plugins[1]["hasBackend"], false);
    }

    #[test]
    fn call_target_rejects_missing_or_oversized_values() {
        assert!(call_target(&json!({"pluginId": "image-workbench", "method": "describe"})).is_ok());
        assert!(call_target(&json!({"pluginId": "  ", "method": "run"})).is_err());
        assert!(call_target(&json!({"pluginId": "ok", "method": " "})).is_err());
        assert!(call_target(&json!({"pluginId": "x".repeat(65), "method": "run"})).is_err());
        assert!(call_target(&json!({"pluginId": "ok", "method": "m".repeat(121)})).is_err());
    }
}
