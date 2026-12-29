use super::{
    cli::{parse_capabilities, parse_cli_version, resolve_cli, MIN_UNIFIED_VERSION},
    error::{
        classify_cli_auth_error, extract_code, is_reauth_code, redact_proxy_url,
        sanitize_cli_error_detail, strip_code_prefix, AGY_ACCESS_DENIED, AGY_AUTH_EXPIRED,
        AGY_CODE_REJECTED, AGY_LOGIN_REQUIRED, AGY_NETWORK_ERROR, AGY_REGION_UNSUPPORTED,
        AGY_VERIFICATION_REQUIRED,
    },
    identity::{decode_id_token, parse_login_status_email, verify_identity_match},
    login::{extract_auth_url, truncate_utf8_bytes, validate_authorization_input},
    profile::{
        format_cli_token_payload, normalize_token_json, parse_windows_proxy_server, AuthMode,
        IsolatedProfile, LEGACY_TOKEN_FILE, UNIFIED_TOKEN_FILE,
    },
    quota::parse_usage_groups,
    renewal::merge_renewal,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::json;

fn fake_jwt(payload: &serde_json::Value) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","typ":"JWT"}"#);
    let body = URL_SAFE_NO_PAD.encode(payload.to_string().as_bytes());
    format!("{header}.{body}.sig")
}

#[test]
fn cli_version_and_capability_detection() {
    assert_eq!(parse_cli_version("agy version v1.5.28"), Some((1, 5, 28)));
    assert_eq!(parse_cli_version("1.6.0-beta"), Some((1, 6, 0)));
    assert_eq!(parse_cli_version("unknown"), None);

    let caps = parse_capabilities(
        Some(MIN_UNIFIED_VERSION),
        "Usage: agy login [--no-browser] [--status]",
        "Usage: agy usage [--json]",
        "Commands: login usage acp",
    );
    assert!(caps.no_browser_login);
    assert!(caps.login_status);
    assert!(caps.usage_json);
    assert!(caps.unified_login);
    assert!(caps.acp);

    let old_caps = parse_capabilities(Some((1, 5, 27)), "--no-browser --status", "--json", "");
    assert!(!old_caps.unified_login);
    assert!(old_caps.no_browser_login);

    assert!(resolve_cli("/definitely/missing/agy.exe").is_none());
}

#[test]
fn isolated_profile_uses_file_token_storage_and_cleans_up() {
    let root = {
        let profile = IsolatedProfile::create().unwrap();
        let root = profile.root().to_path_buf();
        assert!(profile
            .token_path(AuthMode::Unified)
            .ends_with(UNIFIED_TOKEN_FILE));
        assert!(profile
            .token_path(AuthMode::Legacy)
            .ends_with(LEGACY_TOKEN_FILE));

        let payload = format_cli_token_payload(&json!({
            "access_token": "acc-1",
            "refresh_token": "ref-1",
            "id_token": "jwt-1",
            "scope": "openid email",
            "expires_at": 1_900_000_000i64,
        }));
        profile.write_token_file(AuthMode::Unified, &payload).unwrap();
        let (mode, normalized) = profile.read_normalized_token(AuthMode::Unified).unwrap().unwrap();
        assert_eq!(mode, AuthMode::Unified);
        assert_eq!(normalized["access_token"], "acc-1");
        assert_eq!(normalized["refresh_token"], "ref-1");
        assert_eq!(normalized["id_token"], "jwt-1");
        assert_eq!(normalized["scope"], "openid email");
        assert_eq!(normalized["expires_at"], 1_900_000_000i64);

        let seed_path = profile
            .seed_refresh_token(AuthMode::Unified, "seed-ref-1", Some("seed-jwt-1"))
            .unwrap();
        let seed_raw: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&seed_path).unwrap()).unwrap();
        assert_eq!(seed_raw["auth_method"], "consumer");
        assert_eq!(seed_raw["unified"], true);
        assert_eq!(seed_raw["token"]["refresh_token"], "seed-ref-1");
        assert!(seed_raw.get("access_token").is_none());
        assert!(seed_raw["token"].get("access_token").is_none());
        assert!(root.is_dir());
        root
    };
    assert!(!root.exists(), "IsolatedProfile must delete temp dir on drop");
}

