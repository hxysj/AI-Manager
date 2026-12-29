use super::{decrypt_backup_data, sha256_text, AppPaths, ManagerError, Map, Value};
use crate::core::workbuddy_store::{self, WorkBuddyAccount};
use serde_json::json;

pub(super) const FIELD: &str = "workBuddyAccounts";

fn choice_key(account: &WorkBuddyAccount) -> String {
    format!(
        "workbuddy-account:{}",
        json!([account.domain, account.id])
    )
}

fn display_domain(domain: &str) -> &'static str {
    if domain == "workbuddy_ai" {
        "WorkBuddy AI"
    } else {
        "WorkBuddy"
    }
}

fn account_title(account: &WorkBuddyAccount) -> String {
    let label = if !account.email.trim().is_empty() {
        account.email.trim()
    } else if !account.nickname.trim().is_empty() {
        account.nickname.trim()
    } else if !account.uid.trim().is_empty() {
        account.uid.trim()
    } else {
        account.id.trim()
    };
    format!("{} / {label}", display_domain(&account.domain))
}

fn preview_content(account: &WorkBuddyAccount) -> Result<String, ManagerError> {
    let fingerprint = sha256_text(&format!(
        "{}|{}|{}|{}",
        account.access_token, account.refresh_token, account.uid, account.enterprise_id
    ));
    Ok(serde_json::to_string_pretty(&json!({
        "域": display_domain(&account.domain),
        "邮箱": account.email,
        "UID": account.uid,
        "凭据指纹": &fingerprint[..12],
        "过期时间": account.expires_at,
    }))?)
}

fn comparable_value(account: &WorkBuddyAccount) -> Value {
    json!({
        "domain": account.domain,
        "email": account.email,
        "uid": account.uid,
        "enterpriseId": account.enterprise_id,
        "accessToken": account.access_token,
        "refreshToken": account.refresh_token,
        "expiresAt": account.expires_at,
        "tokenGeneration": account.token_generation,
    })
}

pub(super) fn collect(paths: &AppPaths) -> Result<Vec<WorkBuddyAccount>, ManagerError> {
    let (accounts, _warnings) = workbuddy_store::list_accounts(paths, None)?;
    Ok(accounts)
}

pub(super) fn decode(backup: &Value) -> Result<Vec<WorkBuddyAccount>, ManagerError> {
    let Some(encrypted) = backup.get(FIELD) else {
        return Ok(Vec::new());
    };
    let encrypted = encrypted
        .as_str()
        .ok_or_else(|| ManagerError::System("WorkBuddy 账号备份格式不正确".into()))?;
    let decrypted = decrypt_backup_data(encrypted)?;
    let accounts: Vec<WorkBuddyAccount> = serde_json::from_value(decrypted)
        .map_err(|error| ManagerError::System(format!("解析 WorkBuddy 账号备份失败：{error}")))?;
    Ok(accounts)
}

pub(super) fn append_preview(
    paths: &AppPaths,
    backup: &[WorkBuddyAccount],
    preview: &mut Value,
) -> Result<(), ManagerError> {
    if backup.is_empty() {
        return Ok(());
    }
    let current = collect(paths)?;
    for account in backup {
        if account.id.trim().is_empty() {
            continue;
        }
        let key = choice_key(account);
        let existing = current.iter().find(|item| choice_key(item) == key);
        if existing.is_some_and(|item| comparable_value(item) == comparable_value(account)) {
            continue;
        }
        let group_path = format!("workbuddy/{}", account.domain);
        let item = json!({
            "key": key,
            "type": "WorkBuddy 账号",
            "name": account_title(account),
            "path": format!("{group_path}/{}", account.id),
            "groupPath": group_path,
            "status": if existing.is_some() { "conflict" } else { "added" },
            "currentContent": existing.map(preview_content).transpose()?.unwrap_or_default(),
            "backupContent": preview_content(account)?,
        });
        let bucket = if existing.is_some() {
            "conflicts"
        } else {
            "added"
        };
        preview[bucket].as_array_mut().unwrap().push(item);
    }
    preview["addedCount"] = json!(preview["added"].as_array().unwrap().len());
    preview["conflictCount"] = json!(preview["conflicts"].as_array().unwrap().len());
    Ok(())
}

pub(super) async fn restore(
    paths: &AppPaths,
    backup: &[WorkBuddyAccount],
    choices: &Map<String, Value>,
) -> Result<(), ManagerError> {
    if backup.is_empty() {
        return Ok(());
    }
    let current = collect(paths)?;
    for account in backup {
        if account.id.trim().is_empty() {
            continue;
        }
        let key = choice_key(account);
        if super::choice_text(choices, &key) == "skip" {
            continue;
        }
        let existing = current.iter().find(|item| choice_key(item) == key);
        let use_backup = super::choice_text(choices, &key) == "backup"
            || super::choice_text(choices, "*") == "backup";
        if existing.is_some_and(|item| comparable_value(item) == comparable_value(account) || !use_backup)
        {
            continue;
        }
        // 使用目标机器的 WorkBuddy 主密钥重新加密保存，避免跨机密钥不匹配。
        workbuddy_store::save_account(paths, account).await?;
    }
    Ok(())
}
