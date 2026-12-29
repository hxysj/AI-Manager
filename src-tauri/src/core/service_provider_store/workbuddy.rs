use super::*;
use crate::core::workbuddy_store::{self, WorkBuddyAccount, WorkBuddyDomain};

pub(crate) fn workbuddy_provider_id(wb_account_id: &str) -> String {
    let digest = hash(wb_account_id);
    format!("wb_acp_{}", &digest[..16])
}

fn allocate_local_port(c: &Connection) -> Result<u16, ManagerError> {
    let used: std::collections::HashSet<u16> = query(
        c,
        "SELECT google_gateway_port AS port FROM service_provider_configs WHERE google_gateway_port IS NOT NULL",
        &[],
    )?
    .into_iter()
    .filter_map(|row| row["port"].as_u64().and_then(|p| u16::try_from(p).ok()))
    .collect();
    for port in 17320u16..18320u16 {
        if !used.contains(&port)
            && std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).is_ok()
        {
            return Ok(port);
        }
    }
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .map_err(|e| fail(format!("无法分配 WorkBuddy 本地转发端口：{e}")))?;
    Ok(listener
        .local_addr()
        .map_err(|e| fail(e.to_string()))?
        .port())
}

pub(crate) fn workbuddy_provider_row(
    c: &Connection,
    provider_id: &str,
) -> Result<Value, ManagerError> {
    query(
        c,
        "SELECT id,name,icon,kind,enabled,proxy,deleted_at AS deletedAt,
                account_id AS accountId,account_email AS accountEmail,
                google_gateway_port AS port,account_metadata_json AS metadataJson
         FROM service_provider_configs
         WHERE id=?1 AND kind='workbuddy_acp' AND deleted_at IS NULL",
        &[&provider_id],
    )?
    .pop()
    .ok_or_else(|| fail("WorkBuddy ACP 服务商不存在或已删除"))
}

