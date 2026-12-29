use super::*;
use crate::core::{database, service_provider_store as store, usage_store};
use rusqlite::{params, Connection, TransactionBehavior};

// 转换后的 Messages 使用可回溯的本地 ID，Usage 可与客户端会话精确去重。
pub(super) fn client_message_id(record: &Value) -> String {
    format!(
        "msg_aim_{}",
        store::text(record, "serviceRequestId").replace('-', "")
    )
}

// Hyper 可能在响应头返回前取消处理任务；最后一个上下文退出时关闭遗留账本。
pub(super) struct RequestLease {
    paths: AppPaths,
    request_id: String,
}

impl Drop for RequestLease {
    fn drop(&mut self) {
        let result = (|| -> Result<(), ManagerError> {
            let mut c = database::open(&self.paths)?;
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let now = store::now();
            tx.execute(
                "UPDATE service_gateway_attempts SET state='unknown',finished_at=?2,
                 error_message='请求处理已中断，最终用量未知'
                 WHERE request_id=?1 AND finished_at IS NULL",
                params![self.request_id, now],
            )?;
            tx.execute(
                "UPDATE service_gateway_requests SET state='unknown',finished_at=?2,
                 error_message='请求处理已中断，最终用量未知'
                 WHERE id=?1 AND finished_at IS NULL",
                params![self.request_id, now],
            )?;
            tx.commit()?;
            Ok(())
        })();
        if let Err(error) = result {
            eprintln!("共享网关中断请求保存失败：{error}");
        }
    }
}

pub async fn start(registry: &GatewayServerRegistry, paths: &AppPaths) -> Result<(), ManagerError> {
    {
        let _guard = registry.store_lock.lock().await;
        prune_gateway_logs(paths)?;
    }
    let address = SocketAddr::from(([127, 0, 0, 1], store::PORT));
    let mut guard = registry.inner.lock().await;
    if guard.as_ref().is_some_and(|(_, task)| !task.is_finished()) {
        return Ok(());
    }
    let listener = TcpListener::bind(address)
        .await
        .map_err(|cause| ManagerError::System(format!("共享网关无法监听 {address}：{cause}")))?;
    *guard = Some((
        address,
        spawn_listener_with_catalog_refresh(
            listener,
            GatewayContext {
                paths: paths.clone(),
                cli_targets: json!([]),
                store_lock: registry.store_lock.clone(),
                service_mode: true,
                legacy_request: None,
                _service_request: None,
            },
            true,
        ),
    ));
    Ok(())
}

fn accepting(c: &Connection) -> Result<bool, ManagerError> {
    Ok(c.query_row("SELECT EXISTS(SELECT 1 FROM app_metadata WHERE key=?1 AND value='service')
        AND NOT EXISTS(SELECT 1 FROM app_metadata WHERE key='service_provider:accepting' AND value='0')",
        [store::MODE_KEY], |r| r.get(0))?)
}

pub(crate) fn authorize(c: &Connection, secret: &str) -> Result<Value, ManagerError> {
    if secret.is_empty() {
        return Err(store::fail("缺少共享网关 Token"));
    }
    store::query(c, "SELECT t.id AS tokenId,i.id AS instanceId,i.agent_type AS agentType,i.provider_id AS providerId,
        i.model_id AS modelId,i.client_protocol AS clientProtocol,i.agent_version AS agentVersion,i.config_path AS configPath,p.revision AS providerRevision,
        t.reasoning_effort_limit AS reasoningEffortLimit,p.kind AS providerKind
        FROM service_gateway_tokens t JOIN service_agent_instances i ON i.id=t.instance_id
        JOIN service_provider_configs p ON p.id=i.provider_id
        JOIN service_provider_agent_bindings b ON b.provider_id=p.id AND b.agent_type=i.agent_type
        WHERE t.token_hash=?1 AND t.status='active' AND (t.expires_at IS NULL OR t.expires_at>?2)
        AND i.status='active' AND i.sync_status='synced' AND p.enabled=1 AND p.deleted_at IS NULL AND b.enabled=1",
        &[&store::hash(secret), &store::now()])?.pop().ok_or_else(|| store::fail("Token 无效、实例未同步或 Agent 未获授权"))
}

fn receive(
    paths: &AppPaths,
    secret: &str,
    path: &str,
    protocol: &str,
    client_id: &str,
) -> Result<(Value, Value), ManagerError> {
    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if !accepting(&tx)? {
        return Err(store::fail("共享网关未启用或正在切换"));
    }
    let auth = authorize(&tx, secret);
    let identity = auth.as_ref().ok().cloned().unwrap_or(json!({}));
    let request_id = store::id();
    let generation = store::generation(&tx)?;
    tx.execute("INSERT INTO service_gateway_requests(id,token_id,instance_id,agent_type,generation,client_request_id,
        protocol_in,request_path,state,status_code,error_message,created_at,finished_at)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
        params![request_id,identity["tokenId"].as_str(),identity["instanceId"].as_str(),store::text(&identity,"agentType"),
            generation,client_id,protocol,path,if auth.is_ok(){"received"}else{"rejected"},
            if auth.is_ok(){None}else{Some(401)},auth.as_ref().err().map(ToString::to_string).unwrap_or_default(),
            store::now(),if auth.is_ok(){None}else{Some(store::now())}])?;
    tx.commit()?;
    let identity = auth?;
    Ok((
        identity.clone(),
        json!({"serviceRequestId":request_id,"generation":generation,"id":request_id,
        "tokenId":identity["tokenId"],"instanceId":identity["instanceId"],"agentType":identity["agentType"],
        "providerRevision":identity["providerRevision"],"usageKnown":false}),
    ))
}

fn auth_field_for_config(config: &Value) -> String {
    if store::text(config, "upstreamProtocol") == "anthropic"
        && store::text(config, "authMode") == "x-api-key"
    {
        "ANTHROPIC_API_KEY".into()
    } else {
        "ANTHROPIC_AUTH_TOKEN".into()
    }
}

pub(super) fn resolve(
    paths: &AppPaths,
    identity: &Value,
    requested: &str,
) -> Result<(GatewayTarget, Value), ManagerError> {
    let c = database::open(paths)?;
    let provider = store::text(identity, "providerId");
    let agent = store::text(identity, "agentType");
    let config = store::config(&c, provider)?;
    let desktop_model = if agent == "claude-desktop" {
        let binding = store::query(&c,
            "SELECT options_json AS optionsJson FROM service_provider_agent_bindings WHERE provider_id=?1 AND agent_type=?2 AND enabled=1",
            &[&provider, &agent])?.pop().ok_or_else(|| store::fail("此服务商尚未授权 Desktop"))?;
        let fallback = store::query(&c,
            "SELECT upstream_model_id AS name FROM service_provider_model_catalog WHERE id=?1 AND provider_id=?2 AND enabled=1",
            &[&store::text(identity,"modelId"),&provider])?.pop().unwrap_or(json!({}));
        store::desktop_model_mappings(&binding["options"], store::text(&fallback, "name"))
            .into_iter()
            .find(|mapping| mapping["clientModelName"] == requested)
            .map(|mapping| store::text(&mapping, "upstreamModelId").to_owned())
    } else {
        None
    };
    // 客户端显式选择的模型按原请求解析；实例模型只用于未指定模型的请求。
    // Desktop 档位和多协议工具仍保留用户主动配置的别名映射。
    let models = store::query(&c, "SELECT id,upstream_model_id AS upstreamModelId,catalog_json AS catalogJson FROM service_provider_model_catalog
        WHERE provider_id=?1 AND enabled=1 AND id=coalesce(
        (SELECT model_id FROM service_agent_model_routes WHERE provider_id=?1 AND agent_type=?3 AND client_model_name=?2 AND enabled=1),
        CASE WHEN ?5 IS NOT NULL THEN
            (SELECT id FROM service_provider_model_catalog WHERE provider_id=?1 AND upstream_model_id=?5)
        ELSE (SELECT id FROM service_provider_model_catalog WHERE provider_id=?1 AND upstream_model_id=?2 AND enabled=1) END,
        CASE WHEN ?2='' THEN ?4 END)",
        &[&provider,&requested,&agent,&store::text(identity,"modelId"),&desktop_model])?;
    let model = models
        .into_iter()
        .next()
        .ok_or_else(|| store::fail("模型未配置、已禁用或未映射到此服务商"))?;
    Ok((
        GatewayTarget {
            id: provider.into(),
            name: store::text(&config, "name").into(),
            provider_type: format!("service-{}", store::text(&config, "upstreamProtocol")),
            base_url: store::text(&config, "baseUrl").into(),
            proxy: store::text(&config, "proxy").into(),
            auth_field: auth_field_for_config(&config),
            headers: config["headers"].clone(),
            cli: agent.into(),
            kind: match store::text(&config, "kind") {
                "codex_account" => TargetKind::CodexAccount,
                "google_account" => TargetKind::GoogleAccount,
                "workbuddy_acp" => TargetKind::WorkBuddyAcp,
                _ => TargetKind::Provider,
            },
            service_source: true,
        },
        model,
    ))
}

