-- Articles the user removed from the library. The row stays so the same link is not
-- saved again by the next search.
ALTER TABLE canonical_items ADD COLUMN removed_at TEXT;

-- News sites the user does not want stories from. niche_id NULL blocks the site for
-- every niche. A site is matched by its web address (domain, and any subdomain) or,
-- when the address is unknown (Google News links), by the outlet name.
CREATE TABLE IF NOT EXISTS blocked_sources (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    niche_id    TEXT REFERENCES niches(id) ON DELETE CASCADE,
    domain      TEXT,
    source_name TEXT,
    created_at  TEXT NOT NULL DEFAULT (datetime('now')),
    CHECK (domain IS NOT NULL OR source_name IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS idx_blocked_sources_niche ON blocked_sources(niche_id);

INSERT OR IGNORE INTO app_migrations(version) VALUES ('0012_article_removal_and_blocked_sources');
