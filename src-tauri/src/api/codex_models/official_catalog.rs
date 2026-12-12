use crate::api::claude_desktop;
use crate::core::{error::ManagerError, paths::AppPaths};
use serde_json::{json, Value};
use std::{collections::HashSet, io::Read, path::PathBuf, sync::OnceLock};

const MAX_BYTES: usize = 8 * 1024 * 1024;
const PROJECT_CONFIG: &str =
    "https://raw.githubusercontent.com/jlcodes99/cockpit-tools/main/remote-config.json";
const PROJECT: &str = "https://raw.githubusercontent.com/jlcodes99/cockpit-tools/main/resources/codex/codex_client_models.json";
const PRIMARY: &str =
    "https://raw.githubusercontent.com/router-for-me/models/refs/heads/main/codex_client_models.json";
const MIRROR: &str = "https://models.router-for.me/codex_client_models.json";
// Snapshot of cockpit-tools resources/codex at 6c6bc86a.
const EMBEDDED: &str = include_str!("codex_client_models.json");
const RECOMMENDED_ORDER: [&str; 10] = [
    "gpt-6.1-sol", "gpt-6.2-sol", "gpt-6.2-astra", "gpt-6.1-terra",
    "gpt-6-astra", "gpt-6-sol", "gpt-6-luna", "gpt-5.6-sol",
    "gpt-5.6-terra", "gpt-5.6-luna",
];
const PINNED_FRONTIER: &[&str] = &[
    "gpt-6.1-sol", "gpt-6.2-sol", "gpt-6.2-astra", "gpt-6.1-terra",
    "gpt-6-astra", "gpt-6-sol", "gpt-6-luna",
];

fn cache_path(paths: &AppPaths) -> PathBuf {
    PathBuf::from(&paths.storage_dir).join("codex-client-models.cache.json")
}

pub(crate) fn recommended(paths: &AppPaths) -> Value {
    let cached = std::fs::File::open(cache_path(paths)).ok().and_then(|file| {
        let mut bytes = Vec::new();
        file.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes).ok()?;
        parse_with_embedded_defaults(&bytes)
    });
    if let Some(catalog) = cached {
        return candidates(&catalog, "shared_catalog_cache");
    }
    static BUNDLED: OnceLock<Value> = OnceLock::new();
    BUNDLED.get_or_init(|| {
        let catalog = parse(EMBEDDED.as_bytes()).expect("bundled Codex model data must be valid");
        candidates(&catalog, "embedded_catalog")
    }).clone()
}

pub(crate) async fn refresh(paths: &AppPaths) -> Result<(), ManagerError> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::limited(3))
        .build().map_err(|error| ManagerError::System(error.to_string()))?;
    let prefer_project = download(&client, PROJECT_CONFIG, 64 * 1024).await
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .is_some_and(|config| config["codexModelCatalogSource"] == "project");
    let sources = prefer_project.then_some(PROJECT).into_iter().chain([PRIMARY, MIRROR]);
    for url in sources {
        let Some(bytes) = download(&client, url, MAX_BYTES).await else { continue };
        if let Some(catalog) = parse_with_embedded_defaults(&bytes) {
            return claude_desktop::atomic_write(&cache_path(paths), &serde_json::to_vec(&catalog)?);
        }
    }
    Err(ManagerError::System("远程 Codex 模型列表不可用，继续使用本地目录".into()))
}

