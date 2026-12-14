//! Core domain types for Syndicate.

use serde::{Deserialize, Serialize};

/// Supported Facebook publishing modes for a niche draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PostMode {
    BrandedCard,
    SourcePhoto,
    Gallery,
    LinkCard,
    TextOnly,
}

impl PostMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BrandedCard => "branded_card",
            Self::SourcePhoto => "source_photo",
            Self::Gallery => "gallery",
            Self::LinkCard => "link_card",
            Self::TextOnly => "text_only",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw {
            "source_photo" => Self::SourcePhoto,
            "gallery" => Self::Gallery,
            "link_card" => Self::LinkCard,
            "text_only" => Self::TextOnly,
            _ => Self::BrandedCard,
        }
    }
}

/// Editorial workflow state of a niche draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftStatus {
    New,
    Drafted,
    Approved,
    Publishing,
    Published,
    Rejected,
    DeadLetter,
}

impl DraftStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Drafted => "drafted",
            Self::Approved => "approved",
            Self::Publishing => "publishing",
            Self::Published => "published",
            Self::Rejected => "rejected",
            Self::DeadLetter => "dead_letter",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw {
            "new" => Self::New,
            "approved" => Self::Approved,
            "publishing" => Self::Publishing,
            "published" => Self::Published,
            "rejected" => Self::Rejected,
            "dead_letter" => Self::DeadLetter,
            _ => Self::Drafted,
        }
    }
}

/// Zero-cost / local LLM providers supported by Syndicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmProvider {
    Ollama,
    Groq,
    Gemini,
    Cloudflare,
    Openai,
    Custom,
}

impl LlmProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::Groq => "groq",
            Self::Gemini => "gemini",
            Self::Cloudflare => "cloudflare",
            Self::Openai => "openai",
            Self::Custom => "custom",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw {
            "ollama" => Self::Ollama,
            "groq" => Self::Groq,
            "gemini" => Self::Gemini,
            "cloudflare" => Self::Cloudflare,
            "openai" => Self::Openai,
            _ => Self::Custom,
        }
    }
}

/// User-configured niche channel (replaces hardcoded locality brand).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Niche {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub topic_keywords: Vec<String>,
    pub target_language: String,
    /// ISO 3166-1 alpha-2 country used for Google News edition routing.
    pub target_country: String,
    /// Languages to search Google News in; empty means `target_language` only.
    #[serde(default)]
    pub fetch_languages: Vec<String>,
    /// Also search the languages in `fetch_languages`, with each term translated by AI.
    /// Off: each term is searched only in its own language.
    #[serde(default)]
    pub search_other_languages: bool,
    pub tone_style: String,
    pub default_hashtags: Vec<String>,
    pub max_hashtags: usize,
    pub source_attribution_label: String,
    pub first_comment_sources: bool,
    pub is_active: bool,
}

/// Visual card and media preferences for a niche.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NicheBranding {
    pub niche_id: String,
    pub post_mode: PostMode,
    pub brand_text: String,
    pub logo_path: Option<String>,
    pub aspect_ratio: String,
    pub title_color: String,
    pub title_font_base_px: u32,
    pub branding_color: String,
    pub second_grid_bg_color: String,
    pub second_grid_text_color: String,
    pub divider_color: String,
    pub third_grid_bg_color: String,
    pub third_grid_text_color: String,
    pub font_path: Option<String>,
}

/// Configured feed or URL source feeding into a niche.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestionSource {
    pub id: i64,
    pub niche_id: Option<String>,
    pub source_type: String,
    pub name: String,
    pub feed_url: Option<String>,
    pub poll_interval_minutes: i64,
    pub is_active: bool,
    pub last_polled_at: Option<String>,
    pub last_error: Option<String>,
}

