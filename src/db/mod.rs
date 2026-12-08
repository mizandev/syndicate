//! Local zero-cost SQLite storage layer powered by bundled `rusqlite`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};
use rusqlite::{Connection, params};

use crate::domain::{
    CanonicalArticle, DraftStatus, FacebookPage, IngestionSource, Niche, NicheDraft,
    NicheSearchTerm, OverviewMetrics, PostMode,
};

const INIT_SQL: &str = include_str!("../../migrations/0001_init.sql");
const SEARCH_TERMS_SQL: &str = include_str!("../../migrations/0002_niche_search_terms.sql");
const DEFAULT_TERM_SQL: &str = include_str!("../../migrations/0003_bd_job_syndicate_default.sql");

/// Thread-safe handle to Syndicate's local SQLite database.
pub struct Database {
    conn: Mutex<Connection>,
    db_path: Option<PathBuf>,
}

impl Database {
    /// Opens (or creates) the SQLite database at `path` and applies initial migrations.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path_ref = path.as_ref();
        if let Some(parent) = path_ref.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("failed to create db dir: {}", parent.display()))?;
        }
        let conn = Connection::open(path_ref)
            .with_context(|| format!("failed to open sqlite db: {}", path_ref.display()))?;
        conn.execute_batch(INIT_SQL)
            .context("failed to initialize sqlite schema")?;
        Self::apply_migrations(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            db_path: Some(path_ref.to_path_buf()),
        })
    }

    /// Opens an isolated in-memory SQLite database (ideal for unit tests).
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().context("failed to open in-memory sqlite")?;
        conn.execute_batch(INIT_SQL)
            .context("failed to initialize in-memory sqlite schema")?;
        Self::apply_migrations(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            db_path: None,
        })
    }

    fn apply_migrations(conn: &Connection) -> Result<()> {
        let has_country: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('niches') WHERE name='target_country')",
            [],
            |row| row.get(0),
        )?;
        if !has_country {
            conn.execute(
                "ALTER TABLE niches ADD COLUMN target_country TEXT NOT NULL DEFAULT 'BD'",
                [],
            )?;
        }
        conn.execute_batch(SEARCH_TERMS_SQL)
            .context("failed to apply niche search-term migration")?;

        // One-time normalization: no seeded/demo terms; only BD Job Syndicate initially.
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_migrations (
                version TEXT PRIMARY KEY,
                applied_at TEXT NOT NULL DEFAULT (datetime('now'))
            );",
        )?;
        let default_term_migration_applied: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM app_migrations WHERE version='0003_bd_job_syndicate_default')",
            [],
            |row| row.get(0),
        )?;
        if !default_term_migration_applied {
            conn.execute_batch("BEGIN IMMEDIATE;")?;
            match conn.execute_batch(DEFAULT_TERM_SQL) {
                Ok(()) => conn.execute_batch("COMMIT;")?,
                Err(error) => {
                    let _ = conn.execute_batch("ROLLBACK;");
                    return Err(error.into());
                }
            }
        }
        Ok(())
    }

    pub fn db_path(&self) -> Option<&Path> {
        self.db_path.as_deref()
    }

    /// Reads a setting string from `global_settings`.
    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt =
            conn.prepare("SELECT setting_value FROM global_settings WHERE setting_key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    /// Updates or inserts a setting value in `global_settings`.
    pub fn set_setting(&self, key: &str, value: &str, data_type: &str) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO global_settings (setting_key, setting_value, data_type, updated_at)
             VALUES (?1, ?2, ?3, datetime('now'))
             ON CONFLICT(setting_key) DO UPDATE SET
                setting_value = excluded.setting_value,
                data_type = excluded.data_type,
                updated_at = datetime('now')",
            params![key, value, data_type],
        )?;
        Ok(())
    }

    /// Aggregates overview KPI counts for the desktop dashboard.
    pub fn overview_metrics(&self) -> Result<OverviewMetrics> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let count = |sql: &str| -> Result<usize> {
            let val: i64 = conn.query_row(sql, [], |r| r.get(0))?;
            Ok(val.max(0) as usize)
        };

        Ok(OverviewMetrics {
            active_niches: count("SELECT COUNT(*) FROM niches WHERE is_active = 1")?,
            active_sources: count(
                "SELECT (SELECT COUNT(*) FROM ingestion_sources WHERE is_active = 1 AND source_type != 'google_news') + (SELECT COUNT(*) FROM niche_search_terms WHERE is_active = 1)",
            )?,
            canonical_items: count("SELECT COUNT(*) FROM canonical_items")?,
            drafts_pending_review: count(
                "SELECT COUNT(*) FROM niche_drafts WHERE status IN ('new', 'drafted')",
            )?,
            drafts_approved: count("SELECT COUNT(*) FROM niche_drafts WHERE status = 'approved'")?,
            drafts_published: count(
                "SELECT COUNT(*) FROM niche_drafts WHERE status = 'published'",
            )?,
            connected_pages: count("SELECT COUNT(*) FROM facebook_pages WHERE is_active = 1")?,
            active_ai_keys: count(
                "SELECT COUNT(*) FROM system_secrets WHERE is_active = 1 AND provider != 'facebook_app'",
            )?,
        })
    }

    /// Lists configured niches ordered by name.
    pub fn list_niches(&self) -> Result<Vec<Niche>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, name, slug, description, topic_keywords, target_language, tone_style,
                    default_hashtags, max_hashtags, source_attribution_label,
                    first_comment_sources, is_active, target_country
             FROM niches
             ORDER BY name ASC",
        )?;

        let rows = stmt.query_map([], |row| {
            let keywords_json: String = row.get(4)?;
            let hashtags_json: String = row.get(7)?;
            Ok(Niche {
                id: row.get(0)?,
                name: row.get(1)?,
                slug: row.get(2)?,
                description: row.get(3)?,
                topic_keywords: serde_json::from_str(&keywords_json).unwrap_or_default(),
                target_language: row.get(5)?,
                tone_style: row.get(6)?,
                default_hashtags: serde_json::from_str(&hashtags_json).unwrap_or_default(),
                max_hashtags: row.get::<_, i64>(8)?.max(0) as usize,
                source_attribution_label: row.get(9)?,
                first_comment_sources: row.get::<_, i64>(10)? == 1,
                is_active: row.get::<_, i64>(11)? == 1,
                target_country: row.get(12)?,
            })
        })?;

        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Inserts or updates a niche using its stable ID. JSON fields are serialized here so
    /// callers never need to construct SQL or know the storage representation.
    pub fn save_niche(&self, niche: &Niche) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO niches (id, name, slug, description, topic_keywords, target_language,
                tone_style, default_hashtags, max_hashtags, source_attribution_label,
                first_comment_sources, is_active, target_country, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, datetime('now'))
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, slug=excluded.slug,
                description=excluded.description, topic_keywords=excluded.topic_keywords,
                target_language=excluded.target_language, tone_style=excluded.tone_style,
                default_hashtags=excluded.default_hashtags, max_hashtags=excluded.max_hashtags,
                source_attribution_label=excluded.source_attribution_label,
                first_comment_sources=excluded.first_comment_sources,
                is_active=excluded.is_active, target_country=excluded.target_country, updated_at=datetime('now')",
            params![
                niche.id, niche.name, niche.slug, niche.description,
                serde_json::to_string(&niche.topic_keywords)?, niche.target_language, niche.tone_style,
                serde_json::to_string(&niche.default_hashtags)?, niche.max_hashtags as i64,
                niche.source_attribution_label, niche.first_comment_sources as i64, niche.is_active as i64,
                niche.target_country.trim().to_uppercase()
            ],
        )?;
        Ok(())
    }

    /// Deletes a niche and its dependent configuration through foreign-key cascades.
    pub fn delete_niche(&self, niche_id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute("DELETE FROM niches WHERE id=?1", params![niche_id])? > 0)
    }

    /// Lists first-class Google News search terms for one niche.
    pub fn list_search_terms(&self, niche_id: &str) -> Result<Vec<NicheSearchTerm>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, niche_id, term, is_active, poll_interval_minutes, created_at, updated_at
             FROM niche_search_terms WHERE niche_id=?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![niche_id], |row| {
            Ok(NicheSearchTerm {
                id: row.get(0)?,
                niche_id: row.get(1)?,
                term: row.get(2)?,
                is_active: row.get::<_, i64>(3)? == 1,
                poll_interval_minutes: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Creates or updates one search term. Duplicate terms within a niche are rejected by SQLite.
    pub fn save_search_term(&self, term: &NicheSearchTerm) -> Result<i64> {
        let cleaned = term.term.trim();
        anyhow::ensure!(!cleaned.is_empty(), "search term cannot be empty");
        anyhow::ensure!(
            term.poll_interval_minutes >= 5,
            "poll interval must be at least 5 minutes"
        );
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        if term.id > 0 {
            let changed = conn.execute(
                "UPDATE niche_search_terms SET niche_id=?1, term=?2, is_active=?3,
                 poll_interval_minutes=?4, updated_at=datetime('now') WHERE id=?5",
                params![
                    term.niche_id,
                    cleaned,
                    term.is_active as i64,
                    term.poll_interval_minutes,
                    term.id
                ],
            )?;
            anyhow::ensure!(changed > 0, "search term not found");
            Ok(term.id)
        } else {
            conn.execute(
                "INSERT INTO niche_search_terms (niche_id, term, is_active, poll_interval_minutes)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    term.niche_id,
                    cleaned,
                    term.is_active as i64,
                    term.poll_interval_minutes
                ],
            )?;
            Ok(conn.last_insert_rowid())
        }
    }

    /// Enables or disables a search term without deleting its history/configuration.
    pub fn set_search_term_active(&self, term_id: i64, active: bool) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute(
            "UPDATE niche_search_terms SET is_active=?1, updated_at=datetime('now') WHERE id=?2",
            params![active as i64, term_id],
        )? > 0)
    }

    pub fn delete_search_term(&self, term_id: i64) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute(
            "DELETE FROM niche_search_terms WHERE id=?1",
            params![term_id],
        )? > 0)
    }

    /// Creates or updates an ingestion source. Returns its SQLite row ID.
    pub fn save_source(&self, source: &IngestionSource) -> Result<i64> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        if source.id > 0 {
            conn.execute(
                "UPDATE ingestion_sources SET niche_id=?1, source_type=?2, name=?3, feed_url=?4,
                    poll_interval_minutes=?5, is_active=?6, last_error=?7 WHERE id=?8",
                params![
                    source.niche_id,
                    source.source_type,
                    source.name,
                    source.feed_url,
                    source.poll_interval_minutes,
                    source.is_active as i64,
                    source.last_error,
                    source.id
                ],
            )?;
            Ok(source.id)
        } else {
            conn.execute(
                "INSERT INTO ingestion_sources (niche_id, source_type, name, feed_url,
                    poll_interval_minutes, is_active, last_error) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![source.niche_id, source.source_type, source.name, source.feed_url,
                    source.poll_interval_minutes, source.is_active as i64, source.last_error],
            )?;
            Ok(conn.last_insert_rowid())
        }
    }

    /// Deletes an ingestion source by ID.
    pub fn delete_source(&self, source_id: i64) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute(
            "DELETE FROM ingestion_sources WHERE id=?1",
            params![source_id],
        )? > 0)
    }

    /// Updates editable draft copy before approval/publishing.
    pub fn update_draft_content(&self, draft_id: i64, headline: &str, body: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute(
            "UPDATE niche_drafts SET headline=?1, body=?2, updated_at=datetime('now')
             WHERE id=?3 AND status IN ('new', 'drafted', 'rejected')",
            params![headline, body, draft_id],
        )? > 0)
    }

    /// Lists ingestion feeds across all niches.
    pub fn list_sources(&self) -> Result<Vec<IngestionSource>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, niche_id, source_type, name, feed_url, poll_interval_minutes,
                    is_active, last_polled_at, last_error
             FROM ingestion_sources
             ORDER BY id DESC",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(IngestionSource {
                id: row.get(0)?,
                niche_id: row.get(1)?,
                source_type: row.get(2)?,
                name: row.get(3)?,
                feed_url: row.get(4)?,
                poll_interval_minutes: row.get(5)?,
                is_active: row.get::<_, i64>(6)? == 1,
                last_polled_at: row.get(7)?,
                last_error: row.get(8)?,
            })
        })?;

        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Lists drafts filtered optionally by status (or all when `status_filter` is `None`).

    /// Persists a discovered article once per canonical URL. Returns true only for a new row.
    pub fn save_canonical_item(
        &self,
        url_origin: &str,
        url_hash: &str,
        source_name: &str,
        title_raw: &str,
        title_clean: &str,
        full_content: Option<&str>,
        published_at: Option<&str>,
        url_img_lead: Option<&str>,
        fetch_tier: Option<&str>,
        status: &str,
    ) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let changed = conn.execute(
            "INSERT OR IGNORE INTO canonical_items
             (url_origin, url_hash, source_name, title_raw, title_clean, full_content,
              published_at, url_img_lead, fetch_tier, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                url_origin,
                url_hash,
                source_name,
                title_raw,
                title_clean,
                full_content,
                published_at,
                url_img_lead,
                fetch_tier,
                status
            ],
        )?;
        Ok(changed == 1)
    }

    /// Lists recently discovered canonical articles for the desktop review workflow.
    pub fn list_canonical_articles(&self, limit: usize) -> Result<Vec<CanonicalArticle>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, url_origin, source_name, title_clean, full_content, published_at,
                    url_img_lead, fetch_tier, status, created_at
             FROM canonical_items ORDER BY created_at DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit.min(i64::MAX as usize) as i64], |row| {
            let content: Option<String> = row.get(4)?;
            let full_content = content
                .map(|value| {
                    if (value.contains('<') && value.contains('>')) || value.contains("&lt;") {
                        crate::parser::rss::summary_to_plain_text(&value)
                    } else {
                        value
                    }
                })
                .filter(|value| !value.trim().is_empty());
            Ok(CanonicalArticle {
                id: row.get(0)?,
                url: row.get(1)?,
                source_name: row.get(2)?,
                title: row.get(3)?,
                content_preview: full_content
                    .as_deref()
                    .map(crate::parser::rss::summary_to_plain_text)
                    .filter(|value| !value.is_empty())
                    .map(|value| value.chars().take(360).collect()),
                full_content,
                published_at: row.get(5)?,
                image_url: row.get(6)?,
                fetch_tier: row.get(7)?,
                status: row.get(8)?,
                created_at: row.get(9)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn list_drafts(
        &self,
        status_filter: Option<DraftStatus>,
        limit: usize,
    ) -> Result<Vec<NicheDraft>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let sql = if status_filter.is_some() {
            "SELECT d.id, d.canonical_item_id, d.niche_id, COALESCE(n.name, d.niche_id),
                    d.facebook_page_id, d.headline, d.body, d.social_hook,
                    d.engagement_question, d.hashtags, d.post_mode, d.image_paths,
                    d.rendered_card_path, COALESCE(c.source_name, 'Source'),
                    COALESCE(c.url_origin, ''), d.status, d.created_at
             FROM niche_drafts d
             LEFT JOIN niches n ON d.niche_id = n.id
             LEFT JOIN canonical_items c ON d.canonical_item_id = c.id
             WHERE d.status = ?1
             ORDER BY d.created_at DESC
             LIMIT ?2"
        } else {
            "SELECT d.id, d.canonical_item_id, d.niche_id, COALESCE(n.name, d.niche_id),
                    d.facebook_page_id, d.headline, d.body, d.social_hook,
                    d.engagement_question, d.hashtags, d.post_mode, d.image_paths,
                    d.rendered_card_path, COALESCE(c.source_name, 'Source'),
                    COALESCE(c.url_origin, ''), d.status, d.created_at
             FROM niche_drafts d
             LEFT JOIN niches n ON d.niche_id = n.id
             LEFT JOIN canonical_items c ON d.canonical_item_id = c.id
             ORDER BY d.created_at DESC
             LIMIT ?1"
        };

        let mut stmt = conn.prepare(sql)?;
        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<NicheDraft> {
            let hashtags_json: String = row.get(9)?;
            let post_mode_raw: String = row.get(10)?;
            let images_json: String = row.get(11)?;
            let status_raw: String = row.get(15)?;
            Ok(NicheDraft {
                id: row.get(0)?,
                canonical_item_id: row.get(1)?,
                niche_id: row.get(2)?,
                niche_name: row.get(3)?,
                facebook_page_id: row.get(4)?,
                headline: row.get(5)?,
                body: row.get(6)?,
                social_hook: row.get(7)?,
                engagement_question: row.get(8)?,
                hashtags: serde_json::from_str(&hashtags_json).unwrap_or_default(),
                post_mode: PostMode::from_str_lossy(&post_mode_raw),
                image_paths: serde_json::from_str(&images_json).unwrap_or_default(),
                rendered_card_path: row.get(12)?,
                source_name: row.get(13)?,
                source_url: row.get(14)?,
                status: DraftStatus::from_str_lossy(&status_raw),
                created_at: row.get(16)?,
            })
        };

        let rows = if let Some(status) = status_filter {
            stmt.query_map(params![status.as_str(), limit as i64], map_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            stmt.query_map(params![limit as i64], map_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };

        Ok(rows)
    }

    /// Updates a draft's workflow status (e.g. Approved / Rejected).
    pub fn update_draft_status(
        &self,
        draft_id: i64,
        status: DraftStatus,
        rejection_reason: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE niche_drafts
             SET status = ?1, rejection_reason = ?2, updated_at = datetime('now')
             WHERE id = ?3",
            params![status.as_str(), rejection_reason, draft_id],
        )?;
        Ok(())
    }

    /// Lists connected Facebook Pages (without exposing raw token envelopes).
    pub fn list_facebook_pages(&self) -> Result<Vec<FacebookPage>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, niche_id, page_id, page_name, graph_api_version, token_type,
                    token_expires_at, validation_status, is_active
             FROM facebook_pages
             ORDER BY page_name ASC",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(FacebookPage {
                id: row.get(0)?,
                niche_id: row.get(1)?,
                page_id: row.get(2)?,
                page_name: row.get(3)?,
                graph_api_version: row.get(4)?,
                token_type: row.get(5)?,
                token_expires_at: row.get(6)?,
                validation_status: row.get(7)?,
                is_active: row.get::<_, i64>(8)? == 1,
            })
        })?;

        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initializes_schema_and_seeds() {
        let db = Database::open_in_memory().expect("open memory db");
        let metrics = db.overview_metrics().expect("metrics");
        assert_eq!(metrics.active_niches, 1);
        assert_eq!(metrics.active_sources, 1);
        let niches = db.list_niches().expect("niches");
        assert_eq!(niches[0].slug, "bd-job-syndicate");
        assert_eq!(niches[0].target_country, "BD");
        let terms = db
            .list_search_terms(&niches[0].id)
            .expect("default search term");
        assert_eq!(terms.len(), 1);
        assert_eq!(terms[0].term, "BD Job Syndicate");

        // Removing the default must remain respected on later app launches.
        db.delete_search_term(terms[0].id)
            .expect("remove default term");
        {
            let conn = db.conn.lock().expect("sqlite mutex poisoned");
            Database::apply_migrations(&conn).expect("reapply migrations");
        }
        assert!(
            db.list_search_terms(&niches[0].id)
                .expect("terms after migration")
                .is_empty(),
            "startup migrations must not recreate a removed search term"
        );
    }

    #[test]
    fn canonical_items_are_deduplicated_by_url_hash() {
        let db = Database::open_in_memory().expect("open memory db");
        let args = (
            "https://example.com/story",
            "stable-sha256-hash",
            "Example News",
            "A story",
            "A story",
        );
        assert!(
            db.save_canonical_item(
                args.0,
                args.1,
                args.2,
                args.3,
                args.4,
                Some("Article body"),
                None,
                None,
                Some("direct_desktop"),
                "enriched",
            )
            .unwrap()
        );
        assert!(
            !db.save_canonical_item(
                args.0,
                args.1,
                args.2,
                args.3,
                args.4,
                Some("Article body"),
                None,
                None,
                Some("direct_desktop"),
                "enriched",
            )
            .unwrap()
        );
        let listed = db.list_canonical_articles(10).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].title, "A story");
        assert_eq!(listed[0].content_preview.as_deref(), Some("Article body"));
    }

    #[test]
    fn saves_niches_sources_and_editable_drafts() {
        let db = Database::open_in_memory().expect("open memory db");
        let mut niche = db.list_niches().unwrap().remove(0);
        niche.description = Some("Updated description".into());
        niche.topic_keywords.push("rust".into());
        db.save_niche(&niche).unwrap();
        assert_eq!(
            db.list_niches().unwrap()[0].description.as_deref(),
            Some("Updated description")
        );

        let source = IngestionSource {
            id: 0,
            niche_id: Some(niche.id.clone()),
            source_type: "rss_feed".into(),
            name: "Example feed".into(),
            feed_url: Some("https://example.com/feed.xml".into()),
            poll_interval_minutes: 30,
            is_active: true,
            last_polled_at: None,
            last_error: None,
        };
        let source_id = db.save_source(&source).unwrap();
        assert!(db.list_sources().unwrap().iter().any(|s| s.id == source_id));
        assert!(db.delete_source(source_id).unwrap());
        assert!(!db.delete_source(source_id).unwrap());

        let term = NicheSearchTerm {
            id: 0,
            niche_id: niche.id.clone(),
            term: "GPUI updates".into(),
            is_active: true,
            poll_interval_minutes: 30,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let term_id = db.save_search_term(&term).unwrap();
        let saved_term = db
            .list_search_terms(&niche.id)
            .unwrap()
            .into_iter()
            .find(|item| item.id == term_id)
            .unwrap();
        assert_eq!(saved_term.term, "GPUI updates");
        assert!(db.set_search_term_active(term_id, false).unwrap());
        let paused_term = db
            .list_search_terms(&niche.id)
            .unwrap()
            .into_iter()
            .find(|item| item.id == term_id)
            .unwrap();
        assert!(!paused_term.is_active);
        assert!(db.delete_search_term(term_id).unwrap());
        assert!(!db.delete_search_term(term_id).unwrap());

        let invalid = NicheSearchTerm {
            id: 0,
            niche_id: niche.id.clone(),
            term: "   ".into(),
            is_active: true,
            poll_interval_minutes: 30,
            created_at: String::new(),
            updated_at: String::new(),
        };
        assert!(db.save_search_term(&invalid).is_err());
    }
}
