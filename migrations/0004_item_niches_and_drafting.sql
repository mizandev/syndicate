-- Which niche(s) discovered each canonical article. A URL can surface under several
-- niches' search terms, so this is a link table rather than a column.
CREATE TABLE IF NOT EXISTS canonical_item_niches (
    canonical_item_id INTEGER NOT NULL REFERENCES canonical_items(id) ON DELETE CASCADE,
    niche_id          TEXT NOT NULL REFERENCES niches(id) ON DELETE CASCADE,
    discovered_via    TEXT,
    created_at        TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (canonical_item_id, niche_id)
);
CREATE INDEX IF NOT EXISTS idx_canonical_item_niches_niche
    ON canonical_item_niches(niche_id, canonical_item_id);

-- Articles saved before this migration have no niche link. When the workspace has a
-- single niche, they can only have come from it.
INSERT OR IGNORE INTO canonical_item_niches (canonical_item_id, niche_id, discovered_via)
SELECT c.id, n.id, 'backfill'
FROM canonical_items c, niches n
WHERE (SELECT COUNT(*) FROM niches) = 1;

-- UNIQUE(niche_id, task) never matches NULL niche_ids, so the global seed rows in
-- 0001_init.sql were re-inserted on every launch. Keep the oldest row per task and
-- enforce uniqueness for global defaults from now on.
DELETE FROM llm_task_settings
WHERE niche_id IS NULL
  AND id NOT IN (
      SELECT MIN(id) FROM llm_task_settings WHERE niche_id IS NULL GROUP BY task
  );
CREATE UNIQUE INDEX IF NOT EXISTS idx_llm_task_settings_global_task
    ON llm_task_settings(task) WHERE niche_id IS NULL;

INSERT OR IGNORE INTO global_settings (setting_key, setting_value, data_type, description) VALUES
('ai.drafts_per_niche_per_run', '10', 'integer', 'Maximum new AI drafts generated per niche in one run');

INSERT OR IGNORE INTO app_migrations(version)
VALUES ('0004_item_niches_and_drafting');