pub(crate) fn workbuddy_local_key(c: &Connection, provider_id: &str) -> Result<String, ManagerError> {
    let ciphertext: String = c
        .query_row(
            "SELECT google_local_key_ciphertext FROM service_provider_configs
             WHERE id=?1 AND kind='workbuddy_acp' AND deleted_at IS NULL
               AND account_id<>'' AND google_local_key_ciphertext<>''",
            [provider_id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| fail("WorkBuddy 本地转发凭据不存在，请重新绑定账号"))?;
    decrypt_provider_key(&ciphertext)
}

pub(crate) fn workbuddy_gateway_port(c: &Connection, provider_id: &str) -> Result<u16, ManagerError> {
    let port: i64 = c
        .query_row(
            "SELECT google_gateway_port FROM service_provider_configs
             WHERE id=?1 AND kind='workbuddy_acp' AND deleted_at IS NULL AND google_gateway_port IS NOT NULL",
            [provider_id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| fail("WorkBuddy 本地转发端口无效，请重新绑定账号"))?;
    u16::try_from(port)
        .ok()
        .filter(|p| *p != 0)
        .ok_or_else(|| fail("WorkBuddy 本地转发端口超出范围"))
}

pub(crate) fn workbuddy_account_ref(c: &Connection, provider_id: &str) -> Result<String, ManagerError> {
    c.query_row(
        "SELECT account_id FROM service_provider_configs
         WHERE id=?1 AND kind='workbuddy_acp' AND deleted_at IS NULL AND account_id<>''",
        [provider_id],
        |row| row.get::<_, String>(0),
    )
    .optional()?
    .ok_or_else(|| fail("WorkBuddy ACP 服务商未关联有效账号"))
}

pub(crate) fn find_workbuddy_provider_id_by_account(
    c: &Connection,
    wb_account_id: &str,
) -> Result<Option<String>, ManagerError> {
    Ok(c.query_row(
        "SELECT id FROM service_provider_configs
         WHERE kind='workbuddy_acp' AND account_id=?1 AND deleted_at IS NULL LIMIT 1",
        [wb_account_id],
        |row| row.get::<_, String>(0),
    )
    .optional()?)
}

fn normalize_workbuddy_model_id(domain: WorkBuddyDomain, raw_id: &str) -> String {
    let trimmed = raw_id.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let prefix = domain.acp_model_prefix();
    if trimmed.starts_with(prefix) {
        trimmed.to_string()
    } else if let Some(rest) = trimmed
        .strip_prefix("workbuddy/")
        .or_else(|| trimmed.strip_prefix("workbuddy-ai/"))
    {
        format!("{prefix}{rest}")
    } else {
        format!("{prefix}{trimmed}")
    }
}

fn save_workbuddy_models_tx(
    tx: &Connection,
    provider_id: &str,
    domain: WorkBuddyDomain,
    models: &[Value],
) -> Result<Vec<(String, String)>, ManagerError> {
    let mut saved_ids = Vec::new();
    if models.is_empty() {
        return Ok(saved_ids);
    }
    tx.execute(
        "UPDATE service_provider_models SET enabled=0 WHERE provider_id=?1",
        [provider_id],
    )?;
    for model in models {
        let raw_id = model["id"]
            .as_str()
            .or_else(|| model["upstreamModelId"].as_str())
            .unwrap_or("")
            .trim();
        let full_id = normalize_workbuddy_model_id(domain, raw_id);
        if full_id.is_empty() {
            continue;
        }
        let display_name = model["displayName"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&full_id);
        let context_window = model["contextWindow"]
            .as_i64()
            .or_else(|| model["maxTokens"].as_i64())
            .filter(|size| *size > 0);
        let mut catalog = model
            .get("catalog")
            .filter(|v| v.is_object())
            .cloned()
            .unwrap_or_else(|| json!({}));
        if let Some(efforts) = model.get("reasoningEfforts").and_then(Value::as_array) {
            let levels: Vec<Value> = efforts
                .iter()
                .filter_map(Value::as_str)
                .map(|e| json!({ "effort": e, "description": "" }))
                .collect();
            if !levels.is_empty() {
                catalog["supported_reasoning_levels"] = json!(levels);
            }
        }
        let model_row_id = save_model(
            tx,
            provider_id,
            &json!({
                "upstreamModelId": full_id,
                "displayName": display_name,
                "contextWindow": context_window,
                "catalog": catalog,
                "enabled": true
            }),
        )?;
        saved_ids.push((model_row_id, full_id));
    }
    Ok(saved_ids)
}

/// 将国内版或国际版个人 WorkBuddy 账号以纯引用形式接入服务商配置中心（绝不复制 OAuth token）。
pub(crate) fn upsert_workbuddy_provider(
    paths: &AppPaths,
    wb_account: &WorkBuddyAccount,
    models: &[Value],
    agents: &[String],
    default_model: Option<&str>,
    reasoning_effort: Option<&str>,
) -> Result<Value, ManagerError> {
    if wb_account.is_enterprise() {
        return Err(fail("企业版 WorkBuddy 账号暂不支持接入 ACP 共享网关"));
    }
    initialize(paths)?;
    let domain = wb_account.parsed_domain();
    let provider_id = workbuddy_provider_id(&wb_account.id);
    let display_label = if !wb_account.nickname.trim().is_empty() {
        wb_account.nickname.trim()
    } else if !wb_account.email.trim().is_empty() {
        wb_account.email.trim()
    } else {
        wb_account.id.as_str()
    };
    let domain_suffix = match domain {
        WorkBuddyDomain::Domestic => "WorkBuddy 国内",
        WorkBuddyDomain::International => "WorkBuddy 国际",
    };
    let provider_name = format!("{display_label} ({domain_suffix})");
    let ts = now();

    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existing = query(
        &tx,
        "SELECT id,google_gateway_port AS port,google_local_key_ciphertext AS localKey
         FROM service_provider_configs WHERE id=?1",
        &[&provider_id],
    )?
    .pop();

    let port = existing
        .as_ref()
        .and_then(|row| row["port"].as_u64())
        .and_then(|p| u16::try_from(p).ok())
        .filter(|p| *p != 0)
        .map(Ok)
        .unwrap_or_else(|| allocate_local_port(&tx))?;
    let local_key_cipher = existing
        .as_ref()
        .map(|row| text(row, "localKey").to_string())
        .filter(|cipher| !cipher.is_empty())
        .map(Ok)
        .unwrap_or_else(|| encrypt_provider_key(&id()))?;

    let metadata = json!({
        "apiCredentialKind": "workbuddy_acp",
        "gatewayMode": "native",
        "fixedAccountId": wb_account.id,
        "domain": domain.as_str(),
        "modelPrefix": domain.acp_model_prefix(),
        "nickname": wb_account.nickname,
        "email": wb_account.email,
        "updatedAt": ts,
    });

    if existing.is_some() {
        tx.execute(
            "UPDATE service_provider_configs SET
                name=?2,icon='codebuddy.svg',kind='workbuddy_acp',upstream_protocol='responses',
                auth_mode='bearer',base_url='workbuddy-acp://native',enabled=1,deleted_at=NULL,
                account_id=?3,account_email=?4,credentials_ciphertext='',
                google_local_key_ciphertext=?5,google_gateway_port=?6,account_metadata_json=?7,
                credential_generation=credential_generation+1,revision=revision+1,
                account_updated_at=?8,updated_at=?8
             WHERE id=?1",
            params![
                provider_id,
                provider_name,
                wb_account.id,
                wb_account.email,
                local_key_cipher,
                port as i64,
                metadata.to_string(),
                ts
            ],
        )?;
    } else {
        tx.execute(
            "INSERT INTO service_provider_configs(
                id,name,icon,kind,upstream_protocol,auth_mode,base_url,proxy,headers_json,note,
                enabled,revision,created_at,updated_at,account_id,account_email,
                credentials_ciphertext,credential_generation,account_metadata_json,
                google_local_key_ciphertext,google_gateway_port,account_updated_at
             ) VALUES(
                ?1,?2,'codebuddy.svg','workbuddy_acp','responses','bearer','workbuddy-acp://native',
                '','{}','',1,1,?3,?3,?4,?5,'',1,?6,?7,?8,?3
             )",
            params![
                provider_id,
                provider_name,
                ts,
                wb_account.id,
                wb_account.email,
                metadata.to_string(),
                local_key_cipher,
                port as i64
            ],
        )?;
    }

    let saved_models = save_workbuddy_models_tx(&tx, &provider_id, domain, models)?;
    let requested_default = default_model
        .map(|m| normalize_workbuddy_model_id(domain, m))
        .filter(|m| !m.is_empty());
    let default_model_id: Option<String> = if let Some(ref target_name) = requested_default {
        tx.query_row(
            "SELECT id FROM service_provider_models WHERE provider_id=?1 AND upstream_model_id=?2 AND enabled=1",
            params![provider_id, target_name],
            |row| row.get(0),
        )
        .optional()?
    } else {
        None
    }
    .or_else(|| saved_models.first().map(|(id, _)| id.clone()))
    .or_else(|| {
        tx.query_row(
            "SELECT id FROM service_provider_models WHERE provider_id=?1 AND enabled=1 ORDER BY created_at,id LIMIT 1",
            [&provider_id],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten()
    });

    let all_agents = ["codex", "claude", "claude-desktop", "gateway"];
    let active_agents: Vec<&str> = if agents.is_empty() {
        vec!["codex", "claude", "claude-desktop", "gateway"]
    } else {
        agents
            .iter()
            .map(String::as_str)
            .filter(|a| all_agents.contains(a))
            .collect()
    };

    for agent in all_agents {
        let enabled = active_agents.contains(&agent);
        let options = if agent == "codex" {
            let mut obj = json!({
                "syncModelList": true,
                "serviceTierFast": false,
                "modelContextWindowEnabled": false,
                "modelAutoCompactTokenLimit": 900000
            });
            if let Some(effort) = reasoning_effort.filter(|e| !e.trim().is_empty()) {
                if crate::api::codex_models::effort(&json!(effort)).is_some() {
                    obj["modelReasoningEffort"] = json!(effort);
                }
            }
            obj
        } else if agent == "claude-desktop" {
            json!({ "modelMappings": {} })
        } else {
            json!({})
        };
        tx.execute(
            "INSERT INTO service_provider_agent_bindings(provider_id,agent_type,enabled,default_model_id,options_json,updated_at)
             VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(provider_id,agent_type) DO UPDATE SET
               enabled=excluded.enabled,
               default_model_id=coalesce(excluded.default_model_id,service_provider_agent_bindings.default_model_id),
               options_json=excluded.options_json,
               revision=revision+1,
               updated_at=excluded.updated_at",
            params![
                provider_id,
                agent,
                enabled,
                default_model_id,
                options.to_string(),
                ts
            ],
        )?;
    }

    tx.commit()?;
    Ok(json!({
        "providerId": provider_id,
        "port": port,
        "domain": domain.as_str(),
        "modelPrefix": domain.acp_model_prefix(),
        "modelCount": saved_models.len(),
    }))
}

pub(crate) fn sync_workbuddy_models(
    paths: &AppPaths,
    provider_id: &str,
    domain: WorkBuddyDomain,
    models: &[Value],
) -> Result<(), ManagerError> {
    // 发现为空时保留原有已保存模型目录，不覆盖清空。
    if models.is_empty() {
        return Ok(());
    }
    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let cfg = config(&tx, provider_id)?;
    if cfg["kind"] != "workbuddy_acp" || !cfg["deletedAt"].is_null() {
        return Err(fail("WorkBuddy ACP 服务商不存在或已删除"));
    }
    let saved = save_workbuddy_models_tx(&tx, provider_id, domain, models)?;
    // 模型首次自动探测完成后，为尚未设置默认模型的 Agent 绑定补齐默认模型。
    if let Some((first_model_id, _)) = saved.first() {
        tx.execute(
            "UPDATE service_provider_agent_bindings
             SET default_model_id=?2,revision=revision+1,updated_at=?3
             WHERE provider_id=?1 AND default_model_id IS NULL",
            params![provider_id, first_model_id, now()],
        )?;
    }
    tx.execute(
        "UPDATE service_provider_configs SET revision=revision+1,updated_at=?2 WHERE id=?1",
        params![provider_id, now()],
    )?;
    tx.commit()?;
    Ok(())
}

/// 自动把本地所有非企业版 WorkBuddy 账号同步为共享网关服务商（无需用户手动点击接入）。
/// - 已有记录保留用户的启用状态、模型目录与 Agent 绑定，只同步展示名称与邮箱；
/// - 新账号或曾删除后重新登录的账号自动创建/恢复并默认授权 Codex / Claude / Claude Desktop / 共享网关；
/// - 底层账号已被删除或变为企业版时，自动停用对应的悬空引用。
pub(crate) fn ensure_workbuddy_providers_synced(paths: &AppPaths) -> Result<(), ManagerError> {
    let (accounts, _) = match workbuddy_store::list_accounts(paths, None) {
        Ok(v) => v,
        Err(_) => return Ok(()),
    };
    let eligible: Vec<&WorkBuddyAccount> = accounts
        .iter()
        .filter(|acc| !acc.is_enterprise() && !acc.id.trim().is_empty())
        .collect();

    let mut c = database::open(paths)?;
    if !table_exists(&c, "service_provider_configs")? {
        return Ok(());
    }
    let existing_rows = query(
        &c,
        "SELECT id,name,account_id AS accountId,account_email AS accountEmail,
                enabled,deleted_at AS deletedAt,google_gateway_port AS port,
                google_local_key_ciphertext AS localKey
         FROM service_provider_configs WHERE kind='workbuddy_acp'",
        &[],
    )?;
    if eligible.is_empty() && existing_rows.is_empty() {
        return Ok(());
    }

    let eligible_ids: std::collections::HashSet<&str> =
        eligible.iter().map(|acc| acc.id.as_str()).collect();
    let ts = now();
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;

    for acc in &eligible {
        let domain = acc.parsed_domain();
        let provider_id = workbuddy_provider_id(&acc.id);
        let display_label = if !acc.nickname.trim().is_empty() {
            acc.nickname.trim()
        } else if !acc.email.trim().is_empty() {
            acc.email.trim()
        } else {
            acc.id.as_str()
        };
        let domain_suffix = match domain {
            WorkBuddyDomain::Domestic => "WorkBuddy 国内",
            WorkBuddyDomain::International => "WorkBuddy 国际",
        };
        let provider_name = format!("{display_label} ({domain_suffix})");
        let metadata = json!({
            "apiCredentialKind": "workbuddy_acp",
            "gatewayMode": "native",
            "fixedAccountId": acc.id,
            "domain": domain.as_str(),
            "modelPrefix": domain.acp_model_prefix(),
            "nickname": acc.nickname,
            "email": acc.email,
            "updatedAt": ts,
        });

        if let Some(row) = existing_rows.iter().find(|r| text(r, "id") == provider_id) {
            let was_deleted = !row["deletedAt"].is_null();
            let name_changed = text(row, "name") != provider_name
                || text(row, "accountEmail") != acc.email
                || text(row, "accountId") != acc.id;
            let missing_key = text(row, "localKey").is_empty();
            let missing_port = row["port"].as_u64().is_none_or(|p| p == 0);
            if was_deleted || name_changed || missing_key || missing_port {
                let port = row["port"]
                    .as_u64()
                    .and_then(|p| u16::try_from(p).ok())
                    .filter(|p| *p != 0)
                    .map(Ok)
                    .unwrap_or_else(|| allocate_local_port(&tx))?;
                let local_key_cipher = Some(text(row, "localKey").to_string())
                    .filter(|s| !s.is_empty())
                    .map(Ok)
                    .unwrap_or_else(|| encrypt_provider_key(&id()))?;
                tx.execute(
                    "UPDATE service_provider_configs SET
                        name=?2,account_id=?3,account_email=?4,
                        enabled=CASE WHEN deleted_at IS NOT NULL THEN 1 ELSE enabled END,
                        deleted_at=NULL,google_local_key_ciphertext=?5,google_gateway_port=?6,
                        account_metadata_json=?7,account_updated_at=?8,updated_at=?8
                     WHERE id=?1",
                    params![
                        provider_id,
                        provider_name,
                        acc.id,
                        acc.email,
                        local_key_cipher,
                        port as i64,
                        metadata.to_string(),
                        ts
                    ],
                )?;
            }
            if was_deleted {
                for agent in ["codex", "claude", "claude-desktop", "gateway"] {
                    let options = if agent == "codex" {
                        json!({
                            "syncModelList": true,
                            "serviceTierFast": false,
                            "modelContextWindowEnabled": false,
                            "modelAutoCompactTokenLimit": 900000
                        })
                    } else if agent == "claude-desktop" {
                        json!({ "modelMappings": {} })
                    } else {
                        json!({})
                    };
                    tx.execute(
                        "INSERT INTO service_provider_agent_bindings(provider_id,agent_type,enabled,default_model_id,options_json,updated_at)
                         VALUES(?1,?2,1,NULL,?3,?4)
                         ON CONFLICT(provider_id,agent_type) DO UPDATE SET
                           enabled=1,revision=revision+1,updated_at=excluded.updated_at",
                        params![provider_id, agent, options.to_string(), ts],
                    )?;
                }
            }
        } else {
            let port = allocate_local_port(&tx)?;
            let local_key_cipher = encrypt_provider_key(&id())?;
            tx.execute(
                "INSERT INTO service_provider_configs(
                    id,name,icon,kind,upstream_protocol,auth_mode,base_url,proxy,headers_json,note,
                    enabled,revision,created_at,updated_at,account_id,account_email,
                    credentials_ciphertext,credential_generation,account_metadata_json,
                    google_local_key_ciphertext,google_gateway_port,account_updated_at
                 ) VALUES(
                    ?1,?2,'codebuddy.svg','workbuddy_acp','responses','bearer','workbuddy-acp://native',
                    '','{}','',1,1,?3,?3,?4,?5,'',1,?6,?7,?8,?3
                 )",
                params![
                    provider_id,
                    provider_name,
                    ts,
                    acc.id,
                    acc.email,
                    metadata.to_string(),
                    local_key_cipher,
                    port as i64
                ],
            )?;
            for agent in ["codex", "claude", "claude-desktop", "gateway"] {
                let options = if agent == "codex" {
                    json!({
                        "syncModelList": true,
                        "serviceTierFast": false,
                        "modelContextWindowEnabled": false,
                        "modelAutoCompactTokenLimit": 900000
                    })
                } else if agent == "claude-desktop" {
                    json!({ "modelMappings": {} })
                } else {
                    json!({})
                };
                tx.execute(
                    "INSERT INTO service_provider_agent_bindings(provider_id,agent_type,enabled,default_model_id,options_json,updated_at)
                     VALUES(?1,?2,1,NULL,?3,?4)",
                    params![provider_id, agent, options.to_string(), ts],
                )?;
            }
        }
    }

    for row in &existing_rows {
        let acc_id = text(row, "accountId");
        if row["deletedAt"].is_null() && row["enabled"] == 1 && !eligible_ids.contains(acc_id) {
            let pid = text(row, "id");
            tx.execute(
                "UPDATE service_provider_configs SET enabled=0,revision=revision+1,updated_at=?2 WHERE id=?1",
                params![pid, ts],
            )?;
            tx.execute(
                "UPDATE service_provider_agent_bindings SET enabled=0,revision=revision+1,updated_at=?2 WHERE provider_id=?1",
                params![pid, ts],
            )?;
        }
    }

    tx.commit()?;
    Ok(())
}

/// 删除底层 WorkBuddy 账号时联动停用对应 ACP 服务商并撤销网关令牌，防止产生悬空引用。
pub(crate) fn disable_workbuddy_provider_by_account(
    paths: &AppPaths,
    wb_account_id: &str,
) -> Result<Option<String>, ManagerError> {
    let mut c = database::open(paths)?;
    if !table_exists(&c, "service_provider_configs")? {
        return Ok(None);
    }
    let Some(provider_id) = find_workbuddy_provider_id_by_account(&c, wb_account_id)? else {
        return Ok(None);
    };
    let ts = now();
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "UPDATE service_provider_configs SET enabled=0,revision=revision+1,updated_at=?2 WHERE id=?1",
        params![provider_id, ts],
    )?;
    tx.execute(
        "UPDATE service_provider_agent_bindings SET enabled=0,revision=revision+1,updated_at=?2 WHERE provider_id=?1",
        params![provider_id, ts],
    )?;
    tx.execute(
        "UPDATE service_gateway_tokens SET status='revoked',revoked_at=?2
         WHERE instance_id IN (SELECT id FROM service_agent_instances WHERE provider_id=?1)
           AND status='active'",
        params![provider_id, ts],
    )?;
    tx.commit()?;
    Ok(Some(provider_id))
}