pub(super) fn should_refresh_official_model_on_miss(
    paths: &AppPaths,
    identity: &Value,
    requested: &str,
) -> Result<bool, ManagerError> {
    let provider = store::text(identity, "providerId");
    let agent = store::text(identity, "agentType");
    if provider.is_empty() || agent != "codex" || requested.trim().is_empty() {
        return Ok(false);
    }
    let c = database::open(paths)?;
    let config = store::config(&c, provider)?;
    if store::text(&config, "kind") != "codex_account" {
        return Ok(false);
    }
    // 已存在但被用户停用的模型不能因自动刷新而重新启用。
    let blocked_or_known: bool = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM service_provider_models m
         JOIN service_provider_configs p ON p.id=m.provider_id
         WHERE p.id=?1 AND m.upstream_model_id=?2 AND (m.enabled=0 OR EXISTS(
             SELECT 1 FROM json_each(p.codex_catalog_models_json) WHERE value=?2)))
         OR EXISTS(SELECT 1 FROM service_agent_model_routes
             WHERE provider_id=?1 AND agent_type='codex' AND client_model_name=?2 AND enabled=1)",
        params![provider, requested],
        |row| row.get(0),
    )?;
    Ok(!blocked_or_known)
}

async fn resolve_with_catalog_refresh(
    paths: &AppPaths,
    identity: &Value,
    requested: &str,
    protocol: Protocol,
    record: &mut Value,
) -> Result<(GatewayTarget, Value), ManagerError> {
    match resolve(paths, identity, requested) {
        Ok(resolved) => Ok(resolved),
        Err(original)
            if protocol == Protocol::Responses
                && identity["agentType"] == "codex"
                && identity["providerKind"] == "codex_account"
                && !requested.is_empty()
                && requested.len() <= 256
                && requested.trim() == requested
                && !requested.chars().any(char::is_control) =>
        {
            let provider = store::text(identity, "providerId");
            let c = database::open(paths)?;
            let mapped: bool = c.query_row(
                "SELECT EXISTS(SELECT 1 FROM service_agent_model_routes WHERE provider_id=?1
                 AND agent_type='codex' AND client_model_name=?2 AND enabled=1)",
                params![provider, requested],
                |row| row.get(0),
            )?;
            if mapped {
                return Err(original);
            }
            let (mut target, _) = configured_target(paths, provider)?;
            if target.kind != TargetKind::CodexAccount {
                return Err(original);
            }
            target.cli = "codex".into();
            // 原生 Codex 的模型选择以客户端请求为准，目录只影响管理界面的可选项。
            let model = store::query(
                &c,
                "SELECT id,upstream_model_id AS upstreamModelId,catalog_json AS catalogJson
                 FROM service_provider_models WHERE provider_id=?1 AND upstream_model_id=?2",
                &[&provider, &requested],
            )?
            .pop()
            .unwrap_or_else(|| json!({"upstreamModelId":requested}));
            record["officialModelPassthrough"] = json!(true);
            push_log_stage(
                record,
                "official_model_passthrough",
                "按 Codex 客户端选择转发官方模型",
                json!({"providerId":provider,"requestedModel":requested}),
            );
            Ok((target, model))
        }
        Err(original) => {
            let should_refresh =
                should_refresh_official_model_on_miss(paths, identity, requested).unwrap_or(false);
            if !should_refresh {
                push_log_stage(
                    record,
                    "model_resolution_failed",
                    "请求模型未配置或不可用",
                    json!({
                        "providerId": identity["providerId"],
                        "agentType": identity["agentType"],
                        "requestedModel": requested,
                        "error": original.to_string()
                    }),
                );
                return Err(original);
            }

            let provider = store::text(identity, "providerId");
            let previous_revision = record["providerRevision"].clone();
            push_log_stage(
                record,
                "model_catalog_refresh_started",
                "请求模型未在官方目录中，开始刷新模型目录",
                json!({"providerId":provider,"requestedModel":requested}),
            );
            let refresh_value = json!({
                "providerId": provider,
                "agentVersion": identity["agentVersion"],
                "revision": identity["providerRevision"]
            });
            let catalog = match refresh_catalog(paths, &refresh_value, true, false).await {
                Ok(catalog) => catalog,
                Err(error) => {
                    record["modelCatalogRefresh"] = json!({
                        "status":"failed",
                        "error":error.to_string()
                    });
                    push_log_stage(
                        record,
                        "model_catalog_refresh_failed",
                        "官方模型目录刷新失败",
                        json!({
                            "providerId":provider,
                            "requestedModel":requested,
                            "error":error.to_string()
                        }),
                    );
                    return Err(store::fail(format!("官方模型目录自动刷新失败：{error}")));
                }
            };

            let revision = catalog["catalogRevision"].clone();
            if !revision.is_null() {
                // 模型发现会递增服务商 revision；同步到本次请求，避免被误判为并发配置变更。
                record["providerRevision"] = revision.clone();
            }
            record["modelCatalogRefresh"] = json!({
                "status":"succeeded",
                "previousRevision":previous_revision,
                "revision":revision
            });
            push_log_stage(
                record,
                "model_catalog_refreshed",
                "官方模型目录刷新完成",
                json!({
                    "providerId":provider,
                    "requestedModel":requested,
                    "providerRevision":revision
                }),
            );

            match resolve(paths, identity, requested) {
                Ok(resolved) => Ok(resolved),
                Err(error) => {
                    record["modelCatalogRefresh"]["status"] = json!("model_not_available");
                    push_log_stage(
                        record,
                        "model_resolution_failed",
                        "刷新官方目录后仍无法解析请求模型",
                        json!({
                            "providerId":provider,
                            "requestedModel":requested,
                            "error":error.to_string()
                        }),
                    );
                    Err(error)
                }
            }
        }
    }
}