async fn download(client: &reqwest::Client, url: &str, limit: usize) -> Option<Vec<u8>> {
    let mut response = client.get(url).send().await.ok()?;
    if response.status() != reqwest::StatusCode::OK {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > limit {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(bytes)
}

fn parse_with_embedded_defaults(bytes: &[u8]) -> Option<Value> {
    let mut catalog = parse(bytes)?;
    let models = catalog["models"].as_array_mut()?;
    let present = models.iter().map(|model| model["slug"].as_str().unwrap().to_ascii_lowercase())
        .collect::<HashSet<_>>();
    static DEFAULTS: OnceLock<Value> = OnceLock::new();
    let defaults = DEFAULTS.get_or_init(|| parse(EMBEDDED.as_bytes()).expect("invalid bundled catalog"));
    let templates = defaults["models"].as_array()?;
    for &id in PINNED_FRONTIER {
        if !present.contains(id) {
            models.push(templates.iter().find(|model| model["slug"] == id)?.clone());
        }
    }
    if let Some(model) = models.iter_mut().find(|model| {
        model["slug"] == "gpt-6.1-sol" && model["context_window"] == 272_000
            && model["max_context_window"] == 872_000
            && (model["auto_compact_token_limit"].is_null() || model["auto_compact_token_limit"] == 244_800)
    }) {
        let template = templates.iter().find(|entry| entry["slug"] == "gpt-6.1-sol")?;
        model["context_window"] = template["context_window"].clone();
        model["auto_compact_token_limit"] = template["auto_compact_token_limit"].clone();
    }
    for model in models.iter_mut().filter(|model| {
        matches!(model["slug"].as_str(), Some("gpt-6.2-sol" | "gpt-6.2-astra"))
    }) {
        for (field, tier) in [
            ("additional_speed_tiers", json!("ultrafast")),
            ("service_tiers", json!({"id":"ultrafast","name":"Ultrafast","description":""})),
        ] {
            if model[field].is_null() {
                model[field] = json!([]);
            }
            if let Some(tiers) = model[field].as_array_mut() {
                if !tiers.iter().any(|value| value == "ultrafast" || value["id"] == "ultrafast") {
                    tiers.push(tier);
                }
            }
        }
    }
    (serde_json::to_vec(&catalog).ok()?.len() <= MAX_BYTES).then_some(catalog)
}

fn parse(bytes: &[u8]) -> Option<Value> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let mut catalog: Value = serde_json::from_slice(bytes).ok()?;
    let models = catalog.get_mut("models")?.as_array_mut().filter(|models| !models.is_empty())?;
    let mut seen = HashSet::new();
    for model in models {
        for field in ["slug", "display_name", "description", "visibility",
            "minimal_client_version", "default_reasoning_level"] {
            let text = model[field].as_str()?;
            if text.trim().is_empty() || (field == "slug" && text != text.trim()) {
                return None;
            }
        }
        if model["base_instructions"].as_str().is_none_or(|value| value.trim().is_empty())
            && model["model_messages"]["instructions_template"].as_str()
                .is_none_or(|value| value.trim().is_empty())
        {
            return None;
        }
        for field in ["context_window", "max_context_window", "priority"] {
            let value = model.get_mut(field)?;
            let integer = value.as_i64().or_else(|| {
                let number = value.as_f64()?;
                (number >= 0.0 && number < 9_223_372_036_854_775_808.0 && number.fract() == 0.0)
                    .then_some(number as i64)
            })?;
            *value = json!(integer);
        }
        if !seen.insert(model["slug"].as_str()?.to_ascii_lowercase())
            || model["context_window"].as_u64()? == 0
            || model["context_window"].as_u64()? > model["max_context_window"].as_u64()?
            || model["priority"].as_u64().is_none()
            || model.get("supported_in_api").is_some_and(|value| !value.is_boolean())
        {
            return None;
        }
        let mut levels = HashSet::new();
        for level in model["supported_reasoning_levels"].as_array()? {
            let effort = level["effort"].as_str()?.trim();
            if effort.is_empty() || !levels.insert(effort) {
                return None;
            }
        }
        if !levels.contains(model["default_reasoning_level"].as_str()?.trim()) {
            return None;
        }
    }
    if catalog.get("model_overrides").is_some_and(|overrides| !overrides.is_array()) {
        return None;
    }
    Some(catalog)
}

fn candidates(catalog: &Value, source: &str) -> Value {
    let original = catalog["models"].as_array().unwrap();
    let mut models = original.iter().filter(|model| {
        let slug = model["slug"].as_str().unwrap().to_ascii_lowercase();
        let version = slug.strip_prefix("gpt-").and_then(|version| {
            let mut parts = version.split('-').next()?.split('.');
            Some((parts.next()?.parse::<u32>().ok()?, parts.next()
                .and_then(|value| value.parse::<u32>().ok()).unwrap_or(0)))
        });
        model["supported_in_api"] == true && model["visibility"] == "list"
            && (slug.starts_with("gpt-") || slug.starts_with("codex-"))
            && !matches!(slug.as_str(), "gpt-reserve" | "codex-auto-review")
            && !slug.contains("image")
            && version.is_none_or(|version| version > (5, 5))
    }).cloned().collect::<Vec<_>>();
    models.sort_by_key(|model| (
        RECOMMENDED_ORDER.iter().position(|slug| model["slug"] == *slug).unwrap_or(usize::MAX),
        model["priority"].as_u64().unwrap_or(u64::MAX),
    ));
    // 隐藏内部评审条目保留给 Codex。Reserve 的可用性由账号额度决定。
    for (slug, visibility) in [("codex-auto-review", "hide"), ("gpt-reserve", "list")] {
        if let Some(model) = original.iter().find(|model| model["slug"] == slug) {
            let mut model = model.clone();
            model["visibility"] = json!(visibility);
            models.push(model);
        }
    }
    json!({"models": models, "source": source})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_catalog_uses_a_valid_shared_cache_or_the_bundled_catalog() {
        let directory = std::env::temp_dir().join(format!("codex-catalog-test-{}", uuid::Uuid::new_v4()));
        let paths = crate::core::paths::resolve_app_paths(&directory);
        let path = cache_path(&paths);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();

        let bundled = recommended(&paths);
        assert_eq!(bundled["source"], "embedded_catalog");
        let mut catalog = parse(EMBEDDED.as_bytes()).unwrap();
        let first = bundled["models"][0]["slug"].as_str().unwrap();
        let entry = catalog["models"].as_array_mut().unwrap().iter_mut()
            .find(|entry| entry["slug"] == first).unwrap();
        entry["display_name"] = json!("Remote catalog name");
        std::fs::write(&path, serde_json::to_vec(&catalog).unwrap()).unwrap();
        let cached = recommended(&paths);
        assert_eq!(cached["source"], "shared_catalog_cache");
        assert_eq!(cached["models"][0]["display_name"], "Remote catalog name");

        std::fs::write(&path, r#"{"models":[]}"#).unwrap();
        assert_eq!(recommended(&paths), bundled);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn official_catalog_backfills_the_same_pinned_models_as_cockpit() {
        let mut catalog = parse(EMBEDDED.as_bytes()).unwrap();
        catalog["models"].as_array_mut().unwrap().retain(|model| model["slug"] != "gpt-6.2-sol");
        let merged = parse_with_embedded_defaults(&serde_json::to_vec(&catalog).unwrap()).unwrap();
        let sol = merged["models"].as_array().unwrap().iter()
            .find(|model| model["slug"] == "gpt-6.2-sol").unwrap();
        assert!(sol["additional_speed_tiers"].as_array().unwrap().contains(&json!("ultrafast")));
    }
}
