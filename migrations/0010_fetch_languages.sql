-- Niches can search Google News in several languages. An empty list means
-- "search in the niche's posting language" (target_language).
ALTER TABLE niches ADD COLUMN fetch_languages TEXT NOT NULL DEFAULT '[]';

INSERT OR IGNORE INTO app_migrations(version) VALUES ('0010_fetch_languages');