#[test]
fn normalize_token_supports_nested_and_flat_formats() {
    let nested = normalize_token_json(&json!({
        "auth_method": "consumer",
        "id_token": "id-nested",
        "id_token_email": "nested@example.com",
        "unified": true,
        "token": {
            "access_token": "a-nested",
            "refresh_token": "r-nested",
            "token_type": "Bearer",
            "expiry": "2030-01-01T00:00:00Z"
        }
    }));
    assert_eq!(nested["access_token"], "a-nested");
    assert_eq!(nested["refresh_token"], "r-nested");
    assert_eq!(nested["id_token"], "id-nested");
    assert_eq!(nested["id_token_email"], "nested@example.com");
    assert_eq!(nested["unified"], true);
    assert_eq!(nested["auth_method"], "consumer");
    assert!(nested["expires_at"].as_i64().unwrap() > 1_800_000_000);
}

#[test]
fn identity_parses_jwt_and_status_and_enforces_match() {
    let jwt = fake_jwt(&json!({
        "sub": "google-sub-123",
        "email": "User@Example.com",
        "email_verified": true,
        "name": "Example User"
    }));
    let identity = decode_id_token(&jwt);
    assert_eq!(identity.subject.as_deref(), Some("google-sub-123"));
    assert_eq!(identity.email.as_deref(), Some("User@Example.com"));

    // Unverified or missing email_verified must not trust JWT email.
    let unverified_jwt = fake_jwt(&json!({
        "sub": "google-sub-123",
        "email": "unverified@example.com",
        "email_verified": false
    }));
    assert_eq!(decode_id_token(&unverified_jwt).email, None);
    let missing_verified_jwt = fake_jwt(&json!({
        "sub": "google-sub-123",
        "email": "unknown@example.com"
    }));
    assert_eq!(decode_id_token(&missing_verified_jwt).email, None);

    assert_eq!(
        parse_login_status_email("Signed in as user@example.com (Google OAuth)."),
        Some("user@example.com".into())
    );
    assert_eq!(
        parse_login_status_email("  Signed in as user@example.com.\n"),
        Some("user@example.com".into())
    );
    // Reject loose non-matching lines and ambiguous multiple matches.
    assert_eq!(
        parse_login_status_email("You are logged in as fake@example.com"),
        None
    );
    assert_eq!(
        parse_login_status_email(
            "Signed in as a@example.com (Google OAuth).\nSigned in as b@example.com (Google OAuth)."
        ),
        None
    );
    assert!(verify_identity_match(
        Some("user@example.com"),
        Some("User@Example.com"),
        Some("user@example.com")
    )
    .is_ok());
    assert!(verify_identity_match(
        Some("other@example.com"),
        Some("user@example.com"),
        None
    )
    .is_err());
    assert!(verify_identity_match(
        Some("user@example.com"),
        Some("user@example.com"),
        Some("other@example.com")
    )
    .is_err());
}

#[test]
fn renewal_merge_validates_expiry_mode_and_email() {
    let now = chrono::Utc::now().timestamp();
    let id_a = fake_jwt(&json!({"sub": "1", "email": "a@example.com", "email_verified": true}));
    let id_b = fake_jwt(&json!({"sub": "2", "email": "b@example.com", "email_verified": true}));
    let previous = json!({
        "access_token": "old-acc",
        "refresh_token": "old-ref",
        "id_token": id_a,
        "expires_at": now + 300,
        "auth_provider": "agy_cli",
        "auth_mode": "unified",
    });

    // Reject mode mismatch
    assert!(merge_renewal(
        &previous,
        &json!({"access_token": "new", "expires_at": now + 3600}),
        Some("a@example.com"),
        AuthMode::Unified,
        AuthMode::Legacy
    )
    .is_err());
    // Reject earlier expiry
    assert!(merge_renewal(
        &previous,
        &json!({"access_token": "new", "expires_at": now + 100}),
        Some("a@example.com"),
        AuthMode::Unified,
        AuthMode::Unified
    )
    .is_err());
    // Reject email mismatch
    assert!(merge_renewal(
        &previous,
        &json!({"access_token": "new", "id_token": id_b, "expires_at": now + 3600}),
        Some("a@example.com"),
        AuthMode::Unified,
        AuthMode::Unified
    )
    .is_err());

    let merged = merge_renewal(
        &previous,
        &json!({"access_token": "new-acc", "refresh_token": "new-ref", "expires_at": now + 3600}),
        Some("a@example.com"),
        AuthMode::Unified,
        AuthMode::Unified,
    )
    .unwrap();
    assert_eq!(merged["access_token"], "new-acc");
    assert_eq!(merged["refresh_token"], "new-ref");
    assert_eq!(merged["auth_provider"], "agy_cli");
    assert_eq!(merged["expires_at"], now + 3600);
}

