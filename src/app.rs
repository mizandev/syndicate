//! Application runtime state bridging local SQLite, tokio async tasks, and GPUI views.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use directories::ProjectDirs;

use crate::ai::AccountPool;
use crate::crypto::MasterKeySource;
use crate::db::Database;
use crate::domain::{
    AiKeySummary, CanonicalArticle, FacebookPage, IngestionSource, LlmProvider, Niche, NicheDraft,
    NicheSearchTerm, OverviewMetrics,
};

/// Active navigation workstation in Syndicate's sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Overview,
    NichesAndFeeds,
    ReviewGate,
    BrandStudio,
    AiProviders,
    FacebookSettings,
    Settings,
}

impl Route {
    /// Screen to open at launch: `SYNDICATE_START_ROUTE` (e.g. `review`), else Overview.
    /// Used for documentation screenshots and quick testing of one screen.
    pub fn from_env() -> Self {
        match std::env::var("SYNDICATE_START_ROUTE")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "niches" | "feeds" => Self::NichesAndFeeds,
            "review" => Self::ReviewGate,
            "brand" => Self::BrandStudio,
            "ai" => Self::AiProviders,
            "facebook" => Self::FacebookSettings,
            "settings" => Self::Settings,
            _ => Self::Overview,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::NichesAndFeeds => "Niches & Feeds",
            Self::ReviewGate => "Post Review",
            Self::BrandStudio => "Brand Studio",
            Self::AiProviders => "AI Providers",
            Self::FacebookSettings => "Facebook",
            Self::Settings => "Settings",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Overview => "What needs you today, and how the pipeline is doing",
            Self::NichesAndFeeds => "Niches, their languages and search terms, and saved articles",
            Self::ReviewGate => "Edit, approve and publish AI drafts",
            Self::BrandStudio => "Each niche's post type and card design",
            Self::AiProviders => "Free-tier AI keys, tried in order",
            Self::FacebookSettings => {
                "Facebook Pages, which niche each posts for, and how posts look"
            }
            Self::Settings => "Automation, posting times, browser and app settings",
        }
    }
}

/// Core non-UI application service container shared across GPUI views.
pub struct SyndicateCore {
    pub db: Arc<Database>,
    pub data_dir: PathBuf,
    pub runtime: tokio::runtime::Runtime,
    /// Shared across drafting runs so HTTP 429 cooldowns persist between runs.
    pub ai_pool: Arc<AccountPool>,
    /// Master key wrapping every vault secret (never shown in the UI).
    pub master_key: Arc<String>,
    pub master_key_source: MasterKeySource,
    /// Serializes ingestion/drafting between manual buttons and the scheduler.
    pub pipeline_lock: Arc<tokio::sync::Mutex<()>>,
}

impl SyndicateCore {
    pub fn initialize() -> Result<Self> {
        let data_dir = resolve_data_dir();
        let db_path = data_dir.join("syndicate.db");
        let db = Arc::new(Database::open(&db_path)?);
        let (master_key, master_key_source) = crate::crypto::resolve_master_key(&data_dir)?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .build()?;

        let core = Self {
            db,
            data_dir,
            runtime,
            ai_pool: Arc::new(AccountPool::new()),
            master_key: Arc::new(master_key),
            master_key_source,
            pipeline_lock: Arc::new(tokio::sync::Mutex::new(())),
        };
        let imported = crate::dev_env::import_secrets(&core.db, &core.master_key);
        if !imported.is_empty() {
            tracing::info!(?imported, "stored development keys from .env");
        }
        if let Some(niche) = crate::dev_env::apply_search_settings(&core.db) {
            tracing::info!(niche, "applied .env search settings");
        }
        crate::dev_env::connect_facebook_token(
            &core.runtime,
            core.db.clone(),
            core.master_key.clone(),
        );
        crate::scheduler::spawn(
            &core.runtime,
            crate::scheduler::SchedulerDeps {
                db: core.db.clone(),
                data_dir: core.data_dir.clone(),
                master_key: core.master_key.clone(),
                ai_pool: core.ai_pool.clone(),
                pipeline_lock: core.pipeline_lock.clone(),
            },
        );
        Ok(core)
    }

    fn niches_search_terms(&self) -> Vec<NicheSearchTerm> {
        self.db
            .list_niches()
            .unwrap_or_default()
            .into_iter()
            .flat_map(|niche| self.db.list_search_terms(&niche.id).unwrap_or_default())
            .collect()
    }