fn codex_tool_models(
    c: &rusqlite::Connection,
    provider: &str,
    overrides: &Value,
) -> Result<Vec<Value>, ManagerError> {
    let official = store::config(c, provider)?["kind"] == "codex_account";
    let entries = store::query(c, "
        SELECT m.upstream_model_id AS name,m.upstream_model_id AS upstreamModelId,m.catalog_json AS catalogJson
        FROM service_provider_model_catalog m WHERE m.provider_id=?1 AND m.enabled=1
        AND NOT EXISTS(SELECT 1 FROM service_agent_model_routes r WHERE r.provider_id=?1
            AND r.agent_type='codex' AND r.enabled=1 AND r.client_model_name=m.upstream_model_id)
        UNION ALL
        SELECT r.client_model_name,m.upstream_model_id,m.catalog_json
        FROM service_agent_model_routes r JOIN service_provider_model_catalog m ON m.id=r.model_id AND m.provider_id=r.provider_id
        WHERE r.provider_id=?1 AND r.agent_type='codex' AND r.enabled=1 AND m.enabled=1
        ORDER BY name", &[&provider])?;
    entries
        .into_iter()
        .filter(|entry| entry["catalog"]["visibility"] != "hide")
        .map(|mut entry| {
            let name = store::text(&entry, "upstreamModelId");
            entry["reasoning"] = if official {
                codex_models::reasoning(name, &entry["catalog"])
            } else {
                codex_models::effective_reasoning(name, &entry["catalog"], &overrides[name])?
            };
            Ok(entry)
        })
        .collect()
}

pub(super) fn official_models_response(c: &Connection, provider: &str) -> Result<Value, ManagerError> {
    let entries = store::query(c, "
        SELECT upstream_model_id AS name,catalog_json AS catalogJson,context_window AS contextWindow
        FROM service_provider_model_catalog WHERE provider_id=?1 AND enabled=1
        ORDER BY coalesce(json_extract(catalog_json,'$.priority'),2147483647),upstream_model_id",
        &[&provider])?;
    let models = entries.into_iter().map(|entry| {
            let mut model = entry["catalog"].clone();
            model["slug"] = entry["name"].clone();
            model["prefer_websockets"] = json!(false);
            if !entry["contextWindow"].is_null() {
                model["context_window"] = entry["contextWindow"].clone();
            }
            model
        })
        .collect::<Vec<_>>();
    let data = models.iter().map(|model| {
        let modalities = model.get("input_modalities").cloned().unwrap_or_else(|| json!(["text"]));
        let levels = model["supported_reasoning_levels"].as_array().into_iter().flatten()
            .filter_map(|level| level["effort"].as_str()).collect::<Vec<_>>();
        let mut capabilities = vec!["completion", "tools"];
        if modalities.as_array().is_some_and(|items| items.iter().any(|item| item == "image")) {
            capabilities.push("vision");
        }
        if levels.iter().any(|effort| *effort != "none") {
            capabilities.push("thinking");
        }
        let mut entry = json!({
            "id":model["slug"], "object":"model", "created":0, "owned_by":"configured-upstream",
            "display_name":model["display_name"], "description":model["description"],
            "capabilities":capabilities, "model_info":{
                "upstream_id":model["slug"], "supported_reasoning_efforts":levels,
                "default_reasoning_effort":model["default_reasoning_level"], "input_modalities":modalities
            }
        });
        if model["context_window"].is_number() {
            entry["context_length"] = model["context_window"].clone();
            entry["model_info"]["context_length"] = model["context_window"].clone();
        }
        entry
    }).collect::<Vec<_>>();
    Ok(json!({"object":"list","data":data,"models":models}))
}

pub(super) async fn handle_request(
    request: Request<Incoming>,
    mut context: GatewayContext,
    _peer: SocketAddr,
) -> Response<GatewayBody> {
    let path = request.uri().path().to_string();
    let request_headers = headers_for_log(request.headers());
    let request_content_type = request
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let request_method = request.method().as_str().to_string();
    if request.method() == Method::GET && path == "/health" {
        return json_response(
            StatusCode::OK,
            json!({"ok":store::active(&context.paths).unwrap_or(false),"service":"service-provider-gateway"}),
        );
    }
    if request.method() == Method::GET && path == "/api/hello" {
        // Claude Code 的连通性探测不需要 Token，也不发起模型调用。
        let log_probe = || -> Result<(), ManagerError> {
            let c = database::open(&context.paths)?;
            c.execute(
                "INSERT INTO service_gateway_requests
                 (id,generation,protocol_in,request_path,state,status_code,created_at,finished_at)
                 VALUES(?1,?2,'probe',?3,'completed',200,?4,?4)",
                params![store::id(), store::generation(&c)?, path, store::now()],
            )?;
            Ok(())
        };
        if let Err(error) = log_probe() {
            eprintln!("共享网关探测记录保存失败：{error}");
        }
        return Response::new(Full::new(Bytes::new()).boxed_unsync());
    }
    let secret = request
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .or_else(|| {
            request
                .headers()
                .get("x-api-key")
                .and_then(|v| v.to_str().ok())
        })
        .or_else(|| {
            request
                .headers()
                .get("x-goog-api-key")
                .and_then(|v| v.to_str().ok())
        })
        .unwrap_or("")
        .to_string();
    if request.method() == Method::GET && ["/models", "/v1/models"].contains(&path.as_str()) {
        let auth = match (|| {
            let c = database::open(&context.paths)?;
            if !accepting(&c)? {
                return Err(store::fail("共享网关未启用"));
            }
            authorize(&c, &secret)
        })() {
            Ok(auth) => auth,
            Err(error) => return error_response(StatusCode::UNAUTHORIZED, &error.to_string()),
        };
        if let Err(error) = ensure_official_catalog_if_empty(&context.paths, &auth).await {
            return error_response(StatusCode::BAD_GATEWAY, &error.to_string());
        }
        let c = match database::open(&context.paths) {
            Ok(c) => c,
            Err(error) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
        };
        let auth = match accepting(&c).and_then(|accepting| {
            if !accepting {
                return Err(store::fail("共享网关未启用"));
            }
            authorize(&c, &secret)
        }) {
            Ok(auth) => auth,
            Err(error) => return error_response(StatusCode::UNAUTHORIZED, &error.to_string()),
        };
        let result = (|| {
            let provider = store::text(&auth, "providerId");
            if store::config(&c, provider)?["kind"] == "codex_account" {
                return official_models_response(&c, provider);
            }
            let models = store::query(
                &c,
                "SELECT upstream_model_id AS id,'model' AS object FROM service_provider_model_catalog
                WHERE provider_id=?1 AND enabled=1",
                &[&provider],
            )?;
            Ok::<_, ManagerError>(json!({"object":"list","data":models}))
        })();
        return match result {
            Ok(v) => json_response(StatusCode::OK, v),
            Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
        };
    }
    let compact = ["/responses/compact", "/v1/responses/compact"].contains(&path.as_str());
    let route = if compact {
        Some(GatewayRoute {
            protocol: Protocol::Responses,
            stream: false,
            requested_model: String::new(),
        })
    } else {
        parse_route(&request)
    };
    let protocol = route
        .as_ref()
        .map(|v| protocol_name(v.protocol))
        .unwrap_or("unsupported");
    let client_id = request
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let session_id = [
        "session-id",
        "session_id",
        "x-session-id",
        "x-codex-session-id",
        "conversation_id",
        "conversation-id",
        "x-conversation-id",
        "thread-id",
        "thread_id",
        "x-claude-code-session-id",
    ]
    .iter()
    .find_map(|name| {
        request
            .headers()
            .get(*name)
            .and_then(|value| value.to_str().ok())
            .filter(|value| !value.is_empty())
    })
    .unwrap_or("")
    .to_string();
    let user_agent = request
        .headers()
        .get("user-agent")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    // 官方账号的模型目录可能尚未首次同步。先在 receive() 记录请求修订前补齐目录，
    // 避免目录同步提升 provider revision 后使本次请求被误判为配置并发变更。
    if request.method() == Method::POST && route.is_some() {
        let preflight_identity = (|| {
            let c = database::open(&context.paths)?;
            if !accepting(&c)? {
                return Err(store::fail("共享网关未启用"));
            }
            authorize(&c, &secret)
        })()
        .ok();
        if let Some(identity) = preflight_identity {
            if let Err(error) = ensure_official_catalog_if_empty(&context.paths, &identity).await {
                return error_response(StatusCode::BAD_GATEWAY, &error.to_string());
            }
        }
    }
    let (identity, mut record) = match receive(&context.paths, &secret, &path, protocol, &client_id)
    {
        Ok(v) => v,
        Err(e) => return error_response(StatusCode::UNAUTHORIZED, &e.to_string()),
    };
    record["createdAt"] = json!(now_millis());
    record["requestSource"] = json!("service-provider-gateway");
    record["requestPath"] = json!(path);
    record["requestMethod"] = json!(request_method);
    record["requestHeaders"] = request_headers;
    record["requestContentType"] = json!(request_content_type);
    record["clientIp"] = json!(_peer.ip().to_string());
    record["clientRequestId"] = json!(client_id);

    record["userAgent"] = json!(user_agent);
    record["protocol"] = json!(protocol);
    record["requestBodyCaptureComplete"] = json!(false);
    record["requestBodyLimitBytes"] = json!(MAX_BODY_SIZE);
    record["stages"] = json!([]);
    context._service_request = Some(Arc::new(RequestLease {
        paths: context.paths.clone(),
        request_id: store::text(&record, "serviceRequestId").into(),
    }));
    let started = Instant::now();
    record["serviceCompact"] = json!(compact);
    let result=async {
        let route=route.ok_or_else(||GatewayFailure{status:StatusCode::NOT_FOUND,message:"共享网关不支持该路径或 WebSocket，请使用 HTTP Responses / Messages / Chat".into()})?;
        if request.method()!=Method::POST { return Err(GatewayFailure{status:StatusCode::METHOD_NOT_ALLOWED,message:"该接口需要 POST".into()}); }
        let expected=match store::text(&identity,"clientProtocol") {"messages"=>Protocol::Claude,"chat"=>Protocol::Chat,_=>Protocol::Responses};
        if store::text(&identity,"clientProtocol")!="all" && route.protocol!=expected {return Err(GatewayFailure{status:StatusCode::FORBIDDEN,message:"此 Token 未授权使用该入站协议".into()});}
        let bytes=http_body_util::Limited::new(request.into_body(),MAX_BODY_SIZE).collect().await
            .map_err(|_|GatewayFailure{status:StatusCode::PAYLOAD_TOO_LARGE,message:"请求体过大或读取失败".into()})?.to_bytes();
        log_body(&mut record, "requestBody", &bytes);
        record["requestBodyCaptureComplete"] = json!(true);
        let request_stage_data = json!({
            "method": record["requestMethod"].clone(),
            "path": record["requestPath"].clone(),
            "contentType": record["requestContentType"].clone(),
            "headers": record["requestHeaders"].clone(),
            "bodyField": "requestBody"
        });
        push_log_stage(
            &mut record,
            "client_request_received",
            "收到客户端原始请求",
            request_stage_data,
        );
        let mut payload:Value=serde_json::from_slice(&bytes).ok().filter(Value::is_object)
            .ok_or_else(||GatewayFailure{status:StatusCode::BAD_REQUEST,message:"请求体必须是 JSON 对象".into()})?;
        let session_id = if session_id.is_empty() {
            [&payload["session_id"], &payload["client_metadata"]["session_id"],
             &payload["conversation_id"], &payload["client_metadata"]["thread_id"]]
                .into_iter().filter_map(Value::as_str).find(|s| !s.trim().is_empty())
                .unwrap_or_default().to_owned()
        } else {
            session_id
        };
        record["sessionId"] = json!(session_id);
        crate::api::usage::record_gateway_skills(&context.paths, &record, &payload, &session_id)?;
        if compact && payload["stream"]==true {
            return Err(GatewayFailure{status:StatusCode::BAD_REQUEST,message:"Responses 压缩接口不支持流式请求".into()});
        }
        let requested=if route.protocol==Protocol::Gemini{route.requested_model.clone()}else{store::text(&payload,"model").to_string()};
        let suffix = matches!(route.protocol, Protocol::Responses | Protocol::Chat)
            .then(|| split_reasoning_suffix(&requested)).flatten();
        record["providerId"] = identity["providerId"].clone();
        record["requestedModel"] = json!(requested);
        record["configuredModelId"] = identity["modelId"].clone();
        record["providerRevisionAtReceive"] = record["providerRevision"].clone();
        push_log_stage(
            &mut record,
            "model_resolution_started",
            "开始解析请求模型",
            json!({
                "providerId":identity["providerId"],
                "agentType":identity["agentType"],
                "requestedModel":requested,
                "configuredModelId":identity["modelId"]
            }),
        );
        let (target, model, suffix_effort) = if let Some((name, effort, numeric)) = suffix {
            match resolve(&context.paths, &identity, &requested) {
                Ok((target, model)) => (target, model, None),
                Err(_) => {
                    let (target, model) = resolve_with_catalog_refresh(
                        &context.paths,
                        &identity,
                        &name,
                        route.protocol,
                        &mut record,
                    )
                    .await
                    .map_err(|e|GatewayFailure{status:StatusCode::BAD_REQUEST,message:e.to_string()})?;
                    (target, model, Some((effort, numeric)))
                }
            }
        } else {
            let (target, model) = resolve_with_catalog_refresh(
                &context.paths,
                &identity,
                &requested,
                route.protocol,
                &mut record,
            )
            .await
            .map_err(|e|GatewayFailure{status:StatusCode::BAD_REQUEST,message:e.to_string()})?;
            (target, model, None)
        };
        if compact && upstream_format(&target)!=UpstreamFormat::OpenAiResponses {
            return Err(GatewayFailure{status:StatusCode::UNPROCESSABLE_ENTITY,message:"当前 Chat 或 Anthropic 上游不支持 Responses 原生压缩，请在客户端使用本地压缩或改用 Responses 服务商".into()});
        }
        let physical=store::text(&model,"upstreamModelId");
        if requested.is_empty(){payload["model"]=json!(physical);}
        let model_reasoning = {
            let c = database::open(&context.paths)?;
            let options = store::query(&c, "SELECT options_json AS optionsJson FROM service_provider_agent_bindings
                WHERE provider_id=?1 AND agent_type=?2 AND enabled=1", &[&target.id,&target.cli])?
                .pop().unwrap_or(Value::Null);
            let profile = if target.cli == "codex" {
                crate::api::service_provider::codex_reasoning_profile(
                    &c, &target.id, store::text(&identity, "configPath"),
                )?
            } else {
                None
            };
            let overrides = &profile.as_ref().unwrap_or(&options["options"])["reasoningOverrides"];
            if !compact && target.cli=="codex" && route.protocol==Protocol::Responses {
                let candidates = codex_tool_models(&c, &target.id, overrides)?;
                codex_models::project_spawn_tools(&mut payload, &user_agent, &candidates);
            }
            if target.kind == TargetKind::CodexAccount {
                codex_models::reasoning(physical,&model["catalog"])
            } else {
                codex_models::effective_reasoning(physical,&model["catalog"],&overrides[physical])?
            }
        };
        if let Some((requested_effort, numeric)) = suffix_effort {
            record["requestedReasoningEffort"] = json!(requested_effort);
            let wire_intent = if numeric {
                closest_reasoning_effort(&model_reasoning, &requested_effort).unwrap_or(&requested_effort)
            } else {
                &requested_effort
            };
            if route.protocol == Protocol::Responses {
                if payload["reasoning"].is_null() {
                    payload["reasoning"] = json!({});
                }
                let reasoning = payload["reasoning"].as_object_mut()
                    .ok_or_else(|| GatewayFailure{status:StatusCode::BAD_REQUEST,message:"reasoning 必须为对象".into()})?;
                reasoning.insert("effort".into(), json!(wire_intent));
            } else {
                payload["reasoning_effort"] = json!(wire_intent);
            }
        }
        record["requestedModel"]=json!(if requested.is_empty(){physical}else{&requested});
        record["modelId"]=model["id"].clone();
        record["providerId"]=json!(target.id);
        record["providerName"]=json!(target.name);
        record["physicalModel"]=json!(physical);
        record["modelReasoning"] = model_reasoning;
        record["reasoningEffortLimit"] = identity["reasoningEffortLimit"].clone();
        // 相同 Responses 协议保留原生字段；跨协议仍执行语义校验。
        let canonical=if route.protocol==Protocol::Responses && upstream_format(&target)==UpstreamFormat::OpenAiResponses {
            let mut canonical=canonical_responses(&payload)?;
            canonical.stream|=route.stream;
            canonical
        } else {
            canonical_request(&route,&payload).map_err(|e|GatewayFailure{status:StatusCode::BAD_REQUEST,message:e.to_string()})?
        };
        record["canonicalRequest"] = canonical_request_log(&canonical);
        push_log_stage(
            &mut record,
            "request_normalized",
            "转换为统一内部请求",
            json!({"dataField": "canonicalRequest"}),
        );
        let target_stage_data = json!({
            "providerId": record["providerId"].clone(),
            "providerName": record["providerName"].clone(),
            "physicalModel": record["physicalModel"].clone(),
            "requestedModel": record["requestedModel"].clone()
        });
        push_log_stage(
            &mut record,
            "target_selected",
            "确定上游服务商与模型",
            target_stage_data,
        );
        send_to_target(&context,&target,physical,&canonical,&mut record,started).await
    }.await;
    match result {
        Ok(response) => response,
        Err(error) => {
            let upstream_request_id = record["upstreamRequestId"].as_str().map(str::to_owned);
            let response_body = super::failure_body(&record, &error.message);
            finish_usage(
                &context,
                record,
                None,
                error.status,
                Some(&error.message),
                started,
            )
            .await;
            super::json_response_with_request_id(
                error.status,
                response_body,
                upstream_request_id.as_deref(),
            )
        }
    }
}

pub(super) async fn target_auth(
    paths: &AppPaths,
    target: &GatewayTarget,
) -> Result<TargetAuth, ManagerError> {
    if target.kind == TargetKind::CodexAccount {
        let auth = codex_account::service_proxy_auth(paths, &target.id).await?;
        Ok(TargetAuth {
            token: store::text(&auth, "accessToken").into(),
            key_id: target.id.clone(),
            account_id: store::text(&auth, "accountId").into(),
        })
    } else if target.kind == TargetKind::GoogleAccount {
        let provider = crate::api::google_account::find_account(paths, &target.id)?;
        crate::api::google_gateway::ensure_started(paths, &provider).await?;
        Ok(TargetAuth {
            token: store::google_local_key(&database::open(paths)?, &target.id)?,
            key_id: target.id.clone(),
            account_id: String::new(),
        })
    } else if target.kind == TargetKind::WorkBuddyAcp {
        let wb_id = store::workbuddy_account_ref(&database::open(paths)?, &target.id)?;
        let wb_acc = crate::core::workbuddy_store::load_account(paths, &wb_id)?;
        if wb_acc.is_enterprise() {
            return Err(store::fail("企业版 WorkBuddy 账号暂不支持接入 ACP 共享网关"));
        }
        if wb_acc.status == crate::api::workbuddy::error::WORKBUDDY_REAUTH_REQUIRED {
            return Err(store::fail("WorkBuddy 账号登录态已失效，请重新授权"));
        }
        crate::api::workbuddy::gateway::ensure_started(paths, &target.id).await?;
        Ok(TargetAuth {
            token: store::workbuddy_local_key(&database::open(paths)?, &target.id)?,
            key_id: target.id.clone(),
            account_id: wb_id,
        })
    } else {
        let key = store::credential(&database::open(paths)?, &target.id)?;
        Ok(TargetAuth {
            token: store::text(&key, "secret").into(),
            key_id: store::text(&key, "id").into(),
            account_id: String::new(),
        })
    }
}

pub(super) fn start_attempt(
    paths: &AppPaths,
    target: &GatewayTarget,
    auth: &TargetAuth,
    record: &mut Value,
) -> Result<(), ManagerError> {
    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if !accepting(&tx)? || store::generation(&tx)? != record["generation"].as_i64().unwrap_or(-1) {
        return Err(store::fail("运行模式已经变化，请重试请求"));
    }
    let current = store::query(
        &tx,
        "SELECT p.revision FROM service_provider_configs p
        JOIN service_provider_agent_bindings b ON b.provider_id=p.id AND b.agent_type=?2
        JOIN service_agent_instances i ON i.provider_id=p.id AND i.id=?3
        JOIN service_gateway_tokens t ON t.instance_id=i.id AND t.id=?4 AND t.status='active'
        WHERE p.id=?1 AND p.enabled=1 AND p.deleted_at IS NULL AND b.enabled=1 AND i.status='active'
        AND i.sync_status='synced' AND (t.expires_at IS NULL OR t.expires_at>?5)",
        &[
            &target.id,
            &store::text(record, "agentType"),
            &store::text(record, "instanceId"),
            &store::text(record, "tokenId"),
            &store::now(),
        ],
    )?;
    if current.first().and_then(|v| v["revision"].as_i64()) != record["providerRevision"].as_i64() {
        return Err(store::fail("服务商配置或授权已变化，请重试请求"));
    }
    let passthrough = target.kind == TargetKind::CodexAccount
        && record["officialModelPassthrough"] == true;
    let model = if passthrough {
        // 每个真实模型用独立的用量记录。首次见到的模型先登记，避免记到默认模型名下。
        let physical = store::text(record, "physicalModel");
        let model_id = store::save_model(&tx, &target.id, &json!(physical))?;
        record["modelId"] = json!(model_id);
        store::query(&tx,
            "SELECT upstream_model_id AS upstreamModelId,input_price_micros AS inputPriceMicros,
             cached_input_price_micros AS cachedInputPriceMicros,output_price_micros AS outputPriceMicros,currency
             FROM service_provider_models WHERE provider_id=?1 AND id=?2",
            &[&target.id, &model_id])?
    } else {
        store::query(&tx,
            "SELECT upstream_model_id AS upstreamModelId,input_price_micros AS inputPriceMicros,
             cached_input_price_micros AS cachedInputPriceMicros,output_price_micros AS outputPriceMicros,currency
             FROM service_provider_model_catalog WHERE provider_id=?1 AND id=?2 AND enabled=1",
            &[&target.id, &store::text(record, "modelId")])?
    }
    .pop()
    .ok_or_else(|| store::fail("模型已禁用"))?;
    let model = store::model_pricing(&model, &usage_store::read_pricing_connection(&tx)?);
    let (credential, name, fingerprint) = if target.kind == TargetKind::CodexAccount {
        if store::account(&tx, &target.id)?["accessToken"] != auth.token {
            return Err(store::fail("账号令牌已轮换，请重试"));
        }
        let row = store::query(
            &tx,
            "SELECT id,account_email AS email,credential_generation AS token_generation FROM service_provider_configs WHERE id=?1",
            &[&target.id],
        )?
        .pop()
        .ok_or_else(|| store::fail("账号不存在"))?;
        (
            format!("{}:{}", store::text(&row, "id"), row["token_generation"]),
            store::text(&row, "email").to_string(),
            String::new(),
        )
    } else if target.kind == TargetKind::GoogleAccount {
        if store::google_local_key(&tx, &target.id)? != auth.token {
            return Err(store::fail("Google 转发凭据已变化，请重试"));
        }
        let row = store::query(&tx, "SELECT account_email AS email,credential_generation AS token_generation FROM service_provider_configs WHERE id=?1", &[&target.id])?
            .pop().ok_or_else(|| store::fail("Google 账号不存在"))?;
        (
            format!("google:{}:{}", target.id, row["token_generation"]),
            store::text(&row, "email").into(),
            String::new(),
        )
    } else if target.kind == TargetKind::WorkBuddyAcp {
        if store::workbuddy_local_key(&tx, &target.id)? != auth.token {
            return Err(store::fail("WorkBuddy 转发凭据已变化，请重试"));
        }
        let wb_id = store::workbuddy_account_ref(&tx, &target.id)?;
        let wb_acc = crate::core::workbuddy_store::load_account(paths, &wb_id)?;
        (
            format!("workbuddy:{}:{}", wb_id, wb_acc.token_generation),
            if !wb_acc.email.is_empty() { wb_acc.email } else { wb_acc.nickname },
            String::new(),
        )
    } else {
        let row = store::credential(&tx, &target.id)?;
        if store::text(&row, "id") != auth.key_id || store::text(&row, "secret") != auth.token {
            return Err(store::fail("Key 已轮换，请重试请求"));
        }
        (
            auth.key_id.clone(),
            store::text(&row, "name").into(),
            store::text(&row, "fingerprint").into(),
        )
    };
    let attempt = store::id();
    tx.execute("INSERT INTO service_gateway_attempts(id,request_id,attempt_no,provider_id,provider_name,credential_id,
        credential_name,credential_fingerprint,model_id,upstream_model,protocol_out,state,price_snapshot_json,currency,started_at,
        sent_reasoning_effort,sent_reasoning_budget)
        VALUES(?1,?2,1,?3,?4,?5,?6,?7,?8,?9,?10,'started',?11,?12,?13,?14,?15)",
        params![attempt,store::text(record,"serviceRequestId"),target.id,target.name,credential,name,fingerprint,
            store::text(record,"modelId"),store::text(record,"physicalModel"),store::text(record,"upstreamProtocol"),
            model.to_string(),store::text(&model,"currency"),store::now(),
            record["sentReasoningEffort"].as_str(),record["sentReasoningBudget"].as_i64()])?;
    tx.execute("UPDATE service_gateway_requests SET state='routed',requested_model=?2 WHERE id=?1 AND finished_at IS NULL",
        params![store::text(record,"serviceRequestId"),store::text(record,"requestedModel")])?;
    tx.execute(
        "UPDATE service_gateway_tokens SET last_used_at=?2 WHERE id=?1",
        params![store::text(record, "tokenId"), store::now()],
    )?;
    tx.commit()?;
    record["attemptId"] = json!(attempt);
    Ok(())
}

pub(super) fn response_started(
    paths: &AppPaths,
    record: &Value,
    streaming: bool,
) -> Result<(), ManagerError> {
    database::open(paths)?.execute(
        "UPDATE service_gateway_attempts SET state=?2,status_code=?3,upstream_request_id=?4
        WHERE id=?1 AND finished_at IS NULL",
        params![
            store::text(record, "attemptId"),
            if streaming { "streaming" } else { "started" },
            record["upstreamStatusCode"].as_i64(),
            store::text(record, "upstreamRequestId")
        ],
    )?;
    Ok(())
}

pub(super) fn update_attempt_credential(
    paths: &AppPaths,
    target: &GatewayTarget,
    record: &Value,
) -> Result<(), ManagerError> {
    if target.kind != TargetKind::CodexAccount {
        return Ok(());
    }
    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let row = store::query(
        &tx,
        "SELECT id,account_email AS email,credential_generation AS token_generation
         FROM service_provider_configs WHERE id=?1 AND kind='codex_account'",
        &[&target.id],
    )?
    .pop()
    .ok_or_else(|| store::fail("官方账号不存在"))?;
    tx.execute(
        "UPDATE service_gateway_attempts
         SET credential_id=?2,credential_name=?3
         WHERE id=?1 AND finished_at IS NULL",
        params![
            store::text(record, "attemptId"),
            format!("{}:{}", store::text(&row, "id"), row["token_generation"]),
            store::text(&row, "email")
        ],
    )?;
    tx.commit()?;
    Ok(())
}

pub(crate) fn settle(paths: &AppPaths, record: &Value) -> Result<(), ManagerError> {
    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let success = record["ok"] == true;
    let attempt = store::text(record, "attemptId");
    let input = record["measuredInput"].as_i64();
    let output = record["measuredOutput"].as_i64();
    let cached = record["measuredCache"].as_i64();
    let known = input.is_some() || output.is_some();
    let cancelled = store::text(record, "errorMessage") == "客户端已断开";
    if !attempt.is_empty() {
        let price = store::query(
            &tx,
            "SELECT price_snapshot_json AS priceJson FROM service_gateway_attempts WHERE id=?1",
            &[&attempt],
        )?
        .pop()
        .unwrap_or(json!({}))["price"]
            .clone();
        let cost = store::estimate_request_cost(input, output, cached, &price);
        let credits = record["measuredCredits"]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.0);
        tx.execute("UPDATE service_gateway_attempts SET state=?2,status_code=?3,upstream_request_id=?4,upstream_response_id=?5,
            actual_model=?6,usage_source=?7,input_tokens=?8,output_tokens=?9,cached_input_tokens=?10,
            estimated_cost_micros=?11,error_message=?12,finished_at=?13,reasoning_tokens=?14,service_tier=?15,credits=?16 WHERE id=?1 AND finished_at IS NULL",
            params![attempt,if success{"succeeded"}else if cancelled{"cancelled"}else{"failed"},record["upstreamStatusCode"].as_i64().or(record["statusCode"].as_i64()),
                store::text(record,"upstreamRequestId"),store::text(record,"upstreamResponseId"),store::text(record,"upstreamModel"),
                if known{"upstream"}else{"unknown"},input,output,cached,cost,store::text(record,"errorMessage"),store::now(),
                record["measuredReasoning"].as_i64(),store::text(record,"serviceTier"),credits])?;
    }
    tx.execute("UPDATE service_gateway_requests SET state=?2,status_code=?3,error_message=?4,requested_model=?5,finished_at=?6,
        requested_reasoning_effort=?7
        WHERE id=?1 AND finished_at IS NULL",params![store::text(record,"serviceRequestId"),
        if success{"completed"}else if cancelled{"cancelled"}else if attempt.is_empty(){"rejected"}else{"failed"},record["statusCode"].as_i64(),
        store::text(record,"errorMessage"),store::text(record,"requestedModel"),store::now(),
        record["requestedReasoningEffort"].as_str()])?;
    tx.commit()?;
    Ok(())
}

