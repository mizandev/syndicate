//! Lightweight RSS 2.0 / Atom 1.0 feed parser ported from `echosphere/src/parser/rssParser.ts`.

use quick_xml::Reader;
use quick_xml::events::Event;
use serde::{Deserialize, Serialize};

use crate::parser::title_cleaner::clean_article_title;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedFeedItem {
    pub title_raw: String,
    pub title_clean: String,
    pub source_name: String,
    /// The outlet's home page from Google News' `<source url="...">`, when given.
    pub source_url: Option<String>,
    pub link: String,
    pub guid: Option<String>,
    pub published_at: Option<String>,
    pub summary: Option<String>,
}

/// Filters invalid Google News placeholder items (`news:unfepa`, "Feed is not available").
pub fn is_google_placeholder_item(
    title: Option<&str>,
    link: Option<&str>,
    guid: Option<&str>,
) -> bool {
    if guid.is_some_and(|g| g == "news:unfepa" || g.contains("unfepa")) {
        return true;
    }
    if let Some(l) = link {
        if l.contains("fr_unfepa")
            || l == "https://news.google.com/"
            || l == "http://news.google.com/"
        {
            return true;
        }
        if (l.starts_with("https://news.google.com/?") || l.starts_with("http://news.google.com/?"))
            && !l.contains("/articles/")
            && !l.contains("/rss/articles/")
            && !l.contains("/read/")
        {
            return true;
        }
    }
    if let Some(t) = title {
        let lower = t.to_lowercase();
        if lower.contains("feed is not available")
            || lower.contains("feed not available")
            || lower.contains("feed is unavailable")
            || lower.contains("ফিডটি উপলভ্য")
        {
            return true;
        }
    }
    false
}

