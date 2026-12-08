pub mod discovery;
pub mod google_news;

pub use google_news::{
    GoogleNewsBuiltUrl, GoogleNewsModifiers, GoogleNewsOptions, build_google_news_url,
    encode_google_news_query, resolve_locale,
};

use crate::domain::{Niche, NicheSearchTerm};

/// Builds the default Google News RSS stream for a niche search term.
/// Search terms inherit the niche's country and editorial language.
pub fn build_niche_search_url(niche: &Niche, term: &NicheSearchTerm) -> String {
    build_google_news_url(&GoogleNewsOptions {
        query: term.term.clone(),
        language: Some(niche.target_language.clone()),
        country: Some(niche.target_country.clone()),
        edition: None,
        modifiers: Default::default(),
    })
    .url
}