pub(super) fn configured_target(
    paths: &AppPaths,
    provider: &str,
) -> Result<(GatewayTarget, i64), ManagerError> {
    let config = store::config(&database::open(paths)?, provider)?;
    if config["enabled"] != 1 || !config["deletedAt"].is_null() {
        return Err(store::fail("服务商已禁用或删除"));
    }
    Ok((
        GatewayTarget {
            id: provider.into(),
            name: store::text(&config, "name").into(),
            provider_type: format!("service-{}", store::text(&config, "upstreamProtocol")),
            base_url: store::text(&config, "baseUrl").into(),
            proxy: store::text(&config, "proxy").into(),
            headers: config["headers"].clone(),
            auth_field: auth_field_for_config(&config),
            cli: String::new(),
            kind: match store::text(&config, "kind") {
                "codex_account" => TargetKind::CodexAccount,
                "google_account" => TargetKind::GoogleAccount,
                "workbuddy_acp" => TargetKind::WorkBuddyAcp,
                _ => TargetKind::Provider,
            },
            service_source: true,
        },
        config["revision"].as_i64().unwrap_or(0),
    ))
}

pub(super) fn target_models(
    paths: &AppPaths,
    target: &GatewayTarget,
) -> Result<Vec<String>, ManagerError> {
    let models = store::query(
        &database::open(paths)?,
        "SELECT upstream_model_id AS name FROM service_provider_model_catalog WHERE provider_id=?1 AND enabled=1 ORDER BY created_at,id",
        &[&target.id],
    )?;
    Ok(models
        .iter()
        .map(|model| store::text(model, "name").to_owned())
        .collect())
}

