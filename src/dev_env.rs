//! Development settings from a `.env` file.
//!
//! Debug builds read `.env` from the working folder (or a parent) at start-up, copy the
//! keys below into the encrypted vault and apply the development search settings, so a
//! developer doesn't have to set them up through the UI after every fresh data folder.
//! Release builds never read `.env`.
//! `.env` is git-ignored; `.env.example` lists the variables.

use std::sync::Arc;

use crate::db::Database;
use crate::domain::LlmProvider;

/// Loads `.env` into the process environment (debug builds only).
pub fn load() {
    if cfg!(debug_assertions) {
        match dotenvy::dotenv() {
            Ok(path) => tracing::info!(path = %path.display(), "loaded development .env"),
            Err(e) if e.not_found() => {}
            Err(e) => tracing::warn!(error = %e, "could not read .env"),
        }
    }
}

/// Values may hold several keys separated by commas, which are rotated like any others.
fn keys(var: &str) -> Vec<String> {
    std::env::var(var)
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_string)
        .collect()
}

/// Copies `.env` keys into the vault as `env-<provider>-N`, replacing the copies made last
/// time, so editing `.env` and restarting is enough. Debug builds only.
pub fn import_secrets(db: &Database, master_key: &str) -> Vec<String> {
    let mut imported = Vec::new();
    if !cfg!(debug_assertions) {
        return imported;
    }
    let account = std::env::var("SYNDICATE_CLOUDFLARE_ACCOUNT_ID")
        .ok()
        .filter(|v| !v.trim().is_empty());
    for (provider, var) in [
        (LlmProvider::Groq, "SYNDICATE_GROQ_API_KEY"),
        (LlmProvider::Gemini, "SYNDICATE_GEMINI_API_KEY"),
        (LlmProvider::Cloudflare, "SYNDICATE_CLOUDFLARE_API_TOKEN"),
    ] {
        let values = keys(var);
        if values.is_empty() {
            continue;
        }
        if let Err(e) = db.delete_ai_secrets_with_prefix(provider, "env-") {
            tracing::warn!(error = %e, "could not clear old .env keys");
            continue;
        }
        for (ix, key) in values.iter().enumerate() {
            let ext = (provider == LlmProvider::Cloudflare)
                .then(|| {
                    account
                        .as_ref()
                        .map(|a| serde_json::json!({ "account_id": a.trim() }))
                })
                .flatten();
            let label = format!("env-{}-{}", provider.as_str(), ix + 1);
            match db.save_ai_secret(provider, &label, key, master_key, ext.as_ref()) {
                Ok(_) => imported.push(label),
                Err(e) => tracing::warn!(error = %e, var, "could not store .env key"),
            }
        }
    }
    let app_id = std::env::var("SYNDICATE_FACEBOOK_APP_ID").unwrap_or_default();
    let app_secret = std::env::var("SYNDICATE_FACEBOOK_APP_SECRET").unwrap_or_default();
    if !app_id.trim().is_empty() && !app_secret.trim().is_empty() {
        match db.save_facebook_app(&app_id, &app_secret, master_key) {
            Ok(()) => imported.push("facebook-app".into()),
            Err(e) => tracing::warn!(error = %e, "could not store .env Meta app"),
        }
    }
    imported
}

/// Connects the Page(s) for `SYNDICATE_FACEBOOK_TOKEN` (a Page or user token) in the
/// background when no Page is connected yet. Debug builds only.
pub fn connect_facebook_token(
    runtime: &tokio::runtime::Runtime,
    db: Arc<Database>,
    master_key: Arc<String>,
) {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some(token) = std::env::var("SYNDICATE_FACEBOOK_TOKEN")
        .ok()
        .filter(|t| !t.trim().is_empty())
    else {
        return;
    };
    if db.list_facebook_pages().is_ok_and(|p| !p.is_empty()) {
        return;
    }
    runtime.spawn(async move {
        let niche = db.list_niches().ok().and_then(|n| n.first().map(|n| n.id.clone()));
        match crate::publisher::connect::connect_token(db, master_key, niche, token).await {
            Ok(done) => tracing::info!(pages = ?done.pages, long_lived = done.long_lived, "connected .env Facebook token"),
            Err(e) => tracing::warn!(error = %e, "could not connect .env Facebook token"),
        }
    });
}

/// Search settings for development, from `.env`, applied to one niche at start-up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DevSearch {
    /// The niche to set up (name, slug or id); the first niche when unset.
    pub niche: Option<String>,
    /// Search terms. They become the niche's active terms; its other terms are paused.
    pub terms: Vec<String>,
    /// Topic keywords, replacing the niche's when set.
    pub keywords: Option<Vec<String>>,
    /// Languages to translate the terms into. `Some(empty)` turns translation off.
    pub languages: Option<Vec<String>>,
}

