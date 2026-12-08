//! RSS/Atom feed discovery from HTML `<link rel="alternate">` and common paths.

use regex::Regex;
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredFeed {
    pub url: String,
    pub title: Option<String>,
    pub kind: String,
}

const COMMON_FEED_PATHS: &[&str] = &[
    "/feed",
    "/feed/",
    "/rss.xml",
    "/rss",
    "/feed.xml",
    "/atom.xml",
    "/?feed=rss2",
];

/// Ensures user input website string has an HTTP/HTTPS scheme.
pub fn normalize_website_url(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    }
}

/// Scans HTML for `<link rel="alternate" ...>` feed declarations.
pub fn discover_feeds_from_html(html: &str, base_url: &str) -> Vec<DiscoveredFeed> {
    let Ok(base) = Url::parse(base_url) else {
        return Vec::new();
    };
    let link_re = Regex::new(r#"(?i)<link\s+[^>]*rel=["'](?:alternate|feed)["'][^>]*>"#).unwrap();
    let type_re = Regex::new(r#"(?i)type=["']([^"']+)["']"#).unwrap();
    let href_re = Regex::new(r#"(?i)href=["']([^"']+)["']"#).unwrap();
    let title_re = Regex::new(r#"(?i)title=["']([^"']+)["']"#).unwrap();

    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for m in link_re.find_iter(html) {
        let tag = m.as_str();
        let kind_raw = type_re
            .captures(tag)
            .and_then(|c| c.get(1))
            .map(|g| g.as_str().to_lowercase())
            .unwrap_or_default();
        let href = href_re
            .captures(tag)
            .and_then(|c| c.get(1))
            .map(|g| g.as_str())
            .unwrap_or_default();

        if href.is_empty() {
            continue;
        }
        let is_feed = kind_raw.contains("rss")
            || kind_raw.contains("atom")
            || kind_raw.contains("xml")
            || href.ends_with(".xml")
            || href.ends_with(".rss");

        if !is_feed {
            continue;
        }
        if let Ok(abs) = base.join(href) {
            let abs_str = abs.to_string();
            if seen.insert(abs_str.clone()) {
                let title = title_re
                    .captures(tag)
                    .and_then(|c| c.get(1))
                    .map(|g| g.as_str().to_string());
                out.push(DiscoveredFeed {
                    url: abs_str,
                    title,
                    kind: if kind_raw.contains("atom") {
                        "atom10".to_string()
                    } else {
                        "rss20".to_string()
                    },
                });
            }
        }
    }

    out
}

/// Returns candidate well-known feed URLs for a root domain.
pub fn common_feed_candidates(base_url: &str) -> Vec<String> {
    let Ok(base) = Url::parse(&normalize_website_url(base_url)) else {
        return Vec::new();
    };
    COMMON_FEED_PATHS
        .iter()
        .filter_map(|path| base.join(path).ok().map(|u| u.to_string()))
        .collect()
}