fn should_refresh_official_catalog(kind: &str, has_models: bool) -> bool {
    matches!(kind, "codex_account" | "google_account" | "workbuddy_acp") && !has_models
}

async fn ensure_official_catalog_if_empty(
    paths: &AppPaths,
    identity: &Value,
) -> Result<(), ManagerError> {
    let provider = store::text(identity, "providerId");
    if provider.is_empty() {
        return Ok(());
    }
    let c = database::open(paths)?;
    let config = store::config(&c, provider)?;
    let kind = store::text(&config, "kind");
    if !matches!(kind, "codex_account" | "google_account" | "workbuddy_acp") {
        return Ok(());
    }
    let has_models = official_catalog_initialized(&c, provider, kind)?;
    drop(c);
    if should_refresh_official_catalog(kind, has_models) {
        refresh_catalog(paths, &json!({"providerId":provider}), true, false).await?;
    }
    Ok(())
}

pub(crate) fn official_catalog_initialized(
    c: &Connection, provider: &str, kind: &str,
) -> Result<bool, ManagerError> {
    let sql = if kind == "codex_account" {
        "SELECT codex_catalog_models_json IS NOT NULL FROM service_provider_configs WHERE id=?1"
    } else {
        "SELECT EXISTS(SELECT 1 FROM service_provider_models WHERE provider_id=?1)"
    };
    Ok(c.query_row(sql, [provider], |row| row.get(0))?)
}

