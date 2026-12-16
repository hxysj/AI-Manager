CREATE VIEW IF NOT EXISTS service_codex_catalog_eligibility AS
WITH codex_limits AS (
    SELECT p.id AS provider_id,
        CASE WHEN entry.type='object' THEN entry.value ELSE '{}' END AS limit_json,
        CASE WHEN typeof(entry.key)='text' THEN entry.key END AS limit_key
    FROM service_provider_configs p,
        json_each(coalesce(p.quota_json -> '$.additional_rate_limits',
                           p.quota_json -> '$.additionalRateLimits')) entry
    WHERE p.kind='codex_account'
), codex_limit_names AS (
    SELECT provider_id, replace(replace(lower(trim(name.value)), '_', '-'), ' ', '-') AS model,
        coalesce(limit_json -> '$.rate_limit.allowed',
                 limit_json -> '$.rateLimit.allowed',
                 limit_json -> '$.allowed') AS allowed
    FROM codex_limits, json_each(json_array(limit_key,
        json_extract(limit_json,'$.limit_name'), json_extract(limit_json,'$.limitName'),
        json_extract(limit_json,'$.name'), json_extract(limit_json,'$.metered_feature'),
        json_extract(limit_json,'$.meteredFeature'))) name
    WHERE name.type='text'
)
SELECT m.id FROM service_provider_models m
    JOIN service_provider_configs p ON p.id=m.provider_id
    WHERE p.kind='codex_account'
            AND p.enabled=1 AND p.deleted_at IS NULL AND p.credentials_ciphertext<>''
            AND EXISTS(SELECT 1 FROM json_each(p.codex_catalog_models_json) verified
                WHERE verified.value=m.upstream_model_id)
            AND json_type(m.catalog_json,'$.supported_in_api') IS NOT 'false'
            AND NOT EXISTS(SELECT 1 FROM codex_limit_names q WHERE q.provider_id=p.id
                AND q.model=lower(m.upstream_model_id) AND q.allowed='false')
            AND (lower(m.upstream_model_id)<>'gpt-5.3-codex-spark' OR (
                EXISTS(SELECT 1 FROM codex_limit_names q WHERE q.provider_id=p.id
                    AND q.model IN ('gpt-5.3-codex-spark','codex-spark') AND q.allowed='true')
                AND NOT EXISTS(SELECT 1 FROM codex_limit_names q WHERE q.provider_id=p.id
                    AND q.model='codex-spark' AND q.allowed='false')
            ))
            AND (lower(m.upstream_model_id)<>'gpt-reserve' OR (
                json_type(p.quota_json,'$.rate_limit.allowed')='false'
                AND json_extract(p.quota_json,'$.rate_limit_upsell.banner_type')='luna_reserve'
                AND EXISTS(SELECT 1 FROM codex_limit_names q WHERE q.provider_id=p.id
                    AND q.allowed='true' AND (q.model IN ('gpt-reserve','gptreserve')
                        OR q.model GLOB 'gpt-reserve-*' OR q.model GLOB 'gptreserve-*'))
            ));

CREATE VIEW IF NOT EXISTS service_provider_model_catalog AS
SELECT m.id,m.provider_id,m.upstream_model_id,m.display_name,m.context_window,m.catalog_json,
    CASE
        WHEN p.kind='codex_account' THEN m.enabled AND eligible.id IS NOT NULL
        WHEN k.models_json IS NULL THEN m.enabled
        ELSE CAST(entry.value AS INTEGER)
    END AS enabled,
    m.input_price_micros,m.cached_input_price_micros,m.output_price_micros,m.currency,m.created_at
FROM service_provider_models m JOIN service_provider_configs p ON p.id=m.provider_id
LEFT JOIN service_codex_catalog_eligibility eligible ON eligible.id=m.id
LEFT JOIN service_provider_keys k ON k.provider_id=m.provider_id AND k.is_active=1
    AND k.is_current=1 AND k.status='active' AND k.secret_ciphertext<>''
LEFT JOIN json_each(k.models_json) entry ON entry.key=m.upstream_model_id
WHERE p.kind<>'api' OR entry.key IS NOT NULL OR (k.models_json IS NULL AND NOT EXISTS(
    SELECT 1 FROM service_provider_keys other WHERE other.provider_id=m.provider_id AND other.id IS NOT k.id
));
