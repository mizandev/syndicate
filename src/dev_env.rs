//! Development secrets from a `.env` file.
//!
//! Debug builds read `.env` from the working folder (or a parent) at start-up and copy
//! the keys below into the encrypted vault, so a developer doesn't have to set them up
//! through the UI after every fresh data folder. Release builds never read `.env`.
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
