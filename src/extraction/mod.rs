//! Native HTML article extraction. This module is deliberately platform-independent.
//! It uses the existing `scraper` dependency and does not require a browser runtime.

use anyhow::{Result, bail};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExtractedArticle {
    pub canonical_url: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub published_at: Option<String>,
    pub description: Option<String>,
    pub site_name: Option<String>,
    pub lead_image: Option<String>,
    pub article_text: String,
    pub article_html: Option<String>,
}

/// Extracts an article from already-fetched HTML. JSON-LD and social metadata are
/// preferred for metadata; article text uses semantic selectors and paragraph scoring.
pub fn extract_article(html: &str, page_url: &str) -> Result<ExtractedArticle> {
    if html.trim().is_empty() {
        bail!("cannot extract article from empty HTML");
    }
    let document = Html::parse_document(html);
    let base = Url::parse(page_url).ok();
    let mut out = ExtractedArticle::default();

    out.canonical_url = first_attr(&document, &["link[rel='canonical']"], "href")
        .and_then(|v| resolve_url(base.as_ref(), &v));
    if out.canonical_url.is_none() {
        out.canonical_url = Some(page_url.to_string());
    }
    out.title = first_meta(&document, &["og:title", "twitter:title"])
        .or_else(|| first_text(&document, &["article h1", "main h1", "h1", "title"]));
    out.description = first_meta(
        &document,
        &["og:description", "description", "twitter:description"],
    );
    out.site_name = first_meta(&document, &["og:site_name"]);
    out.lead_image = first_meta(&document, &["og:image", "twitter:image"])
        .and_then(|v| resolve_url(base.as_ref(), &v));
    out.published_at = first_meta(
        &document,
        &[
            "article:published_time",
            "datePublished",
            "pubdate",
            "publishdate",
            "date",
        ],
    );
    out.author = first_meta(&document, &["author", "article:author"]).or_else(|| {
        first_text(
            &document,
            &["[rel='author']", ".author", "[class*='author']"],
        )
    });

    let json_ld = json_ld_objects(&document);
    for object in &json_ld {
        if out.title.is_none() {
            out.title = json_string(object, &["headline", "name"]);
        }
        if out.author.is_none() {
            out.author = json_author(object);
        }
        if out.published_at.is_none() {
            out.published_at = json_string(object, &["datePublished", "dateCreated"]);
        }
        if out.description.is_none() {
            out.description = json_string(object, &["description"]);
        }
        if out.lead_image.is_none() {
            out.lead_image = json_image(object).and_then(|v| resolve_url(base.as_ref(), &v));
        }
        if out.article_text.is_empty() {
            out.article_text = json_string(object, &["articleBody"]).unwrap_or_default();
        }
    }

    if out.article_text.trim().len() < 200 {
        out.article_text = extract_body_text(&document);
    }
    out.article_text = normalize_text(&out.article_text);
    if out.title.as_deref().unwrap_or_default().trim().is_empty() {
        out.title = None;
    }
    if out.article_text.is_empty() {
        bail!("no meaningful article body found");
    }
    Ok(out)
}

fn extract_body_text(document: &Html) -> String {
    let mut best = String::new();
    // Semantic containers are preferred over the whole document.
    for selector in ["article", "main", "[role='main']", "body"] {
        let Ok(sel) = Selector::parse(selector) else {
            continue;
        };
        for node in document.select(&sel) {
            let mut paragraphs = Vec::new();
            let Ok(p_sel) = Selector::parse("p, h2, h3, blockquote") else {
                continue;
            };
            for p in node.select(&p_sel) {
                let text = normalize_text(&p.text().collect::<Vec<_>>().join(" "));
                if text.len() >= 35 && !is_boilerplate(&text) {
                    paragraphs.push(text);
                }
            }
            let candidate = paragraphs.join("\n\n");
            if candidate.len() > best.len() {
                best = candidate;
            }
        }
        if best.len() >= 200 {
            break;
        }
    }
    best
}

fn is_boilerplate(text: &str) -> bool {
    let s = text.to_lowercase();
    [
        "cookie policy",
        "privacy policy",
        "terms of service",
        "subscribe to our newsletter",
        "sign up for our newsletter",
        "all rights reserved",
        "advertisement",
        "read more:",
    ]
    .iter()
    .any(|needle| s.contains(needle))
}