fn env_value(var: &str) -> Option<String> {
    std::env::var(var)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn split_on(value: &str, separators: &[char]) -> Vec<String> {
    value
        .split(separators)
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

impl DevSearch {
    /// Reads `SYNDICATE_DEV_NICHE`, `SYNDICATE_DEV_SEARCH_TERMS` (separated by `;`),
    /// `SYNDICATE_DEV_TOPIC_KEYWORDS` (by commas) and `SYNDICATE_DEV_SEARCH_LANGUAGES`
    /// (codes by commas, or `none`).
    pub fn from_env() -> Self {
        Self {
            niche: env_value("SYNDICATE_DEV_NICHE"),
            terms: env_value("SYNDICATE_DEV_SEARCH_TERMS")
                .map(|v| split_on(&v, &[';', '\n']))
                .unwrap_or_default(),
            keywords: env_value("SYNDICATE_DEV_TOPIC_KEYWORDS").map(|v| split_on(&v, &[',', '،'])),
            languages: env_value("SYNDICATE_DEV_SEARCH_LANGUAGES").map(|v| {
                if v.eq_ignore_ascii_case("none") || v.eq_ignore_ascii_case("off") {
                    Vec::new()
                } else {
                    split_on(&v, &[',', ' '])
                }
            }),
        }
    }

    fn is_empty(&self) -> bool {
        self.terms.is_empty() && self.keywords.is_none() && self.languages.is_none()
    }
}

/// Applies the `.env` search settings (debug builds only). Returns the niche's name
/// when something was applied.
pub fn apply_search_settings(db: &Database) -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let dev = DevSearch::from_env();
    match apply_dev_search(db, &dev) {
        Ok(applied) => applied,
        Err(e) => {
            tracing::warn!(error = %e, "could not apply .env search settings");
            None
        }
    }
}

/// Makes `dev.terms` the niche's active search terms (its other terms are paused, not
/// deleted) and sets its keywords and search languages when given.
pub fn apply_dev_search(db: &Database, dev: &DevSearch) -> anyhow::Result<Option<String>> {
    if dev.is_empty() {
        return Ok(None);
    }
    let niches = db.list_niches()?;
    let niche = match dev.niche.as_deref() {
        Some(wanted) => niches.iter().find(|n| {
            n.name.eq_ignore_ascii_case(wanted)
                || n.slug.eq_ignore_ascii_case(wanted)
                || n.id == wanted
        }),
        None => niches.first(),
    };
    let Some(mut niche) = niche.cloned() else {
        anyhow::bail!(
            "no niche called {:?}; create it in the app first",
            dev.niche.as_deref().unwrap_or("")
        );
    };

    let mut changed = false;
    if let Some(keywords) = &dev.keywords
        && *keywords != niche.topic_keywords
    {
        niche.topic_keywords = keywords.clone();
        changed = true;
    }
    if let Some(languages) = &dev.languages {
        let on = !languages.is_empty();
        let codes: Vec<String> = languages
            .iter()
            .filter_map(|c| crate::i18n::language(c))
            .map(|l| l.code.to_string())
            .collect();
        if niche.search_other_languages != on || (on && niche.fetch_languages != codes) {
            niche.search_other_languages = on;
            if on {
                niche.fetch_languages = codes;
            }
            changed = true;
        }
    }
    if changed {
        db.save_niche(&niche)?;
    }

    if !dev.terms.is_empty() {
        let existing = db.list_search_terms(&niche.id)?;
        for term in &existing {
            let wanted = dev.terms.iter().any(|t| t.eq_ignore_ascii_case(&term.term));
            if term.is_active != wanted {
                db.set_search_term_active(term.id, wanted)?;
            }
        }
        for text in &dev.terms {
            if !existing.iter().any(|t| t.term.eq_ignore_ascii_case(text)) {
                db.save_search_term(&crate::domain::NicheSearchTerm {
                    id: 0,
                    niche_id: niche.id.clone(),
                    term: text.clone(),
                    language: None,
                    language_set_by: String::new(),
                    is_active: true,
                    poll_interval_minutes: 30,
                    created_at: String::new(),
                    updated_at: String::new(),
                })?;
            }
        }
    }
    Ok(Some(niche.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_search_settings_set_up_the_niche() {
        let db = Database::open_in_memory().unwrap();
        let niche = db.list_niches().unwrap()[0].clone();
        let dev = DevSearch {
            niche: None,
            terms: vec!["Job Syndicate BD".into()],
            keywords: Some(vec!["চাকরি".into(), "job circular".into()]),
            languages: Some(vec!["bn".into(), "hi".into()]),
        };
        assert_eq!(
            apply_dev_search(&db, &dev).unwrap(),
            Some(niche.name.clone())
        );
        // Running again changes nothing.
        apply_dev_search(&db, &dev).unwrap();

        let terms = db.list_search_terms(&niche.id).unwrap();
        let active: Vec<&str> = terms
            .iter()
            .filter(|t| t.is_active)
            .map(|t| t.term.as_str())
            .collect();
        assert_eq!(active, vec!["Job Syndicate BD"]);
        assert!(
            terms
                .iter()
                .all(|t| t.is_active || t.term != "Job Syndicate BD")
        );
        let saved = db.list_niches().unwrap()[0].clone();
        assert!(saved.search_other_languages);
        assert_eq!(saved.fetch_languages, vec!["bn", "hi"]);
        assert_eq!(saved.topic_keywords, vec!["চাকরি", "job circular"]);

        let off = DevSearch {
            languages: Some(Vec::new()),
            ..DevSearch::default()
        };
        apply_dev_search(&db, &off).unwrap();
        assert!(!db.list_niches().unwrap()[0].search_other_languages);

        let missing = DevSearch {
            niche: Some("No such niche".into()),
            terms: vec!["x".into()],
            ..DevSearch::default()
        };
        assert!(apply_dev_search(&db, &missing).is_err());
    }
}