/// Deduplicated source article or item harvested from the web.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanonicalItem {
    pub id: i64,
    pub url_origin: String,
    pub url_hash: String,
    pub source_name: String,
    pub title_clean: String,
    pub full_content: Option<String>,
    pub published_at: Option<String>,
    pub url_img_lead: Option<String>,
    pub url_img_og: Option<String>,
    pub local_img_path: Option<String>,
    pub child_ids: Vec<i64>,
    pub status: String,
}

/// Editorial draft queued for Review Gate & Facebook Page publishing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NicheDraft {
    pub id: i64,
    pub canonical_item_id: i64,
    pub niche_id: String,
    pub niche_name: String,
    pub facebook_page_id: Option<String>,
    pub headline: String,
    pub body: String,
    pub social_hook: Option<String>,
    pub engagement_question: Option<String>,
    pub hashtags: Vec<String>,
    pub post_mode: PostMode,
    pub image_paths: Vec<String>,
    pub rendered_card_path: Option<String>,
    pub source_name: String,
    pub source_url: String,
    /// Other outlets that reported the same story (merged fuzzy duplicates).
    pub other_sources: Vec<SourceRef>,
    pub status: DraftStatus,
    pub created_at: String,
    /// Last publishing error, if any.
    pub last_error: Option<String>,
}

/// Target Facebook Page credentials & token health metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FacebookPage {
    pub id: String,
    pub niche_id: Option<String>,
    pub page_id: String,
    pub page_name: String,
    pub graph_api_version: String,
    pub token_type: Option<String>,
    pub token_expires_at: Option<i64>,
    pub validation_status: String,
    pub is_active: bool,
}

/// Summary counts shown on the Overview workstation.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OverviewMetrics {
    pub active_niches: usize,
    pub active_sources: usize,
    pub canonical_items: usize,
    pub drafts_pending_review: usize,
    pub drafts_approved: usize,
    pub drafts_published: usize,
    /// Drafts that failed to publish three times.
    pub drafts_failed: usize,
    pub connected_pages: usize,
    pub active_ai_keys: usize,
}

/// A term's language was guessed from its alphabet.
pub const TERM_LANGUAGE_GUESS: &str = "guess";
/// The AI said which language the term is in while translating it.
pub const TERM_LANGUAGE_AI: &str = "ai";
/// The user picked the language; the AI never changes it.
pub const TERM_LANGUAGE_USER: &str = "user";

/// A first-class Google News search stream owned by a niche.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NicheSearchTerm {
    pub id: i64,
    pub niche_id: String,
    pub term: String,
    /// ISO code of the language the term is written in; `None` until worked out.
    #[serde(default)]
    pub language: Option<String>,
    /// Who set `language`: [`TERM_LANGUAGE_GUESS`], [`TERM_LANGUAGE_AI`] or
    /// [`TERM_LANGUAGE_USER`].
    #[serde(default)]
    pub language_set_by: String,
    pub is_active: bool,
    pub poll_interval_minutes: i64,
    pub created_at: String,
    pub updated_at: String,
}

/// A locally stored article discovered by an ingestion run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanonicalArticle {
    pub id: i64,
    pub url: String,
    pub source_name: String,
    pub title: String,
    pub content_preview: Option<String>,
    pub full_content: Option<String>,
    pub published_at: Option<String>,
    pub image_url: Option<String>,
    pub fetch_tier: Option<String>,
    pub status: String,
    pub created_at: String,
    /// Niches whose searches found this article.
    pub niche_ids: Vec<String>,
}

/// A news site the user does not want stories from: for one niche, or for all when
/// `niche_id` is `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedSource {
    pub id: i64,
    pub niche_id: Option<String>,
    pub domain: Option<String>,
    pub source_name: Option<String>,
}

impl BlockedSource {
    /// What the block shows as: the domain, else the outlet name.
    pub fn label(&self) -> String {
        self.domain
            .clone()
            .or_else(|| self.source_name.clone())
            .unwrap_or_default()
    }

