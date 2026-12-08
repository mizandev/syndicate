//! Declarative Google News RSS URL builder ported from Echosphere
//! (`src/ingestion/googleNewsBuilder.ts`) and generalized for multi-niche queries.

use serde::{Deserialize, Serialize};

pub const GOOGLE_NEWS_BASE_URL: &str = "https://news.google.com/rss";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GoogleNewsModifiers {
    pub site: Option<String>,
    pub exclude_sites: Vec<String>,
    pub when: Option<String>,
    pub include_keywords: Vec<String>,
    pub exclude_keywords: Vec<String>,
    pub exact_phrase: bool,
    pub in_title_only: bool,
    pub after_date: Option<String>,
    pub before_date: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GoogleNewsOptions {
    pub query: String,
    pub language: Option<String>,
    pub country: Option<String>,
    pub edition: Option<String>,
    pub modifiers: GoogleNewsModifiers,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleNewsBuiltUrl {
    pub url: String,
    pub label: String,
    pub language: String,
    pub country: String,
    pub edition: String,
    pub query_string: String,
}

/// Resolves `hl`, `gl`, and `ceid` parameters with known locale corrections (`BD:en -> BD:bn`).
pub fn resolve_locale(
    language: Option<&str>,
    country: Option<&str>,
    edition: Option<&str>,
) -> (String, String, String) {
    let mut lang = language.unwrap_or("en").trim().to_string();
    let mut ctry = country.unwrap_or("US").trim().to_uppercase();
    let mut ed = edition
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("{ctry}:{lang}"));

    if ed == "BD:en" {
        ed = "BD:bn".to_string();
        ctry = "BD".to_string();
        lang = "bn".to_string();
    }

    (lang, ctry, ed)
}

/// Encodes query string for Google News search URL (`+` for spaces while keeping `:`).
pub fn encode_google_news_query(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        match byte {
            b' ' => out.push('+'),
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b':' => {
                out.push(byte as char);
            }
            _ => {
                use std::fmt::Write as _;
                let _ = write!(&mut out, "%{byte:02X}");
            }
        }
    }
    out
}

/// Compiles query text and search modifiers into a full Google News RSS search URL.
pub fn build_google_news_url(options: &GoogleNewsOptions) -> GoogleNewsBuiltUrl {
    let (language, country, edition) = resolve_locale(
        options.language.as_deref(),
        options.country.as_deref(),
        options.edition.as_deref(),
    );

    let mut parts: Vec<String> = Vec::new();
    let base_q = options.query.trim();
    if !base_q.is_empty() {
        let formatted = if options.modifiers.exact_phrase && !base_q.starts_with('"') {
            format!("\"{base_q}\"")
        } else if options.modifiers.in_title_only {
            format!("intitle:{base_q}")
        } else {
            base_q.to_string()
        };
        parts.push(formatted);
    }

    for kw in &options.modifiers.include_keywords {
        let trimmed = kw.trim();
        if !trimmed.is_empty() {
            parts.push(trimmed.to_string());
        }
    }
    for kw in &options.modifiers.exclude_keywords {
        let trimmed = kw.trim().trim_start_matches('-');
        if !trimmed.is_empty() {
            parts.push(format!("-{trimmed}"));
        }
    }
    if let Some(site) = options.modifiers.site.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(format!("site:{site}"));
    }
    for ex_site in &options.modifiers.exclude_sites {
        let trimmed = ex_site.trim();
        if !trimmed.is_empty() {
            parts.push(format!("-site:{trimmed}"));
        }
    }
    if let Some(after) = options.modifiers.after_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(format!("after:{after}"));
    }
    if let Some(before) = options.modifiers.before_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(format!("before:{before}"));
    }
    if let Some(when) = options.modifiers.when.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(format!("when:{when}"));
    }

    let query_string = parts.join(" ");
    let encoded_q = encode_google_news_query(&query_string);
    let url = format!(
        "{GOOGLE_NEWS_BASE_URL}/search?q={encoded_q}&hl={language}&gl={country}&ceid={edition}"
    );

    GoogleNewsBuiltUrl {
        url,
        label: format!("Google News: {query_string}"),
        language,
        country,
        edition,
        query_string,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_bd_english_fallback() {
        let (hl, gl, ceid) = resolve_locale(Some("en"), Some("BD"), None);
        assert_eq!((hl.as_str(), gl.as_str(), ceid.as_str()), ("bn", "BD", "BD:bn"));
    }

    #[test]
    fn builds_declarative_niche_url() {
        let built = build_google_news_url(&GoogleNewsOptions {
            query: "rust gui".to_string(),
            language: Some("en-US".to_string()),
            country: Some("US".to_string()),
            edition: Some("US:en".to_string()),
            modifiers: GoogleNewsModifiers {
                when: Some("7d".to_string()),
                exclude_keywords: vec!["crypto".to_string()],
                ..Default::default()
            },
        });
        assert!(built.url.starts_with("https://news.google.com/rss/search?q=rust+gui+-crypto+when:7d"));
        assert!(built.url.contains("ceid=US:en"));
    }
}
