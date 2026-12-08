-- =============================================================================
-- SYNDICATE — Local SQLite Schema (v1.0)
-- =============================================================================
-- Streamlined from Echosphere's v5.0 schema for zero-cost local desktop
-- execution: multi-niche interest curation -> AI rewrite -> Facebook Pages.
-- =============================================================================

PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;

-- =============================================================================
-- LAYER 0: SETTINGS, PROMPTS & ENVELOPE-ENCRYPTED VAULT
-- =============================================================================

CREATE TABLE IF NOT EXISTS global_settings (
    setting_key   TEXT PRIMARY KEY,
    setting_value TEXT NOT NULL,
    data_type     TEXT NOT NULL DEFAULT 'string'
                  CHECK (data_type IN ('string', 'integer', 'float', 'json', 'boolean')),
    description   TEXT,
    updated_at    TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS system_prompts (
    name               TEXT PRIMARY KEY,
    prompt_text        TEXT NOT NULL,
    required_variables TEXT NOT NULL DEFAULT '[]',
    description        TEXT,
    updated_at         TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS system_secrets (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    provider            TEXT NOT NULL CHECK (
                            provider IN ('ollama', 'groq', 'gemini', 'cloudflare', 'openai', 'facebook_app', 'custom')
                        ),
    secret_name         TEXT NOT NULL,
    envelope_data       TEXT NOT NULL, -- v1-aes-gcm encrypted JSON envelope (or local endpoint config)
    is_active           INTEGER NOT NULL DEFAULT 1,
    usage_count         INTEGER NOT NULL DEFAULT 0,
    rate_limit_reset_at INTEGER,       -- Unix epoch ms when HTTP 429 cooldown expires
    ext_data            TEXT,          -- JSON: {account_id, base_url, masked_id}
    created_at          TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_system_secrets_provider ON system_secrets(provider, is_active);

-- =============================================================================
-- LAYER 1: NICHES, BRANDING, ROUTING & LLM TASK CONFIG
-- =============================================================================

CREATE TABLE IF NOT EXISTS niches (
    id                        TEXT PRIMARY KEY,
    name                      TEXT NOT NULL,
    slug                      TEXT NOT NULL UNIQUE,
    description               TEXT,
    topic_keywords            TEXT NOT NULL DEFAULT '[]', -- JSON array
    target_language           TEXT NOT NULL DEFAULT 'en', -- ISO code e.g. 'en', 'bn', 'es'
    tone_style                TEXT NOT NULL DEFAULT 'insightful',
    default_hashtags          TEXT NOT NULL DEFAULT '[]', -- JSON array
    max_hashtags              INTEGER NOT NULL DEFAULT 5,
    source_attribution_label  TEXT NOT NULL DEFAULT 'Source:',
    first_comment_sources     INTEGER NOT NULL DEFAULT 1, -- 1 = put source links in 1st comment
    is_active                 INTEGER NOT NULL DEFAULT 1,
    created_at                TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at                TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS niche_branding (
    niche_id               TEXT PRIMARY KEY REFERENCES niches(id) ON DELETE CASCADE,
    post_mode              TEXT NOT NULL DEFAULT 'branded_card'
                           CHECK (post_mode IN ('branded_card', 'source_photo', 'gallery', 'link_card', 'text_only')),
    brand_text             TEXT NOT NULL DEFAULT '',
    logo_path              TEXT,
    aspect_ratio           TEXT NOT NULL DEFAULT '1:1' CHECK (aspect_ratio IN ('1:1', '4:5', '16:9')),
    title_color            TEXT NOT NULL DEFAULT '#facc15',
    title_font_base_px     INTEGER NOT NULL DEFAULT 52,
    branding_color         TEXT NOT NULL DEFAULT '#2563eb',
    second_grid_bg_color   TEXT NOT NULL DEFAULT '#0f172a',
    second_grid_text_color TEXT NOT NULL DEFAULT '#f8fafc',
    divider_color          TEXT NOT NULL DEFAULT '#facc15',
    third_grid_bg_color    TEXT NOT NULL DEFAULT '#b91c1c',
    third_grid_text_color  TEXT NOT NULL DEFAULT '#ffffff',
    font_path              TEXT,
    min_source_bytes       INTEGER NOT NULL DEFAULT 5120,
    min_source_dim_px      INTEGER NOT NULL DEFAULT 200,
    reject_url_patterns    TEXT NOT NULL DEFAULT '["logo","icon","avatar","pixel","1x1","spacer"]',
    updated_at             TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS niche_routing_rules (
    id                     INTEGER PRIMARY KEY AUTOINCREMENT,
    niche_id               TEXT NOT NULL REFERENCES niches(id) ON DELETE CASCADE,
    include_keywords       TEXT NOT NULL DEFAULT '[]',
    exclude_keywords       TEXT NOT NULL DEFAULT '[]',
    min_keyword_score      INTEGER NOT NULL DEFAULT 1,
    auto_approve_threshold REAL NOT NULL DEFAULT 0.85,
    is_active              INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS idx_niche_routing_niche ON niche_routing_rules(niche_id, is_active);

CREATE TABLE IF NOT EXISTS llm_task_settings (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    niche_id           TEXT REFERENCES niches(id) ON DELETE CASCADE, -- NULL = global default
    task               TEXT NOT NULL CHECK (task IN (
                           'rewrite', 'translate', 'caption_facebook',
                           'engagement_question', 'hashtag_suggest', 'query_translate'
                       )),
    primary_provider   TEXT NOT NULL CHECK (primary_provider IN ('ollama', 'groq', 'gemini', 'cloudflare', 'openai', 'custom')),
    primary_model      TEXT NOT NULL,
    fallback_provider  TEXT CHECK (fallback_provider IN ('ollama', 'groq', 'gemini', 'cloudflare', 'openai', 'custom')),
    fallback_model     TEXT,
    fallback2_provider TEXT CHECK (fallback2_provider IN ('ollama', 'groq', 'gemini', 'cloudflare', 'openai', 'custom')),
    fallback2_model    TEXT,
    temperature        REAL NOT NULL DEFAULT 0.7,
    max_tokens         INTEGER NOT NULL DEFAULT 2048,
    timeout_seconds    REAL NOT NULL DEFAULT 30.0,
    is_active          INTEGER NOT NULL DEFAULT 1,
    updated_at         TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE(niche_id, task)
);
CREATE INDEX IF NOT EXISTS idx_llm_task_niche ON llm_task_settings(niche_id, task, is_active);

-- =============================================================================
-- LAYER 2: INGESTION SOURCES & CANONICAL ITEMS
-- =============================================================================

CREATE TABLE IF NOT EXISTS ingestion_sources (
    id                    INTEGER PRIMARY KEY AUTOINCREMENT,
    niche_id              TEXT REFERENCES niches(id) ON DELETE SET NULL,
    source_type           TEXT NOT NULL CHECK (source_type IN ('google_news', 'rss_feed', 'web_page', 'manual')),
    name                  TEXT NOT NULL,
    feed_url              TEXT,
    query_params          TEXT, -- JSON: {q, hl, gl, ceid, when, site, exclude_sites}
    poll_interval_minutes INTEGER NOT NULL DEFAULT 30,
    is_active             INTEGER NOT NULL DEFAULT 1,
    last_polled_at        TEXT,
    last_error            TEXT,
    created_at            TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_ingestion_sources_niche ON ingestion_sources(niche_id, is_active);

CREATE TABLE IF NOT EXISTS canonical_items (
    id                INTEGER PRIMARY KEY AUTOINCREMENT,
    ingestion_source_id INTEGER REFERENCES ingestion_sources(id) ON DELETE SET NULL,
    url_origin        TEXT NOT NULL,
    url_hash          TEXT NOT NULL UNIQUE, -- SHA-256 of canonical url_origin
    url_google        TEXT,
    source_name       TEXT NOT NULL,
    title_raw         TEXT NOT NULL,
    title_clean       TEXT NOT NULL,
    full_content      TEXT,
    published_at      TEXT,
    url_img_lead      TEXT,
    url_img_og        TEXT,
    local_img_path    TEXT,
    parent_id         INTEGER REFERENCES canonical_items(id) ON DELETE SET NULL,
    child_ids         TEXT NOT NULL DEFAULT '[]', -- JSON array of merged duplicate IDs
    similarity_score  REAL,
    fetch_tier        TEXT,
    fetch_error       TEXT,
    fetch_retry_count INTEGER NOT NULL DEFAULT 0,
    status            TEXT NOT NULL DEFAULT 'new'
                      CHECK (status IN ('new', 'enriched', 'routed', 'archived', 'fetch_failed')),
    created_at        TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at        TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_canonical_items_status ON canonical_items(status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_canonical_items_parent ON canonical_items(parent_id);

-- =============================================================================
-- LAYER 3: NICHE DRAFTS, FACEBOOK PAGES & DELIVERY LOGS
-- =============================================================================

CREATE TABLE IF NOT EXISTS facebook_pages (
    id                 TEXT PRIMARY KEY, -- UUID or Page ID key
    niche_id           TEXT REFERENCES niches(id) ON DELETE SET NULL,
    page_id            TEXT NOT NULL UNIQUE,
    page_name          TEXT NOT NULL,
    graph_api_version  TEXT NOT NULL DEFAULT 'v26.0',
    token_envelope     TEXT NOT NULL, -- v1-aes-gcm encrypted Page Access Token
    token_type         TEXT DEFAULT 'page',
    token_expires_at   INTEGER,       -- Unix timestamp (NULL = never / permanent page token)
    last_validated_at  TEXT,
    validation_status  TEXT NOT NULL DEFAULT 'unverified'
                       CHECK (validation_status IN ('valid', 'expiring', 'invalid', 'unverified')),
    is_active          INTEGER NOT NULL DEFAULT 1,
    created_at         TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS niche_drafts (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    canonical_item_id   INTEGER NOT NULL REFERENCES canonical_items(id) ON DELETE CASCADE,
    niche_id            TEXT NOT NULL REFERENCES niches(id) ON DELETE CASCADE,
    facebook_page_id    TEXT REFERENCES facebook_pages(id) ON DELETE SET NULL,
    headline            TEXT NOT NULL,
    body                TEXT NOT NULL,
    social_hook         TEXT,
    engagement_question TEXT,
    hashtags            TEXT NOT NULL DEFAULT '[]', -- JSON array
    post_mode           TEXT NOT NULL DEFAULT 'branded_card'
                        CHECK (post_mode IN ('branded_card', 'source_photo', 'gallery', 'link_card', 'text_only')),
    image_paths         TEXT NOT NULL DEFAULT '[]', -- JSON array of local image paths
    rendered_card_path  TEXT,
    rejection_reason    TEXT,
    retry_count         INTEGER NOT NULL DEFAULT 0,
    last_error          TEXT,
    status              TEXT NOT NULL DEFAULT 'drafted'
                        CHECK (status IN ('new', 'drafted', 'approved', 'publishing', 'published', 'rejected', 'dead_letter')),
    created_at          TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at          TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE(canonical_item_id, niche_id)
);
CREATE INDEX IF NOT EXISTS idx_niche_drafts_status ON niche_drafts(status, created_at DESC);

CREATE TABLE IF NOT EXISTS delivery_logs (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    draft_id         INTEGER NOT NULL REFERENCES niche_drafts(id) ON DELETE CASCADE,
    facebook_page_id TEXT NOT NULL REFERENCES facebook_pages(id) ON DELETE CASCADE,
    fb_post_id       TEXT,
    fb_photo_id      TEXT,
    post_mode        TEXT NOT NULL,
    caption_sent     TEXT NOT NULL,
    first_comment_id TEXT,
    delivery_status  TEXT NOT NULL CHECK (delivery_status IN ('success', 'failed')),
    error_message    TEXT,
    delivered_at     TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_delivery_logs_draft ON delivery_logs(draft_id);

CREATE TABLE IF NOT EXISTS delivery_edits (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    delivery_log_id INTEGER NOT NULL REFERENCES delivery_logs(id) ON DELETE CASCADE,
    previous_text   TEXT NOT NULL,
    new_text        TEXT NOT NULL,
    reason          TEXT,
    edited_at       TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS api_usage (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    niche_id   TEXT REFERENCES niches(id) ON DELETE SET NULL,
    provider   TEXT NOT NULL,
    model      TEXT NOT NULL,
    operation  TEXT NOT NULL,
    status     TEXT NOT NULL,
    tokens_in  INTEGER DEFAULT 0,
    tokens_out INTEGER DEFAULT 0,
    latency_ms INTEGER DEFAULT 0,
    error_msg  TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- =============================================================================
-- DEFAULT ZERO-COST SEEDS
-- =============================================================================

INSERT OR IGNORE INTO global_settings (setting_key, setting_value, data_type, description) VALUES
('scheduler.enabled', 'false', 'boolean', 'Enable automatic background harvest & draft generation'),
('scheduler.poll_interval_minutes', '30', 'integer', 'Default feed poll interval in minutes'),
('browser.headless_path', '', 'string', 'Optional override path to msedge.exe / chrome / chromium binary'),
('facebook.graph_api_version', 'v26.0', 'string', 'Meta Graph API version used for Page publishing'),
('facebook.use_batch', 'true', 'boolean', 'Use Graph API batch endpoint when publishing multiple items'),
('ai.ollama_base_url', 'http://localhost:11434/v1', 'string', 'Local zero-cost Ollama OpenAI-compatible base URL'),
('dedupe.fuzzy_threshold', '0.72', 'float', 'Minimum token-set similarity ratio to merge duplicate coverage');

INSERT OR IGNORE INTO llm_task_settings (
    niche_id, task, primary_provider, primary_model, fallback_provider, fallback_model, fallback2_provider, fallback2_model, temperature, max_tokens
) VALUES
(NULL, 'rewrite', 'groq', 'llama-3.3-70b-versatile', 'gemini', 'gemini-2.5-flash-lite', 'ollama', 'llama3.2', 0.65, 2048),
(NULL, 'caption_facebook', 'groq', 'llama-3.3-70b-versatile', 'gemini', 'gemini-2.5-flash-lite', 'ollama', 'llama3.2', 0.75, 1024),
(NULL, 'query_translate', 'groq', 'llama-3.1-8b-instant', 'ollama', 'llama3.2', NULL, NULL, 0.2, 256),
(NULL, 'engagement_question', 'groq', 'llama-3.1-8b-instant', 'ollama', 'llama3.2', NULL, NULL, 0.8, 256),
(NULL, 'hashtag_suggest', 'groq', 'llama-3.1-8b-instant', 'ollama', 'llama3.2', NULL, NULL, 0.4, 256);

INSERT OR IGNORE INTO niches (
    id, name, slug, description, topic_keywords, target_language, tone_style, default_hashtags, max_hashtags, source_attribution_label, first_comment_sources
) VALUES (
    'niche-tech-ai',
    'Open Source & Local AI',
    'open-source-local-ai',
    'Curated releases, benchmarks, and practical guides on local LLMs, Rust tooling, and zero-cost indie software.',
    '["local llm","open weights","rust","gpui","sqlite","self-hosted"]',
    'en',
    'sharp, builder-focused, zero-hype analysis',
    '["#OpenSource","#LocalAI","#BuildInPublic"]',
    5,
    'Sources:',
    1
);

INSERT OR IGNORE INTO niche_branding (niche_id, post_mode, brand_text) VALUES
('niche-tech-ai', 'branded_card', 'SYNDICATE // AI DESK');

INSERT OR IGNORE INTO ingestion_sources (
    niche_id, source_type, name, feed_url, query_params, poll_interval_minutes, is_active
) VALUES (
    'niche-tech-ai',
    'google_news',
    'Google News — Open Source AI (EN)',
    'https://news.google.com/rss/search?q=%22open+source+AI%22+OR+%22local+LLM%22+when:2d&hl=en-US&gl=US&ceid=US:en',
    '{"q":"\"open source AI\" OR \"local LLM\"","when":"2d","hl":"en-US","gl":"US","ceid":"US:en"}',
    60,
    1
);
