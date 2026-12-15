pub mod dates;
pub mod dedupe;
pub mod discovery;
pub mod google_news;

pub use google_news::{
    GoogleNewsBuiltUrl, GoogleNewsModifiers, GoogleNewsOptions, build_google_news_url,
    encode_google_news_query, resolve_locale,
};

use crate::domain::{Niche, NicheSearchTerm};

/// One Google News search for a term.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermSearch {
    /// Language searched in.
    pub language: String,
    /// The query: the term itself, or its translation.
    pub query: String,
    pub url: String,
}

/// Languages that hint at what a term is written in: the posting language, then the
/// niche's search languages.
pub fn search_hints(niche: &Niche) -> Vec<String> {
    let mut hints = vec![niche.target_language.clone()];
    hints.extend(niche.fetch_languages.iter().cloned());
    hints
}

/// The language a term is searched in: the one recorded for it, or a guess.
pub fn term_language(niche: &Niche, term: &NicheSearchTerm) -> String {
    match term.language.as_deref().and_then(crate::i18n::language) {
        Some(known) => known.code.to_string(),
        None => {
            let hints = search_hints(niche);
            let hints: Vec<&str> = hints.iter().map(String::as_str).collect();
            crate::i18n::guess_language(&term.term, &hints)
                .0
                .to_string()
        }
    }
}

/// Languages a niche's terms are translated into, or none when it searches each term
/// only in its own language. With none picked, the posting language is used.
pub fn other_search_languages(niche: &Niche) -> Vec<String> {
    if !niche.search_other_languages {
        return Vec::new();
    }
    crate::i18n::effective_fetch_languages(&niche.fetch_languages, &niche.target_language)
}

/// Builds the Google News RSS searches for a term: in its own language, plus (when the
/// niche searches other languages) its translation in each of those languages. Each uses
/// the edition closest to the niche's country. A language with no translation yet is
/// left out rather than searched with words its readers wouldn't use.
pub fn build_niche_search_urls(
    niche: &Niche,
    term: &NicheSearchTerm,
    translations: &[(String, String)],
) -> Vec<TermSearch> {
    let own = term_language(niche, term);
    let mut wanted = vec![(own.clone(), term.term.clone())];
    for language in other_search_languages(niche) {
        if language == own {
            continue;
        }
        if let Some((_, text)) = translations.iter().find(|(l, _)| *l == language) {
            wanted.push((language, text.clone()));
        }
    }
    wanted
        .into_iter()
        .filter_map(|(language, query)| {
            let edition = crate::i18n::news_edition(&language, &niche.target_country)?;
            let url = build_google_news_url(&GoogleNewsOptions {
                query: query.clone(),
                language: Some(edition.hl.to_string()),
                country: Some(edition.gl.to_string()),
                edition: Some(edition.ceid.to_string()),
                modifiers: Default::default(),
            })
            .url;
            Some(TermSearch {
                language,
                query,
                url,
            })
        })
        .collect()
}

/// Keywords a story must mention to be kept: the niche's own, plus their translations
/// when the niche searches other languages.
pub fn niche_keywords(db: &crate::db::Database, niche: &Niche) -> Vec<String> {
    let mut keywords = topic_keywords(niche);
    if niche.search_other_languages && !keywords.is_empty() {
        let own = keywords.clone();
        for (_, words) in db.keyword_translations(&niche.id, &own).unwrap_or_default() {
            for word in words {
                if word.chars().count() >= 2 && !keywords.contains(&word) {
                    keywords.push(word);
                }
            }
        }
    }
    keywords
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
    /// Stories skipped because they mention none of the niche's topic keywords.
    #[serde(default)]
    pub off_topic_skipped: usize,
    /// Stories skipped because their news site is blocked.
    #[serde(default)]
    pub blocked_skipped: usize,
    pub article_fetch_failures: usize,
    /// Articles whose Google News date was off from the publisher's own date.
    pub dates_corrected: usize,
    /// Headline-only articles saved earlier that were read again and filled in.
    #[serde(default)]
    pub articles_refreshed: usize,
    /// Searches in another language skipped because the term has no translation yet.
    #[serde(default)]
    pub searches_untranslated: usize,
    /// Searches Google News answered with no stories at all, as `"words" (language)`.
    #[serde(default)]
    pub empty_searches: Vec<String>,
    /// Active terms that can't be searched: their language has no Google News edition
    /// and nothing else is searched for them.
    #[serde(default)]
    pub terms_unsearchable: usize,
}