/// Converts RSS description/summary markup (including entity-escaped HTML) to plain text.
/// Feed snippets must never be persisted as raw HTML or rendered as markup in the UI.
pub fn summary_to_plain_text(value: &str) -> String {
    // Feeds commonly contain either literal HTML or HTML escaped one or two times.
    // Parse repeatedly so escaped tags become text nodes, never visible markup.
    let mut candidate = value.to_string();
    for _ in 0..3 {
        let fragment = scraper::Html::parse_fragment(&candidate);
        let text = fragment.root_element().text().collect::<Vec<_>>().join(" ");
        if text == candidate || !(text.contains('<') && text.contains('>')) {
            candidate = text;
            break;
        }
        candidate = text;
    }
    candidate
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

/// Parses RSS `<item>` or Atom `<entry>` nodes into normalized `ParsedFeedItem` entries.
pub fn parse_feed_items(xml: &str) -> Vec<ParsedFeedItem> {
    let mut reader = Reader::from_str(xml);

    let mut items = Vec::new();
    let mut in_item = false;
    let mut current_tag = String::new();
    // Text of the open element. The reader hands it over in pieces, split at each `&amp;`.
    let mut text = String::new();

    let mut title = String::new();
    let mut link = String::new();
    let mut guid = String::new();
    let mut pub_date = String::new();
    let mut source = String::new();
    let mut source_url = String::new();
    let mut summary = String::new();

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = e.name().as_ref().to_lowercase();
                if in_item {
                    append_field(
                        &current_tag,
                        std::mem::take(&mut text).trim(),
                        &mut title,
                        &mut link,
                        &mut guid,
                        &mut pub_date,
                        &mut source,
                        &mut summary,
                    );
                }
                if name == "item" || name == "entry" {
                    in_item = true;
                    text.clear();
                    current_tag.clear();
                    title.clear();
                    link.clear();
                    guid.clear();
                    pub_date.clear();
                    source.clear();
                    source_url.clear();
                    summary.clear();
                } else if in_item {
                    current_tag = name.clone();
                    if name == "source" {
                        if let Some(value) = attribute(e, "url") {
                            source_url = value;
                        }
                    }
                    if name == "link" && link.is_empty() {
                        if let Some(value) = attribute(e, "href") {
                            link = value;
                        }
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                if in_item && e.name().as_ref().eq_ignore_ascii_case("link") && link.is_empty() {
                    if let Some(value) = attribute(e, "href") {
                        link = value;
                    }
                }
            }
            Ok(Event::Text(e)) if in_item => text.push_str(e.as_ref()),
            Ok(Event::CData(e)) if in_item => text.push_str(e.as_ref()),
            Ok(Event::GeneralRef(e)) if in_item => match e.resolve_char_ref() {
                Ok(Some(character)) => text.push(character),
                _ => match quick_xml::escape::resolve_predefined_entity(e.as_ref()) {
                    Some(known) => text.push_str(known),
                    // An HTML entity such as &nbsp;: kept for the HTML step to read.
                    None => {
                        text.push('&');
                        text.push_str(e.as_ref());
                        text.push(';');
                    }
                },
            },
            Ok(Event::End(ref e)) => {
                let name = e.name().as_ref().to_lowercase();
                if in_item {
                    append_field(
                        &current_tag,
                        std::mem::take(&mut text).trim(),
                        &mut title,
                        &mut link,
                        &mut guid,
                        &mut pub_date,
                        &mut source,
                        &mut summary,
                    );
                }
                if name == "item" || name == "entry" {
                    in_item = false;
                    if !link.trim().is_empty()
                        && !is_google_placeholder_item(
                            Some(&title),
                            Some(&link),
                            (!guid.is_empty()).then_some(guid.as_str()),
                        )
                    {
                        let (title_clean, source_name) = clean_article_title(
                            &title,
                            (!source.is_empty()).then_some(source.as_str()),
                        );
                        items.push(ParsedFeedItem {
                            title_raw: title.trim().to_string(),
                            title_clean,
                            source_name,
                            source_url: (!source_url.trim().is_empty())
                                .then(|| source_url.trim().to_string()),
                            link: link.trim().to_string(),
                            guid: (!guid.is_empty()).then(|| guid.trim().to_string()),
                            published_at: (!pub_date.is_empty())
                                .then(|| pub_date.trim().to_string()),
                            summary: (!summary.is_empty()).then(|| summary.trim().to_string()),
                        });
                    }
                }
                current_tag.clear();
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    items
}

/// An attribute's value with entities such as `&amp;` resolved, or as written when it
/// holds one XML does not know.
fn attribute(element: &quick_xml::events::BytesStart<'_>, name: &str) -> Option<String> {
    element
        .attributes()
        .flatten()
        .find(|attr| attr.key.as_ref() == name)
        .map(|attr| {
            quick_xml::escape::unescape(&attr.value)
                .unwrap_or(std::borrow::Cow::Borrowed(&attr.value))
                .into_owned()
        })
}

#[allow(clippy::too_many_arguments)]
fn append_field(
    tag: &str,
    val: &str,
    title: &mut String,
    link: &mut String,
    guid: &mut String,
    pub_date: &mut String,
    source: &mut String,
    summary: &mut String,
) {
    match tag {
        "title" => title.push_str(val),
        "link" => {
            if link.is_empty() {
                link.push_str(val);
            }
        }
        "guid" | "id" => guid.push_str(val),
        "pubdate" | "published" | "updated" => {
            if pub_date.is_empty() {
                pub_date.push_str(val);
            }
        }
        "source" => source.push_str(val),
        "description" | "summary" | "content" => summary.push_str(val),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_text_and_links_whole_around_entities() {
        let items = parse_feed_items(
            r#"<rss><channel><item>
                <title>Jobs &amp; Careers &#8211; R&amp;D <![CDATA[<b>now</b>]]></title>
                <link>https://example.com/a?x=1&amp;y=2&amp;z=3</link>
                <source url="https://example.com/?a=1&amp;b=2">Example</source>
                <description>&lt;p&gt;One&nbsp;two&lt;/p&gt;</description>
            </item></channel></rss>"#,
        );
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title_raw, "Jobs & Careers \u{2013} R&D <b>now</b>");
        assert_eq!(items[0].link, "https://example.com/a?x=1&y=2&z=3");
        assert_eq!(
            items[0].source_url.as_deref(),
            Some("https://example.com/?a=1&b=2")
        );
        assert_eq!(items[0].summary.as_deref(), Some("<p>One&nbsp;two</p>"));
        let atom = parse_feed_items(
            r#"<feed><entry><title>A</title><link href="https://example.com/?a=1&amp;b=2"/></entry></feed>"#,
        );
        assert_eq!(atom[0].link, "https://example.com/?a=1&b=2");
    }

    #[test]
    fn strips_html_from_feed_summaries() {
        let summary =
            r#"<p>Latest <a href="https://example.com/story">job circular</a> details</p>"#;
        assert_eq!(
            summary_to_plain_text(summary),
            "Latest job circular details"
        );
        assert!(!summary_to_plain_text(summary).contains("<a"));
    }

    #[test]
    fn strips_entity_escaped_html_from_feed_summaries() {
        let summary = "&lt;p&gt;Latest &lt;a href=\"https://example.com/story\"&gt;job circular&lt;/a&gt; details&lt;/p&gt;";
        assert_eq!(
            summary_to_plain_text(summary),
            "Latest job circular details"
        );
    }

    #[test]
    fn parses_rss_and_filters_google_placeholder() {
        let rss = r#"
        <rss><channel>
            <item>
                <title>Local Rust Meetup Announced - DevNews</title>
                <link>https://example.com/rust-meetup</link>
                <guid>guid-1</guid>
            </item>
            <item>
                <title>Feed is not available</title>
                <link>https://news.google.com/</link>
                <guid>news:unfepa</guid>
            </item>
        </channel></rss>"#;

        let parsed = parse_feed_items(rss);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title_clean, "Local Rust Meetup Announced");
        assert_eq!(parsed[0].source_name, "DevNews");
    }
}
