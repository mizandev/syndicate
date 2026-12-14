-- Token-set similarity is generous: Echosphere tuned 82/100 to avoid merging
-- unrelated stories. Only raise the original seed; keep a user-chosen value.
UPDATE global_settings
SET setting_value = '0.82', updated_at = datetime('now')
WHERE setting_key = 'dedupe.fuzzy_threshold' AND setting_value = '0.72';

INSERT OR IGNORE INTO global_settings (setting_key, setting_value, data_type, description) VALUES
('dedupe.window_hours', '72', 'integer', 'How far back new titles are compared for cross-outlet duplicates');

CREATE INDEX IF NOT EXISTS idx_canonical_items_root_recent
    ON canonical_items(parent_id, created_at DESC);

INSERT OR IGNORE INTO app_migrations(version) VALUES ('0006_fuzzy_dedupe');
