use super::*;
use crate::core::paths::resolve_app_paths;
use crate::core::{
    provider_store, rule_store, skill_store, translation_store, usage_store,
};
use serde_json::json;

struct LegacyData {
    root: std::path::PathBuf,
    paths: AppPaths,
}

impl LegacyData {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("legacy-upgrade-{}", uuid::Uuid::new_v4()));
        let paths = resolve_app_paths(&root);
        let connection = open(&paths).unwrap();
        connection
            .execute_batch(include_str!("fixtures/legacy-0be86b3.sql"))
            .unwrap();
        Self { root, paths }
    }

    fn initialize(&self) -> Result<(), ManagerError> {
        // 与安装包启动相同的前置迁移，再验证首屏涉及的各存储模块。
        translation_store::initialize(&self.paths)?;
        provider_store::initialize(&self.paths)?;
        skill_store::initialize(&self.paths)?;
        usage_store::initialize(&self.paths)?;
        rule_store::initialize(&self.paths)?;
        Ok(())
    }

    fn initial_state(&self) -> serde_json::Value {
        let settings = crate::core::settings::normalize_app_settings(
            self.root.join("app-settings.json"),
            Some(json!({"dataPath":self.root,"cliConfigPaths":{
                "claude":self.root.join("claude"),"codex":self.root.join("codex")
            }})),
        );
        crate::core::storage_state::create_initial_state(&self.paths, &settings).unwrap()
    }
}

