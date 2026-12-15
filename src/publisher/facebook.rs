//! Native Rust Facebook Page Graph API publisher ported from
//! `echosphere/legacy/python/src/news_bot/publisher.py`.
//!
//! Uses direct multipart binary uploads (`POST /{page_id}/photos`) so zero paid
//! external image/CDN hosting is required.

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::Client;
use reqwest::multipart::{Form, Part};
use serde::{Deserialize, Serialize};

const LINE_SEPARATOR: &str = "▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬";

/// Facebook Graph API error codes that represent transient rate limits or hiccups.
const RETRYABLE_GRAPH_CODES: &[i64] = &[1, 2, 4, 17, 32, 341, 368, 613];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenDebugInfo {
    pub is_valid: bool,
    pub token_type: Option<String>,
    pub profile_id: Option<String>,
    pub expires_at: Option<i64>,
    pub error_message: Option<String>,
}

/// Composes final Facebook caption from discrete draft fields, configured niche hashtags,
/// and optional inline source attribution.
pub fn compose_post_text(
    headline: &str,
    body: &str,
    social_hook: Option<&str>,
    engagement_question: Option<&str>,
    source_label: &str,
    source_name: &str,
    source_url: &str,
    first_comment_sources: bool,
    configured_hashtags: &[String],
    draft_hashtags: &[String],
    max_hashtags: usize,
) -> String {
    let mut parts: Vec<String> = Vec::new();

    if let Some(hook) = social_hook.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(hook.to_string());
    }
    if !headline.trim().is_empty() {
        parts.push(headline.trim().to_string());
    }
    if !body.trim().is_empty() {
        parts.push(body.trim().to_string());
    }

    if !first_comment_sources && !source_url.trim().is_empty() {
        parts.push(format!("{source_label} {source_name} — {source_url}"));
    }

    if let Some(question) = engagement_question.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(LINE_SEPARATOR.to_string());
        parts.push(question.to_string());
    }

    let mut final_tags: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for raw in configured_hashtags.iter().chain(draft_hashtags.iter()) {
        let cleaned = raw.trim().trim_start_matches('#');
        if cleaned.is_empty() {
            continue;
        }
        let key = cleaned.to_lowercase();
        if seen.insert(key) {
            final_tags.push(format!("#{cleaned}"));
            if max_hashtags > 0 && final_tags.len() >= max_hashtags {
                break;
            }
        }
    }

    if !final_tags.is_empty() {
        parts.push(final_tags.join(" "));
    }

    parts.join("\n\n")
}

/// Graph API root for a version such as `v26.0`. A full `http(s)://` base URL is used as
/// is, which lets tests point the publisher at a local fake Graph server.
pub fn graph_root(graph_version: &str) -> String {
    let v = graph_version.trim().trim_end_matches('/');
    if v.starts_with("http://") || v.starts_with("https://") {
        v.to_string()
    } else {
        format!("https://graph.facebook.com/{v}")
    }
}

/// Page identity returned by `GET /me` for a Page Access Token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageIdentity {
    pub id: String,
    pub name: String,
}

/// Looks up which Page a Page Access Token belongs to (`GET /me?fields=id,name`).
/// Doubles as a token health check: an expired or revoked token returns an error.
pub async fn fetch_page_identity(
    client: &Client,
    graph_version: &str,
    page_token: &str,
) -> Result<PageIdentity> {
    let url = format!("{}/me", graph_root(graph_version));
    let resp = client
        .get(&url)
        .timeout(Duration::from_secs(15))
        .query(&[("fields", "id,name"), ("access_token", page_token)])
        .send()
        .await
        // The address holds the token, and errors are saved and shown.
        .map_err(reqwest::Error::without_url)
        .context("failed to reach the Facebook Graph API")?;
    let status = resp.status();
    let body: serde_json::Value = resp.json().await.context("invalid Graph API JSON")?;
    if !status.is_success() {
        let msg = body["error"]["message"].as_str().unwrap_or("unknown error");
        bail!("Facebook rejected the token (HTTP {status}): {msg}");
    }
    Ok(PageIdentity {
        id: body["id"]
            .as_str()
            .context("Graph /me reply missing id")?
            .to_string(),
        name: body["name"].as_str().unwrap_or("Facebook Page").to_string(),
    })
}