/// 组装状态页返回的 WorkBuddy ACP 关联投影，动态从加密账号库读取脱敏余额，不暴露任何 Token。
pub(super) fn list_workbuddy_projections(
    paths: &AppPaths,
    c: &Connection,
) -> Result<Vec<Value>, ManagerError> {
    let rows = query(
        c,
        "SELECT id AS providerId,account_id AS accountId,account_email AS email,
                google_gateway_port AS port,account_metadata_json AS metadataJson
         FROM service_provider_configs
         WHERE kind='workbuddy_acp' AND account_id<>'' AND deleted_at IS NULL",
        &[],
    )?;
    let mut out = Vec::with_capacity(rows.len());
    for mut row in rows {
        let wb_id = text(&row, "accountId").to_string();
        if let Ok(acc) = workbuddy_store::load_account(paths, &wb_id) {
            row["domain"] = json!(acc.parsed_domain().as_str());
            row["nickname"] = json!(acc.nickname);
            row["email"] = json!(acc.email);
            row["status"] = json!(if acc.status.is_empty() { "active" } else { acc.status.as_str() });
            row["quotaRaw"] = acc.quota_raw;
            row["usageRaw"] = acc.usage_raw;
            row["checkinStreak"] = json!(acc.checkin_streak);
            row["lastCheckinTime"] = json!(acc.last_checkin_time);
            row["tokenGeneration"] = json!(acc.token_generation);
            row["accountExists"] = json!(true);
        } else {
            row["status"] = json!("missing");
            row["accountExists"] = json!(false);
        }
        out.push(row);
    }
    Ok(out)
}
