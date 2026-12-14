INSERT OR IGNORE INTO global_settings (setting_key, setting_value, data_type, description) VALUES
('ai.bengali_english_bridge', 'true', 'boolean',
 'Rewrite Bengali sources for Bengali niches via an English factual bridge (bn -> en -> bn); costs one extra AI call per article');

INSERT OR IGNORE INTO app_migrations(version) VALUES ('0007_language_bridge');