pub async fn fetch_models(paths: &AppPaths, value: &Value) -> Result<Value, ManagerError> {
    refresh_catalog(paths, value, true, true).await
}

pub(crate) async fn fetch_models_before_start(
    paths: &AppPaths,
    value: &Value,
) -> Result<Value, ManagerError> {
    refresh_catalog(paths, value, true, false).await
}

pub(super) async fn refresh_official_catalogs(paths: &AppPaths) {
    use std::time::Duration;
    loop {
        if let Err(error) = codex_models::official_catalog::refresh(paths).await {
            eprintln!("更新远程 Codex 模型目录失败，将使用已有目录：{error}");
        }
        let providers = database::open(paths).and_then(|c| {
            if !accepting(&c)? {
                return Ok(Vec::new());
            }
            store::query(&c, "SELECT p.id AS providerId FROM service_provider_configs p
                WHERE p.kind='codex_account' AND p.enabled=1 AND p.deleted_at IS NULL
                AND p.credentials_ciphertext<>'' AND NOT EXISTS(
                    SELECT 1 FROM service_gateway_requests r
                    JOIN service_agent_instances i ON i.id=r.instance_id
                    WHERE i.provider_id=p.id AND r.finished_at IS NULL
                )", &[])
        });
        match providers {
            Ok(providers) => {
                for provider in providers {
                    if let Err(error) = refresh_catalog(paths, &provider, true, true).await {
                        eprintln!("同步官方模型列表失败：{error}");
                    }
                }
            }
            Err(error) => eprintln!("读取官方账号失败：{error}"),
        }
        tokio::time::sleep(Duration::from_secs(3600)).await;
    }
}

pub(super) async fn refresh_active_catalogs(paths: &AppPaths) {
    use std::time::Duration;
    let interval = Duration::from_secs(3600);
    let mut ticker = tokio::time::interval_at(tokio::time::Instant::now() + interval, interval);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        ticker.tick().await;
        let active = (|| {
            let c = database::open(paths)?;
            if !accepting(&c)? {
                return Ok(Vec::new());
            }
            store::query(&c, "SELECT p.id AS providerId
                FROM service_provider_configs p JOIN service_agent_instances i ON i.provider_id=p.id
                JOIN service_provider_agent_bindings b ON b.provider_id=p.id AND b.agent_type='codex'
                WHERE p.kind='api' AND p.enabled=1 AND p.deleted_at IS NULL
                AND i.agent_type='codex' AND i.status='active' AND i.sync_status='synced' AND b.enabled=1
                AND coalesce(json_extract(b.options_json,'$.syncModelList'),1)<>0
                AND NOT EXISTS(SELECT 1 FROM service_gateway_requests r
                    WHERE r.instance_id=i.id AND r.finished_at IS NULL)
                GROUP BY p.id ORDER BY p.id", &[])
        })();
        match active {
            Ok(providers) => {
                for provider in providers {
                    if let Err(error) = refresh_catalog(paths, &provider, false, true).await {
                        eprintln!("后台模型目录刷新失败：{error}");
                    }
                }
            }
            Err(error) => eprintln!("无法读取需刷新的模型目录：{error}"),
        }
    }
}

async fn refresh_catalog(
    paths: &AppPaths,
    value: &Value,
    discover_models: bool,
    sync: bool,
) -> Result<Value, ManagerError> {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex as SyncMutex};
    use tokio::sync::watch;

    type RefreshKey = (String, String, Option<String>, i64, bool, bool);
    type RefreshResult = Result<Value, String>;
    static PENDING: LazyLock<
        SyncMutex<HashMap<RefreshKey, watch::Receiver<Option<RefreshResult>>>>,
    > = LazyLock::new(|| SyncMutex::new(HashMap::new()));
    let provider = store::text(value, "providerId");
    let (api_key, revision) = {
        let c = database::open(paths)?;
        let config = store::config(&c, provider)?;
        let revision = config["revision"].as_i64().unwrap_or(0);
        if value["revision"]
            .as_i64()
            .is_some_and(|expected| expected != revision)
        {
            return Err(store::fail("配置已被修改，请重新选择服务商"));
        }
        let key = if config["kind"] == "api" {
            Some(store::credential_for(
                &c,
                provider,
                value["keyId"].as_str(),
            )?)
        } else {
            None
        };
        (key, revision)
    };
    let key = (
        paths.storage_files.database.clone(),
        provider.to_owned(),
        api_key
            .as_ref()
            .map(|key| store::text(key, "id").to_owned()),
        revision,
        discover_models,
        sync,
    );
    let mut receiver = {
        let mut pending = PENDING.lock().unwrap();
        if let Some(receiver) = pending.get(&key) {
            receiver.clone()
        } else {
            let (sender, receiver) = watch::channel(None);
            pending.insert(key.clone(), receiver.clone());
            let paths = paths.clone();
            let value = value.clone();
            tokio::spawn(async move {
                let result = load_and_apply_catalog(
                    &paths,
                    &value,
                    api_key,
                    revision,
                    discover_models,
                    sync,
                )
                .await
                .map_err(|error| error.to_string());
                let mut pending = PENDING.lock().unwrap();
                sender.send_replace(Some(result));
                pending.remove(&key);
            });
            receiver
        }
    };
    let result = receiver
        .wait_for(Option::is_some)
        .await
        .map_err(|_| store::fail("模型目录刷新已中断"))?
        .clone()
        .unwrap();
    result.map_err(store::fail)
}

pub(super) fn apply_official_codex_catalog(
    paths: &AppPaths,
    provider: &str,
    revision: i64,
    discover_models: bool,
    sync: bool,
    mut catalog: Value,
) -> Result<Value, ManagerError> {
    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let previous: Option<String> = tx.query_row(
        "SELECT codex_catalog_models_json FROM service_provider_configs
         WHERE id=?1 AND kind='codex_account'",
        [provider], |row| row.get(0),
    )?;
    if store::config(&tx, provider)?["revision"].as_i64() != Some(revision)
        || (!discover_models && !accepting(&tx)?)
    {
        return Err(store::fail("获取模型期间服务商已发生变化，请重新获取"));
    }

    let mut names = catalog["models"].as_array().into_iter().flatten()
        .map(|model| store::text(model, "slug"))
        .collect::<Vec<_>>();
    names.sort_unstable();
    let model_scope = serde_json::to_string(&names)?;
    let mut changed = previous.as_deref() != Some(model_scope.as_str());
    for item in catalog["models"].as_array().into_iter().flatten() {
        let name = store::text(item, "slug");
        let existing = store::query(
            &tx,
            "SELECT id,enabled,context_window AS contextWindow,catalog_json AS catalogJson
             FROM service_provider_models WHERE provider_id=?1 AND upstream_model_id=?2",
            &[&provider, &name],
        )?
        .pop();

        if let Some(existing) = existing {
            if existing["catalog"] == *item && existing["contextWindow"] == item["context_window"] {
                continue;
            }
            tx.execute(
                "UPDATE service_provider_models
                 SET catalog_json=?2,context_window=?3,updated_at=?4,display_name=?5 WHERE id=?1",
                params![
                    store::text(&existing, "id"),
                    item.to_string(),
                    item["context_window"].as_i64(),
                    store::now(),
                    item["display_name"].as_str().unwrap_or(name)
                ],
            )?;
            // 只更新目录元数据，不触碰 enabled、价格或用户路由。
            changed = true;
        } else if discover_models {
            store::save_model(
                &tx,
                provider,
                &json!({
                    "upstreamModelId": item["slug"],
                    "displayName": item["display_name"],
                    "contextWindow": item["context_window"],
                    "catalog": item
                }),
            )?;
            changed = true;
        }
    }

    if changed {
        tx.execute(
            "UPDATE service_provider_configs SET revision=revision+1,updated_at=?2,
                codex_catalog_models_json=?3 WHERE id=?1",
            params![provider, store::now(), model_scope],
        )?;
    }
    let catalog_revision = revision + i64::from(changed);
    let needs_sync = if sync && !changed {
        let projection_pending = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM service_agent_instances WHERE provider_id=?1 AND status='active'
             AND config_path NOT LIKE 'external:%' AND config_path NOT LIKE 'internal:%' AND config_path NOT LIKE 'test:%'
             AND applied_revision IS NOT ?2)",
            params![provider, revision],
            |row| row.get::<_, bool>(0),
        )?;
        projection_pending
    } else {
        sync && changed
    };
    catalog["models"] = official_models_response(&tx, provider)?["models"].clone();
    tx.commit()?;
    if needs_sync {
        crate::api::service_provider::sync_provider(paths, provider)?;
    }
    catalog["catalogRevision"] = json!(catalog_revision);
    Ok(catalog)
}