    /// True when a story from `urls` (its link, the outlet's home page) or named
    /// `source_name` comes from this site. A domain also covers its subdomains.
    pub fn matches(&self, urls: &[&str], source_name: &str) -> bool {
        if let Some(domain) = self.domain.as_deref() {
            let hit = urls
                .iter()
                .filter_map(|u| site_domain(u))
                .any(|host| host == domain || host.ends_with(&format!(".{domain}")));
            if hit {
                return true;
            }
        }
        self.source_name.as_deref().is_some_and(|name| {
            !name.trim().is_empty() && name.trim().eq_ignore_ascii_case(source_name.trim())
        })
    }

    /// True for this niche's blocks and the blocks for every niche.
    pub fn applies_to(&self, niche_id: &str) -> bool {
        self.niche_id.as_deref().is_none_or(|id| id == niche_id)
    }
}

/// The site part of a web address or typed domain, lower case and without "www.":
/// "https://www.Prothomalo.com/x" and "prothomalo.com" both give "prothomalo.com".
/// Google News links give `None`, since they don't say which outlet a story is from.
pub fn site_domain(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let with_scheme = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("https://{raw}")
    };
    let host = url::Url::parse(&with_scheme)
        .ok()?
        .host_str()?
        .to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
    (host.contains('.') && host != "news.google.com").then_some(host)
}

/// An article linked to a niche that has no draft for that niche yet.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftCandidate {
    pub canonical_item_id: i64,
    pub niche_id: String,
    pub url: String,
    pub source_name: String,
    pub title: String,
    pub content: String,
}

/// Provider fallback chain and sampling settings for one LLM task.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmTaskSettings {
    pub task: String,
    /// Ordered `(provider, model)` pairs: primary, fallback, fallback2.
    pub chain: Vec<(LlmProvider, String)>,
    pub temperature: f32,
    pub max_tokens: u32,
    pub timeout_seconds: f64,
}

/// AI-generated draft content ready to be stored for Review Gate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewDraft {
    pub canonical_item_id: i64,
    pub niche_id: String,
    pub headline: String,
    pub body: String,
    pub social_hook: Option<String>,
    pub engagement_question: Option<String>,
    pub hashtags: Vec<String>,
}

/// One row of `system_secrets` for an AI provider (envelope still encrypted).
#[derive(Debug, Clone)]
pub struct AiSecretRecord {
    pub id: i64,
    pub provider: LlmProvider,
    pub secret_name: String,
    pub envelope_data: String,
    pub ext_data: Option<String>,
    pub usage_count: u64,
    /// Unix epoch ms until which the key is cooling down after an HTTP 429.
    pub rate_limit_reset_at: Option<i64>,
}

/// Display-safe view of a stored AI key (never contains the key itself).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiKeySummary {
    pub id: i64,
    pub provider: LlmProvider,
    pub secret_name: String,
    pub masked_id: String,
    pub account_id: Option<String>,
    pub usage_count: u64,
    pub is_active: bool,
    pub rate_limit_reset_at: Option<i64>,
    pub created_at: String,
}

/// One LLM call outcome for the `api_usage` telemetry table.
#[derive(Debug, Clone)]
pub struct ApiUsageRecord<'a> {
    pub niche_id: Option<&'a str>,
    pub provider: LlmProvider,
    pub model: &'a str,
    pub operation: &'a str,
    pub status: &'a str,
    pub total_tokens: u32,
    pub latency_ms: u64,
    pub error_msg: Option<&'a str>,
}

/// A reporting outlet and its article URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRef {
    pub name: String,
    pub url: String,
}

/// A published post whose story gained reporting outlets after it went live.
#[derive(Debug, Clone)]
pub struct LiveSourceSync {
    pub delivery_log_id: i64,
    pub draft_id: i64,
    pub page_row_id: String,
    pub fb_post_id: String,
    pub first_comment_id: Option<String>,
    pub caption_sent: String,
    pub sources_sent: usize,
    pub sources_now: usize,
}