fn first_meta(document: &Html, keys: &[&str]) -> Option<String> {
    for key in keys {
        for selector in [
            format!("meta[property='{key}']"),
            format!("meta[name='{key}']"),
            format!("meta[itemprop='{key}']"),
        ] {
            if let Ok(sel) = Selector::parse(&selector) {
                if let Some(value) = document
                    .select(&sel)
                    .find_map(|e| e.value().attr("content"))
                {
                    let value = normalize_text(value);
                    if !value.is_empty() {
                        return Some(value);
                    }
                }
            }
        }
    }
    None
}

fn first_attr(document: &Html, selectors: &[&str], attr: &str) -> Option<String> {
    for selector in selectors {
        if let Ok(sel) = Selector::parse(selector) {
            if let Some(value) = document.select(&sel).find_map(|e| e.value().attr(attr)) {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn first_text(document: &Html, selectors: &[&str]) -> Option<String> {
    for selector in selectors {
        if let Ok(sel) = Selector::parse(selector) {
            if let Some(node) = document.select(&sel).next() {
                let value = normalize_text(&node.text().collect::<Vec<_>>().join(" "));
                if !value.is_empty() {
                    return Some(value);
                }
            }
        }
    }
    None
}

fn json_ld_objects(document: &Html) -> Vec<serde_json::Value> {
    let Ok(sel) = Selector::parse("script[type='application/ld+json']") else {
        return vec![];
    };
    let mut result = Vec::new();
    for script in document.select(&sel) {
        let raw = script.text().collect::<String>();
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
            collect_json_objects(&value, &mut result);
        }
    }
    result
}

fn collect_json_objects(value: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
    match value {
        serde_json::Value::Object(map) => {
            let typ = map
                .get("@type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            if typ.contains("article") || map.contains_key("articleBody") {
                out.push(value.clone());
            }
            for child in map.values() {
                collect_json_objects(child, out);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                collect_json_objects(item, out);
            }
        }
        _ => {}
    }
}

fn json_string(value: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(|v| v.as_str())
            .map(normalize_text)
            .filter(|v| !v.is_empty())
    })
}
fn json_author(value: &serde_json::Value) -> Option<String> {
    let author = value.get("author")?;
    if let Some(s) = author.as_str() {
        return Some(s.to_string());
    }
    if let Some(s) = author.get("name").and_then(|v| v.as_str()) {
        return Some(s.to_string());
    }
    author
        .as_array()?
        .iter()
        .filter_map(|a| a.get("name").and_then(|v| v.as_str()))
        .next()
        .map(str::to_string)
}
fn json_image(value: &serde_json::Value) -> Option<String> {
    let image = value.get("image")?;
    if let Some(s) = image.as_str() {
        return Some(s.to_string());
    }
    if let Some(s) = image.get("url").and_then(|v| v.as_str()) {
        return Some(s.to_string());
    }
    image.as_array()?.iter().find_map(|v| {
        v.as_str()
            .map(str::to_string)
            .or_else(|| v.get("url").and_then(|u| u.as_str()).map(str::to_string))
    })
}
fn resolve_url(base: Option<&Url>, value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(url) = Url::parse(value) {
        return Some(url.to_string());
    }
    base?.join(value).ok().map(|u| u.to_string())
}
fn normalize_text(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_article_and_resolves_relative_metadata_urls() {
        let html = r#"<!doctype html><html><head>
          <meta property="og:title" content="Example report">
          <meta property="og:image" content="/images/lead.jpg">
          <script type="application/ld+json">{"@type":"NewsArticle","headline":"Structured headline","author":{"name":"A. Writer"},"datePublished":"2026-12-01","articleBody":"Structured body content long enough to use."}</script>
        </head><body><nav>Home</nav><article><h1>Example report</h1><p>This is a substantial paragraph containing the actual article text, with enough words to be retained by the extraction process.</p><p>A second substantial paragraph adds more useful context and details to the article.</p></article></body></html>"#;
        let result = extract_article(html, "https://example.com/news/story").unwrap();
        assert_eq!(result.title.as_deref(), Some("Example report"));
        assert_eq!(result.author.as_deref(), Some("A. Writer"));
        assert_eq!(
            result.lead_image.as_deref(),
            Some("https://example.com/images/lead.jpg")
        );
        assert!(result.article_text.contains("substantial paragraph"));
    }

    #[test]
    fn rejects_empty_or_unextractable_documents() {
        assert!(extract_article("", "https://example.com").is_err());
        assert!(
            extract_article(
                "<html><body><nav>Home</nav></body></html>",
                "https://example.com"
            )
            .is_err()
        );
    }
}
