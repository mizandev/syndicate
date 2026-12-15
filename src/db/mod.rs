//! Local zero-cost SQLite storage layer powered by bundled `rusqlite`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};

use crate::domain::{
    AiKeySummary, AiSecretRecord, ApiUsageRecord, BlockedSource, CanonicalArticle, DraftCandidate,
    DraftStatus, FacebookPage, IngestionSource, LiveSourceSync, LlmProvider, LlmTaskSettings,
    NewDraft, Niche, NicheBranding, NicheDraft, NicheSearchTerm, OverviewMetrics, PostMode,
    SourceRef, site_domain,
};

const INIT_SQL: &str = include_str!("../../migrations/0001_init.sql");
const SEARCH_TERMS_SQL: &str = include_str!("../../migrations/0002_niche_search_terms.sql");
const DEFAULT_TERM_SQL: &str = include_str!("../../migrations/0003_bd_job_syndicate_default.sql");
const ITEM_NICHES_SQL: &str = include_str!("../../migrations/0004_item_niches_and_drafting.sql");
const CLOUD_FIRST_SQL: &str = include_str!("../../migrations/0005_cloud_first_provider_chain.sql");
const FUZZY_DEDUPE_SQL: &str = include_str!("../../migrations/0006_fuzzy_dedupe.sql");

/// Versioned one-time migrations, applied in order inside a transaction each.
const VERSIONED_MIGRATIONS: &[(&str, &str)] = &[
    ("0004_item_niches_and_drafting", ITEM_NICHES_SQL),
    ("0005_cloud_first_provider_chain", CLOUD_FIRST_SQL),
    ("0006_fuzzy_dedupe", FUZZY_DEDUPE_SQL),
    (
        "0007_language_bridge",
        include_str!("../../migrations/0007_language_bridge.sql"),
    ),
    (
        "0008_live_source_sync",
        include_str!("../../migrations/0008_live_source_sync.sql"),
    ),
    (
        "0009_scheduler",
        include_str!("../../migrations/0009_scheduler.sql"),
    ),
    (
        "0010_fetch_languages",
        include_str!("../../migrations/0010_fetch_languages.sql"),
    ),
    (
        "0011_multilingual_search",
        include_str!("../../migrations/0011_multilingual_search.sql"),
    ),
    (
        "0012_article_removal_and_blocked_sources",
        include_str!("../../migrations/0012_article_removal_and_blocked_sources.sql"),
    ),
];

/// Thread-safe handle to Syndicate's local SQLite database.
pub struct Database {
    conn: Mutex<Connection>,
    db_path: Option<PathBuf>,
}