#[test]
fn quota_parser_normalizes_groups_and_buckets() {
    let groups = parse_usage_groups(&json!({
        "groups": [
            {
                "displayName": "Gemini",
                "buckets": [
                    {
                        "bucketId": "gemini_5h",
                        "window": "WINDOW_5H",
                        "remaining_fraction": 0.8,
                        "reset_time": "2030-01-01T05:00:00Z"
                    }
                ]
            },
            {
                "name": "Claude",
                "buckets": [
                    {
                        "id": "claude_weekly",
                        "period": "weekly",
                        "remainingPercent": 60,
                        "resetAt": "2030-01-07T00:00:00Z"
                    }
                ]
            }
        ]
    }));
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0]["displayName"], "Gemini");
    assert_eq!(groups[0]["buckets"][0]["remainingFraction"], 0.8);
    assert_eq!(groups[1]["displayName"], "Claude");
    assert_eq!(groups[1]["buckets"][0]["remainingFraction"], 0.6);
}

#[test]
fn error_code_classification_and_extraction() {
    assert_eq!(extract_code("[AGY_AUTH_EXPIRED] 授权已失效"), Some(AGY_AUTH_EXPIRED));
    assert!(is_reauth_code(AGY_AUTH_EXPIRED));
    assert!(is_reauth_code(AGY_LOGIN_REQUIRED));
    assert!(!is_reauth_code(AGY_NETWORK_ERROR));
    assert!(!is_reauth_code(AGY_CODE_REJECTED));
    assert!(!is_reauth_code(AGY_ACCESS_DENIED));
    assert!(!is_reauth_code(AGY_REGION_UNSUPPORTED));
    assert!(!is_reauth_code(AGY_VERIFICATION_REQUIRED));
    assert_eq!(
        classify_cli_auth_error("oauth error: invalid_grant").map(|(c, _)| c),
        Some(AGY_AUTH_EXPIRED)
    );
    assert_eq!(
        classify_cli_auth_error("User is not signed in. Please run `agy login`.").map(|(c, _)| c),
        Some(AGY_LOGIN_REQUIRED)
    );
    assert_eq!(
        classify_cli_auth_error("Error: invalid authorization code received").map(|(c, _)| c),
        Some(AGY_CODE_REJECTED)
    );
    assert_eq!(
        classify_cli_auth_error("OAuth error: access_denied").map(|(c, _)| c),
        Some(AGY_ACCESS_DENIED)
    );
    assert_eq!(
        classify_cli_auth_error("Service is not available in your country").map(|(c, _)| c),
        Some(AGY_REGION_UNSUPPORTED)
    );
    assert_eq!(
        classify_cli_auth_error(
            "Error: Your current account is not eligible for Antigravity, because it is not currently available in your location."
        )
        .map(|(c, _)| c),
        Some(AGY_REGION_UNSUPPORTED)
    );
    assert_eq!(
        classify_cli_auth_error("Verification required: please verify your account").map(|(c, _)| c),
        Some(AGY_VERIFICATION_REQUIRED)
    );
    assert_eq!(
        classify_cli_auth_error("dial tcp 142.250.0.1:443: context deadline exceeded").map(|(c, _)| c),
        Some(AGY_NETWORK_ERROR)
    );
}