/// Inspects a Facebook Page Access Token via `/debug_token`.
pub async fn validate_page_token(
    client: &Client,
    graph_version: &str,
    page_token: &str,
    app_id: &str,
    app_secret: &str,
) -> Result<TokenDebugInfo> {
    let url = format!("{}/debug_token", graph_root(graph_version));
    let app_token = format!("{app_id}|{app_secret}");
    let resp = client
        .get(&url)
        .timeout(Duration::from_secs(15))
        .query(&[("input_token", page_token), ("access_token", &app_token)])
        .send()
        .await
        // The address holds the token, and errors are saved and shown.
        .map_err(reqwest::Error::without_url)
        .context("failed to call Facebook debug_token endpoint")?;

    let json: serde_json::Value = resp.json().await.context("invalid debug_token JSON")?;
    let data = &json["data"];
    if data.is_null() {
        let msg = json["error"]["message"]
            .as_str()
            .unwrap_or("unknown token validation error")
            .to_string();
        return Ok(TokenDebugInfo {
            is_valid: false,
            token_type: None,
            profile_id: None,
            expires_at: None,
            error_message: Some(msg),
        });
    }

    Ok(TokenDebugInfo {
        is_valid: data["is_valid"].as_bool().unwrap_or(false),
        token_type: data["type"].as_str().map(ToOwned::to_owned),
        profile_id: data["profile_id"].as_str().map(ToOwned::to_owned),
        expires_at: data["expires_at"].as_i64(),
        error_message: data["error"]["message"].as_str().map(ToOwned::to_owned),
    })
}

/// Posts a text-only status update to `/{page_id}/feed`.
pub async fn post_text_only(
    client: &Client,
    graph_version: &str,
    page_id: &str,
    page_token: &str,
    message: &str,
) -> Result<String> {
    let url = format!("{}/{page_id}/feed", graph_root(graph_version));
    post_form_with_retry(
        client,
        &url,
        &[("message", message), ("access_token", page_token)],
    )
    .await
}

/// Posts a link preview update to `/{page_id}/feed`.
pub async fn post_with_link(
    client: &Client,
    graph_version: &str,
    page_id: &str,
    page_token: &str,
    message: &str,
    link_url: &str,
) -> Result<String> {
    let url = format!("{}/{page_id}/feed", graph_root(graph_version));
    post_form_with_retry(
        client,
        &url,
        &[
            ("message", message),
            ("link", link_url),
            ("access_token", page_token),
        ],
    )
    .await
}

/// Uploads a local image directly to `/{page_id}/photos` via multipart binary upload ($0 CDN needed).
pub async fn post_with_image(
    client: &Client,
    graph_version: &str,
    page_id: &str,
    page_token: &str,
    message: &str,
    image_path: &Path,
) -> Result<String> {
    let url = format!("{}/{page_id}/photos", graph_root(graph_version));
    let json =
        upload_photo_bytes(client, &url, page_token, Some(message), true, image_path).await?;
    // `post_id` is the feed story (where comments belong); `id` is the photo object.
    Ok(json["post_id"]
        .as_str()
        .or_else(|| json["id"].as_str())
        .unwrap_or_default()
        .to_string())
}

/// Uploads multiple unpublished photos (`published=false`), then publishes a single `/feed` gallery post.
pub async fn post_gallery(
    client: &Client,
    graph_version: &str,
    page_id: &str,
    page_token: &str,
    message: &str,
    image_paths: &[&Path],
) -> Result<String> {
    let photo_url = format!("{}/{page_id}/photos", graph_root(graph_version));
    let mut attached = Vec::with_capacity(image_paths.len());

    for path in image_paths {
        let resp = upload_photo_bytes(client, &photo_url, page_token, None, false, path).await?;
        let media_id = resp["id"]
            .as_str()
            .context("unpublished photo upload missing id")?;
        attached.push(serde_json::json!({ "media_fbid": media_id }));
    }

    let feed_url = format!("{}/{page_id}/feed", graph_root(graph_version));
    let attached_json = serde_json::to_string(&attached)?;
    post_form_with_retry(
        client,
        &feed_url,
        &[
            ("message", message),
            ("attached_media", &attached_json),
            ("access_token", page_token),
        ],
    )
    .await
}

/// Posts source attribution as the first comment under `post_id`.
pub async fn post_first_comment(
    client: &Client,
    graph_version: &str,
    post_id: &str,
    page_token: &str,
    comment_text: &str,
) -> Result<String> {
    let url = format!("{}/{post_id}/comments", graph_root(graph_version));
    post_form_with_retry(
        client,
        &url,
        &[("message", comment_text), ("access_token", page_token)],
    )
    .await
}

