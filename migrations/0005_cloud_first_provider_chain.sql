-- Free-tier cloud providers lead every chain; local Ollama is only a last resort
-- (the app also enforces this order at run time). Replace Ollama in the seeded
-- global chains with Cloudflare Workers AI so all three free tiers are configured.
UPDATE llm_task_settings
SET fallback2_provider = 'cloudflare',
    fallback2_model = '@cf/meta/llama-3.3-70b-instruct-fp8-fast',
    updated_at = datetime('now')
WHERE niche_id IS NULL AND task IN ('rewrite', 'caption_facebook')
  AND fallback2_provider = 'ollama';

UPDATE llm_task_settings
SET fallback_provider = 'cloudflare',
    fallback_model = '@cf/meta/llama-3.1-8b-instruct',
    updated_at = datetime('now')
WHERE niche_id IS NULL AND task IN ('query_translate', 'engagement_question', 'hashtag_suggest')
  AND fallback_provider = 'ollama';

INSERT OR IGNORE INTO app_migrations(version)
VALUES ('0005_cloud_first_provider_chain');