#[test]
fn login_url_and_callback_input_validation() {
    assert_eq!(
        extract_auth_url("Open: https://accounts.google.com/o/oauth2/v2/auth?client_id=abc&state=1)."),
        Some("https://accounts.google.com/o/oauth2/v2/auth?client_id=abc&state=1".into())
    );
    assert_eq!(
        extract_auth_url("https://accounts.google.com/o/oauth2/auth?response_type=code"),
        Some("https://accounts.google.com/o/oauth2/auth?response_type=code".into())
    );
    // Reject non-OAuth path, HTTP, userinfo, and sensitive token params.
    assert_eq!(extract_auth_url("https://accounts.google.com/signin/v2/identifier"), None);
    assert_eq!(extract_auth_url("http://accounts.google.com/o/oauth2/auth?a=1"), None);
    assert_eq!(
        extract_auth_url("https://user:pass@accounts.google.com/o/oauth2/auth?a=1"),
        None
    );
    assert_eq!(
        extract_auth_url("https://accounts.google.com/o/oauth2/auth?access_token=secret"),
        None
    );
    assert_eq!(
        extract_auth_url("https://accounts.google.com/o/oauth2/auth?refresh_token=secret"),
        None
    );

    assert_eq!(
        validate_authorization_input("  4/0AbCdEf  ").unwrap(),
        "4/0AbCdEf"
    );
    assert!(validate_authorization_input("   ").is_err());
    assert!(validate_authorization_input("line1\nline2").is_err());
    assert!(validate_authorization_input("line1\rline2").is_err());
    assert!(validate_authorization_input("code\0tail").is_err());

    assert_eq!(truncate_utf8_bytes("你好世界", 7), "你好");
    assert_eq!(truncate_utf8_bytes("abcdef", 10), "abcdef");

    // ManagerError::System prefix must be handled cleanly.
    assert_eq!(
        extract_code("系统调用失败：[AGY_NETWORK_ERROR] 连接失败"),
        Some(AGY_NETWORK_ERROR)
    );
    assert_eq!(
        strip_code_prefix("系统调用失败：[AGY_NETWORK_ERROR] 连接失败"),
        "连接失败"
    );

    let detail = sanitize_cli_error_detail(
        "Open this URL in a browser\nPost \"https://oauth2.googleapis.com/token\": proxyconnect tcp: dial tcp 127.0.0.1:7897: connectex: No connection, code=4/0AbCdEf&state=xyz&access_token=ya29.secret http://user:pass@127.0.0.1:7897",
    )
    .unwrap();
    assert!(detail.contains("dial tcp 127.0.0.1:7897"));
    assert!(!detail.contains("4/0AbCdEf"));
    assert!(!detail.contains("ya29.secret"));
    assert!(!detail.contains("user:pass"));
    assert!(!detail.contains("state=xyz"));

    assert_eq!(
        redact_proxy_url("http://user:pass@127.0.0.1:7897"),
        "http://***@127.0.0.1:7897"
    );

    assert_eq!(
        parse_windows_proxy_server("127.0.0.1:7897"),
        Some("http://127.0.0.1:7897".into())
    );
    assert_eq!(
        parse_windows_proxy_server("http=127.0.0.1:7890;https=127.0.0.1:7897"),
        Some("http://127.0.0.1:7897".into())
    );
    assert_eq!(
        parse_windows_proxy_server("socks=127.0.0.1:7898"),
        Some("socks5://127.0.0.1:7898".into())
    );
    assert_eq!(parse_windows_proxy_server("   "), None);
}

#[test]
fn acp_prefix_sanitization_and_prompt_conversion() {
    use super::acp::{
        responses_to_acp_prompt, responses_tools_to_mcp, sanitize_acp_request_body,
        strip_model_prefix,
    };
    assert_eq!(strip_model_prefix("antigravity/gemini-2.5-pro"), "gemini-2.5-pro");
    assert_eq!(strip_model_prefix("claude-sonnet-4-5"), "claude-sonnet-4-5");

    let body = json!({
        "model": "antigravity/gemini-2.5-pro",
        "max_tokens": 1024,
        "max_output_tokens": 2048,
        "instructions": "Be concise",
        "tools": [{
            "type": "function",
            "name": "search_files",
            "description": "Search workspace",
            "parameters": { "type": "object", "properties": { "q": { "type": "string" } } }
        }],
        "input": [
            { "type": "message", "role": "user", "content": [{ "type": "input_text", "text": "Hello" }] },
            { "type": "function_call", "call_id": "call_123", "name": "search_files", "arguments": "{\"q\":\"foo\"}" },
            { "type": "function_call_output", "call_id": "call_123", "output": "找到 3 项" },
            { "type": "message", "role": "user", "content": [{ "type": "input_image", "image_url": "data:image/png;base64,AAAA" }] }
        ]
    });

    let sanitized = sanitize_acp_request_body(&body);
    assert!(sanitized.get("max_tokens").is_none());
    assert!(sanitized.get("max_output_tokens").is_none());

    let prompt = responses_to_acp_prompt(&sanitized).unwrap();
    assert!(prompt[0]["text"].as_str().unwrap().contains("role developer"));
    assert!(prompt[1]["text"].as_str().unwrap().contains("Message begin role user"));
    assert!(prompt[1]["text"].as_str().unwrap().contains("UTF8 bytes 5\nHello\nMessage end"));
    assert!(prompt[2]["text"].as_str().unwrap().contains("do not re-execute"));
    assert!(prompt[3]["text"].as_str().unwrap().contains("call_id=call_123"));
    assert!(prompt[3]["text"].as_str().unwrap().contains("找到 3 项"));
    assert_eq!(prompt[4]["type"], "image");
    assert_eq!(prompt[4]["mimeType"], "image/png");

    let mcp_tools = responses_tools_to_mcp(&body);
    assert_eq!(mcp_tools.len(), 1);
    assert_eq!(mcp_tools[0]["name"], "search_files");
    assert!(mcp_tools[0]["inputSchema"].is_object());
}