impl Drop for LegacyData {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn legacy_upgrade_empty_release_schema() {
    let data = LegacyData::new();
    data.initialize().unwrap();
    data.initialize().unwrap();
}

#[test]
fn legacy_upgrade_uuid_desktop_keys_and_active_account() {
    let data = LegacyData::new();
    let desktop_id = uuid::Uuid::new_v4().to_string();
    let account_id = uuid::Uuid::new_v4().to_string();
    let encrypted = crate::api::runtime_provider::encrypt_provider_key("legacy-secret").unwrap();
    let hash = crate::core::provider_key_usage::fingerprint("legacy-secret");
    let connection = open(&data.paths).unwrap();
    for (table, item) in [
        (
            "claude_desktop_providers",
            json!({"id":desktop_id,"name":"旧桌面供应商","mode":"custom"}),
        ),
        (
            "codex_accounts",
            json!({"id":account_id,"email":"legacy@example.test","auth":{"accessToken":"legacy-token"}}),
        ),
    ] {
        connection
            .execute(
                &format!("INSERT INTO {table} VALUES(?1,0,?2)"),
                params![item["id"].as_str().unwrap(), item.to_string()],
            )
            .unwrap();
    }
    connection
        .execute(
            "INSERT INTO provider_keys VALUES(?1,?2)",
            params![
                format!("claude-desktop:{desktop_id}"),
                json!({"keys":[{"id":"legacy-key","value":encrypted}],"activeKeyId":"legacy-key"})
                    .to_string()
            ],
        )
        .unwrap();
    connection.execute("INSERT INTO provider_key_usage(provider_id,key_id,key_hash,request_count,success_count) VALUES(?1,'legacy-key',?2,7,7)",
        params![format!("claude-desktop:{desktop_id}"),hash]).unwrap();
    connection
        .execute(
            "INSERT INTO codex_active_account VALUES(1,?1)",
            [&account_id],
        )
        .unwrap();
    drop(connection);
    data.initialize().unwrap();
    assert_eq!(
        provider_store::read_keys(&data.paths).unwrap()[&format!("claude-desktop:{desktop_id}")]
            ["activeKeyId"],
        "legacy-key"
    );
    assert_eq!(
        provider_store::read_active_codex_account_id(&data.paths).unwrap(),
        account_id
    );
    data.initialize().unwrap();
    let connection = open(&data.paths).unwrap();
    assert_eq!(connection.query_row("SELECT request_count FROM provider_keys WHERE provider_id=?1 AND id='legacy-key' AND is_current=1",
        [&desktop_id], |row| row.get::<_,i64>(0)).unwrap(), 7);
    drop(connection);
    assert_eq!(data.initial_state()["codexAccounts"][0]["id"], account_id);
    crate::api::runtime_provider::capture_key_bindings(&data.paths).unwrap();
}

#[test]
fn legacy_upgrade_populated_skills_rules_usage_and_translation() {
    let data = LegacyData::new();
    let connection = open(&data.paths).unwrap();
    for (table, key, item) in [
        (
            "skills",
            "old-skill",
            json!({"id":"old-skill","name":"old-skill","description":"技能描述","content":"旧正文","installedTargets":["claude"]}),
        ),
        (
            "skill_groups",
            "old-group",
            json!({"id":"old-group","name":"旧分组","skillIds":["old-skill"]}),
        ),
        (
            "skill_repositories",
            "old-repo",
            json!({"id":"old-repo","name":"旧仓库","source":"https://example.test/repo.git"}),
        ),
        (
            "skill_repository_cache",
            "old-repo",
            json!({"id":"old-repo","status":"ready","skills":[{"name":"cached-skill","description":"缓存描述"}],"lastSyncedAt":100}),
        ),
    ] {
        connection
            .execute(
                &format!("INSERT INTO {table} VALUES(?1,0,?2)"),
                params![key, item.to_string()],
            )
            .unwrap();
    }
    connection
        .execute(
            "INSERT INTO rule_prompts VALUES('old-rule','common','old.md',100,?1)",
            [json!({"id":"old-rule","name":"旧规则"}).to_string()],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO rule_profiles VALUES('claude',?1)",
            [json!({"activePromptId":"old-rule"}).to_string()],
        )
        .unwrap();
    connection.execute("INSERT INTO usage_logs(request_id,raw_path,created_at,app_type,payload_json) VALUES('old-request','old-session',100,'claude',?1)",
        [json!({"inputTokens":123,"outputTokens":45,"totalCostUsd":0.25,"costLockedAt":100}).to_string()]).unwrap();
    connection
        .execute(
            "INSERT INTO usage_request_records VALUES('old-request',100,?1)",
            [
                json!({"requestId":"old-request","providerId":"old-provider","apiKeyId":"old-key"})
                    .to_string(),
            ],
        )
        .unwrap();
    connection
        .execute("INSERT INTO usage_pricing_config VALUES(1,7.5)", [])
        .unwrap();
    connection.execute("INSERT INTO codex_quota_stages VALUES('old-stage','old-account','primary',1000,100,200,0,?1)",
        [json!({"id":"old-stage","usedPercent":25.0,"limitWindowSeconds":900}).to_string()]).unwrap();
    connection
        .execute(
            "INSERT INTO translation_history VALUES('old-translation',100,?1)",
            [
                json!({"sourceText":"原文","translatedText":"translation","status":"completed"})
                    .to_string(),
            ],
        )
        .unwrap();
    connection.execute("INSERT INTO translation_requests VALUES('old-translation-request','old-translation',100,?1)",
        [json!({"inputTokens":10,"outputTokens":20,"status":"completed"}).to_string()]).unwrap();
    drop(connection);
    data.initialize().unwrap();
    data.initialize().unwrap();
    let skills = skill_store::read_skills(&data.paths).unwrap();
    assert_eq!(skills[0]["description"], "技能描述");
    assert_eq!(skills[0]["groupId"], "old-group");
    assert!(skills[0].get("content").is_none());
    assert_eq!(
        skill_store::read_repositories(&data.paths).unwrap()[0]["skills"][0]["name"],
        "cached-skill"
    );
    assert_eq!(
        rule_store::read_profiles(&data.paths).unwrap()["claude"]["activePromptId"],
        "old-rule"
    );
    let logs = usage_store::read_all_logs(&data.paths).unwrap();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0]["inputTokens"], 123);
    assert_eq!(logs[0]["providerId"], "old-provider");
    assert_eq!(logs[0]["apiKeyId"], "old-key");
    assert_eq!(logs[0]["totalCostUsd"], 0.25);
    assert_eq!(
        usage_store::read_pricing(&data.paths).unwrap()["exchangeRate"],
        7.5
    );
    assert_eq!(
        translation_store::list(&data.paths, &json!({})).unwrap()["items"][0]["sourceText"],
        "原文"
    );
    let connection = open(&data.paths).unwrap();
    assert_eq!(
        connection
            .query_row(
                "SELECT used_percent FROM codex_quota_stages WHERE id='old-stage'",
                [],
                |row| row.get::<_, f64>(0)
            )
            .unwrap(),
        25.0
    );
    assert_eq!(connection.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN (
        'providers_legacy',
        'rule_prompts','skill_installs','skill_trash','usage_logs','usage_request_records','translation_history','translation_requests')",
        [], |row|row.get::<_,i64>(0)).unwrap(),0);
    assert_eq!(
        connection
            .query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
    drop(connection);
    let state = data.initial_state();
    assert_eq!(state["skills"][0]["description"], "技能描述");
    assert_eq!(state["rules"]["prompts"][0]["id"], "old-rule");
}

