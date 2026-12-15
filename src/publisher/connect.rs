//! Connecting Facebook Pages with as little copying as possible.
//!
//! Facebook does not let apps create Pages or hand out tokens without the person signing
//! in, so the person does those two things in their own browser. Everything after that is
//! automatic: a copied user token is exchanged for a long-lived one with the person's own
//! free Meta app, every Page they manage is listed, and each Page token (which then has no
//! expiry date) is stored encrypted.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use regex::Regex;
use reqwest::Client;

use crate::db::Database;

pub const CREATE_PAGE_URL: &str = "https://www.facebook.com/pages/create";
pub const CREATE_APP_URL: &str = "https://developers.facebook.com/apps/creation/";
pub const APPS_URL: &str = "https://developers.facebook.com/apps/";

/// Permissions the user token needs: posting, reading posts back, and the sources comment.
pub const PAGE_PERMISSIONS: &[&str] = &[
    "pages_show_list",
    "pages_manage_posts",
    "pages_read_engagement",
    "pages_manage_engagement",
];

pub fn app_settings_url(app_id: &str) -> String {
    format!("https://developers.facebook.com/apps/{app_id}/settings/basic/")
}

/// Graph API Explorer, opened on the call that lists the person's Pages.
pub fn explorer_url(app_id: Option<&str>) -> String {
    let base = match app_id {
        Some(id) => format!("https://developers.facebook.com/tools/explorer/{id}/"),
        None => "https://developers.facebook.com/tools/explorer/".to_string(),
    };
    format!("{base}?method=GET&path=me%2Faccounts")
}

static ACCESS_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^EAA[A-Za-z0-9]{60,}$").unwrap());
static APP_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{14,17}$").unwrap());
static APP_SECRET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9a-f]{32}$").unwrap());

pub fn looks_like_token(text: &str) -> bool {
    ACCESS_TOKEN.is_match(text.trim())
}
pub fn looks_like_app_id(text: &str) -> bool {
    APP_ID.is_match(text.trim())
}
pub fn looks_like_app_secret(text: &str) -> bool {
    APP_SECRET.is_match(text.trim())
}

/// Swaps a short-lived user token (about an hour) for a long-lived one (about 60 days).
pub async fn exchange_long_lived(
    client: &Client,
    graph_version: &str,
    app_id: &str,
    app_secret: &str,
    user_token: &str,
) -> Result<String> {
    let resp = client
        .get(format!(
            "{}/oauth/access_token",
            super::graph_root(graph_version)
        ))
        .timeout(Duration::from_secs(20))
        .query(&[
            ("grant_type", "fb_exchange_token"),
            ("client_id", app_id),
            ("client_secret", app_secret),
            ("fb_exchange_token", user_token),
        ])
        .send()
        .await
        // The address holds the token, and errors are saved and shown.
        .map_err(reqwest::Error::without_url)
        .context("failed to reach Facebook")?;
    let status = resp.status();
    let body: serde_json::Value = resp.json().await.context("invalid Graph API JSON")?;
    if !status.is_success() {
        let msg = body["error"]["message"].as_str().unwrap_or("unknown error");
        bail!("Facebook would not extend the token: {msg}");
    }
    body["access_token"]
        .as_str()
        .map(str::to_string)
        .context("Facebook reply had no access_token")
}

/// A Page the user manages, with its Page token.
pub struct ManagedPage {
    pub id: String,
    pub name: String,
    pub token: String,
}

/// Lists the Pages a user token can post to. Errors for a Page token, which has no
/// `accounts` edge.
pub async fn managed_pages(
    client: &Client,
    graph_version: &str,
    user_token: &str,
) -> Result<Vec<ManagedPage>> {
    let resp = client
        .get(format!("{}/me/accounts", super::graph_root(graph_version)))
        .timeout(Duration::from_secs(20))
        .query(&[
            ("fields", "id,name,access_token"),
            ("limit", "100"),
            ("access_token", user_token),
        ])
        .send()
        .await
        // The address holds the token, and errors are saved and shown.
        .map_err(reqwest::Error::without_url)
        .context("failed to reach Facebook")?;
    let status = resp.status();
    let body: serde_json::Value = resp.json().await.context("invalid Graph API JSON")?;
    if !status.is_success() {
        let msg = body["error"]["message"].as_str().unwrap_or("unknown error");
        bail!("{msg}");
    }
    Ok(body["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some(ManagedPage {
                id: p["id"].as_str()?.to_string(),
                name: p["name"].as_str().unwrap_or("Facebook Page").to_string(),
                token: p["access_token"].as_str()?.to_string(),
            })
        })
        .collect())
}

