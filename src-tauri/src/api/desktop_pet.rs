use crate::core::{
    error::ManagerError,
    paths::AppPaths,
    settings::{DesktopPetDaily, DesktopSettings},
};
use chrono::{Local, TimeZone};
use serde_json::{json, Value};

const REWARDS: [(&str, &str, u64, f64); 3] = [
    ("snack", "补给包", 10_000, 25.0),
    ("tonic", "活力药水", 50_000, 50.0),
    ("stone", "突破石", 200_000, 5.0),
];

pub(crate) async fn dispatch(
    paths: &AppPaths,
    desktop: &DesktopSettings,
    action: &str,
    input: &Value,
) -> Result<(Value, Option<DesktopSettings>), ManagerError> {
    if !matches!(action, "state" | "claim" | "use-item" | "interact") {
        return Err(ManagerError::UnknownChannel(format!("desktop-pet:{action}")));
    }
    let pet_id = input["petId"].as_str().unwrap_or("");
    if action != "state" && (!desktop.enabled || desktop.pet_id != pet_id) {
        return Err(ManagerError::System("请先启动这只桌宠".into()));
    }
    let mut next = desktop.clone();
    if matches!(action, "state" | "claim") {
        let now = Local::now();
        let date = now.date_naive();
        let day = date.format("%Y-%m-%d").to_string();
        let end = now.timestamp_millis() as u64;
        let start = (0..1440)
            .find_map(|minute| {
                let time = date.and_hms_opt(minute / 60, minute % 60, 0)?;
                Local.from_local_datetime(&time).earliest()
            })
            .ok_or_else(|| ManagerError::System("无法读取今日任务的起始时间".into()))?
            .timestamp_millis() as u64;
        let paths = paths.clone();
        let tokens = tauri::async_runtime::spawn_blocking(move || {
            super::usage::daily_model_tokens(&paths, start, end)
        })
        .await
        .map_err(|error| ManagerError::System(error.to_string()))??;
        // 日期变化只重置领奖记录。已经领到背包里的道具继续保留。
        if next.daily.day != day {
            next.daily = DesktopPetDaily { day: day.clone(), claimed: Vec::new() };
        }
        if action == "claim" {
            if input["day"] != day {
                return Err(ManagerError::System("每日任务已刷新，请重新查看进度".into()));
            }
            let (item, _, goal, _) = REWARDS.iter().find(|(item, _, _, _)| input["item"] == *item)
                .ok_or_else(|| ManagerError::System("桌宠奖励不存在".into()))?;
            if tokens < *goal || next.daily.claimed.iter().any(|id| id == item) {
                return Err(ManagerError::System("任务尚未完成或奖励已领取".into()));
            }
            let care = next.care.get_mut(pet_id)
                .ok_or_else(|| ManagerError::System("桌宠存档尚未初始化".into()))?;
            let quantity = care.items.entry((*item).into()).or_default();
            *quantity = quantity.saturating_add(1);
            next.daily.claimed.push((*item).into());
        }
        let tasks = REWARDS.map(|(item, label, goal, effect)| json!({
            "item": item, "label": label, "goal": goal, "effect": effect,
            "claimed": next.daily.claimed.iter().any(|id| id == item)
        }));
        return Ok((json!({"day":day,"tokens":tokens,"tasks":tasks}), (action == "claim").then_some(next)));
    }

    let care = next.care.get_mut(pet_id)
        .ok_or_else(|| ManagerError::System("桌宠存档尚未初始化".into()))?;
    let animation = if action == "interact" {
        match input["interaction"].as_str() {
            Some("play") if care.values.energy >= 8.0 => {
                care.values.energy -= 8.0;
                care.values.mood = (care.values.mood + 10.0).min(care.limits.mood);
                "jump"
            }
            Some("rest") if care.values.satiety >= 5.0 => {
                care.values.satiety -= 5.0;
                care.values.energy = (care.values.energy + 10.0).min(care.limits.energy);
                "sleep"
            }
            _ => return Err(ManagerError::System("桌宠当前无法进行这项互动".into())),
        }
    } else {
        let (item, _, _, effect) = REWARDS.iter().find(|(item, _, _, _)| input["item"] == *item)
            .ok_or_else(|| ManagerError::System("桌宠道具不存在".into()))?;
        let quantity = care.items.get_mut(*item)
            .filter(|quantity| **quantity > 0)
            .ok_or_else(|| ManagerError::System("桌宠道具数量不足".into()))?;
        let (value, limit, animation) = match input["metric"].as_str() {
            Some("satiety") => (&mut care.values.satiety, &mut care.limits.satiety, "greeting"),
            Some("mood") => (&mut care.values.mood, &mut care.limits.mood, "jump"),
            Some("energy") => (&mut care.values.energy, &mut care.limits.energy, "sleep"),
            _ => return Err(ManagerError::System("请选择要调整的桌宠数值".into())),
        };
        if *item == "stone" {
            let limit_increase = (*limit + *effect).min(f64::from(u32::MAX)) - *limit;
            if limit_increase <= 0.0 {
                return Err(ManagerError::System("这项数值已达到可保存的最大上限".into()));
            }
            *limit += limit_increase;
            *value += limit_increase;
        } else {
            if *value >= *limit {
                return Err(ManagerError::System("这项数值已满".into()));
            }
            *value = (*value + *effect).min(*limit);
        }
        *quantity -= 1;
        animation
    };
    care.last_action = animation.into();
    care.updated_at = Local::now().timestamp_millis() as u64;
    Ok((Value::Null, Some(next)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{
        paths::resolve_app_paths,
        usage_store::{self, UsageSessionUpdate},
    };

    #[test]
    fn desktop_pet_rewards_use_daily_tokens_and_keep_each_pet_save() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let parent = std::env::temp_dir().canonicalize().unwrap();
                let root = parent.join(format!("ai-manager-pet-{}", uuid::Uuid::new_v4()));
                let paths = resolve_app_paths(&root);
                let now = Local::now();
                let timestamp = now.timestamp_millis() as u64;
                usage_store::replace_sessions(
                    &paths,
                    &[UsageSessionUpdate {
                        raw_path: "pet-rewards-fixture".into(),
                        app_type: "codex".into(),
                        updated_at: timestamp,
                        logs: vec![json!({
                            "requestId":"desktop-pet-tokens", "appType":"codex",
                            "rawPath":"pet-rewards-fixture", "createdAt":timestamp,
                            "inputTokens":190_000, "cacheReadTokens":80_000, "outputTokens":10_000
                        })],
                        records: Vec::new(),
                    }],
                ).unwrap();
                let mut desktop = DesktopSettings { enabled: true, pet_id: "first".into(), ..Default::default() };
                assert!(desktop.initialize_care().unwrap());
                let initial = &desktop.care["first"];
                assert!((60.0..=90.0).contains(&initial.limits.satiety));
                assert!((60.0..=90.0).contains(&initial.limits.mood));
                assert!((60.0..=90.0).contains(&initial.limits.energy));
                assert_eq!(initial.values.satiety, initial.limits.satiety);
                assert_eq!(initial.values.mood, initial.limits.mood);
                assert_eq!(initial.values.energy, initial.limits.energy);
                desktop.daily = DesktopPetDaily { day: "2000-01-01".into(), claimed: vec!["stone".into()] };
                let (daily, change) = dispatch(&paths, &desktop, "state", &Value::Null).await.unwrap();
                assert!(change.is_none());
                assert_eq!(daily["tokens"], 200_000);
                assert_eq!(daily["tasks"][2]["claimed"], false);
                let claim = json!({"petId":"first","item":"stone","day":daily["day"]});
                let (_, saved) = dispatch(&paths, &desktop, "claim", &claim).await.unwrap();
                let mut desktop = saved.unwrap();
                assert!(dispatch(&paths, &desktop, "claim", &claim).await.is_err());
                assert_eq!(desktop.care["first"].items["stone"], 1);
                let initial_mood_limit = desktop.care["first"].limits.mood;
                let use_stone = json!({"petId":"first","item":"stone","metric":"mood"});
                let (_, saved) = dispatch(&paths, &desktop, "use-item", &use_stone).await.unwrap();
                desktop = saved.unwrap();
                assert_eq!(desktop.care["first"].limits.mood, initial_mood_limit + 5.0);
                assert_eq!(desktop.care["first"].items["stone"], 0);
                let first = serde_json::to_value(&desktop.care["first"]).unwrap();
                desktop.enabled = false;
                assert!(dispatch(&paths, &desktop, "use-item", &use_stone).await.is_err());
                assert!(!desktop.initialize_care().unwrap());
                desktop.enabled = true;
                desktop.pet_id = "second".into();
                assert!(desktop.initialize_care().unwrap());
                let claim = json!({"petId":"second","item":"stone","day":daily["day"]});
                assert!(dispatch(&paths, &desktop, "claim", &claim).await.is_err());
                desktop.pet_id = "first".into();
                assert!(!desktop.initialize_care().unwrap());
                assert_eq!(serde_json::to_value(&desktop.care["first"]).unwrap(), first);
                let restored = crate::core::settings::normalize_app_settings(
                    root.join("app-settings.json"),
                    Some(json!({"desktop":desktop})),
                );
                assert_eq!(serde_json::to_value(&restored.desktop.care["first"]).unwrap(), first);
                let resolved = root.canonicalize().unwrap();
                assert_eq!(resolved.parent(), Some(parent.as_path()));
                std::fs::remove_dir_all(resolved).unwrap();
            });
    }
}
