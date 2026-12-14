INSERT OR IGNORE INTO global_settings (setting_key, setting_value, data_type, description) VALUES
('scheduler.auto_draft', 'true', 'boolean', 'Generate AI drafts automatically after each scheduled ingestion'),
('scheduler.posting_hours', '08-23', 'string', 'Local hours when approved drafts may be auto-published (start-end, 24h)'),
('scheduler.min_minutes_between_posts', '30', 'integer', 'Minimum minutes between automatic Facebook posts'),
('scheduler.max_posts_per_day', '12', 'integer', 'Maximum automatic Facebook posts per local day'),
('scheduler.last_run_summary', '', 'string', 'What the last automatic run did');

INSERT OR IGNORE INTO app_migrations(version) VALUES ('0009_scheduler');
