-- First-class Google News search streams. Search terms are not RSS URLs.
CREATE TABLE IF NOT EXISTS niche_search_terms (
 id INTEGER PRIMARY KEY AUTOINCREMENT,
 niche_id TEXT NOT NULL REFERENCES niches(id) ON DELETE CASCADE,
 term TEXT NOT NULL CHECK (length(trim(term)) > 0),
 is_active INTEGER NOT NULL DEFAULT 1,
 poll_interval_minutes INTEGER NOT NULL DEFAULT 30 CHECK (poll_interval_minutes >= 5),
 created_at TEXT NOT NULL DEFAULT (datetime('now')),
 updated_at TEXT NOT NULL DEFAULT (datetime('now')),
 UNIQUE(niche_id, term COLLATE NOCASE)
);
CREATE INDEX IF NOT EXISTS idx_niche_search_terms_niche ON niche_search_terms(niche_id, is_active, id);

-- Convert existing niche topic keywords into manageable Google News streams once.
INSERT OR IGNORE INTO niche_search_terms (niche_id, term, is_active, poll_interval_minutes)
SELECT n.id, trim(j.value), n.is_active, 30
FROM niches n, json_each(n.topic_keywords) j
WHERE trim(CAST(j.value AS TEXT)) <> '';

-- Re-home legacy Google News source rows as search-term records. From this
-- migration onward, Google News is generated from niche terms rather than
-- stored as a manually maintained feed URL.
INSERT OR IGNORE INTO niche_search_terms (niche_id, term, is_active, poll_interval_minutes)
SELECT niche_id, trim(json_extract(query_params, '$.q')), is_active, poll_interval_minutes
FROM ingestion_sources
WHERE source_type='google_news' AND niche_id IS NOT NULL
  AND json_valid(query_params) AND length(trim(json_extract(query_params, '$.q'))) > 0;
DELETE FROM ingestion_sources WHERE source_type='google_news' AND niche_id IS NOT NULL;