    /// The whole article library, most recently published first.
    pub fn articles(&self) -> Vec<CanonicalArticle> {
        newest_first(
            self.db
                .list_canonical_articles(usize::MAX)
                .unwrap_or_else(|error| {
                    tracing::error!(error = %error, "could not read the article library");
                    Vec::new()
                }),
        )
    }

    pub fn snapshot(&self) -> AppSnapshot {
        AppSnapshot {
            metrics: self.db.overview_metrics().unwrap_or_default(),
            niches: self.db.list_niches().unwrap_or_default(),
            sources: self.db.list_sources().unwrap_or_default(),
            search_terms: self.niches_search_terms(),
            drafts: self.db.list_review_queue(50).unwrap_or_default(),
            pages: self.db.list_facebook_pages().unwrap_or_default(),
            articles: self.articles(),
            ai_keys: self.db.list_ai_key_summaries().unwrap_or_default(),
            rewrite_chain: crate::ai::effective_chain(
                &self
                    .db
                    .llm_task_settings(None, "rewrite")
                    .ok()
                    .flatten()
                    .map(|s| s.chain)
                    .unwrap_or_default(),
                &crate::ai::models::model_choices(&self.db),
            ),
            model_lists: crate::ai::models::saved_model_lists(&self.db),
            model_set_by_user: crate::ai::models::CHOOSABLE
                .into_iter()
                .filter(|p| crate::ai::models::chosen_by_user(&self.db, *p))
                .collect(),
            master_key_source: self.master_key_source.describe(),
            scheduler_enabled: self
                .db
                .get_setting("scheduler.enabled")
                .ok()
                .flatten()
                .is_some_and(|v| v.trim() == "true"),
            scheduler_summary: self
                .db
                .get_setting("scheduler.last_run_summary")
                .ok()
                .flatten()
                .filter(|v| !v.trim().is_empty()),
            posting_policy: crate::scheduler::posting_policy(&self.db),
            poll_interval_minutes: self
                .db
                .get_setting("scheduler.poll_interval_minutes")
                .ok()
                .flatten()
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(30),
            posts_today: crate::scheduler::posts_today(&self.db, chrono::Local::now()).unwrap_or(0),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AppSnapshot {
    pub metrics: OverviewMetrics,
    pub niches: Vec<Niche>,
    pub sources: Vec<IngestionSource>,
    pub search_terms: Vec<NicheSearchTerm>,
    pub drafts: Vec<NicheDraft>,
    pub pages: Vec<FacebookPage>,
    pub articles: Vec<CanonicalArticle>,
    /// Each provider's last fetched model list, best first.
    pub model_lists: std::collections::HashMap<crate::domain::LlmProvider, Vec<String>>,
    /// Providers whose model the person picked (the rest use the best listed one).
    pub model_set_by_user: Vec<crate::domain::LlmProvider>,
    pub ai_keys: Vec<AiKeySummary>,
    /// Effective rewrite chain: free-tier cloud providers first, local Ollama last.
    pub rewrite_chain: Vec<(LlmProvider, String)>,
    pub master_key_source: String,
    pub scheduler_enabled: bool,
    pub scheduler_summary: Option<String>,
    pub posting_policy: crate::scheduler::PostingPolicy,
    pub poll_interval_minutes: i64,
    /// Successful Facebook posts since local midnight.
    pub posts_today: usize,
}

/// `SYNDICATE_DATA_DIR` points the app at another data folder (a demo or test profile);
/// otherwise data lives in `%LOCALAPPDATA%/syndicate/Syndicate/data`.
/// Newest story first, by its publish time; the time it was saved stands in when the
/// publish time is missing.
fn newest_first(
    mut articles: Vec<crate::domain::CanonicalArticle>,
) -> Vec<crate::domain::CanonicalArticle> {
    use crate::ingestion::dates::sort_timestamp;
    articles.sort_by_cached_key(|a| {
        let when = a
            .published_at
            .as_deref()
            .and_then(sort_timestamp)
            .or_else(|| sort_timestamp(&a.created_at).map(|t| t + 6 * 3600))
            .unwrap_or(0);
        std::cmp::Reverse(when)
    });
    articles
}

/// The folder holding the database, media, vault key and logs.
pub fn resolve_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("SYNDICATE_DATA_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(proj) = ProjectDirs::from("io", "syndicate", "Syndicate") {
        return proj.data_local_dir().to_path_buf();
    }
    PathBuf::from("./data")
}