#[test]
fn acp_session_update_and_responses_mapper_emit_valid_events() {
    use super::acp::{parse_session_update, AcpEvent, AcpResponsesMapper};
    let events = parse_session_update(&json!({
        "update": { "sessionUpdate": "agent_message_chunk", "content": { "text": "Hi " } }
    }));
    assert!(matches!(events.as_slice(), [AcpEvent::TextDelta(t)] if t == "Hi "));

    let thought = parse_session_update(&json!({
        "update": { "sessionUpdate": "agent_thought_chunk", "content": { "text": "hmm" } }
    }));
    assert!(matches!(thought.as_slice(), [AcpEvent::ReasoningDelta(t)] if t == "hmm"));

    let mut mapper = AcpResponsesMapper::new("gemini-2.5-pro");
    let start = mapper.start();
    assert_eq!(start[0]["type"], "response.created");
    let mut sse = Vec::new();
    sse.extend(mapper.push(AcpEvent::ReasoningDelta("thinking".into())));
    sse.extend(mapper.push(AcpEvent::TextDelta("Hello".into())));
    sse.extend(mapper.push(AcpEvent::ToolCall {
        call_id: "call_1".into(),
        name: "read_file".into(),
        arguments: "{\"path\":\"a.txt\"}".into(),
    }));
    sse.extend(mapper.push(AcpEvent::Usage {
        input_tokens: 10,
        output_tokens: 20,
        cache_read_tokens: 4,
        tokens_known: true,
        credits: Some(0.25),
    }));
    assert!(sse.iter().any(|e| e["type"] == "response.output_text.delta" && e["delta"] == "Hello"));
    assert!(sse.iter().any(|e| e["type"] == "response.function_call_arguments.delta"));
    let (terminal, turn) = mapper.finish();
    assert_eq!(terminal.last().unwrap()["type"], "response.completed");
    assert!(turn.has_tool_calls);
    assert_eq!(turn.response["usage"]["total_tokens"], 30);
    assert_eq!(turn.response["usage"]["input_tokens_details"]["cached_tokens"], 4);
    assert_eq!(turn.response["usage"]["credits"], 0.25);
    assert_eq!(turn.response["output"].as_array().unwrap().len(), 3);
}

