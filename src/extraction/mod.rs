//! Native HTML article extraction. This module is deliberately platform-independent and
//! does not need a browser.
//!
//! Metadata comes from JSON-LD and social tags (`scraper`). The story body comes from
//! whichever is more complete: the JSON-LD `articleBody`, or the page itself as read by
//! `dom_smoothie` (a port of Mozilla Readability). Many Bangladeshi news sites put only a
//! teaser in JSON-LD, so the page wins when it is clearly longer. Paragraphs are kept,
//! separated by blank lines.

pub mod images;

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
    /// The story's own main photo, or `og_image` when the page has none.
    pub lead_image: Option<String>,
    /// The social preview image; often watermarked or carrying an ad banner.
    #[serde(default)]
    pub og_image: Option<String>,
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
    out.og_image = first_meta(&document, &["og:image", "twitter:image"])
        .and_then(|v| resolve_url(base.as_ref(), &v));
    // JSON-LD's datePublished is checked first below; these are the fallbacks.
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
    let mut json_body = String::new();
    let mut json_dated = false;
    if out.published_at.is_none() {
        out.published_at = first_attr(
            &document,
            &["article time[datetime]", "time[datetime]"],
            "datetime",
        );
    }
    for object in &json_ld {
        if out.title.is_none() {
            out.title = json_string(object, &["headline", "name"]);
        }
        if out.author.is_none() {
            out.author = json_author(object);
        }
        // The publisher's structured date is the most reliable one on the page.
        if !json_dated && let Some(date) = json_string(object, &["datePublished", "dateCreated"]) {
            out.published_at = Some(date);
            json_dated = true;
        }
        if out.description.is_none() {
            out.description = json_string(object, &["description"]);
        }
        if out.og_image.is_none() {
            out.og_image = json_image(object).and_then(|v| resolve_url(base.as_ref(), &v));
        }
        if json_body.is_empty() {
            json_body = object
                .get("articleBody")
                .and_then(|v| v.as_str())
                .map(html_fragment_paragraphs)
                .unwrap_or_default()
                .join("\n\n");
        }
    }

    let (page_paragraphs, page_html) = readable_paragraphs(html, page_url)
        .filter(|(p, _)| p.iter().map(String::len).sum::<usize>() >= 200)
        .unwrap_or_else(|| (extract_body_paragraphs(&document), None));
    let page_body = drop_bylines(page_paragraphs.clone(), out.author.as_deref()).join("\n\n");
    let json_body = drop_bylines(
        json_body.split("\n\n").map(str::to_string).collect(),
        out.author.as_deref(),
    )
    .join("\n\n");
    out.article_text = choose_body(&json_body, &page_body, page_paragraphs.len());
    out.lead_image = images::main_photo(
        &document,
        page_html.as_deref(),
        page_url,
        out.title.as_deref(),
        out.og_image.as_deref(),
    )
    .or_else(|| out.og_image.clone().filter(|u| !images::is_noise(u)));
    if out.article_text == page_body {
        out.article_html = page_html;
    }
    // Strip outlet suffixes such as "Headline | The Daily Star".
    out.title = out
        .title
        .take()
        .map(|t| crate::parser::title_cleaner::clean_article_title(&t, out.site_name.as_deref()).0)
        .filter(|t| !t.trim().is_empty());
    if out.article_text.is_empty() {
        bail!("no meaningful article body found");
    }
    Ok(out)
}

/// Removes author, "Published/Updated" and dateline lines from the top of a story.
fn drop_bylines(paragraphs: Vec<String>, author: Option<&str>) -> Vec<String> {
    static BYLINE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)^(?:by\s|author\b|written by|reporter\b|staff (?:correspondent|reporter)|published\b|updated\b|posted\s*:|lead\s*image|reading time|লেখক|প্রতিবেদক|নিজস্ব প্রতিবেদক|স্টাফ রিপোর্টার|ডেস্ক রিপোর্ট|প্রকাশ(?:িত)?\s*:|প্রকাশের সময়|আপডেট\s*:|হালনাগাদ|পড়ার সময়)",
        )
        .unwrap()
    });
    let author = author.map(|a| normalize_text(a).to_lowercase());
    paragraphs
        .into_iter()
        .enumerate()
        .filter(|(i, p)| {
            if *i >= 4 || p.chars().count() > 160 {
                return true;
            }
            let lower = p.to_lowercase();
            let is_author = author
                .as_deref()
                .is_some_and(|a| !a.is_empty() && lower == a);
            let bare = p.trim_start_matches(['•', '>', '#', ' ']);
            !(BYLINE.is_match(bare.trim()) || is_author)
        })
        .map(|(_, p)| p)
        .collect()
}

