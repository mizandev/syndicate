//! Headline sanitization and outlet suffix stripping ported from `echosphere/src/parser/titleCleaner.ts`.

use regex::Regex;

/// Decodes common named and numeric XML/HTML entities.
pub fn decode_xml_entities(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut text = input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&ndash;", "–")
        .replace("&mdash;", "—")
        .replace("&nbsp;", " ");

    let dec_re = Regex::new(r"&#(\d+);").unwrap();
    text = dec_re
        .replace_all(&text, |caps: &regex::Captures<'_>| {
            caps.get(1)
                .and_then(|m| m.as_str().parse::<u32>().ok())
                .and_then(char::from_u32)
                .map(|c| c.to_string())
                .unwrap_or_default()
        })
        .into_owned();

    let hex_re = Regex::new(r"(?i)&#x([0-9a-f]+);").unwrap();
    hex_re
        .replace_all(&text, |caps: &regex::Captures<'_>| {
            caps.get(1)
                .and_then(|m| u32::from_str_radix(m.as_str(), 16).ok())
                .and_then(char::from_u32)
                .map(|c| c.to_string())
                .unwrap_or_default()
        })
        .into_owned()
}

/// Strips HTML tags and normalizes whitespace.
pub fn clean_raw_title(title: &str) -> String {
    if title.trim().is_empty() {
        return String::new();
    }
    let decoded = decode_xml_entities(title);
    let tag_re = Regex::new(r"<[^>]+>").unwrap();
    let ws_re = Regex::new(r"\s+").unwrap();
    let stripped = tag_re.replace_all(&decoded, "");
    let normalized = stripped.replace(
        ['\u{00A0}', '\u{200B}', '\u{200E}', '\u{200F}', '\u{FEFF}'],
        " ",
    );
    ws_re.replace_all(&normalized, " ").trim().to_string()
}

/// Separates headline and publisher name (e.g., `"Rust UI ships 0.12 - TechCrunch"`).
pub fn clean_article_title(title: &str, existing_source: Option<&str>) -> (String, String) {
    let mut clean = clean_raw_title(title);
    let mut source = existing_source.unwrap_or("").trim().to_string();

    if clean.is_empty() {
        return (
            String::new(),
            if source.is_empty() {
                "News Source".to_string()
            } else {
                source
            },
        );
    }

    if !source.is_empty() {
        let escaped = regex::escape(&source);
        let pattern = format!(r"\s*(?:[-–—|»•/:]|\()\s*{escaped}\s*\)?$");
        if let Ok(re) = Regex::new(&pattern) {
            clean = re.replace(&clean, "").trim().to_string();
        }
    } else {
        for sep in [" - ", " — ", " – ", " | "] {
            if let Some((head, tail)) = clean.rsplit_once(sep) {
                // Own both pieces before mutating `clean`; `rsplit_once` borrows it.
                let head_owned = head.trim().to_string();
                let tail_owned = tail.trim().to_string();
                if !head_owned.is_empty() && !tail_owned.is_empty() && tail_owned.len() <= 48 {
                    clean = head_owned;
                    source = tail_owned;
                    break;
                }
            }
        }
    }

    if source.is_empty() {
        source = "Web Source".to_string();
    }

    (clean, source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_outlet_suffix_when_source_missing() {
        let (clean, src) = clean_article_title(
            "GPUI Kit 0.12 Released &amp; Benchmarked - Rust Weekly",
            None,
        );
        assert_eq!(clean, "GPUI Kit 0.12 Released & Benchmarked");
        assert_eq!(src, "Rust Weekly");
    }
}