#[test]
fn acp_usage_accumulator_parses_workbuddy_meta_usage_and_credits() {
    use super::acp::{AcpEvent, AcpUsageAccumulator};
    let mut acc = AcpUsageAccumulator::default();
    // 同一 messageId 的重复更新应覆盖，不重复累加。
    let ev1 = acc
        .observe_update(&json!({
            "update": {
                "sessionUpdate": "usage_update",
                "used": 1000,
                "size": 128000,
                "cost": { "amount": 0.12, "currency": "" },
                "_meta": {
                    "codebuddy.ai/requestId": "req-1",
                    "codebuddy.ai/messageId": "msg-1",
                    "codebuddy.ai/requestCredits": { "req-1": 0.12 },
                    "usage": {
                        "input_tokens": 100,
                        "output_tokens": 25,
                        "cache_read_input_tokens": 40
                    }
                }
            }
        }))
        .unwrap();
    assert!(matches!(
        ev1,
        AcpEvent::Usage {
            input_tokens: 140,
            output_tokens: 25,
            cache_read_tokens: 40,
            tokens_known: true,
            credits: Some(c),
        } if (c - 0.12).abs() < 1e-6
    ));

    // 不同 messageId 的多步调用应累加 Token，积分使用 cumulative requestCredits。
    let ev2 = acc
        .observe_update(&json!({
            "update": {
                "sessionUpdate": "usage_update",
                "used": 1500,
                "size": 128000,
                "cost": { "amount": 0.08, "currency": "" },
                "_meta": {
                    "codebuddy.ai/requestId": "req-1",
                    "codebuddy.ai/messageId": "msg-2",
                    "codebuddy.ai/requestCredits": { "req-1": 0.20 },
                    "usage": {
                        "prompt_tokens": 200,
                        "completion_tokens": 30,
                        "prompt_tokens_details": { "cached_tokens": 50 }
                    }
                }
            }
        }))
        .unwrap();
    assert!(matches!(
        ev2,
        AcpEvent::Usage {
            input_tokens: 340,
            output_tokens: 55,
            cache_read_tokens: 90,
            tokens_known: true,
            credits: Some(c),
        } if (c - 0.20).abs() < 1e-6
    ));

    // 仅含积分更新不应把 tokens_known 置为 true 或清空已有 Token。
    let mut credits_only = AcpUsageAccumulator::default();
    let ev3 = credits_only
        .observe_update(&json!({
            "update": {
                "sessionUpdate": "usage_update",
                "cost": { "amount": 0.05, "currency": "" },
                "_meta": { "codebuddy.ai/requestId": "req-2" }
            }
        }))
        .unwrap();
    assert!(matches!(
        ev3,
        AcpEvent::Usage {
            tokens_known: false,
            credits: Some(c),
            ..
        } if (c - 0.05).abs() < 1e-6
    ));

    // 同一 requestId 连续累计值（0.10 -> 0.20 -> 0.30）只保留最后一次；跨 requestId 求和（0.30 + 0.45 = 0.75）。
    let mut multi_req = AcpUsageAccumulator::default();
    for val in [0.10, 0.20, 0.30] {
        multi_req.observe_update(&json!({
            "update": {
                "sessionUpdate": "usage_update",
                "_meta": { "codebuddy.ai/requestCredits": { "req-a": val } }
            }
        }));
    }
    let multi_ev = multi_req
        .observe_update(&json!({
            "update": {
                "sessionUpdate": "usage_update",
                "_meta": { "codebuddy.ai/requestCredits": { "req-b": 0.45 } }
            }
        }))
        .unwrap();
    assert!(matches!(
        multi_ev,
        AcpEvent::Usage { credits: Some(c), .. } if (c - 0.75).abs() < 1e-6
    ));

    // 最终 session/prompt 结果中的 usage.credit（包括明确返回的 0）优先于 requestCredits 和步骤积分。
    let final_zero = multi_req
        .observe_prompt_result(&json!({
            "usage": { "credit": 0 }
        }))
        .unwrap();
    assert!(matches!(
        final_zero,
        AcpEvent::Usage { credits: Some(c), .. } if c == 0.0
    ));
}

#[test]
fn installer_validates_whitelist_manifest_and_sha512() {
    use super::installer::{format_sha512_hex, parse_manifest, validate_download_url};
    use sha2::{Digest, Sha512};

    let valid_sha = format_sha512_hex(&Sha512::digest(b"agy-test-payload"));
    assert_eq!(valid_sha.len(), 128);

    let ok_manifest = parse_manifest(&json!({
        "version": "1.6.4",
        "url": "https://storage.googleapis.com/antigravity-public/antigravity-cli/1.6.4-123/windows-x64/cli_windows_x64.exe",
        "sha512": valid_sha,
    }))
    .unwrap();
    assert_eq!(ok_manifest.parsed_version, (1, 6, 4));

    // Reject HTTP, untrusted host, wrong path, credentials, bad sha512
    assert!(validate_download_url("http://storage.googleapis.com/antigravity-public/antigravity-cli/a.exe").is_err());
    assert!(validate_download_url("https://evil.example.com/antigravity-public/antigravity-cli/a.exe").is_err());
    assert!(validate_download_url("https://storage.googleapis.com/other-bucket/a.exe").is_err());
    assert!(validate_download_url("https://user:pass@storage.googleapis.com/antigravity-public/antigravity-cli/a.exe").is_err());
    assert!(parse_manifest(&json!({
        "version": "1.6.4",
        "url": "https://storage.googleapis.com/antigravity-public/antigravity-cli/a.exe",
        "sha512": "not-a-valid-sha512",
    }))
    .is_err());
}
