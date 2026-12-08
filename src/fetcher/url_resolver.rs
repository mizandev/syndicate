//! Google News redirect resolver via Google's `batchexecute` (`Fbv4je`) RPC.
//! Ported from `echosphere/src/fetcher/urlResolver.ts`.

use std::time::Duration;

use regex::Regex;
use reqwest::Client;

const BATCH_EXECUTE_URL: &str = "https://news.google.com/_/DotsSplashUi/data/batchexecute";
const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36";

pub fn is_google_news_url(url: &str) -> bool {
    url.contains("news.google.com/rss/articles/")
        || url.contains("news.google.com/articles/")
        || url.contains("news.google.com/read/")
}

/// Resolves an obfuscated Google News redirect token into the true publisher URL.
/// Falls back cleanly to `google_url` on any network or parsing error.
pub async fn resolve_google_news_url(client: &Client, google_url: &str) -> String {
    if !is_google_news_url(google_url) {
        return google_url.to_string();
    }

    let Ok(resp) = client
        .get(google_url)
        .timeout(Duration::from_secs(7))
        .header("User-Agent", DEFAULT_UA)
        .header(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .send()
        .await
    else {
        return google_url.to_string();
    };

    if !resp.status().is_success() {
        return google_url.to_string();
    }
    let Ok(html) = resp.text().await else {
        return google_url.to_string();
    };

    let Some(raw_data_p) = extract_data_p_attribute(&html) else {
        return google_url.to_string();
    };
    let json_str = raw_data_p
        .replace("&quot;", "\"")
        .replace("%.@.", "[\"garturlreq\",");

    let Ok(serde_json::Value::Array(arr)) = serde_json::from_str(&json_str) else {
        return google_url.to_string();
    };
    if arr.len() < 7 {
        return google_url.to_string();
    }

    let mut sliced = arr[..arr.len() - 6].to_vec();
    sliced.extend_from_slice(&arr[arr.len() - 2..]);
    let Ok(inner_req) = serde_json::to_string(&sliced) else {
        return google_url.to_string();
    };
    let freq_payload = serde_json::json!([[["Fbv4je", inner_req, null, "generic"]]]);

    let Ok(rpc_res) = client
        .post(BATCH_EXECUTE_URL)
        .timeout(Duration::from_secs(7))
        .header("User-Agent", DEFAULT_UA)
        .header("Referer", "https://news.google.com/")
        .form(&[("f.req", freq_payload.to_string())])
        .send()
        .await
    else {
        return google_url.to_string();
    };

    if !rpc_res.status().is_success() {
        return google_url.to_string();
    }
    let Ok(rpc_text) = rpc_res.text().await else {
        return google_url.to_string();
    };

    let Some(idx) = rpc_text.find('[') else {
        return google_url.to_string();
    };
    let Ok(serde_json::Value::Array(parsed)) = serde_json::from_str(&rpc_text[idx..].trim()) else {
        return google_url.to_string();
    };
    let Some(inner_str) = parsed
        .first()
        .and_then(|v| v.get(2))
        .and_then(|v| v.as_str())
    else {
        return google_url.to_string();
    };
    if let Ok(serde_json::Value::Array(inner)) = serde_json::from_str(inner_str)
        && let Some(origin) = inner.get(1).and_then(|v| v.as_str())
    {
        let origin = origin.trim();
        if origin.starts_with("http://") || origin.starts_with("https://") {
            return origin.to_string();
        }
    }

    google_url.to_string()
}

/// Extracts Google's `data-p` attribute while supporting either quote style.
/// The Rust `regex` crate does not support backreferences, so the quote styles
/// are matched with separate expressions instead of trying to match a closing
/// quote identical to the opening quote.
fn extract_data_p_attribute(html: &str) -> Option<&str> {
    let double_quoted = Regex::new(r#"(?s)<c-wiz[^>]+data-p="([^"]*)""#).ok()?;
    if let Some(value) = double_quoted.captures(html).and_then(|caps| caps.get(1)) {
        return Some(value.as_str());
    }

    let single_quoted = Regex::new(r"(?s)<c-wiz[^>]+data-p='([^']*)'").ok()?;
    single_quoted
        .captures(html)
        .and_then(|caps| caps.get(1))
        .map(|value| value.as_str())
}

#[cfg(test)]
mod tests {
    use super::extract_data_p_attribute;

    #[test]
    fn extracts_double_quoted_data_p_attribute() {
        assert_eq!(
            extract_data_p_attribute(r#"<c-wiz class="x" data-p="payload&amp;value">"#),
            Some("payload&amp;value")
        );
    }

    #[test]
    fn extracts_single_quoted_data_p_attribute() {
        assert_eq!(
            extract_data_p_attribute("<c-wiz class='x' data-p='payload&amp;value'>"),
            Some("payload&amp;value")
        );
    }

    #[test]
    fn returns_none_when_data_p_attribute_is_missing() {
        assert_eq!(extract_data_p_attribute("<c-wiz class=\"x\">"), None);
    }
}