/// What happened when a token was connected.
pub struct Connected {
    pub pages: Vec<String>,
    /// True when the Page tokens came from a long-lived user token and so do not expire.
    pub long_lived: bool,
}

/// Connects whatever token the person has: a Page token connects that Page; a user token
/// connects every Page they manage, extended first when a Meta app is saved.
pub async fn connect_token(
    db: Arc<Database>,
    master_key: Arc<String>,
    niche_id: Option<String>,
    token: String,
) -> Result<Connected> {
    let version = db
        .get_setting("facebook.graph_api_version")?
        .unwrap_or_else(|| "v26.0".to_string());
    let client = Client::new();
    let token = token.trim().to_string();

    if let Ok(pages) = managed_pages(&client, &version, &token).await {
        if pages.is_empty() {
            bail!(
                "This is a user token, but it can't see any Pages. Generate it again with the permissions {} and tick your Page when Facebook asks.",
                PAGE_PERMISSIONS.join(", ")
            );
        }
        let (pages, long_lived) = match db.facebook_app(&master_key)? {
            Some((app_id, secret)) => {
                let long = exchange_long_lived(&client, &version, &app_id, &secret, &token).await?;
                (managed_pages(&client, &version, &long).await?, true)
            }
            None => (pages, false),
        };
        let mut names = Vec::new();
        for page in pages {
            let envelope = crate::crypto::encrypt_envelope(&page.token, &master_key)?;
            db.save_facebook_page(
                &page.id,
                &page.name,
                &envelope,
                niche_id.as_deref(),
                &version,
            )?;
            names.push(page.name);
        }
        return Ok(Connected {
            pages: names,
            long_lived,
        });
    }

    let identity = super::fetch_page_identity(&client, &version, &token).await?;
    let envelope = crate::crypto::encrypt_envelope(&token, &master_key)?;
    db.save_facebook_page(
        &identity.id,
        &identity.name,
        &envelope,
        niche_id.as_deref(),
        &version,
    )?;
    Ok(Connected {
        pages: vec![identity.name],
        long_lived: false,
    })
}

/// Checks a Meta app's ID and secret with an app access token call.
pub async fn verify_app(graph_version: &str, app_id: &str, app_secret: &str) -> Result<String> {
    let resp = Client::new()
        .get(format!("{}/{app_id}", super::graph_root(graph_version)))
        .timeout(Duration::from_secs(20))
        .query(&[
            ("fields", "name"),
            ("access_token", &format!("{app_id}|{app_secret}")),
        ])
        .send()
        .await
        // The address holds the token, and errors are saved and shown.
        .map_err(reqwest::Error::without_url)
        .context("failed to reach Facebook")?;
    let status = resp.status();
    let body: serde_json::Value = resp.json().await.context("invalid Graph API JSON")?;
    if !status.is_success() {
        let msg = body["error"]["message"].as_str().unwrap_or("unknown error");
        bail!("Facebook did not accept this App ID and secret: {msg}");
    }
    Ok(body["name"].as_str().unwrap_or("your app").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_copied_facebook_values() {
        assert!(looks_like_token(&format!("EAAB{}", "x1Z".repeat(40))));
        assert!(!looks_like_token("EAAshort"));
        assert!(looks_like_app_id("1234567890123456"));
        assert!(!looks_like_app_id("12345"));
        assert!(looks_like_app_secret("0123456789abcdef0123456789abcdef"));
        assert!(!looks_like_app_secret("0123456789ABCDEF0123456789ABCDEF0"));
    }

    #[test]
    fn explorer_opens_on_the_pages_call() {
        assert_eq!(
            explorer_url(Some("42")),
            "https://developers.facebook.com/tools/explorer/42/?method=GET&path=me%2Faccounts"
        );
    }
}
