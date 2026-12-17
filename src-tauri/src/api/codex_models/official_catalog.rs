use crate::api::claude_desktop;
use crate::core::{error::ManagerError, paths::AppPaths};
use serde_json::{json, Value};
use std::{collections::HashSet, io::Read, path::PathBuf, sync::OnceLock, time::Duration};

const MAX_BYTES: usize = 8 * 1024 * 1024;
const PROJECT_CONFIG: &str =
    "https://raw.githubusercontent.com/jlcodes99/cockpit-tools/main/remote-config.json";
const PROJECT: &str = "https://raw.githubusercontent.com/jlcodes99/cockpit-tools/main/resources/codex/codex_client_models.json";
const PRIMARY: &str =
    "https://raw.githubusercontent.com/router-for-me/models/refs/heads/main/codex_client_models.json";
const MIRROR: &str = "https://models.router-for.me/codex_client_models.json";
const EMBEDDED: &str = include_str!("codex_client_models.json");
const RECOMMENDED_ORDER: [&str; 8] = [
    "gpt-6.3-astra", "gpt-6.2-sol", "gpt-6.2-astra", "gpt-6.1-terra",
    "gpt-6.1-sol", "gpt-6-astra", "gpt-6-sol", "gpt-6-luna",
];

fn bundled() -> &'static Value {
    static BUNDLED: OnceLock<Value> = OnceLock::new();
    BUNDLED.get_or_init(|| parse(EMBEDDED.as_bytes()).expect("bundled Codex model data must be valid"))
}

fn cache_path(paths: &AppPaths) -> PathBuf {
    PathBuf::from(&paths.storage_dir).join("codex-client-models.cache.json")
}

fn read_cache(paths: &AppPaths) -> Option<Value> {
    let file = std::fs::File::open(cache_path(paths)).ok()?;
    let mut bytes = Vec::new();
    file.take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    parse(&bytes)
}

pub(crate) fn recommended(paths: &AppPaths) -> Value {
    let cached = read_cache(paths);
    let source = if cached.is_some() {
        "shared_catalog_cache"
    } else {
        "embedded_catalog"
    };
    let models = active_models(cached.as_ref(), bundled());
    candidates(&models, source)
}

pub(crate) async fn refresh(paths: &AppPaths) -> Result<(), ManagerError> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::limited(3))
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|error| ManagerError::System(error.to_string()))?;
    let prefer_project = download(&client, PROJECT_CONFIG, 64 * 1024).await
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .is_some_and(|config| config["codexModelCatalogSource"] == "project");
    let sources: &[&str] = if prefer_project {
        &[PROJECT, PRIMARY, MIRROR]
    } else {
        &[PRIMARY, MIRROR]
    };
    for url in sources {
        if let Some(catalog) = download_catalog(&client, url).await {
            let bytes = serde_json::to_vec(&catalog)?;
            if bytes.len() <= MAX_BYTES {
                return claude_desktop::atomic_write(&cache_path(paths), &bytes);
            }
        }
    }
    Err(ManagerError::System("所有远程 Codex 模型目录均不可用".into()))
}

async fn download_catalog(client: &reqwest::Client, url: &str) -> Option<Value> {
    parse(&download(client, url, MAX_BYTES).await?)
}

async fn download(client: &reqwest::Client, url: &str, limit: usize) -> Option<Vec<u8>> {
    let mut response = client.get(url).send().await.ok()?;
    if response.status() != reqwest::StatusCode::OK
        || response.content_length().is_some_and(|size| size > limit as u64)
    {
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

fn active_models(remote: Option<&Value>, bundled: &Value) -> Vec<Value> {
    let defaults = bundled["models"].as_array().unwrap();
    let Some(remote) = remote else { return defaults.clone() };
    let mut models = remote["models"].as_array().unwrap().clone();
    let mut seen = HashSet::new();
    models.retain(|model| seen.insert(model["slug"].as_str().unwrap().to_ascii_lowercase()));
    for slug in RECOMMENDED_ORDER {
        let Some(default) = defaults.iter().find(|m| m["slug"] == slug) else { continue };
        let Some(model) = models.iter_mut().find(|m| m["slug"].as_str().unwrap().eq_ignore_ascii_case(slug)) else {
            models.push(default.clone());
            continue;
        };
        model["slug"] = json!(slug);
        if slug == "gpt-6.1-sol" && model["context_window"] == 272_000
            && model["max_context_window"] == 872_000
            && (model["auto_compact_token_limit"].is_null() || model["auto_compact_token_limit"] == 244_800)
        {
            model["context_window"] = default["context_window"].clone();
            model["auto_compact_token_limit"] = default["auto_compact_token_limit"].clone();
        }
    }
    for model in &mut models {
        if model["slug"] != "gpt-6.2-sol" && model["slug"] != "gpt-6.2-astra" {
            continue;
        }
        for (key, tier) in [
            ("additional_speed_tiers", json!("ultrafast")),
            ("service_tiers", json!({"id":"ultrafast","name":"Ultrafast","description":""})),
        ] {
            if model[key].is_null() {
                model[key] = json!([]);
            }
            if let Some(tiers) = model[key].as_array_mut() {
                if !tiers.iter().any(|v| v == "ultrafast" || v["id"] == "ultrafast") {
                    tiers.push(tier);
                }
            }
        }
    }
    models
}

fn parse(contents: &[u8]) -> Option<Value> {
    if contents.len() > MAX_BYTES {
        return None;
    }
    let mut catalog: Value = serde_json::from_slice(contents).ok()?;
    let models = catalog.get_mut("models")?.as_array_mut().filter(|models| !models.is_empty())?;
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
        if model["context_window"].as_u64()? == 0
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

fn candidates(original: &[Value], source: &str) -> Value {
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
        if let Some(model) = original.iter().find(|model| {
            model["slug"].as_str().is_some_and(|name| name.eq_ignore_ascii_case(slug))
        }) {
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
    fn active_catalog_prefers_remote_metadata_and_only_adds_missing_pins() {
        let embedded = json!({"models":[{"slug":"gpt-6.1-sol"},{"slug":"gpt-6.3-astra"},{"slug":"old"}]});
        let remote = json!({"models":[{"slug":"GPT-6.1-SOL","source":"remote"},{"slug":"new"}]});
        let models = active_models(Some(&remote), &embedded);
        assert_eq!(models, vec![json!({"slug":"gpt-6.1-sol","source":"remote"}),
            json!({"slug":"new"}), json!({"slug":"gpt-6.3-astra"})]);
        assert_eq!(active_models(None, &embedded), embedded["models"].as_array().unwrap().clone());
    }
}