/// SHA-256 of an article URL, as stored in `canonical_items.url_hash`.
pub fn url_hash(url: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(url.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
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
            Self::run_in_transaction(conn, DEFAULT_TERM_SQL)?;
        }
        for (version, sql) in VERSIONED_MIGRATIONS {
            if !Self::migration_applied(conn, version)? {
                Self::run_in_transaction(conn, sql)
                    .with_context(|| format!("failed to apply migration {version}"))?;
            }
        }
        Ok(())
    }

    fn migration_applied(conn: &Connection, version: &str) -> Result<bool> {
        Ok(conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM app_migrations WHERE version=?1)",
            params![version],
            |row| row.get(0),
        )?)
    }

    fn run_in_transaction(conn: &Connection, sql: &str) -> Result<()> {
        conn.execute_batch("BEGIN IMMEDIATE;")?;
        match conn.execute_batch(sql) {
            Ok(()) => {
                conn.execute_batch("COMMIT;")?;
                Ok(())
            }
            Err(error) => {
                let _ = conn.execute_batch("ROLLBACK;");
                Err(error.into())
            }
        }
    }

    /// Direct connection access for tests that need to set up unusual states.
    #[cfg(test)]
    pub(crate) fn conn_for_tests(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().expect("sqlite mutex poisoned")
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
            drafts_failed: count("SELECT COUNT(*) FROM niche_drafts WHERE status = 'dead_letter'")?,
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
                    first_comment_sources, is_active, target_country, fetch_languages,
                    search_other_languages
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
                fetch_languages: serde_json::from_str(&row.get::<_, String>(13)?)
                    .unwrap_or_default(),
                search_other_languages: row.get::<_, i64>(14)? == 1,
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
                first_comment_sources, is_active, target_country, fetch_languages,
                search_other_languages, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                datetime('now'))
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, slug=excluded.slug,
                description=excluded.description, topic_keywords=excluded.topic_keywords,
                target_language=excluded.target_language, tone_style=excluded.tone_style,
                default_hashtags=excluded.default_hashtags, max_hashtags=excluded.max_hashtags,
                source_attribution_label=excluded.source_attribution_label,
                first_comment_sources=excluded.first_comment_sources,
                is_active=excluded.is_active, target_country=excluded.target_country,
                fetch_languages=excluded.fetch_languages,
                search_other_languages=excluded.search_other_languages,
                updated_at=datetime('now')",
            params![
                niche.id,
                niche.name,
                niche.slug,
                niche.description,
                serde_json::to_string(&niche.topic_keywords)?,
                niche.target_language,
                niche.tone_style,
                serde_json::to_string(&niche.default_hashtags)?,
                niche.max_hashtags as i64,
                niche.source_attribution_label,
                niche.first_comment_sources as i64,
                niche.is_active as i64,
                niche.target_country.trim().to_uppercase(),
                serde_json::to_string(&niche.fetch_languages)?,
                niche.search_other_languages as i64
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
            "SELECT id, niche_id, term, is_active, poll_interval_minutes, created_at, updated_at,
                    language, language_set_by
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
                language: row.get(7)?,
                language_set_by: row.get(8)?,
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
            // An edited term has its language worked out again (unless the user chose it).
            let changed = conn.execute(
                "UPDATE niche_search_terms SET niche_id=?1,
                 language=CASE WHEN term=?2 OR language_set_by='user' THEN language ELSE NULL END,
                 language_set_by=CASE WHEN term=?2 OR language_set_by='user'
                     THEN language_set_by ELSE 'guess' END,
                 term=?2, is_active=?3, poll_interval_minutes=?4, updated_at=datetime('now')
                 WHERE id=?5",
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
                "INSERT INTO niche_search_terms (niche_id, term, is_active, poll_interval_minutes,
                    language, language_set_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    term.niche_id,
                    cleaned,
                    term.is_active as i64,
                    term.poll_interval_minutes,
                    term.language
                        .as_deref()
                        .map(str::trim)
                        .filter(|l| !l.is_empty()),
                    if term.language_set_by.is_empty() {
                        crate::domain::TERM_LANGUAGE_GUESS
                    } else {
                        term.language_set_by.as_str()
                    }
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

    /// Records the language a term is written in. A language the user picked is never
    /// replaced by a guess or the AI. Changing it drops the term's translations, which
    /// were made from the old reading.
    pub fn set_search_term_language(
        &self,
        term_id: i64,
        language: &str,
        set_by: &str,
    ) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let current: Option<(Option<String>, String)> = conn
            .query_row(
                "SELECT language, language_set_by FROM niche_search_terms WHERE id=?1",
                params![term_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((old, old_by)) = current else {
            return Ok(false);
        };
        if old_by == crate::domain::TERM_LANGUAGE_USER
            && set_by != crate::domain::TERM_LANGUAGE_USER
        {
            return Ok(false);
        }
        let changed = old.as_deref() != Some(language);
        conn.execute(
            "UPDATE niche_search_terms SET language=?1, language_set_by=?2,
             updated_at=datetime('now') WHERE id=?3",
            params![language, set_by, term_id],
        )?;
        if changed && old.is_some() {
            conn.execute(
                "DELETE FROM search_term_translations WHERE term_id=?1",
                params![term_id],
            )?;
        }
        Ok(true)
    }

    /// Translations of a term as (language, text), leaving out ones made from an older
    /// wording of the term.
    pub fn search_term_translations(&self, term_id: i64) -> Result<Vec<(String, String)>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT t.language, t.text FROM search_term_translations t
             JOIN niche_search_terms s ON s.id = t.term_id AND s.term = t.source_term
             WHERE t.term_id=?1 ORDER BY t.language",
        )?;
        let rows = stmt.query_map(params![term_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn save_search_term_translation(
        &self,
        term_id: i64,
        language: &str,
        text: &str,
        source_term: &str,
        provider: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO search_term_translations (term_id, language, text, source_term, provider)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(term_id, language) DO UPDATE SET text=excluded.text,
                source_term=excluded.source_term, provider=excluded.provider,
                created_at=datetime('now')",
            params![term_id, language, text.trim(), source_term, provider],
        )?;
        Ok(())
    }

    /// Forgets a niche's term and keyword translations so the next run makes new ones.
    pub fn clear_niche_translations(&self, niche_id: &str) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "DELETE FROM search_term_translations WHERE term_id IN
                (SELECT id FROM niche_search_terms WHERE niche_id=?1)",
            params![niche_id],
        )?;
        conn.execute(
            "DELETE FROM niche_keyword_translations WHERE niche_id=?1",
            params![niche_id],
        )?;
        Ok(())
    }

    /// Topic keywords translated into each language, for the current keyword list only.
    pub fn keyword_translations(
        &self,
        niche_id: &str,
        keywords: &[String],
    ) -> Result<Vec<(String, Vec<String>)>> {
        let source = serde_json::to_string(keywords)?;
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT language, keywords FROM niche_keyword_translations
             WHERE niche_id=?1 AND source_keywords=?2 ORDER BY language",
        )?;
        let rows = stmt.query_map(params![niche_id, source], |row| {
            let json: String = row.get(1)?;
            Ok((
                row.get::<_, String>(0)?,
                serde_json::from_str(&json).unwrap_or_default(),
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn save_keyword_translation(
        &self,
        niche_id: &str,
        language: &str,
        source_keywords: &[String],
        keywords: &[String],
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO niche_keyword_translations (niche_id, language, source_keywords, keywords)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(niche_id, language) DO UPDATE SET source_keywords=excluded.source_keywords,
                keywords=excluded.keywords, created_at=datetime('now')",
            params![
                niche_id,
                language,
                serde_json::to_string(source_keywords)?,
                serde_json::to_string(keywords)?
            ],
        )?;
        Ok(())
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
             WHERE id=?3 AND status IN ('new', 'drafted', 'approved', 'rejected', 'dead_letter')",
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

    /// The saved article with this URL hash: (id, fetch tier, already has full text).
    pub fn canonical_item_by_hash(
        &self,
        url_hash: &str,
    ) -> Result<Option<(i64, Option<String>, bool)>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT id, fetch_tier, status IN ('enriched', 'routed', 'archived')
             FROM canonical_items WHERE url_hash = ?1",
            [url_hash],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn canonical_item_hash(&self, id: i64) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT url_hash FROM canonical_items WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    /// URL and feed date of a saved article.
    pub fn canonical_item_url(&self, id: i64) -> Result<Option<(String, Option<String>)>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.query_row(
            "SELECT url_origin, published_at FROM canonical_items WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(Into::into)
    }

    /// Replaces a saved article's text and details after it was read again. The URL is
    /// updated too unless another saved article already has it.
    #[allow(clippy::too_many_arguments)]
    pub fn update_canonical_content(
        &self,
        id: i64,
        url: &str,
        title: Option<&str>,
        content: Option<&str>,
        published_at: Option<&str>,
        image: Option<&str>,
        source_name: Option<&str>,
        fetch_tier: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE canonical_items SET
                url_origin = CASE WHEN EXISTS (SELECT 1 FROM canonical_items o WHERE o.url_hash = ?9 AND o.id != ?1)
                                  THEN url_origin ELSE ?2 END,
                url_hash = CASE WHEN EXISTS (SELECT 1 FROM canonical_items o WHERE o.url_hash = ?9 AND o.id != ?1)
                                THEN url_hash ELSE ?9 END,
                updated_at = datetime('now'),
                title_clean = COALESCE(?3, title_clean),
                full_content = COALESCE(?4, full_content),
                published_at = COALESCE(?5, published_at),
                url_img_lead = COALESCE(?6, url_img_lead),
                source_name = COALESCE(?7, source_name),
                fetch_tier = ?8,
                status = CASE WHEN status = 'new' AND ?4 IS NOT NULL THEN 'enriched' ELSE status END
             WHERE id = ?1",
            params![id, url, title, content, published_at, image, source_name, fetch_tier, url_hash(url)],
        )?;
        Ok(())
    }

    /// Lists recently discovered canonical articles for the desktop review workflow.
    pub fn list_canonical_articles(&self, limit: usize) -> Result<Vec<CanonicalArticle>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, url_origin, source_name, title_clean, full_content, published_at,
                    url_img_lead, fetch_tier, status, created_at,
                    (SELECT group_concat(niche_id, char(31)) FROM canonical_item_niches l
                     WHERE l.canonical_item_id = canonical_items.id)
             FROM canonical_items WHERE removed_at IS NULL
             ORDER BY created_at DESC, id DESC LIMIT ?1",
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
                niche_ids: row
                    .get::<_, Option<String>>(10)?
                    .map(|ids| ids.split('\u{1f}').map(str::to_string).collect())
                    .unwrap_or_default(),
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Takes an article out of the library and out of drafting. The row is kept so the
    /// next search does not save the same link again.
    pub fn remove_article(&self, id: i64) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute(
            "UPDATE canonical_items SET removed_at = datetime('now'), updated_at = datetime('now')
             WHERE id = ?1 AND removed_at IS NULL",
            [id],
        )? > 0)
    }

    /// Blocked news sites: all of them, newest first.
    pub fn list_blocked_sources(&self) -> Result<Vec<BlockedSource>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, niche_id, domain, source_name FROM blocked_sources ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(BlockedSource {
                id: row.get(0)?,
                niche_id: row.get(1)?,
                domain: row.get(2)?,
                source_name: row.get(3)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Blocks a news site for one niche (or all, with `niche_id` `None`) and takes its
    /// saved stories out: a niche block unlinks them from that niche, and a story no
    /// niche keeps is removed from the library. Returns how many stories were affected.
    pub fn block_source(
        &self,
        niche_id: Option<&str>,
        domain: Option<&str>,
        source_name: Option<&str>,
    ) -> Result<usize> {
        let domain = domain.and_then(site_domain);
        let source_name = source_name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string);
        if domain.is_none() && source_name.is_none() {
            anyhow::bail!("give a web address such as example.com");
        }
        let block = BlockedSource {
            id: 0,
            niche_id: niche_id.map(str::to_string),
            domain: domain.clone(),
            source_name: if domain.is_some() {
                None
            } else {
                source_name.clone()
            },
        };
        let mut conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.transaction()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM blocked_sources
                 WHERE niche_id IS ?1 AND domain IS ?2 AND source_name IS ?3)",
            params![block.niche_id, block.domain, block.source_name],
            |row| row.get(0),
        )?;
        if !exists {
            tx.execute(
                "INSERT INTO blocked_sources (niche_id, domain, source_name) VALUES (?1, ?2, ?3)",
                params![block.niche_id, block.domain, block.source_name],
            )?;
        }
        let items: Vec<(i64, String, String)> = {
            let mut stmt = tx.prepare(
                "SELECT c.id, c.url_origin, COALESCE(c.source_name, '') FROM canonical_items c
                 WHERE c.removed_at IS NULL
                   AND (?1 IS NULL OR EXISTS (SELECT 1 FROM canonical_item_niches l
                        WHERE l.canonical_item_id = c.id AND l.niche_id = ?1))",
            )?;
            stmt.query_map(params![block.niche_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut affected = 0;
        for (id, url, name) in items {
            if !block.matches(&[url.as_str()], &name) {
                continue;
            }
            affected += 1;
            if let Some(niche) = niche_id {
                tx.execute(
                    "DELETE FROM canonical_item_niches WHERE canonical_item_id = ?1 AND niche_id = ?2",
                    params![id, niche],
                )?;
            }
            tx.execute(
                "UPDATE canonical_items SET removed_at = datetime('now')
                 WHERE id = ?1 AND (?2 IS NULL OR NOT EXISTS (
                     SELECT 1 FROM canonical_item_niches l WHERE l.canonical_item_id = ?1))",
                params![id, niche_id],
            )?;
        }
        tx.commit()?;
        Ok(affected)
    }

    /// Unblocks a site. Stories already taken out stay out; new ones come in again.
    pub fn unblock_source(&self, id: i64) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute("DELETE FROM blocked_sources WHERE id = ?1", [id])? > 0)
    }

    /// Lists drafts filtered optionally by status (or all when `status_filter` is `None`).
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
                    COALESCE(c.url_origin, ''), d.status, d.created_at, d.last_error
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
                    COALESCE(c.url_origin, ''), d.status, d.created_at, d.last_error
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
                other_sources: Vec::new(),
                status: DraftStatus::from_str_lossy(&status_raw),
                created_at: row.get(16)?,
                last_error: row.get(17)?,
            })
        };

        let mut rows = if let Some(status) = status_filter {
            stmt.query_map(params![status.as_str(), limit as i64], map_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            stmt.query_map(params![limit as i64], map_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        for draft in &mut rows {
            draft.other_sources = Self::duplicate_sources(&conn, draft.canonical_item_id)?;
        }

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

    /// Records that an article (identified by its URL hash) was discovered by a niche.
    /// Safe to call repeatedly, including for articles that were already saved.
    pub fn link_item_to_niche(&self, url_hash: &str, niche_id: &str, via: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        // A story no niche kept (its site was blocked for the niche that found it) comes
        // back when another niche finds it. One the user removed keeps its links.
        conn.execute(
            "UPDATE canonical_items SET removed_at = NULL
             WHERE url_hash = ?1 AND removed_at IS NOT NULL AND NOT EXISTS (
                 SELECT 1 FROM canonical_item_niches l WHERE l.canonical_item_id = canonical_items.id)",
            params![url_hash],
        )?;
        Ok(conn.execute(
            "INSERT OR IGNORE INTO canonical_item_niches (canonical_item_id, niche_id, discovered_via)
             SELECT id, ?2, ?3 FROM canonical_items WHERE url_hash = ?1",
            params![url_hash, niche_id, via],
        )? > 0)
    }

    /// Lists articles linked to `niche_id` that have usable text and no draft for that
    /// niche yet, oldest first so the queue drains in discovery order.
    pub fn list_draft_candidates(
        &self,
        niche_id: &str,
        limit: usize,
    ) -> Result<Vec<DraftCandidate>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT c.id, l.niche_id, c.url_origin, c.source_name, c.title_clean, c.full_content
             FROM canonical_item_niches l
             JOIN canonical_items c ON c.id = l.canonical_item_id
             WHERE l.niche_id = ?1
               AND c.status IN ('new', 'enriched', 'routed')
               AND c.removed_at IS NULL
               AND length(trim(COALESCE(c.full_content, ''))) > 0
               AND NOT EXISTS (
                   SELECT 1 FROM niche_drafts d
                   WHERE d.canonical_item_id = c.id AND d.niche_id = l.niche_id
               )
             ORDER BY c.created_at ASC, c.id ASC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(
            params![niche_id, limit.min(i64::MAX as usize) as i64],
            |row| {
                let raw: String = row.get(5)?;
                let content = if (raw.contains('<') && raw.contains('>')) || raw.contains("&lt;") {
                    crate::parser::rss::summary_to_plain_text(&raw)
                } else {
                    raw
                };
                Ok(DraftCandidate {
                    canonical_item_id: row.get(0)?,
                    niche_id: row.get(1)?,
                    url: row.get(2)?,
                    source_name: row.get(3)?,
                    title: row.get(4)?,
                    content,
                })
            },
        )?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Loads the provider chain for an LLM task, preferring a niche-specific override
    /// over the global default.
    pub fn llm_task_settings(
        &self,
        niche_id: Option<&str>,
        task: &str,
    ) -> Result<Option<LlmTaskSettings>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT primary_provider, primary_model, fallback_provider, fallback_model,
                    fallback2_provider, fallback2_model, temperature, max_tokens, timeout_seconds
             FROM llm_task_settings
             WHERE task = ?1 AND is_active = 1 AND (niche_id = ?2 OR niche_id IS NULL)
             ORDER BY (niche_id IS NULL) ASC, id ASC
             LIMIT 1",
        )?;
        let mut rows = stmt.query(params![task, niche_id])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let mut chain = Vec::new();
        for (p, m) in [(0, 1), (2, 3), (4, 5)] {
            let provider: Option<String> = row.get(p)?;
            let model: Option<String> = row.get(m)?;
            if let (Some(provider), Some(model)) = (provider, model)
                && !model.trim().is_empty()
            {
                chain.push((
                    LlmProvider::from_str_lossy(&provider),
                    model.trim().to_string(),
                ));
            }
        }
        Ok(Some(LlmTaskSettings {
            task: task.to_string(),
            chain,
            temperature: row.get::<_, f64>(6)? as f32,
            max_tokens: row.get::<_, i64>(7)?.clamp(64, 32_768) as u32,
            timeout_seconds: row.get(8)?,
        }))
    }

    /// Stores a new AI draft for Review Gate and marks its article as routed.
    /// Returns `None` when a draft for this article and niche already exists.
    pub fn insert_draft(&self, draft: &NewDraft) -> Result<Option<i64>> {
        let mut conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.transaction()?;
        let changed = tx.execute(
            "INSERT OR IGNORE INTO niche_drafts
             (canonical_item_id, niche_id, facebook_page_id, headline, body, social_hook,
              engagement_question, hashtags, post_mode, status)
             VALUES (?1, ?2,
                     (SELECT id FROM facebook_pages WHERE niche_id = ?2 AND is_active = 1
                      ORDER BY created_at ASC LIMIT 1),
                     ?3, ?4, ?5, ?6, ?7,
                     COALESCE((SELECT post_mode FROM niche_branding WHERE niche_id = ?2), 'branded_card'),
                     'drafted')",
            params![
                draft.canonical_item_id,
                draft.niche_id,
                draft.headline,
                draft.body,
                draft.social_hook,
                draft.engagement_question,
                serde_json::to_string(&draft.hashtags)?,
            ],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        let id = tx.last_insert_rowid();
        tx.execute(
            "UPDATE canonical_items SET status = 'routed', updated_at = datetime('now')
             WHERE id = ?1 AND status IN ('new', 'enriched')",
            params![draft.canonical_item_id],
        )?;
        tx.commit()?;
        Ok(Some(id))
    }

    /// Appends one LLM call to the `api_usage` telemetry table.
    pub fn record_api_usage(&self, usage: &ApiUsageRecord<'_>) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO api_usage (niche_id, provider, model, operation, status, tokens_out,
                                    latency_ms, error_msg)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                usage.niche_id,
                usage.provider.as_str(),
                usage.model,
                usage.operation,
                usage.status,
                usage.total_tokens as i64,
                usage.latency_ms.min(i64::MAX as u64) as i64,
                usage
                    .error_msg
                    .map(|e| e.chars().take(1000).collect::<String>()),
            ],
        )?;
        Ok(())
    }

    /// Lists active AI provider secrets (still encrypted) for the account pool.
    pub fn list_ai_secrets(&self) -> Result<Vec<AiSecretRecord>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, provider, secret_name, envelope_data, ext_data, usage_count,
                    rate_limit_reset_at
             FROM system_secrets
             WHERE is_active = 1 AND provider != 'facebook_app'
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let provider: String = row.get(1)?;
            Ok(AiSecretRecord {
                id: row.get(0)?,
                provider: LlmProvider::from_str_lossy(&provider),
                secret_name: row.get(2)?,
                envelope_data: row.get(3)?,
                ext_data: row.get(4)?,
                usage_count: row.get::<_, i64>(5)?.max(0) as u64,
                rate_limit_reset_at: row.get(6)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Encrypts and stores an AI provider API key in the vault. Returns its row ID.
    pub fn save_ai_secret(
        &self,
        provider: LlmProvider,
        secret_name: &str,
        api_key: &str,
        master_key: &str,
        ext_data: Option<&serde_json::Value>,
    ) -> Result<i64> {
        anyhow::ensure!(!api_key.trim().is_empty(), "API key cannot be empty");
        let envelope = crate::crypto::encrypt_envelope(api_key.trim(), master_key)?;
        let mut ext = ext_data.cloned().unwrap_or_else(|| serde_json::json!({}));
        ext["masked_id"] = serde_json::Value::String(crate::crypto::mask_credential(api_key));
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO system_secrets (provider, secret_name, envelope_data, ext_data)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                provider.as_str(),
                secret_name.trim(),
                envelope,
                ext.to_string()
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Stores the person's own Meta app (ID in the clear, secret encrypted), replacing any
    /// earlier one. It is only used to extend Facebook tokens.
    pub fn save_facebook_app(
        &self,
        app_id: &str,
        app_secret: &str,
        master_key: &str,
    ) -> Result<()> {
        anyhow::ensure!(
            !app_id.trim().is_empty() && !app_secret.trim().is_empty(),
            "App ID and secret are both needed"
        );
        let envelope = crate::crypto::encrypt_envelope(app_secret.trim(), master_key)?;
        let ext = serde_json::json!({
            "app_id": app_id.trim(),
            "masked_id": crate::crypto::mask_credential(app_secret),
        });
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "DELETE FROM system_secrets WHERE provider = 'facebook_app'",
            [],
        )?;
        conn.execute(
            "INSERT INTO system_secrets (provider, secret_name, envelope_data, ext_data)
             VALUES ('facebook_app', 'meta-app', ?1, ?2)",
            params![envelope, ext.to_string()],
        )?;
        Ok(())
    }

    /// The saved Meta app's ID, without decrypting the secret.
    pub fn facebook_app_id(&self) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let ext: Option<String> = conn
            .query_row(
                "SELECT ext_data FROM system_secrets WHERE provider = 'facebook_app' ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten();
        Ok(ext
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|v| v["app_id"].as_str().map(str::to_string)))
    }

    /// The saved Meta app's ID and decrypted secret.
    pub fn facebook_app(&self, master_key: &str) -> Result<Option<(String, String)>> {
        let row: Option<(String, Option<String>)> = {
            let conn = self.conn.lock().expect("sqlite mutex poisoned");
            conn.query_row(
                "SELECT envelope_data, ext_data FROM system_secrets WHERE provider = 'facebook_app' ORDER BY id DESC LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?
        };
        let Some((envelope, ext)) = row else {
            return Ok(None);
        };
        let app_id = ext
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|v| v["app_id"].as_str().map(str::to_string));
        let Some(app_id) = app_id else {
            return Ok(None);
        };
        Ok(Some((
            app_id,
            crate::crypto::decrypt_envelope(&envelope, master_key)?,
        )))
    }

    /// Lists every stored AI key for the AI Providers screen, without decrypting anything.
    pub fn list_ai_key_summaries(&self) -> Result<Vec<AiKeySummary>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, provider, secret_name, ext_data, usage_count, is_active,
                    rate_limit_reset_at, created_at
             FROM system_secrets
             WHERE provider NOT IN ('facebook_app', 'ollama')
             ORDER BY provider ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let provider: String = row.get(1)?;
            let ext: serde_json::Value = row
                .get::<_, Option<String>>(3)?
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
            Ok(AiKeySummary {
                id: row.get(0)?,
                provider: LlmProvider::from_str_lossy(&provider),
                secret_name: row.get(2)?,
                masked_id: ext["masked_id"].as_str().unwrap_or("***").to_string(),
                account_id: ext["account_id"].as_str().map(str::to_string),
                usage_count: row.get::<_, i64>(4)?.max(0) as u64,
                is_active: row.get::<_, i64>(5)? == 1,
                rate_limit_reset_at: row.get(6)?,
                created_at: row.get(7)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Pauses or resumes an AI key without deleting it.
    /// Removes a provider's keys whose label starts with `prefix` (the `.env` copies).
    pub fn delete_ai_secrets_with_prefix(
        &self,
        provider: LlmProvider,
        prefix: &str,
    ) -> Result<usize> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute(
            "DELETE FROM system_secrets WHERE provider = ?1 AND substr(secret_name, 1, length(?2)) = ?2",
            params![provider.as_str(), prefix],
        )?)
    }

    pub fn set_ai_secret_active(&self, secret_id: i64, active: bool) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute(
            "UPDATE system_secrets SET is_active = ?1
             WHERE id = ?2 AND provider != 'facebook_app'",
            params![active as i64, secret_id],
        )? > 0)
    }

    /// Permanently removes an AI key from the vault.
    pub fn delete_ai_secret(&self, secret_id: i64) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute(
            "DELETE FROM system_secrets WHERE id = ?1 AND provider != 'facebook_app'",
            params![secret_id],
        )? > 0)
    }

    /// Persists an HTTP 429 cooldown so it survives restarts and shows in the UI.
    pub fn set_secret_rate_limit(&self, secret_id: i64, until_epoch_ms: i64) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE system_secrets SET rate_limit_reset_at = ?1 WHERE id = ?2",
            params![until_epoch_ms, secret_id],
        )?;
        Ok(())
    }

    /// Increments a vault secret's usage counter after a successful call.
    pub fn increment_secret_usage(&self, secret_id: i64) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE system_secrets SET usage_count = usage_count + 1 WHERE id = ?1",
            params![secret_id],
        )?;
        Ok(())
    }

    /// Recent story roots (not themselves duplicates) discovered by a niche, used as the
    /// comparison set for fuzzy deduplication. Excludes `exclude_hash` (the new item).
    pub fn recent_story_titles(
        &self,
        niche_id: &str,
        window_hours: i64,
        exclude_hash: &str,
    ) -> Result<Vec<(i64, String)>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT c.id, c.title_clean
             FROM canonical_item_niches l
             JOIN canonical_items c ON c.id = l.canonical_item_id
             WHERE l.niche_id = ?1 AND c.parent_id IS NULL AND c.url_hash != ?3
               AND c.created_at >= datetime('now', printf('-%d hours', ?2))
             ORDER BY c.created_at DESC
             LIMIT 1000",
        )?;
        let rows = stmt.query_map(
            params![niche_id, window_hours.max(1), exclude_hash],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Marks the item with `url_hash` as a duplicate of `parent_id`: it is archived (so it
    /// is never drafted on its own) and recorded in the parent's `child_ids`.
    pub fn attach_duplicate(&self, url_hash: &str, parent_id: i64, score: f64) -> Result<bool> {
        let mut conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.transaction()?;
        let child_id: Option<i64> = tx
            .query_row(
                "SELECT id FROM canonical_items WHERE url_hash = ?1 AND id != ?2",
                params![url_hash, parent_id],
                |row| row.get(0),
            )
            .ok();
        let Some(child_id) = child_id else {
            return Ok(false);
        };
        tx.execute(
            "UPDATE canonical_items
             SET parent_id = ?1, similarity_score = ?2, status = 'archived', updated_at = datetime('now')
             WHERE id = ?3",
            params![parent_id, score, child_id],
        )?;
        tx.execute(
            "UPDATE canonical_items
             SET child_ids = json_insert(COALESCE(NULLIF(child_ids, ''), '[]'), '$[#]', ?1),
                 updated_at = datetime('now')
             WHERE id = ?2
               AND NOT EXISTS (SELECT 1 FROM json_each(COALESCE(NULLIF(child_ids, ''), '[]'))
                               WHERE value = ?1)",
            params![child_id, parent_id],
        )?;
        tx.commit()?;
        Ok(true)
    }

    fn duplicate_sources(conn: &Connection, parent_id: i64) -> Result<Vec<SourceRef>> {
        let mut stmt = conn.prepare_cached(
            "SELECT source_name, url_origin FROM canonical_items
             WHERE parent_id = ?1 ORDER BY created_at ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![parent_id], |row| {
            Ok(SourceRef {
                name: row.get(0)?,
                url: row.get(1)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Review Gate queue: drafts awaiting review, approved drafts waiting to publish, and
    /// drafts whose publishing failed for good, newest first.
    pub fn list_review_queue(&self, limit: usize) -> Result<Vec<NicheDraft>> {
        let mut drafts = Vec::new();
        for status in [
            DraftStatus::Publishing,
            DraftStatus::Approved,
            DraftStatus::Drafted,
            DraftStatus::DeadLetter,
        ] {
            drafts.extend(self.list_drafts(Some(status), limit)?);
        }
        Ok(drafts)
    }

    /// Loads one draft by ID.
    pub fn get_draft(&self, draft_id: i64) -> Result<Option<NicheDraft>> {
        Ok(self
            .list_drafts(None, usize::MAX >> 1)?
            .into_iter()
            .find(|d| d.id == draft_id))
    }

    /// Lead image URL of a draft's source article, if any.
    pub fn article_lead_image(&self, canonical_item_id: i64) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn
            .query_row(
                "SELECT COALESCE(NULLIF(url_img_lead, ''), NULLIF(url_img_og, ''))
                 FROM canonical_items WHERE id = ?1",
                params![canonical_item_id],
                |row| row.get::<_, Option<String>>(0),
            )
            .ok()
            .flatten())
    }

    /// Visual branding for a niche, falling back to schema defaults when not configured.
    pub fn niche_branding(&self, niche_id: &str) -> Result<NicheBranding> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let found = conn
            .query_row(
                "SELECT post_mode, brand_text, logo_path, aspect_ratio, title_color,
                        title_font_base_px, branding_color, second_grid_bg_color,
                        second_grid_text_color, divider_color, third_grid_bg_color,
                        third_grid_text_color, font_path
                 FROM niche_branding WHERE niche_id = ?1",
                params![niche_id],
                |row| {
                    Ok(NicheBranding {
                        niche_id: niche_id.to_string(),
                        post_mode: PostMode::from_str_lossy(&row.get::<_, String>(0)?),
                        brand_text: row.get(1)?,
                        logo_path: row.get(2)?,
                        aspect_ratio: row.get(3)?,
                        title_color: row.get(4)?,
                        title_font_base_px: row.get::<_, i64>(5)?.max(8) as u32,
                        branding_color: row.get(6)?,
                        second_grid_bg_color: row.get(7)?,
                        second_grid_text_color: row.get(8)?,
                        divider_color: row.get(9)?,
                        third_grid_bg_color: row.get(10)?,
                        third_grid_text_color: row.get(11)?,
                        font_path: row.get(12)?,
                    })
                },
            )
            .ok();
        Ok(found.unwrap_or_else(|| NicheBranding {
            niche_id: niche_id.to_string(),
            post_mode: PostMode::BrandedCard,
            brand_text: String::new(),
            logo_path: None,
            aspect_ratio: "1:1".into(),
            title_color: "#facc15".into(),
            title_font_base_px: 52,
            branding_color: "#2563eb".into(),
            second_grid_bg_color: "#0f172a".into(),
            second_grid_text_color: "#f8fafc".into(),
            divider_color: "#facc15".into(),
            third_grid_bg_color: "#b91c1c".into(),
            third_grid_text_color: "#ffffff".into(),
            font_path: None,
        }))
    }

    /// Saves a niche's visual branding (insert or update).
    pub fn save_niche_branding(&self, b: &NicheBranding) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO niche_branding (niche_id, post_mode, brand_text, logo_path, aspect_ratio,
                 title_color, title_font_base_px, branding_color, second_grid_bg_color,
                 second_grid_text_color, divider_color, third_grid_bg_color,
                 third_grid_text_color, font_path, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, datetime('now'))
             ON CONFLICT(niche_id) DO UPDATE SET post_mode=excluded.post_mode,
                 brand_text=excluded.brand_text, logo_path=excluded.logo_path,
                 aspect_ratio=excluded.aspect_ratio, title_color=excluded.title_color,
                 title_font_base_px=excluded.title_font_base_px,
                 branding_color=excluded.branding_color,
                 second_grid_bg_color=excluded.second_grid_bg_color,
                 second_grid_text_color=excluded.second_grid_text_color,
                 divider_color=excluded.divider_color,
                 third_grid_bg_color=excluded.third_grid_bg_color,
                 third_grid_text_color=excluded.third_grid_text_color,
                 font_path=excluded.font_path, updated_at=datetime('now')",
            params![
                b.niche_id,
                b.post_mode.as_str(),
                b.brand_text,
                b.logo_path,
                b.aspect_ratio,
                b.title_color,
                b.title_font_base_px as i64,
                b.branding_color,
                b.second_grid_bg_color,
                b.second_grid_text_color,
                b.divider_color,
                b.third_grid_bg_color,
                b.third_grid_text_color,
                b.font_path
            ],
        )?;
        Ok(())
    }

    /// Connects (or re-connects) a Facebook Page. The token must already be encrypted.
    pub fn save_facebook_page(
        &self,
        page_id: &str,
        page_name: &str,
        token_envelope: &str,
        niche_id: Option<&str>,
        graph_api_version: &str,
    ) -> Result<String> {
        let id = format!("fb-{page_id}");
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "INSERT INTO facebook_pages (id, niche_id, page_id, page_name, graph_api_version,
                 token_envelope, token_type, last_validated_at, validation_status, is_active)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'page', datetime('now'), 'valid', 1)
             ON CONFLICT(page_id) DO UPDATE SET
                niche_id = COALESCE(excluded.niche_id, facebook_pages.niche_id),
                page_name = excluded.page_name,
                graph_api_version = excluded.graph_api_version,
                token_envelope = excluded.token_envelope,
                last_validated_at = datetime('now'),
                validation_status = 'valid',
                is_active = 1",
            params![
                id,
                niche_id,
                page_id,
                page_name,
                graph_api_version,
                token_envelope
            ],
        )?;
        Ok(id)
    }

    /// Sets (or clears) the niche a Page posts for. A niche posts to one Page, so the
    /// niche is taken off any other Page first.
    pub fn set_page_niche(&self, id: &str, niche_id: Option<&str>) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        if let Some(niche) = niche_id {
            conn.execute(
                "UPDATE facebook_pages SET niche_id = NULL WHERE niche_id = ?1 AND id != ?2",
                params![niche, id],
            )?;
        }
        Ok(conn.execute(
            "UPDATE facebook_pages SET niche_id = ?1 WHERE id = ?2",
            params![niche_id, id],
        )? > 0)
    }

    /// Removes a connected Page and its encrypted token.
    pub fn delete_facebook_page(&self, id: &str) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute("DELETE FROM facebook_pages WHERE id = ?1", params![id])? > 0)
    }

    /// Returns a Page plus its encrypted token envelope.
    pub fn facebook_page_with_token(&self, id: &str) -> Result<Option<(FacebookPage, String)>> {
        let envelope: Option<String> = {
            let conn = self.conn.lock().expect("sqlite mutex poisoned");
            conn.query_row(
                "SELECT token_envelope FROM facebook_pages WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .ok()
        };
        let Some(envelope) = envelope else {
            return Ok(None);
        };
        Ok(self
            .list_facebook_pages()?
            .into_iter()
            .find(|p| p.id == id)
            .map(|page| (page, envelope)))
    }

    /// Records the outcome of a token health check.
    pub fn set_page_validation(&self, id: &str, status: &str) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE facebook_pages SET validation_status = ?1, last_validated_at = datetime('now')
             WHERE id = ?2",
            params![status, id],
        )?;
        Ok(())
    }

    /// Atomically moves an approved draft to `publishing`, so a double click cannot post
    /// twice. Returns false when the draft is not approved.
    pub fn claim_draft_for_publishing(&self, draft_id: i64) -> Result<bool> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.execute(
            "UPDATE niche_drafts SET status = 'publishing', updated_at = datetime('now')
             WHERE id = ?1 AND status = 'approved'",
            params![draft_id],
        )? > 0)
    }

    /// Records a successful Facebook delivery and marks the draft published.
    #[allow(clippy::too_many_arguments)]
    pub fn record_publish_success(
        &self,
        draft_id: i64,
        page_row_id: &str,
        fb_post_id: &str,
        post_mode: PostMode,
        caption: &str,
        first_comment_id: Option<&str>,
        rendered_card_path: Option<&str>,
        sources_sent: usize,
    ) -> Result<()> {
        let mut conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO delivery_logs (draft_id, facebook_page_id, fb_post_id, post_mode,
                 caption_sent, first_comment_id, delivery_status, sources_sent)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'success', ?7)",
            params![
                draft_id,
                page_row_id,
                fb_post_id,
                post_mode.as_str(),
                caption,
                first_comment_id,
                sources_sent as i64
            ],
        )?;
        tx.execute(
            "UPDATE niche_drafts SET status = 'published', facebook_page_id = ?2, last_error = NULL,
                 post_mode = ?3, rendered_card_path = COALESCE(?4, rendered_card_path),
                 updated_at = datetime('now')
             WHERE id = ?1",
            params![draft_id, page_row_id, post_mode.as_str(), rendered_card_path],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Records a failed delivery. The draft returns to `approved` for a retry, or to
    /// `dead_letter` once `max_retries` attempts have failed. Returns the new status.
    pub fn record_publish_failure(
        &self,
        draft_id: i64,
        page_row_id: Option<&str>,
        post_mode: PostMode,
        caption: &str,
        error: &str,
        max_retries: i64,
    ) -> Result<DraftStatus> {
        let mut conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.transaction()?;
        if let Some(page) = page_row_id {
            tx.execute(
                "INSERT INTO delivery_logs (draft_id, facebook_page_id, post_mode, caption_sent,
                     delivery_status, error_message)
                 VALUES (?1, ?2, ?3, ?4, 'failed', ?5)",
                params![draft_id, page, post_mode.as_str(), caption, error],
            )?;
        }
        tx.execute(
            "UPDATE niche_drafts SET retry_count = retry_count + 1, last_error = ?2,
                 status = CASE WHEN retry_count + 1 >= ?3 THEN 'dead_letter' ELSE 'approved' END,
                 updated_at = datetime('now')
             WHERE id = ?1",
            params![draft_id, error, max_retries],
        )?;
        let status: String = tx.query_row(
            "SELECT status FROM niche_drafts WHERE id = ?1",
            params![draft_id],
            |row| row.get(0),
        )?;
        tx.commit()?;
        Ok(DraftStatus::from_str_lossy(&status))
    }

    /// Published posts whose story has gained reporting outlets since it was posted
    /// (or last synced), most recent first. Only posts from the last 30 days.
    pub fn live_posts_needing_source_sync(&self) -> Result<Vec<LiveSourceSync>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT l.id, l.draft_id, l.facebook_page_id, l.fb_post_id, l.first_comment_id,
                    l.caption_sent, l.sources_sent,
                    1 + (SELECT COUNT(*) FROM canonical_items k WHERE k.parent_id = d.canonical_item_id)
             FROM delivery_logs l
             JOIN niche_drafts d ON d.id = l.draft_id
             WHERE l.delivery_status = 'success' AND l.fb_post_id IS NOT NULL
               AND d.status = 'published'
               AND l.delivered_at >= datetime('now', '-30 days')
               AND 1 + (SELECT COUNT(*) FROM canonical_items k WHERE k.parent_id = d.canonical_item_id)
                   > l.sources_sent
             ORDER BY l.delivered_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(LiveSourceSync {
                delivery_log_id: row.get(0)?,
                draft_id: row.get(1)?,
                page_row_id: row.get(2)?,
                fb_post_id: row.get(3)?,
                first_comment_id: row.get(4)?,
                caption_sent: row.get(5)?,
                sources_sent: row.get::<_, i64>(6)?.max(0) as usize,
                sources_now: row.get::<_, i64>(7)?.max(0) as usize,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Records a successful live edit and the new source count.
    pub fn record_source_sync(
        &self,
        delivery_log_id: i64,
        sources_now: usize,
        previous_text: &str,
        new_text: &str,
        edited_caption: bool,
    ) -> Result<()> {
        let mut conn = self.conn.lock().expect("sqlite mutex poisoned");
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO delivery_edits (delivery_log_id, previous_text, new_text, reason)
             VALUES (?1, ?2, ?3, 'new duplicate source')",
            params![delivery_log_id, previous_text, new_text],
        )?;
        tx.execute(
            "UPDATE delivery_logs SET sources_sent = ?2,
                 caption_sent = CASE WHEN ?4 THEN ?3 ELSE caption_sent END
             WHERE id = ?1",
            params![
                delivery_log_id,
                sources_now as i64,
                new_text,
                edited_caption
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Stops further live edits of a post Facebook no longer has, and notes why.
    pub fn mark_live_post_gone(
        &self,
        delivery_log_id: i64,
        draft_id: i64,
        reason: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        conn.execute(
            "UPDATE delivery_logs SET sources_sent = 1000000, error_message = ?2 WHERE id = ?1",
            params![delivery_log_id, reason],
        )?;
        conn.execute(
            "UPDATE niche_drafts SET last_error = ?2, updated_at = datetime('now') WHERE id = ?1",
            params![draft_id, reason],
        )?;
        Ok(())
    }

    /// The approved draft that has waited longest, for paced automatic publishing.
    pub fn oldest_approved_draft_id(&self) -> Result<Option<i64>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn
            .query_row(
                "SELECT id FROM niche_drafts WHERE status = 'approved'
                 ORDER BY updated_at ASC, id ASC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .ok())
    }

    /// UTC time (`YYYY-MM-DD HH:MM:SS`) of the most recent successful Facebook post.
    pub fn last_successful_delivery_at(&self) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        Ok(conn.query_row(
            "SELECT MAX(delivered_at) FROM delivery_logs WHERE delivery_status = 'success'",
            [],
            |row| row.get(0),
        )?)
    }

    /// Successful Facebook posts since a UTC `YYYY-MM-DD HH:MM:SS` time.
    pub fn successful_deliveries_since(&self, utc: &str) -> Result<usize> {
        let conn = self.conn.lock().expect("sqlite mutex poisoned");
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM delivery_logs WHERE delivery_status = 'success' AND delivered_at >= ?1",
            params![utc],
            |row| row.get(0),
        )?;
        Ok(n.max(0) as usize)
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
    fn env_key_copies_are_replaced_and_facebook_app_round_trips() {
        let db = Database::open_in_memory().expect("open memory db");
        let mk = "test-master-key-test-master-key-1";
        db.save_ai_secret(LlmProvider::Groq, "env-groq-1", "gsk_old", mk, None)
            .unwrap();
        db.save_ai_secret(LlmProvider::Groq, "personal", "gsk_mine", mk, None)
            .unwrap();
        assert_eq!(
            db.delete_ai_secrets_with_prefix(LlmProvider::Groq, "env-")
                .unwrap(),
            1
        );
        let left: Vec<_> = db
            .list_ai_key_summaries()
            .unwrap()
            .into_iter()
            .map(|k| k.secret_name)
            .collect();
        assert_eq!(left, vec!["personal".to_string()]);

        assert_eq!(db.facebook_app(mk).unwrap(), None);
        db.save_facebook_app("1234567890123456", "0123456789abcdef0123456789abcdef", mk)
            .unwrap();
        db.save_facebook_app("6543210987654321", "fedcba9876543210fedcba9876543210", mk)
            .unwrap();
        assert_eq!(
            db.facebook_app_id().unwrap().as_deref(),
            Some("6543210987654321")
        );
        assert_eq!(
            db.facebook_app(mk).unwrap(),
            Some((
                "6543210987654321".to_string(),
                "fedcba9876543210fedcba9876543210".to_string()
            ))
        );
        // The Meta app is not an AI key.
        assert_eq!(db.list_ai_key_summaries().unwrap().len(), 1);
    }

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
    fn relaunch_keeps_one_global_llm_setting_per_task() {
        let db = Database::open_in_memory().expect("open memory db");
        {
            let conn = db.conn.lock().expect("sqlite mutex poisoned");
            // Simulate several app launches: INIT_SQL re-runs its seed inserts each time.
            for _ in 0..3 {
                conn.execute_batch(INIT_SQL).unwrap();
                Database::apply_migrations(&conn).unwrap();
            }
            let rewrites: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_task_settings WHERE niche_id IS NULL AND task='rewrite'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(rewrites, 1);
        }
        let settings = db
            .llm_task_settings(Some("niche-tech-ai"), "rewrite")
            .unwrap()
            .unwrap();
        let providers: Vec<LlmProvider> = settings.chain.iter().map(|(p, _)| *p).collect();
        assert_eq!(
            providers,
            vec![
                LlmProvider::Groq,
                LlmProvider::Gemini,
                LlmProvider::Cloudflare
            ]
        );
    }

    #[test]
    fn draft_candidates_follow_niche_links_and_existing_drafts() {
        let db = Database::open_in_memory().expect("open memory db");
        let niche_id = db.list_niches().unwrap()[0].id.clone();
        db.save_canonical_item(
            "https://example.com/x",
            "hash-x",
            "Src",
            "T",
            "T",
            Some("<p>Body &amp; more</p>"),
            None,
            None,
            None,
            "enriched",
        )
        .unwrap();
        assert!(db.list_draft_candidates(&niche_id, 10).unwrap().is_empty());
        assert!(
            db.link_item_to_niche("hash-x", &niche_id, "google_news")
                .unwrap()
        );
        assert!(
            !db.link_item_to_niche("hash-x", &niche_id, "google_news")
                .unwrap()
        );
        let candidates = db.list_draft_candidates(&niche_id, 10).unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].content, "Body & more");

        let draft = NewDraft {
            canonical_item_id: candidates[0].canonical_item_id,
            niche_id: niche_id.clone(),
            headline: "H".into(),
            body: "B".into(),
            social_hook: None,
            engagement_question: None,
            hashtags: vec![],
        };
        assert!(db.insert_draft(&draft).unwrap().is_some());
        assert!(db.insert_draft(&draft).unwrap().is_none());
        assert!(db.list_draft_candidates(&niche_id, 10).unwrap().is_empty());
        assert_eq!(db.list_canonical_articles(10).unwrap()[0].status, "routed");
        assert_eq!(
            db.list_drafts(None, 10).unwrap()[0].post_mode,
            PostMode::BrandedCard
        );
    }

    #[test]
    fn removed_and_blocked_stories_leave_the_library() {
        let db = Database::open_in_memory().expect("open memory db");
        let niche_id = db.list_niches().unwrap()[0].id.clone();
        for (url, hash, src) in [
            ("https://www.blocked.example/a", "b1", "Blocked Daily"),
            ("https://news.blocked.example/b", "b2", "Blocked Daily"),
            (
                "https://news.google.com/rss/articles/x",
                "b3",
                "Named Outlet",
            ),
            ("https://kept.example/c", "b4", "Kept Times"),
        ] {
            db.save_canonical_item(
                url,
                hash,
                src,
                "t",
                "t",
                Some("Body"),
                None,
                None,
                None,
                "enriched",
            )
            .unwrap();
            db.link_item_to_niche(hash, &niche_id, "google_news")
                .unwrap();
        }
        let count = |db: &Database| db.list_canonical_articles(100).unwrap().len();
        assert_eq!(count(&db), 4);

        // A niche block by domain covers subdomains and takes the stories out.
        assert_eq!(
            db.block_source(Some(&niche_id), Some("https://blocked.example/x"), None)
                .unwrap(),
            2
        );
        assert_eq!(count(&db), 2);
        // Blocking again adds no second entry; a Google link is blocked by outlet name.
        db.block_source(Some(&niche_id), Some("blocked.example"), None)
            .unwrap();
        assert_eq!(
            db.block_source(
                None,
                Some("https://news.google.com/x"),
                Some("Named Outlet")
            )
            .unwrap(),
            1
        );
        let blocks = db.list_blocked_sources().unwrap();
        assert_eq!(blocks.len(), 2);
        assert!(
            blocks
                .iter()
                .any(|b| b.niche_id.is_none() && b.source_name.as_deref() == Some("Named Outlet"))
        );
        assert!(blocks[1].matches(&["https://m.blocked.example/z"], ""));
        assert!(!blocks[1].matches(&["https://notblocked.example/z"], ""));

        let kept = db.list_canonical_articles(100).unwrap()[0].id;
        assert!(db.remove_article(kept).unwrap());
        assert_eq!(count(&db), 0);
        // Found again: the removed and the globally blocked stories stay out, the one only
        // blocked for a niche comes back for whoever finds it.
        for hash in ["b3", "b4"] {
            db.link_item_to_niche(hash, &niche_id, "google_news")
                .unwrap();
        }
        assert_eq!(count(&db), 0);
        db.link_item_to_niche("b1", &niche_id, "google_news")
            .unwrap();
        assert_eq!(count(&db), 1);
        db.remove_article(db.list_canonical_articles(1).unwrap()[0].id)
            .unwrap();
        assert!(db.list_draft_candidates(&niche_id, 10).unwrap().is_empty());
        assert!(db.unblock_source(blocks[0].id).unwrap());
    }

    #[test]
    fn fuzzy_duplicates_are_archived_under_their_story() {
        let db = Database::open_in_memory().expect("open memory db");
        let niche_id = db.list_niches().unwrap()[0].id.clone();
        for (url, hash, src, title) in [
            (
                "https://a.example/1",
                "h1",
                "Daily Star",
                "Govt announces teacher posts",
            ),
            (
                "https://b.example/2",
                "h2",
                "Prothom Alo",
                "Teacher posts announced by govt",
            ),
        ] {
            db.save_canonical_item(
                url,
                hash,
                src,
                title,
                title,
                Some("Body"),
                None,
                None,
                None,
                "enriched",
            )
            .unwrap();
            db.link_item_to_niche(hash, &niche_id, "google_news")
                .unwrap();
        }
        let recent = db.recent_story_titles(&niche_id, 72, "h2").unwrap();
        assert_eq!(recent.len(), 1);
        let parent_id = recent[0].0;
        assert!(db.attach_duplicate("h2", parent_id, 88.0).unwrap());
        assert!(db.attach_duplicate("h2", parent_id, 88.0).unwrap()); // idempotent
        assert!(!db.attach_duplicate("h1", parent_id, 88.0).unwrap()); // never self-parent

        // Only the parent story is drafted; the duplicate becomes an extra source.
        let candidates = db.list_draft_candidates(&niche_id, 10).unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].canonical_item_id, parent_id);
        assert!(db.recent_story_titles(&niche_id, 72, "none").unwrap().len() == 1);
        let child_ids: String = db
            .conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT child_ids FROM canonical_items WHERE id=?1",
                [parent_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Vec<i64>>(&child_ids).unwrap().len(),
            1
        );

        db.insert_draft(&NewDraft {
            canonical_item_id: parent_id,
            niche_id,
            headline: "H".into(),
            body: "B".into(),
            social_hook: None,
            engagement_question: None,
            hashtags: vec![],
        })
        .unwrap();
        let drafts = db.list_drafts(None, 10).unwrap();
        assert_eq!(
            drafts[0].other_sources,
            vec![SourceRef {
                name: "Prothom Alo".into(),
                url: "https://b.example/2".into()
            }]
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
            language: None,
            language_set_by: String::new(),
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
            language: None,
            language_set_by: String::new(),
            is_active: true,
            poll_interval_minutes: 30,
            created_at: String::new(),
            updated_at: String::new(),
        };
        assert!(db.save_search_term(&invalid).is_err());
    }

    #[test]
    fn term_languages_and_translations_follow_the_term() {
        use crate::domain::{TERM_LANGUAGE_AI, TERM_LANGUAGE_GUESS, TERM_LANGUAGE_USER};
        let db = Database::open_in_memory().expect("open memory db");
        let mut niche = db.list_niches().unwrap()[0].clone();
        assert!(!niche.search_other_languages);
        niche.search_other_languages = true;
        niche.fetch_languages = vec!["bn".into(), "hi".into()];
        db.save_niche(&niche).unwrap();
        assert!(db.list_niches().unwrap()[0].search_other_languages);

        let mut term = NicheSearchTerm {
            id: 0,
            niche_id: niche.id.clone(),
            term: "Job Syndicate BD".into(),
            language: Some("en".into()),
            language_set_by: TERM_LANGUAGE_GUESS.into(),
            is_active: true,
            poll_interval_minutes: 30,
            created_at: String::new(),
            updated_at: String::new(),
        };
        term.id = db.save_search_term(&term).unwrap();
        db.save_search_term_translation(
            term.id,
            "bn",
            "চাকরি সিন্ডিকেট বাংলাদেশ",
            &term.term,
            Some("groq"),
        )
        .unwrap();
        assert_eq!(db.search_term_translations(term.id).unwrap().len(), 1);

        // The AI may correct a guess; the same language keeps the translations.
        assert!(
            db.set_search_term_language(term.id, "en", TERM_LANGUAGE_AI)
                .unwrap()
        );
        assert_eq!(db.search_term_translations(term.id).unwrap().len(), 1);
        // The user's choice wins, drops translations made from the old reading, and
        // the AI can't undo it.
        assert!(
            db.set_search_term_language(term.id, "es", TERM_LANGUAGE_USER)
                .unwrap()
        );
        assert!(db.search_term_translations(term.id).unwrap().is_empty());
        assert!(
            !db.set_search_term_language(term.id, "en", TERM_LANGUAGE_AI)
                .unwrap()
        );

        // Editing the wording hides translations of the old wording.
        db.save_search_term_translation(term.id, "bn", "চাকরি", &term.term, None)
            .unwrap();
        term.term = "Job circular BD".into();
        db.save_search_term(&term).unwrap();
        assert!(db.search_term_translations(term.id).unwrap().is_empty());
        let saved = db
            .list_search_terms(&niche.id)
            .unwrap()
            .into_iter()
            .find(|t| t.id == term.id)
            .unwrap();
        assert_eq!(saved.language.as_deref(), Some("es")); // the user's choice stays

        let keywords = vec!["চাকরি".to_string(), "job circular".to_string()];
        db.save_keyword_translation(&niche.id, "hi", &keywords, &["नौकरी".to_string()])
            .unwrap();
        assert_eq!(
            db.keyword_translations(&niche.id, &keywords).unwrap().len(),
            1
        );
        assert!(
            db.keyword_translations(&niche.id, &keywords[..1])
                .unwrap()
                .is_empty()
        );
        db.clear_niche_translations(&niche.id).unwrap();
        assert!(
            db.keyword_translations(&niche.id, &keywords)
                .unwrap()
                .is_empty()
        );
    }
}