/// Echosphere's rule: the page wins over JSON-LD when it has at least 3 paragraphs and is
/// more than 1.3 times longer (JSON-LD holding just a teaser); otherwise JSON-LD wins when
/// it has real text.
fn choose_body(json_body: &str, page_body: &str, page_paragraphs: usize) -> String {
    let (json_len, page_len) = (json_body.chars().count(), page_body.chars().count());
    if json_len >= 200 && !(page_paragraphs >= 3 && page_len as f64 > json_len as f64 * 1.3) {
        json_body.to_string()
    } else if page_len >= json_len {
        page_body.to_string()
    } else {
        json_body.to_string()
    }
}

/// Main story paragraphs and their HTML, as found by Readability.
fn readable_paragraphs(html: &str, page_url: &str) -> Option<(Vec<String>, Option<String>)> {
    let cfg = dom_smoothie::Config {
        max_elements_to_parse: 20_000,
        ..Default::default()
    };
    let mut reader = dom_smoothie::Readability::new(html, Some(page_url), Some(cfg)).ok()?;
    let article = reader.parse().ok()?;
    let paragraphs = html_fragment_paragraphs(&article.content);
    (!paragraphs.is_empty()).then(|| (paragraphs, Some(article.content.to_string())))
}

/// Paragraph texts from an HTML fragment, or from plain text split on blank lines.
/// Also handles JSON-LD bodies that hold escaped HTML (`&lt;p&gt;...`).
fn html_fragment_paragraphs(fragment: &str) -> Vec<String> {
    let unescaped;
    let fragment = if fragment.contains("&lt;p") || fragment.contains("&lt;/p") {
        unescaped = Html::parse_fragment(fragment)
            .root_element()
            .text()
            .collect::<String>();
        unescaped.as_str()
    } else {
        fragment
    };
    if !fragment.contains('<') {
        return fragment
            .split("\n\n")
            .flat_map(|block| block.split('\n'))
            .map(normalize_text)
            .filter(|p| !p.is_empty() && !is_boilerplate(p))
            .collect();
    }
    let doc = Html::parse_fragment(fragment);
    let Ok(blocks) = Selector::parse("p, h2, h3, h4, blockquote, li") else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for el in doc.select(&blocks) {
        // Skip a block nested in another block we already take (a <p> inside a <blockquote>).
        let nested = el
            .ancestors()
            .filter_map(scraper::ElementRef::wrap)
            .any(|a| matches!(a.value().name(), "p" | "blockquote" | "li"));
        if nested {
            continue;
        }
        let text = block_text(el);
        if text.chars().count() < 2 || is_boilerplate(&text) {
            continue;
        }
        // Light markup the reader and the AI both understand: "## " starts a subheading,
        // "• " a list item and "> " a quote. Line breaks inside a block are kept.
        let marked = match el.value().name() {
            "h2" | "h3" | "h4" => format!("## {}", text.replace('\n', " ")),
            "li" => format!("• {text}"),
            "blockquote" => format!("> {text}"),
            _ => text,
        };
        if !out.contains(&marked) {
            out.push(marked);
        }
    }
    if out.is_empty() {
        let text = normalize_text(&doc.root_element().text().collect::<String>());
        if !text.is_empty() {
            out.push(text);
        }
    }
    out
}

/// Last resort when Readability finds nothing: the longest run of paragraphs inside
/// `article`, `main` or the page, ignoring headers, footers, navigation and sidebars.
fn extract_body_paragraphs(document: &Html) -> Vec<String> {
    let mut best: Vec<String> = Vec::new();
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
                let in_chrome = p
                    .ancestors()
                    .filter_map(scraper::ElementRef::wrap)
                    .any(|a| {
                        matches!(
                            a.value().name(),
                            "header" | "footer" | "nav" | "aside" | "form"
                        )
                    });
                // Text nodes already carry their own spacing; joining with a space would
                // put one before punctuation after a link ("Myanmar .").
                let text = normalize_text(&p.text().collect::<String>());
                if !in_chrome && text.chars().count() >= 35 && !is_boilerplate(&text) {
                    paragraphs.push(text);
                }
            }
            if paragraphs.iter().map(String::len).sum::<usize>()
                > best.iter().map(String::len).sum::<usize>()
            {
                best = paragraphs;
            }
        }
        if best.iter().map(String::len).sum::<usize>() >= 200 {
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
        "guidelines for submission",
        "for the latest opinions, commentaries",
        "আরও পড়ুন",
        "সর্বস্বত্ব সংরক্ষিত",
    ]
    .iter()
    .any(|needle| s.contains(needle))
}