/// Runs one complete local ingestion pass over active niche search terms and optional RSS feeds.
/// Network work is asynchronous; database writes remain short, serialized SQLite operations.
pub async fn run_ingestion_once(
    db: &crate::db::Database,
    browser_override: Option<&str>,
) -> anyhow::Result<IngestionReport> {
    let client = http_client()?;
    let niches = db.list_niches()?;
    let sources = db.list_sources()?;
    let blocks = db.list_blocked_sources()?;
    let mut report = IngestionReport::default();

    // Search terms are first-class streams and inherit locale from their owning niche.
    for niche in niches.iter().filter(|n| n.is_active) {
        let keywords = niche_keywords(db, niche);
        let others = other_search_languages(niche);
        for term in db
            .list_search_terms(&niche.id)?
            .into_iter()
            .filter(|t| t.is_active)
        {
            let translations = if others.is_empty() {
                Vec::new()
            } else {
                db.search_term_translations(term.id)?
            };
            let searches = build_niche_search_urls(niche, &term, &translations);
            let own = term_language(niche, &term);
            report.searches_untranslated += others
                .iter()
                .filter(|l| **l != own && !searches.iter().any(|s| s.language == **l))
                .count();
            if searches.is_empty() {
                report.terms_unsearchable += 1;
            }
            for search in searches {
                let (seen, errors) = (report.items_seen, report.feed_errors);
                ingest_feed(
                    db,
                    &client,
                    &search.url,
                    &niche.name,
                    Some(niche),
                    &keywords,
                    &blocks,
                    "google_news",
                    browser_override,
                    &mut report,
                )
                .await?;
                if report.items_seen == seen && report.feed_errors == errors {
                    report.empty_searches.push(format!(
                        "\"{}\" ({})",
                        search.query,
                        crate::i18n::language_name(&search.language)
                    ));
                }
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
        let niche = source
            .niche_id
            .as_deref()
            .and_then(|id| niches.iter().find(|n| n.id == id));
        let keywords = niche.map(|n| niche_keywords(db, n)).unwrap_or_default();
        ingest_feed(
            db,
            &client,
            feed_url,
            &source.name,
            niche,
            &keywords,
            &blocks,
            "rss_feed",
            browser_override,
            &mut report,
        )
        .await?;
    }

    tracing::info!(
        feeds = report.feeds_checked,
        feed_errors = report.feed_errors,
        seen = report.items_seen,
        "search finished"
    );
    Ok(report)
}

#[allow(clippy::too_many_arguments)]
async fn ingest_feed(
    db: &crate::db::Database,
    client: &reqwest::Client,
    feed_url: &str,
    fallback_source: &str,
    niche: Option<&Niche>,
    keywords: &[String],
    blocks: &[crate::domain::BlockedSource],
    discovered_via: &str,
    browser_override: Option<&str>,
    report: &mut IngestionReport,
) -> anyhow::Result<()> {
    use crate::fetcher::is_google_news_url;
    use crate::parser::parse_feed_items;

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

    // Global blocks, plus this niche's own.
    let blocks: Vec<&crate::domain::BlockedSource> = blocks
        .iter()
        .filter(|b| niche.map_or(b.niche_id.is_none(), |n| b.applies_to(&n.id)))
        .collect();
    let blocked = |urls: &[&str], name: &str| blocks.iter().any(|b| b.matches(urls, name));

    // Bound per-feed work so one large feed cannot monopolize a manual run.
    // Article extraction remains sequential for now; the cap keeps latency predictable.
    // Google orders by relevance and gives up to 100, so without this the 20 read can be
    // old or off-topic while newer on-topic ones are never reached.
    let mut items = parse_feed_items(&xml);
    items.sort_by_cached_key(|item| {
        let when = item
            .published_at
            .as_deref()
            .and_then(dates::sort_timestamp)
            .unwrap_or(0);
        (
            !is_on_topic(keywords, &item.title_clean, None),
            std::cmp::Reverse(when),
        )
    });
    for item in items.into_iter().take(20) {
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
        // Check before the Google link is looked up, so a blocked site costs nothing.
        let feed_source = if item.source_name.trim().is_empty() {
            fallback_source
        } else {
            item.source_name.as_str()
        };
        if blocked(
            &[item.source_url.as_deref().unwrap_or(""), &absolute_item_url],
            feed_source,
        ) {
            report.blocked_skipped += 1;
            continue;
        }
        let resolved = resolve_with_retry(client, &absolute_item_url).await;
        let mut canonical_url = resolved.trim().to_string();
        if let Ok(mut parsed) = url::Url::parse(&canonical_url) {
            parsed.set_fragment(None);
            canonical_url = parsed.to_string();
        }
        if canonical_url.is_empty() {
            continue;
        }
        if blocked(&[&canonical_url], feed_source) {
            report.blocked_skipped += 1;
            continue;
        }

        // Already saved with its full text: just link it to this niche, don't fetch again.
        // A saved headline-only entry is read again and filled in.
        // An earlier run may have saved it under the Google link when the lookup failed.
        let known = match db.canonical_item_by_hash(&crate::db::url_hash(&canonical_url))? {
            Some(found) => Some(found),
            None => db.canonical_item_by_hash(&crate::db::url_hash(&absolute_item_url))?,
        };
        if let Some((id, _, true)) = known {
            // By its own hash: it may be saved under the Google link.
            if let Some(niche) = niche
                && let Some(hash) = db.canonical_item_hash(id)?
            {
                db.link_item_to_niche(&hash, &niche.id, discovered_via)?;
            }
            report.duplicates_skipped += 1;
            continue;
        }
        if let Some((id, _, false)) = known
            && !is_google_news_url(&canonical_url)
        {
            if refetch_article(db, client, id, browser_override)
                .await
                .unwrap_or(false)
            {
                report.articles_refreshed += 1;
            }
            if let Some(niche) = niche
                && let Some(hash) = db.canonical_item_hash(id)?
            {
                db.link_item_to_niche(&hash, &niche.id, discovered_via)?;
            }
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
            let (fetched, extracted) =
                fetch_article(client, &canonical_url, browser_override).await;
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

        if blocked(&[&canonical_url], &source_name) {
            report.blocked_skipped += 1;
            continue;
        }

        // Google News matches loosely (any word of the term, related stories), so a story
        // must mention one of the niche's keywords to be kept.
        if niche.is_some() && !is_on_topic(keywords, &title_clean, content.as_deref()) {
            report.off_topic_skipped += 1;
            continue;
        }

        let dates = dates::reconcile(
            feed_date.as_deref(),
            publisher_date.as_deref(),
            chrono::Utc::now(),
        );
        if dates.feed_was_wrong {
            report.dates_corrected += 1;
        }
        let published = dates.published_at;
        let url_hash = crate::db::url_hash(&canonical_url);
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

/// The niche's keywords that work as an on-topic check. A keyword that only repeats the
/// niche's name is ignored, so a niche without real keywords keeps everything.
pub fn topic_keywords(niche: &Niche) -> Vec<String> {
    let name = niche.name.trim().to_lowercase();
    niche
        .topic_keywords
        .iter()
        .flat_map(|k| k.split([',', '،', ';']))
        .map(|k| k.trim().trim_matches('"').to_lowercase())
        .filter(|k| k.chars().count() >= 2 && *k != name)
        .collect()
}

/// True when the headline or the opening of the story mentions one of `keywords`
/// (lowercase, from [`niche_keywords`]). A phrase also counts when the headline has all
/// its words in another order. No keywords means every story is on topic.
pub fn is_on_topic(keywords: &[String], title: &str, text: Option<&str>) -> bool {
    if keywords.is_empty() {
        return true;
    }
    let opening: String = text.unwrap_or("").chars().take(2000).collect();
    let title = plain_letters(&title.to_lowercase());
    let opening = plain_letters(&opening.to_lowercase());
    keywords.iter().any(|k| {
        let k = plain_letters(k);
        title.contains(&k)
            || opening.contains(&k)
            || (k.contains(' ') && k.split_whitespace().all(|word| title.contains(word)))
    })
}

/// Bengali য়, ড় and ঢ় can be typed as one character or as a letter plus a dot, and look
/// the same. Writes them one way and drops invisible joiners, so both compare equal.
fn plain_letters(text: &str) -> String {
    text.replace('\u{9df}', "\u{9af}\u{9bc}")
        .replace('\u{9dc}', "\u{9a1}\u{9bc}")
        .replace('\u{9dd}', "\u{9a2}\u{9bc}")
        .replace(['\u{200c}', '\u{200d}'], "")
}

/// Google sometimes refuses a burst of link lookups; one more try after a pause usually
/// gets the publisher's address.
async fn resolve_with_retry(client: &reqwest::Client, url: &str) -> String {
    use crate::fetcher::{is_google_news_url, resolve_google_news_url};
    let first = resolve_google_news_url(client, url).await;
    if !is_google_news_url(&first) {
        return first;
    }
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    resolve_google_news_url(client, url).await
}

/// Reads a saved article again with the current reader and stores the result. Used for
/// articles saved before the reader improved and for headline-only entries. Returns true
/// when full text was found.
pub async fn refetch_article(
    db: &crate::db::Database,
    client: &reqwest::Client,
    id: i64,
    browser_override: Option<&str>,
) -> anyhow::Result<bool> {
    let (url, feed_date) = db
        .canonical_item_url(id)?
        .ok_or_else(|| anyhow::anyhow!("article was removed"))?;
    let url = resolve_with_retry(client, &url).await;
    if crate::fetcher::is_google_news_url(&url) {
        anyhow::bail!("Google News would not give the publisher's link. Try again in a minute.");
    }
    let (fetched, extracted) = fetch_article(client, &url, browser_override).await;
    let article = extracted?;
    let text = Some(article.article_text.trim()).filter(|t| !t.is_empty());
    let published = dates::reconcile(
        feed_date.as_deref(),
        article.published_at.as_deref(),
        chrono::Utc::now(),
    )
    .published_at;
    db.update_canonical_content(
        id,
        article
            .canonical_url
            .as_deref()
            .filter(|u| !u.is_empty())
            .unwrap_or(&url),
        article
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty()),
        text,
        published.as_deref(),
        article.lead_image.as_deref(),
        article.site_name.as_deref(),
        fetched.tier_used,
    )?;
    Ok(text.is_some())
}

/// A client set up the way ingestion uses it.
pub fn http_client() -> anyhow::Result<reqwest::Client> {
    use std::time::Duration;
    Ok(reqwest::Client::builder()
        .user_agent("Syndicate/0.1 (+local content research)")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .redirect(reqwest::redirect::Policy::limited(8))
        .build()?)
}

/// A page that only says access was refused ("Access Denied", "Just a moment...") is not
/// the story; the feed's headline is kept instead.
fn reject_block_page(
    article: crate::extraction::ExtractedArticle,
) -> anyhow::Result<crate::extraction::ExtractedArticle> {
    static BLOCKED: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)^(?:access denied|just a moment|attention required|403 forbidden|forbidden|request blocked|are you a robot|captcha|error 40[34]|page not found|404)\b").unwrap()
    });
    let title = article.title.as_deref().unwrap_or("").trim();
    if BLOCKED.is_match(title) && article.article_text.chars().count() < 600 {
        anyhow::bail!("the site refused the request ({title})");
    }
    Ok(article)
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
    let mut extracted = extract_article(&fetched.html, url).and_then(reject_block_page);
    let thin = extracted
        .as_ref()
        .map_or(true, |a| a.article_text.chars().count() < 300);
    if thin && let Some(amp) = amp_url(&fetched.html, url) {
        let amp_fetch = fetch_with_local_fallback(client, &amp, browser_override).await;
        if let Ok(amp_article) = extract_article(&amp_fetch.html, &amp).and_then(reject_block_page)
        {
            let longer = extracted.as_ref().map_or(true, |a| {
                amp_article.article_text.len() > a.article_text.len()
            });
            if longer {
                extracted = Ok(amp_article);
                fetched.tier_used = "amp_page";
            }
        }
    }
    (fetched, extracted)
}

#[cfg(test)]
mod tests {
    use crate::domain::{Niche, NicheSearchTerm};

    fn niche(keywords: &[&str]) -> Niche {
        Niche {
            id: "n".into(),
            name: "BD Job Syndicate".into(),
            slug: "n".into(),
            description: None,
            topic_keywords: keywords.iter().map(|k| k.to_string()).collect(),
            target_language: "bn".into(),
            target_country: "BD".into(),
            fetch_languages: Vec::new(),
            search_other_languages: false,
            tone_style: String::new(),
            default_hashtags: Vec::new(),
            max_hashtags: 0,
            source_attribution_label: String::new(),
            first_comment_sources: false,
            is_active: true,
        }
    }

    #[test]
    fn keeps_only_stories_that_mention_a_keyword() {
        let on_topic = |n: &Niche, title: &str, text: Option<&str>| {
            super::is_on_topic(&super::topic_keywords(n), title, text)
        };
        // Only the niche's name as a keyword: no check.
        assert!(on_topic(
            &niche(&["BD Job Syndicate"]),
            "School summer holidays",
            None
        ));
        let jobs = niche(&["নিয়োগ", "job circular, বিসিএস"]);
        assert!(on_topic(&jobs, "শিক্ষক নিয়োগ নীতিমালায় পরিবর্তন", None));
        assert!(on_topic(&jobs, "Update", Some("The Job Circular is out")));
        // The same word typed with the one-character and the two-character letter.
        assert!(on_topic(
            &niche(&["নি\u{9df}োগ"]),
            "শিক্ষক নি\u{9af}\u{9bc}োগ",
            None
        ));
        assert!(on_topic(&jobs, "New circular for a bank job", None));
        assert!(!on_topic(
            &jobs,
            "Budget",
            Some("A circular on a new job rule")
        ));
        assert!(on_topic(&jobs, "৫০তম বিসিএসের ফল", None));
        assert!(!on_topic(
            &jobs,
            "Summer Vacation, School",
            Some("ছুটি নিয়ে নতুন নিয়ম")
        ));
    }

    fn term(text: &str, language: Option<&str>) -> NicheSearchTerm {
        NicheSearchTerm {
            id: 1,
            niche_id: "n".into(),
            term: text.into(),
            language: language.map(str::to_string),
            language_set_by: String::new(),
            is_active: true,
            poll_interval_minutes: 30,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn searches_a_term_in_its_own_language_unless_asked_for_more() {
        let mut n = niche(&[]);
        n.fetch_languages = vec!["bn".into(), "hi".into(), "en".into()];
        let t = term("Job Syndicate BD", None);
        let translations = vec![("bn".to_string(), "চাকরি সিন্ডিকেট বাংলাদেশ".to_string())];

        // Off: English only, in the edition nearest Bangladesh.
        let searches = super::build_niche_search_urls(&n, &t, &translations);
        assert_eq!(searches.len(), 1);
        assert_eq!(searches[0].language, "en");
        assert!(
            searches[0].url.contains("ceid=IN:en"),
            "{}",
            searches[0].url
        );
        assert!(searches[0].url.contains("q=Job"));

        // On: plus the Bengali translation; Hindi waits for its translation.
        n.search_other_languages = true;
        let searches = super::build_niche_search_urls(&n, &t, &translations);
        let langs: Vec<&str> = searches.iter().map(|s| s.language.as_str()).collect();
        assert_eq!(langs, vec!["en", "bn"]);
        assert_eq!(searches[1].query, "চাকরি সিন্ডিকেট বাংলাদেশ");
        assert!(searches[1].url.contains("ceid=BD:bn"));

        // A term in a language without an edition is only searched through translations.
        let urdu = term("نوکری کی خبریں", Some("ur"));
        assert!(super::build_niche_search_urls(&n, &urdu, &[]).is_empty());
    }
}
