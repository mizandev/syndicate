//! Tries multilingual search end to end without touching the app's library: translates
//! search terms with the AI keys from `.env`, then searches each Google News edition and
//! shows how many stories the on-topic check keeps.
//!
//! ```text
//! cargo run --example search_languages                      # the .env search settings
//! cargo run --example search_languages -- "job fair" bn hi  # a term and languages
//! ```
//!
//! Uses an in-memory database, so nothing is saved.

use std::sync::Arc;

use syndicate::ai::{AccountPool, prepare_search_terms};
use syndicate::db::Database;
use syndicate::dev_env::{self, DevSearch};
use syndicate::ingestion::{build_niche_search_urls, is_on_topic, niche_keywords, term_language};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dev_env::load();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut dev = DevSearch::from_env();
    if let Some((term, languages)) = args.split_first() {
        dev.terms = vec![term.clone()];
        dev.languages = Some(languages.to_vec());
    }
    if dev.terms.is_empty() {
        anyhow::bail!("give a search term, or set SYNDICATE_DEV_SEARCH_TERMS in .env");
    }
    dev.niche = None;

    let db = Arc::new(Database::open_in_memory()?);
    let master_key = "example-only-master-key-not-stored";
    let keys = dev_env::import_secrets(&db, master_key);
    println!("AI keys from .env: {}", keys.len());
    let mut niche = db.list_niches()?[0].clone();
    niche.name = "Job Syndicate BD".into();
    niche.description = Some("Job circulars and career news for Bangladesh.".into());
    niche.target_language = "bn".into();
    niche.target_country = "BD".into();
    db.save_niche(&niche)?;
    dev_env::apply_dev_search(&db, &dev)?;
    let niche = db.list_niches()?[0].clone();

    let started = std::time::Instant::now();
    let report = prepare_search_terms(&db, &AccountPool::new(), Some(master_key), None).await?;
    println!(
        "Translation: {} translations, {} languages checked, keywords in {} languages, {} failed {:?} ({:.1}s)",
        report.translations,
        report.languages_checked,
        report.keyword_languages,
        report.failed,
        report.last_error,
        started.elapsed().as_secs_f32()
    );
    let keywords = niche_keywords(&db, &niche);
    println!("On-topic keywords: {}", keywords.join(", "));

    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .build()?;
    for term in db
        .list_search_terms(&niche.id)?
        .into_iter()
        .filter(|t| t.is_active)
    {
        println!(
            "\nTerm {:?}: written in {} ({})",
            term.term,
            term_language(&niche, &term),
            term.language_set_by
        );
        let translations = db.search_term_translations(term.id)?;
        for search in build_niche_search_urls(&niche, &term, &translations) {
            let xml = client.get(&search.url).send().await?.text().await?;
            let items = syndicate::parser::parse_feed_items(&xml);
            let kept: Vec<_> = items
                .iter()
                .filter(|i| is_on_topic(&keywords, &i.title_clean, None))
                .collect();
            println!(
                "  [{}] {:?}: {} stories, {} mention a keyword in the headline",
                search.language,
                search.query,
                items.len(),
                kept.len()
            );
            for item in kept.iter().take(3) {
                println!("      - {}", item.title_clean);
            }
        }
    }
    Ok(())
}