/// The page's AMP version, if it links one. AMP pages carry the whole story in plain HTML,
/// which helps when the normal page builds its text with scripts.
pub fn amp_url(html: &str, page_url: &str) -> Option<String> {
    let document = Html::parse_document(html);
    let href = first_attr(&document, &["link[rel='amphtml']"], "href")?;
    resolve_url(Url::parse(page_url).ok().as_ref(), &href).filter(|u| u != page_url)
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
/// A block's text with `<br>` kept as line breaks and other whitespace collapsed.
fn block_text(el: scraper::ElementRef) -> String {
    let mut raw = String::new();
    for node in el.descendants() {
        match node.value() {
            scraper::Node::Text(t) => raw.push_str(t),
            scraper::Node::Element(e) if e.name() == "br" => raw.push('\n'),
            _ => {}
        }
    }
    raw.split('\n')
        .map(normalize_text)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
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
    fn keeps_headings_lists_quotes_and_line_breaks() {
        let html = "<div><p>First line<br>second line</p><h2>What changes</h2>\
                    <ul><li>Point one</li><li>Point two</li></ul>\
                    <blockquote><p>Quoted words</p></blockquote></div>";
        assert_eq!(
            html_fragment_paragraphs(html),
            vec![
                "First line\nsecond line",
                "## What changes",
                "• Point one",
                "• Point two",
                "> Quoted words",
            ]
        );
    }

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

    fn story(paragraphs: usize) -> String {
        (0..paragraphs)
            .map(|i| format!("<p>Paragraph {i} of the story carries enough words to count as real article text for readers.</p>"))
            .collect()
    }

    #[test]
    fn page_beats_json_ld_teaser_and_keeps_paragraphs() {
        let html = format!(
            r#"<html><head><title>T</title><script type="application/ld+json">
            {{"@type":"NewsArticle","headline":"Big story","articleBody":"Only a short teaser of the story that the site puts in JSON-LD, which is long enough to pass the two hundred character floor but is clearly much shorter than the real article on the page itself."}}
            </script></head><body><header><p>Site menu and other chrome that is not the story at all, really.</p></header>
            <article>{}</article><footer><p>Editor and publisher address line, phone and email details.</p></footer></body></html>"#,
            story(8)
        );
        let a = extract_article(&html, "https://example.com/a").unwrap();
        assert!(a.article_text.contains("Paragraph 7"), "{}", a.article_text);
        assert!(!a.article_text.contains("teaser"));
        assert!(!a.article_text.contains("Editor and publisher"));
        assert_eq!(a.article_text.matches("\n\n").count(), 7, "paragraphs kept");
    }

    #[test]
    fn json_ld_body_wins_when_complete_and_escaped_html_is_cleaned() {
        let body = "&lt;p&gt;First paragraph of a complete story body given in JSON-LD by the publisher, long enough to stand on its own.&lt;/p&gt;&lt;p&gt;Second paragraph continues the story with more detail so the total is comfortably over two hundred characters.&lt;/p&gt;";
        let html = format!(
            r#"<html><head><script type="application/ld+json">{{"@type":"NewsArticle","articleBody":"{body}"}}</script></head>
            <body><article><p>Short page text.</p></article></body></html>"#
        );
        let a = extract_article(&html, "https://example.com/b").unwrap();
        assert!(
            a.article_text.starts_with("First paragraph"),
            "{}",
            a.article_text
        );
        assert!(!a.article_text.contains("&lt;") && !a.article_text.contains("<p>"));
        assert!(a.article_text.contains("\n\nSecond paragraph"));
    }

    #[test]
    fn no_space_before_punctuation_after_links() {
        let html = format!(
            "<html><body><main><p>The trade sits inside <a href='/m'>Myanmar</a>. That is where it starts, and where the money returns, every single time this happens.</p>{}</main></body></html>",
            story(3)
        );
        let a = extract_article(&html, "https://example.com/c").unwrap();
        assert!(
            a.article_text.contains("inside Myanmar. That"),
            "{}",
            a.article_text
        );
    }

    #[test]
    fn strips_outlet_suffix_and_finds_amp() {
        let html = format!(
            r#"<html><head><meta property="og:title" content="Rohingya need a unified strategy | The Daily Star">
            <meta property="og:site_name" content="The Daily Star"><link rel="amphtml" href="/amp/story/1"></head>
            <body><article>{}</article></body></html>"#,
            story(4)
        );
        let a = extract_article(&html, "https://example.com/story/1").unwrap();
        assert_eq!(a.title.as_deref(), Some("Rohingya need a unified strategy"));
        assert_eq!(
            amp_url(&html, "https://example.com/story/1").as_deref(),
            Some("https://example.com/amp/story/1")
        );
    }
}
