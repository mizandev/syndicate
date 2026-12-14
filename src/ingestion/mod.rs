pub mod dates;
pub mod dedupe;
pub mod discovery;
pub mod google_news;

pub use google_news::{
    GoogleNewsBuiltUrl, GoogleNewsModifiers, GoogleNewsOptions, build_google_news_url,
    encode_google_news_query, resolve_locale,
};

use crate::domain::{Niche, NicheSearchTerm};

/// Builds the Google News RSS streams for a niche search term: one per language the
/// niche searches in, each using the verified edition closest to the niche's country.
pub fn build_niche_search_urls(niche: &Niche, term: &NicheSearchTerm) -> Vec<String> {
    crate::i18n::effective_fetch_languages(&niche.fetch_languages, &niche.target_language)
        .iter()
        .filter_map(|code| crate::i18n::news_edition(code, &niche.target_country))
        .map(|edition| {
            build_google_news_url(&GoogleNewsOptions {
                query: term.term.clone(),
                language: Some(edition.hl.to_string()),
                country: Some(edition.gl.to_string()),
                edition: Some(edition.ceid.to_string()),
                modifiers: Default::default(),
            })
            .url
        })
        .collect()
}

/// Result summary for one manual or scheduled ingestion pass.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct IngestionReport {
    pub feeds_checked: usize,
    pub feed_errors: usize,
    pub items_seen: usize,
    pub articles_saved: usize,
    pub duplicates_skipped: usize,
    /// New articles recognised as the same story from another outlet and merged.
    pub stories_merged: usize,
    pub article_fetch_failures: usize,
    /// Articles whose Google News date was off from the publisher's own date.
    pub dates_corrected: usize,
}

/// Runs one complete local ingestion pass over active niche search terms and optional RSS feeds.
/// Network work is asynchronous; database writes remain short, serialized SQLite operations.
pub async fn run_ingestion_once(
    db: &crate::db::Database,
    browser_override: Option<&str>,
) -> anyhow::Result<IngestionReport> {
    use std::time::Duration;

    let client = reqwest::Client::builder()
        .user_agent("Syndicate/0.1 (+local content research)")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .redirect(reqwest::redirect::Policy::limited(8))
        .build()?;
    let niches = db.list_niches()?;
    let sources = db.list_sources()?;
    let mut report = IngestionReport::default();

    // Search terms are first-class streams and inherit locale from their owning niche.
    for niche in niches.iter().filter(|n| n.is_active) {
        for term in db
            .list_search_terms(&niche.id)?
            .into_iter()
            .filter(|t| t.is_active)
        {
            for feed_url in build_niche_search_urls(niche, &term) {
                ingest_feed(
                    db,
                    &client,
                    &feed_url,
                    &niche.name,
                    Some(niche),
                    "google_news",
                    browser_override,
                    &mut report,
                )
                .await?;
            }
        }
    }

    // Direct RSS/Atom feeds are additive; Google News remains the default provider.
    for source in sources
        .iter()
        .filter(|s| s.is_active && s.feed_url.is_some())
    {
        if let Some(niche_id) = source.niche_id.as_deref()
            && !niches.iter().any(|n| n.id == niche_id && n.is_active)
        {
            continue;
        }
        let Some(feed_url) = source.feed_url.as_deref() else {
            continue;
        };
        ingest_feed(
            db,
            &client,
            feed_url,
            &source.name,
            source
                .niche_id
                .as_deref()
                .and_then(|id| niches.iter().find(|n| n.id == id)),
            "rss_feed",
            browser_override,
            &mut report,
        )
        .await?;
    }

    Ok(report)
}