async fn load_and_apply_catalog(
    paths: &AppPaths,
    value: &Value,
    api_key: Option<Value>,
    revision: i64,
    discover_models: bool,
    sync: bool,
) -> Result<Value, ManagerError> {
    let (target, current_revision) = configured_target(paths, store::text(value, "providerId"))?;
    if current_revision != revision {
        return Err(store::fail("获取模型期间服务商已发生变化，请重新获取"));
    }
    if target.kind == TargetKind::GoogleAccount {
        let models = crate::api::agy::acp::list_models(paths, &target.id).await?;
        if !models.is_empty() {
            store::sync_google_models(paths, &target.id, &models)?;
            crate::api::google_account::update_metadata(
                paths,
                &target.id,
                json!({
                    "models": models,
                    "updatedAt": chrono::Utc::now().timestamp_millis(),
                }),
            )?;
        }
        if sync {
            crate::api::service_provider::sync_provider(paths, &target.id)?;
        }
        return store::state(paths);
    }
    if target.kind == TargetKind::WorkBuddyAcp {
        let wb_id = store::workbuddy_account_ref(&database::open(paths)?, &target.id)?;
        let wb_acc = crate::core::workbuddy_store::load_account(paths, &wb_id)?;
        let models = crate::api::workbuddy::acp::list_models(paths, &wb_id).await?;
        if !models.is_empty() {
            store::sync_workbuddy_models(paths, &target.id, wb_acc.parsed_domain(), &models)?;
        }
        if sync {
            crate::api::service_provider::sync_provider(paths, &target.id)?;
        }
        let mut state = store::state(paths)?;
        if let Ok(updated) = store::config(&database::open(paths)?, &target.id) {
            state["catalogRevision"] = updated["revision"].clone();
        }
        return Ok(state);
    }
    if target.kind == TargetKind::CodexAccount {
        store::validate_credential(&database::open(paths)?, &target.id)?;
        let mut catalog = codex_models::official_catalog::recommended(paths);
        catalog["previousRevision"] = json!(revision);
        return apply_official_codex_catalog(paths, &target.id, revision, discover_models, sync, catalog);
    }
    let key = api_key.as_ref().ok_or_else(|| store::fail("服务商缺少可用的 API Key"))?;
    let auth = TargetAuth {
        token: store::text(key, "secret").into(),
        key_id: store::text(key, "id").into(),
        account_id: String::new(),
    };
    let client = target_client(&target)?;
    let mut headers = HeaderMap::new();
    add_custom_headers(&mut headers, &target.headers)?;
    let is_anthropic = target.provider_type == "service-anthropic";
    if is_anthropic {
        headers.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));
    }
    let use_x_api_key = is_anthropic && target.auth_field == "ANTHROPIC_API_KEY";
    let base_url = codex_models::models_url(&target.base_url)?;
    let remote_catalog = async {
        const MAX_CATALOG_SIZE: usize = 8 * 1024 * 1024;
        const MAX_ANTHROPIC_PAGES: usize = 20;
        let mut combined_items: Option<Vec<Value>> = None;
        let mut after_id: Option<String> = None;
        let mut page = 0usize;
        let raw: Value = loop {
            page += 1;
            let mut request_url = base_url.clone();
            if let Some(cursor) = after_id.as_deref() {
                request_url.query_pairs_mut().append_pair("after_id", cursor);
            }
            let mut req = client.get(request_url).headers(headers.clone());
            req = if use_x_api_key {
                req.header("x-api-key", &auth.token)
            } else {
                req.bearer_auth(&auth.token)
            };
            let mut response = req
                .send()
                .await
                .map_err(|error| store::fail(format!("无法获取模型列表：{error}")))?;
            if !response.status().is_success() {
                return Err(ManagerError::OpenAiRequest {
                    status_code: response.status().as_u16(),
                    message: "获取模型目录失败".into(),
                });
            }
            if response
                .content_length()
                .is_some_and(|length| length > MAX_CATALOG_SIZE as u64)
            {
                return Err(store::fail("模型目录超过 8 MiB"));
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|error| store::fail(format!("模型目录下载中断：{error}")))?
            {
                if bytes.len() + chunk.len() > MAX_CATALOG_SIZE {
                    return Err(store::fail("模型目录超过 8 MiB"));
                }
                bytes.extend_from_slice(&chunk);
            }
            let payload: Value = serde_json::from_slice(&bytes)
                .map_err(|error| store::fail(format!("模型目录 JSON 无效：{error}")))?;
            if !is_anthropic {
                break payload;
            }
            let page_items = payload["data"].as_array().cloned().unwrap_or_default();
            let items = combined_items.get_or_insert_with(Vec::new);
            items.extend(page_items);
            let has_more = payload["has_more"] == true;
            let last_id = payload["last_id"]
                .as_str()
                .filter(|v| !v.is_empty())
                .map(str::to_owned);
            if has_more && page < MAX_ANTHROPIC_PAGES {
                if let Some(cursor) = last_id {
                    if after_id.as_deref() != Some(cursor.as_str()) {
                        after_id = Some(cursor);
                        continue;
                    }
                }
            }
            break json!({"data": items.clone()});
        };
        codex_models::validate_remote_reasoning(&raw)?;
        let items = raw.get("models").or_else(|| raw.get("data")).unwrap_or(&raw);
        if items.as_array().is_some_and(Vec::is_empty) {
            Ok(json!({"models":[]}))
        } else {
            codex_models::normalize_catalog(&raw)
        }
    }.await;
    let mut catalog = remote_catalog?;
    catalog["previousRevision"] = json!(revision);
    // 先完整校验，再一次性写入；已有模型的价格和启用状态保持不变。
    let mut c = database::open(paths)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if store::config(&tx, &target.id)?["revision"].as_i64() != Some(revision)
        || (!discover_models && !accepting(&tx)?)
    {
        return Err(store::fail("获取模型期间服务商已发生变化，请重新获取"));
    }
    let mut changed = false;
    let key_scope = if api_key.is_some() {
        store::query(&tx, "SELECT models_json AS modelsJson, (SELECT count(*) FROM service_provider_keys
            WHERE provider_id=?2)=1 AS singleKey FROM service_provider_keys WHERE id=?1 AND provider_id=?2
            AND is_current=1 AND status='active'", &[&auth.key_id, &target.id])?
            .pop().ok_or_else(|| store::fail("获取模型期间 API Key 已发生变化，请重新获取"))?
    } else {
        Value::Null
    };
    let previous = &key_scope["models"];
    let mut available = serde_json::Map::new();
    for item in catalog["models"].as_array().into_iter().flatten() {
        let name = store::text(item, "slug");
        let existing = store::query(
            &tx,
            "SELECT id,enabled,context_window AS contextWindow,catalog_json AS catalogJson FROM service_provider_models
             WHERE provider_id=?1 AND upstream_model_id=?2",
            &[&target.id, &name],
        )?
        .pop();
        if api_key.is_some() {
            if !discover_models
                && previous.get(name).is_none()
                && !(previous.is_null() && key_scope["singleKey"] == 1)
            {
                continue;
            }
            let enabled = previous.get(name).cloned().unwrap_or_else(|| {
                existing
                    .as_ref()
                    .filter(|_| previous.is_null() && key_scope["singleKey"] == 1)
                    .map_or(json!(1), |model| model["enabled"].clone())
            });
            available.insert(name.into(), enabled);
        }
        if let Some(existing) = existing {
            if existing["catalog"] == *item && existing["contextWindow"] == item["context_window"] {
                continue;
            }
            // 只返回模型 ID 的发现接口不应覆盖上次确认的能力。
            if item["reasoning_source"] == "template"
                && codex_models::reasoning(store::text(item, "slug"), &existing["catalog"])["state"]
                    != "unknown"
            {
                continue;
            }
            tx.execute("UPDATE service_provider_models SET catalog_json=?2,context_window=?3,updated_at=?4 WHERE id=?1",
                params![store::text(&existing,"id"),item.to_string(),item["context_window"].as_i64(),store::now()])?;
            changed = true;
        } else if discover_models {
            store::save_model(
                &tx,
                &target.id,
                &json!({"upstreamModelId":item["slug"],"displayName":item["display_name"],
                "contextWindow":item["context_window"],"catalog":item}),
            )?;
            changed = true;
        }
    }
    if api_key.is_some() && discover_models && *previous != json!(available) {
        tx.execute(
            "UPDATE service_provider_keys SET models_json=?2 WHERE id=?1",
            params![
                auth.key_id,
                serde_json::Value::Object(available).to_string()
            ],
        )?;
        changed = true;
    }
    if !changed {
        let projection_pending = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM service_agent_instances WHERE provider_id=?1 AND status='active'
             AND config_path NOT LIKE 'external:%' AND config_path NOT LIKE 'internal:%' AND config_path NOT LIKE 'test:%'
             AND last_error<>'' AND applied_revision<>?2)",
            params![target.id, revision],
            |row| row.get::<_, bool>(0),
        )?;
        tx.commit()?;
        if sync && projection_pending {
            crate::api::service_provider::sync_provider(paths, &target.id)?;
        }
        catalog["catalogRevision"] = json!(revision);
        return Ok(catalog);
    }
    if let Some(binding) = store::query(
        &tx,
        "SELECT enabled,options_json AS optionsJson FROM service_provider_agent_bindings
        WHERE provider_id=?1 AND agent_type='codex'",
        &[&target.id],
    )?
    .pop()
    {
        store::validate_agent_options(
            &tx,
            &target.id,
            "codex",
            api_key.is_none() && binding["enabled"] == 1,
            &binding["options"],
        )?;
    }
    for profile in store::query(
        &tx,
        "SELECT options_json AS optionsJson FROM service_codex_reasoning_profiles
        WHERE provider_id=?1",
        &[&target.id],
    )? {
        store::validate_agent_options(&tx, &target.id, "codex", false, &profile["options"])?;
    }
    tx.execute(
        "UPDATE service_provider_configs SET revision=revision+1,updated_at=?2 WHERE id=?1",
        params![target.id, store::now()],
    )?;
    tx.commit()?;
    if sync {
        crate::api::service_provider::sync_provider(paths, &target.id)?;
    }
    catalog["catalogRevision"] = json!(revision + 1);
    Ok(catalog)
}