#[test]
fn legacy_upgrade_pre_database_json_and_separate_usage_database() {
    let data = LegacyData::new();
    let connection = open(&data.paths).unwrap();
    for name in read_table_names(&connection, "main").unwrap() {
        connection
            .execute_batch(&format!("DROP TABLE {}", quote_identifier(&name)))
            .unwrap();
    }
    drop(connection);
    let files = &data.paths.storage_files;
    for (path, value) in [
        (
            &files.providers,
            json!([{"id":"json-provider","name":"旧供应商","cli":"codex"}]),
        ),
        (
            &files.skills,
            json!([{"id":"json-skill","name":"json-skill","description":"JSON 技能"}]),
        ),
        (
            &files.skill_groups,
            json!([{"id":"json-group","name":"JSON 分组","skillIds":["json-skill"]}]),
        ),
        (
            &files.runtime_provider_keys,
            json!({"json-provider":{"keys":[{"id":"json-key","value":"encrypted"}],"activeKeyId":"json-key"}}),
        ),
        (
            &files.runtime_profiles,
            json!([{"id":"json-profile","cli":"codex","providerId":"json-provider","model":"old-model"}]),
        ),
        (
            &files.usage_request_records,
            json!([{"requestId":"json-request","providerId":"json-provider","apiKeyId":"json-key","createdAt":100}]),
        ),
        (
            &files.usage_logs,
            json!([{"requestId":"json-request","inputTokens":11,"totalCostUsd":0.2}]),
        ),
    ] {
        std::fs::create_dir_all(Path::new(path).parent().unwrap()).unwrap();
        std::fs::write(path, value.to_string()).unwrap();
    }
    std::fs::create_dir_all(Path::new(&files.usage_database).parent().unwrap()).unwrap();
    let usage = Connection::open(&files.usage_database).unwrap();
    usage
        .execute_batch(include_str!("fixtures/legacy-0be86b3.sql"))
        .unwrap();
    usage.execute("INSERT INTO usage_logs(request_id,raw_path,created_at,payload_json) VALUES('separate-request','old-file',100,?1)",
        [json!({"inputTokens":42}).to_string()]).unwrap();
    drop(usage);
    data.initialize().unwrap();
    data.initialize().unwrap();
    assert_eq!(
        provider_store::read_providers(&data.paths).unwrap()[0]["id"],
        "json-provider"
    );
    assert_eq!(
        provider_store::read_keys(&data.paths).unwrap()["json-provider"]["activeKeyId"],
        "json-key"
    );
    assert_eq!(
        skill_store::read_skills(&data.paths).unwrap()[0]["groupId"],
        "json-group"
    );
    let logs = usage_store::read_all_logs(&data.paths).unwrap();
    assert_eq!(logs.len(), 2);
    assert_eq!(
        logs.iter()
            .find(|log| log["requestId"] == "separate-request")
            .unwrap()["inputTokens"],
        42
    );
    let json_log = logs
        .iter()
        .find(|log| log["requestId"] == "json-request")
        .unwrap();
    assert_eq!(json_log["providerId"], "json-provider");
    assert_eq!(json_log["apiKeyId"], "json-key");
    assert_eq!(json_log["inputTokens"], 11);
    assert_eq!(json_log["totalCostUsd"], 0.2);
    assert!(!Path::new(&files.providers).exists());
    assert!(!Path::new(&files.usage_database).exists());
}
