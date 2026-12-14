-- How many reporting outlets the live Facebook post currently lists, so a later
-- duplicate from another outlet can be added to the post (Echosphere's updator.py).
ALTER TABLE delivery_logs ADD COLUMN sources_sent INTEGER NOT NULL DEFAULT 1;

INSERT OR IGNORE INTO global_settings (setting_key, setting_value, data_type, description) VALUES
('facebook.update_live_post_on_duplicate', 'true', 'boolean',
 'When another outlet reports an already-published story, add it to the live post''s sources');

INSERT OR IGNORE INTO app_migrations(version) VALUES ('0008_live_source_sync');
