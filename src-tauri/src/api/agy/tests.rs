use super::{
    cli::{parse_capabilities, parse_cli_version, resolve_cli, MIN_UNIFIED_VERSION},
    error::{classify_cli_auth_error, extract_code, is_reauth_code, AGY_AUTH_EXPIRED, AGY_LOGIN_REQUIRED},
    identity::{decode_id_token, parse_login_status_email, verify_identity_match},
    profile::{
        format_cli_token_payload, normalize_token_json, AuthMode, IsolatedProfile,
        LEGACY_TOKEN_FILE, UNIFIED_TOKEN_FILE,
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
    assert_eq!(nested["auth_method"], "consumer");
    assert!(nested["expires_at"].as_i64().unwrap() > 1_800_000_000);
}

#[test]
fn identity_parses_jwt_and_status_and_enforces_match() {
    let jwt = fake_jwt(&json!({
        "sub": "google-sub-123",
        "email": "User@Example.com",
        "name": "Example User"
    }));
    let identity = decode_id_token(&jwt);
    assert_eq!(identity.subject.as_deref(), Some("google-sub-123"));
    assert_eq!(identity.email.as_deref(), Some("User@Example.com"));

    assert_eq!(
        parse_login_status_email("Signed in as user@example.com (Google OAuth)."),
        Some("user@example.com".into())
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
    let id_a = fake_jwt(&json!({"sub": "1", "email": "a@example.com"}));
    let id_b = fake_jwt(&json!({"sub": "2", "email": "b@example.com"}));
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
    assert!(!is_reauth_code("AGY_NETWORK_ERROR"));
    assert_eq!(
        classify_cli_auth_error("oauth error: invalid_grant").map(|(c, _)| c),
        Some(AGY_AUTH_EXPIRED)
    );
    assert_eq!(
        classify_cli_auth_error("User is not signed in. Please run `agy login`.").map(|(c, _)| c),
        Some(AGY_LOGIN_REQUIRED)
    );
}