/// Replaces the `message` of an existing post or comment (`POST /{node_id}`).
pub async fn edit_message(
    client: &Client,
    graph_version: &str,
    node_id: &str,
    page_token: &str,
    message: &str,
) -> Result<()> {
    let url = format!("{}/{node_id}", graph_root(graph_version));
    post_form_with_retry(
        client,
        &url,
        &[("message", message), ("access_token", page_token)],
    )
    .await
    .map(|_| ())
}

/// Substrings in a Graph error (code 100) that mean the object itself is gone
/// (ported from Echosphere's `updator.py`).
const REMOVED_HINTS: &[&str] = &[
    "does not exist",
    "unsupported post request",
    "unsupported get request",
    "invalid post id",
    "has been removed",
    "no longer available",
    "cannot be found",
];

/// True when a Graph API error says the post or comment was deleted.
pub fn error_means_removed(error: &str) -> bool {
    let lower = error.to_lowercase();
    lower.contains("code 100") && REMOVED_HINTS.iter().any(|h| lower.contains(h))
}

async fn upload_photo_bytes(
    client: &Client,
    url: &str,
    page_token: &str,
    caption: Option<&str>,
    published: bool,
    image_path: &Path,
) -> Result<serde_json::Value> {
    let bytes = tokio::fs::read(image_path)
        .await
        .with_context(|| format!("failed to read image: {}", image_path.display()))?;
    let filename = image_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("media.png")
        .to_string();
    let mime = match image_path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .as_deref()
    {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        _ => "image/png",
    };

    let mut form = Form::new()
        .text("access_token", page_token.to_string())
        .text("published", if published { "true" } else { "false" });
    if let Some(msg) = caption {
        form = form.text("caption", msg.to_string());
    }
    let part = Part::bytes(bytes).file_name(filename).mime_str(mime)?;
    form = form.part("source", part);

    let resp = client
        .post(url)
        .timeout(Duration::from_secs(60))
        .multipart(form)
        .send()
        .await
        // The address holds the token, and errors are saved and shown.
        .map_err(reqwest::Error::without_url)
        .context("failed to upload photo to Facebook Graph API")?;

    let status = resp.status();
    let body: serde_json::Value = resp.json().await.context("invalid photo upload JSON")?;
    if !status.is_success() {
        bail!("Facebook photo upload failed (HTTP {status}): {body}");
    }
    Ok(body)
}

async fn post_form_with_retry(
    client: &Client,
    url: &str,
    params: &[(&str, &str)],
) -> Result<String> {
    for attempt in 0..3u64 {
        let resp = client
            .post(url)
            .timeout(Duration::from_secs(30))
            .form(params)
            .send()
            .await
            // The address holds the token, and errors are saved and shown.
            .map_err(reqwest::Error::without_url);

        match resp {
            Ok(r) => {
                let status = r.status();
                let body: serde_json::Value = r.json().await.unwrap_or_default();
                if status.is_success() {
                    return Ok(body["id"].as_str().unwrap_or_default().to_string());
                }
                let graph_code = body["error"]["code"].as_i64().unwrap_or_default();
                let retryable = status.as_u16() == 429
                    || status.is_server_error()
                    || RETRYABLE_GRAPH_CODES.contains(&graph_code);
                if retryable && attempt < 2 {
                    tokio::time::sleep(Duration::from_secs(2 * (attempt + 1))).await;
                    continue;
                }
                bail!("Facebook Graph API error (HTTP {status}, code {graph_code}): {body}");
            }
            Err(err) if attempt < 2 => {
                tracing::warn!(
                    "transient Facebook HTTP error (attempt {}): {err}",
                    attempt + 1
                );
                tokio::time::sleep(Duration::from_secs(2 * (attempt + 1))).await;
            }
            Err(err) => return Err(err).context("Facebook Graph API request failed"),
        }
    }
    bail!("exhausted Facebook Graph API retries")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composes_facebook_post_deduping_hashtags() {
        let txt = compose_post_text(
            "Rust Desktop UI Hits 120 FPS",
            "A new GPUI component release lowers local app memory.",
            Some("Native desktop apps are back."),
            Some("Would you build desktop tools in Rust?"),
            "Source:",
            "TechWire",
            "https://example.com/post",
            false,
            &["#Rust".to_string(), "#OpenSource".to_string()],
            &["rust".to_string(), "GPUI".to_string()],
            4,
        );
        assert!(txt.contains("Source: TechWire — https://example.com/post"));
        assert!(txt.contains("#Rust #OpenSource #GPUI"));
        assert!(!txt.contains("#rust"));
    }
}