pub async fn test(paths: &AppPaths, value: &Value) -> Result<Value, ManagerError> {
    if !store::active(paths)? {
        return Err(store::fail("请先启用新模式再运行兼容性测试"));
    }
    let provider = store::text(value, "providerId");
    let agent = store::text(value, "agentType");
    if !["codex", "claude", "claude-desktop", "gateway"].contains(&agent) {
        return Err(store::fail("Agent 类型无效"));
    }
    let (target, revision) = configured_target(paths, provider)?;
    let model = {
        let c = database::open(paths)?;
        store::query(&c,"SELECT m.id,m.upstream_model_id AS name,p.revision FROM service_provider_model_catalog m
            JOIN service_provider_configs p ON p.id=m.provider_id JOIN service_provider_agent_bindings b ON b.provider_id=p.id
            AND b.agent_type=?3 AND b.enabled=1 WHERE m.provider_id=?1 AND m.id=?2 AND m.enabled=1",
            &[&provider,&store::text(value,"modelId"),&agent])?.pop().ok_or_else(||store::fail("模型或 Agent 授权无效"))?
    };
    if model["revision"].as_i64() != Some(revision) {
        return Err(store::fail("准备测试期间配置已变化，请重新测试"));
    }
    let instance = store::id();
    let token = format!("sk-test-{}{}", store::id(), store::id());
    let protocol = if ["codex", "gateway"].contains(&agent) {
        "responses"
    } else {
        "messages"
    };
    {
        let mut c = database::open(paths)?;
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO service_agent_instances(id,agent_type,name,config_path,agent_version,client_protocol,provider_id,
            model_id,status,sync_status,created_at,updated_at) VALUES(?1,?2,'兼容性测试',?3,?4,?5,?6,?7,'active','synced',?8,?8)",
            params![instance,agent,format!("test:{instance}"),store::text(value,"agentVersion"),protocol,provider,store::text(&model,"id"),store::now()])?;
        tx.execute("INSERT INTO service_gateway_tokens(id,token_hash,token_prefix,instance_id,expires_at,created_at)
            VALUES(?1,?2,'test',?3,?4,?5)",params![store::id(),store::hash(&token),instance,store::now()+300_000,store::now()])?;
        tx.commit()?;
    }
    let result=async{
        let tool=json!({"type":"object","properties":{"value":{"type":"string"}},"required":["value"],"additionalProperties":false});
        let mut body=if protocol=="responses"{
            json!({"model":model["name"],"input":"Call echo with value ping.","tools":[{"type":"function","name":"echo","description":"Echo a value","parameters":tool}],
                "tool_choice":{"type":"function","name":"echo"}})
        }else{
            json!({"model":model["name"],"max_tokens":128,"messages":[{"role":"user","content":"Call echo with value ping."}],
                "tools":[{"name":"echo","description":"Echo a value","input_schema":tool}],"tool_choice":{"type":"tool","name":"echo"}})
        };
        let client=Client::builder().no_proxy().build().map_err(|e|store::fail(e.to_string()))?;
        let url=format!("http://127.0.0.1:{}/v1/{}",store::PORT,protocol);
        let first=client.post(&url).bearer_auth(&token).json(&body).send().await.map_err(|_|store::fail("测试网关连接失败"))?;
        if !first.status().is_success(){return Err(store::fail(format!("工具调用测试失败：HTTP {}",first.status().as_u16())));}
        let response:Value=first.json().await.map_err(|_|store::fail("工具调用响应无效"))?;
        if protocol=="responses"{
            let call=response["output"].as_array().into_iter().flatten().find(|v|v["type"]=="function_call" && v["name"]=="echo")
                .ok_or_else(||store::fail("上游未返回预期 function_call，不能判定工具兼容"))?;
            let mut input=vec![json!({"role":"user","content":"Call echo with value ping."})];
            input.extend(response["output"].as_array().cloned().unwrap_or_default());
            input.push(json!({"type":"function_call_output","call_id":call["call_id"],"output":"ping"}));
            body["input"]=json!(input);
            body["tool_choice"]=json!("none");
        }else{
            let call=response["content"].as_array().into_iter().flatten().find(|v|v["type"]=="tool_use" && v["name"]=="echo")
                .ok_or_else(||store::fail("上游未返回预期 tool_use，不能判定工具兼容"))?;
            body["messages"]=json!([{"role":"user","content":"Call echo with value ping."},
                {"role":"assistant","content":response["content"]},
                {"role":"user","content":[{"type":"tool_result","tool_use_id":call["id"],"content":"ping"}]}]);
            body["tool_choice"]=json!({"type":"auto"});
        }
        body["stream"]=json!(true);
        let second=client.post(&url).bearer_auth(&token).json(&body).send().await.map_err(|_|store::fail("工具结果测试连接失败"))?;
        if !second.status().is_success(){return Err(store::fail(format!("工具结果测试失败：HTTP {}",second.status().as_u16())));}
        let declared_sse = stream::declares_sse(second.headers());
        let mut parser=stream::Parser::new(if protocol=="responses"{UpstreamFormat::OpenAiResponses}else{UpstreamFormat::Anthropic});
        stream::consume(second,declared_sse,&mut parser,None,true,&mut None).await.map_err(store::fail)?;
        if parser.response.text.is_empty(){return Err(store::fail("工具结果返回后未收到完整文本，测试未通过"));}
        if store::config(&database::open(paths)?,provider)?["revision"].as_i64()!=Some(revision){
            return Err(store::fail("测试期间配置已变化，不能确认当前修订兼容"));
        }
        Ok::<_,ManagerError>(())
    }.await;
    {
        let c = database::open(paths)?;
        c.execute(
            "UPDATE service_gateway_tokens SET status='revoked',revoked_at=?2 WHERE instance_id=?1",
            params![instance, store::now()],
        )?;
        c.execute("UPDATE service_agent_instances SET status='detached',sync_status='restored' WHERE id=?1",[&instance])?;
        c.execute("INSERT INTO service_operations(id,operation_type,provider_id,agent_type,model_id,provider_revision,agent_version,
            client_protocol,upstream_protocol,capability,status,evidence_json,created_at,completed_at)
            VALUES(?1,'compatibility',?2,?3,?4,?5,?6,?7,?8,'tool_roundtrip_stream',?9,?10,?11,?11)",
            params![store::id(),provider,agent,store::text(&model,"id"),model["revision"].as_i64(),store::text(value,"agentVersion"),
                protocol,match upstream_format(&target){
                    UpstreamFormat::OpenAiChat => "chat",
                    UpstreamFormat::Anthropic => "anthropic",
                    _ => "responses",
                },
                if result.is_ok(){"passed"}else{"failed"},
                json!({"instanceId":instance,"error":result.as_ref().err().map(ToString::to_string)}).to_string(),store::now()])?;
    }
    result?;
    Ok(json!({"status":"passed","capability":"tool_roundtrip_stream"}))
}