#[allow(clippy::too_many_arguments)]
async fn ingest_feed(
    db: &crate::db::Database,
    client: &reqwest::Client,
    feed_url: &str,
    fallback_source: &str,
    niche: Option<&Niche>,
    discovered_via: &str,
    browser_override: Option<&str>,
    report: &mut IngestionReport,
) -> anyhow::Result<()> {
    use crate::fetcher::{is_google_news_url, resolve_google_news_url};
    use crate::parser::parse_feed_items;
    use sha2::{Digest, Sha256};

    report.feeds_checked += 1;
    let response = match client.get(feed_url).send().await {
        Ok(response) if response.status().is_success() => response,
        Ok(response) => {
            report.feed_errors += 1;
            tracing::warn!(url = feed_url, status = %response.status(), "RSS feed request failed");
            return Ok(());
        }
        Err(error) => {
            report.feed_errors += 1;
            tracing::warn!(url = feed_url, error = %error, "RSS feed request failed");
            return Ok(());
        }
    };
    let xml = match response.text().await {
        Ok(xml) => xml,
        Err(error) => {
            report.feed_errors += 1;
            tracing::warn!(url = feed_url, error = %error, "RSS feed body could not be read");
            return Ok(());
        }
    };

    // Bound per-feed work so one large feed cannot monopolize a manual run.
    // Article extraction remains sequential for now; the cap keeps latency predictable.
    for item in parse_feed_items(&xml).into_iter().take(20) {
        report.items_seen += 1;
        let feed_base = match url::Url::parse(feed_url) {
            Ok(base) => base,
            Err(_) => continue,
        };
        let absolute_item_url = match url::Url::parse(&item.link) {
            Ok(url) => url.to_string(),
            Err(_) => match feed_base.join(&item.link) {
                Ok(url) => url.to_string(),
                Err(_) => continue,
            },
        };
        let resolved = resolve_google_news_url(client, &absolute_item_url).await;
        let mut canonical_url = resolved.trim().to_string();
        if let Ok(mut parsed) = url::Url::parse(&canonical_url) {
            parsed.set_fragment(None);
            canonical_url = parsed.to_string();
        }
        if canonical_url.is_empty() {
            continue;
        }

        let mut content = item
            .summary
            .as_deref()
            .map(crate::parser::rss::summary_to_plain_text)
            .filter(|text| !text.is_empty());
        let mut image = None;
        let feed_date = item.published_at.clone();
        let mut publisher_date = None;
        let mut source_name = if item.source_name.trim().is_empty() {
            fallback_source.to_string()
        } else {
            item.source_name.clone()
        };
        let mut title_clean = item.title_clean.clone();
        let mut fetch_tier = "feed_metadata".to_string();
        let mut status = "new".to_string();

        if !is_google_news_url(&canonical_url) {
            let (fetched, extracted) = fetch_article(client, &canonical_url, browser_override).await;
            if !fetched.html.is_empty() {
                match extracted {
                    Ok(article) => {
                        if let Some(url) = article.canonical_url.as_deref()
                            && !url.is_empty()
                        {
                            canonical_url = url.to_string();
                        }
                        if let Some(title) = article.title.as_deref()
                            && !title.trim().is_empty()
                        {
                            title_clean = title.trim().to_string();
                        }
                        if !article.article_text.trim().is_empty() {
                            content = Some(article.article_text);
                            status = "enriched".to_string();
                        }
                        image = article.lead_image;
                        publisher_date = article.published_at;
                        source_name = article.site_name.unwrap_or(source_name);
                        fetch_tier = fetched.tier_used.to_string();
                    }
                    Err(_) => {
                        report.article_fetch_failures += 1;
                        fetch_tier = format!("{}:extraction_failed", fetched.tier_used);
                    }
                }
            } else {
                report.article_fetch_failures += 1;
                fetch_tier = fetched.tier_used.to_string();
            }
        }

        let dates = dates::reconcile(feed_date.as_deref(), publisher_date.as_deref(), chrono::Utc::now());
        if dates.feed_was_wrong {
            report.dates_corrected += 1;
        }
        let published = dates.published_at;
        let digest = Sha256::digest(canonical_url.as_bytes());
        let url_hash = digest
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let saved = db.save_canonical_item(
            &canonical_url,
            &url_hash,
            &source_name,
            &item.title_raw,
            &title_clean,
            content.as_deref().filter(|s| !s.trim().is_empty()),
            published.as_deref(),
            image.as_deref(),
            Some(&fetch_tier),
            &status,
        )?;
        // Link even when the URL was already known: another niche may have found it first.
        if let Some(niche) = niche {
            db.link_item_to_niche(&url_hash, &niche.id, discovered_via)?;
            if saved && merge_if_duplicate_story(db, niche, &url_hash, &title_clean)? {
                report.stories_merged += 1;
            }
        }
        if saved {
            report.articles_saved += 1;
        } else {
            report.duplicates_skipped += 1;
        }
    }
    Ok(())
}

/// Compares a newly saved article's title with the niche's recent stories and, on a
/// fuzzy match, files it under the existing story as an extra source.
fn merge_if_duplicate_story(
    db: &crate::db::Database,
    niche: &Niche,
    url_hash: &str,
    title: &str,
) -> anyhow::Result<bool> {
    let threshold =
        dedupe::threshold_from_setting(db.get_setting("dedupe.fuzzy_threshold")?.as_deref());
    let window_hours = db
        .get_setting("dedupe.window_hours")?
        .and_then(|v| v.trim().parse::<i64>().ok())
        .unwrap_or(72);
    let existing = db.recent_story_titles(&niche.id, window_hours, url_hash)?;
    let stopwords = dedupe::build_stopwords(&niche.topic_keywords);
    let found = dedupe::find_duplicate(
        title,
        existing.iter().map(|(id, t)| (*id, t.as_str())),
        threshold,
        &stopwords,
    );
    match found {
        Some((parent_id, score)) => db.attach_duplicate(url_hash, parent_id, score),
        None => Ok(false),
    }
}

/// Fetches a story page and extracts it. When the page yields little text (script-built
/// pages) and links an AMP copy, the AMP copy is used if it gives more.
pub async fn fetch_article(
    client: &reqwest::Client,
    url: &str,
    browser_override: Option<&str>,
) -> (
    crate::fetcher::FetchResult,
    anyhow::Result<crate::extraction::ExtractedArticle>,
) {
    use crate::extraction::{amp_url, extract_article};
    use crate::fetcher::fetch_with_local_fallback;
    let mut fetched = fetch_with_local_fallback(client, url, browser_override).await;
    if fetched.html.is_empty() {
        return (fetched, Err(anyhow::anyhow!("page could not be fetched")));
    }
    let mut extracted = extract_article(&fetched.html, url);
    let thin = extracted
        .as_ref()
        .map_or(true, |a| a.article_text.chars().count() < 300);
    if thin && let Some(amp) = amp_url(&fetched.html, url) {
        let amp_fetch = fetch_with_local_fallback(client, &amp, browser_override).await;
        if let Ok(amp_article) = extract_article(&amp_fetch.html, &amp) {
            let longer = extracted
                .as_ref()
                .map_or(true, |a| amp_article.article_text.len() > a.article_text.len());
            if longer {
                extracted = Ok(amp_article);
                fetched.tier_used = "amp_page";
            }
        }
    }
    (fetched, extracted)
}
