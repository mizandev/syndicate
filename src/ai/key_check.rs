//! Recognises free-tier API keys copied to the clipboard and checks them with the
//! provider before they are saved. Nothing here signs in or creates accounts: the person
//! does that in their own browser, and the app picks up the key they copy.

use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Result, bail};
use regex::Regex;

use crate::domain::LlmProvider;

/// Where each provider hands out free keys.
pub fn key_page(provider: LlmProvider) -> Option<&'static str> {
    match provider {
        LlmProvider::Groq => Some("https://console.groq.com/keys"),
        LlmProvider::Gemini => Some("https://aistudio.google.com/app/apikey"),
        LlmProvider::Cloudflare => Some("https://dash.cloudflare.com/profile/api-tokens"),
        _ => None,
    }
}

/// What to click on the provider's page, in one line.
pub fn key_steps(provider: LlmProvider) -> &'static str {
    match provider {
        LlmProvider::Groq => "Sign in, click Create API Key, then Copy.",
        LlmProvider::Gemini => "Sign in with Google, click Create API key, then copy it.",
        LlmProvider::Cloudflare => {
            "Sign in, click Create Token, use the Workers AI template, create it, then copy the token."
        }
        _ => "",
    }
}

static GROQ: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bgsk_[A-Za-z0-9]{40,64}\b").unwrap());
static GEMINI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bAIza[0-9A-Za-z_\-]{35}\b").unwrap());
/// Current Cloudflare tokens are `cfut_` (user) or `cfat_` (account) plus 40 characters and
/// a checksum; older ones are 40 bare characters.
static CLOUDFLARE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bcf(?:ut|at)_[A-Za-z0-9]{40,60}\b|^[A-Za-z0-9_\-]{40}$").unwrap()
});

/// Finds a key for `provider` in copied text.
pub fn find_key(provider: LlmProvider, text: &str) -> Option<String> {
    let text = text.trim();
    if text.len() > 4096 {
        return None;
    }
    let re = match provider {
        LlmProvider::Groq => &*GROQ,
        LlmProvider::Gemini => &*GEMINI,
        LlmProvider::Cloudflare => &*CLOUDFLARE,
        _ => return None,
    };
    re.find(text).map(|m| m.as_str().to_string())
}

/// A checked key, and the Cloudflare account it belongs to.
pub struct VerifiedKey {
    pub account_id: Option<String>,
    pub account_name: Option<String>,
}

/// Makes one free, read-only call with the key to prove it works.
pub async fn verify(provider: LlmProvider, key: &str) -> Result<VerifiedKey> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()?;
    match provider {
        LlmProvider::Groq => {
            let r = client
                .get("https://api.groq.com/openai/v1/models")
                .bearer_auth(key)
                .send()
                .await?;
            if !r.status().is_success() {
                bail!(
                    "Groq did not accept this key (HTTP {}).",
                    r.status().as_u16()
                );
            }
            Ok(VerifiedKey {
                account_id: None,
                account_name: None,
            })
        }
        LlmProvider::Gemini => {
            let r = client
                .get("https://generativelanguage.googleapis.com/v1beta/models")
                .header("x-goog-api-key", key)
                .send()
                .await?;
            if !r.status().is_success() {
                bail!(
                    "Google did not accept this key (HTTP {}).",
                    r.status().as_u16()
                );
            }
            Ok(VerifiedKey {
                account_id: None,
                account_name: None,
            })
        }
        LlmProvider::Cloudflare => {
            let r = client
                .get("https://api.cloudflare.com/client/v4/accounts")
                .bearer_auth(key)
                .send()
                .await?;
            let status = r.status();
            let body: serde_json::Value = r.json().await.unwrap_or_default();
            if !status.is_success() || body["success"] != serde_json::Value::Bool(true) {
                bail!(
                    "Cloudflare did not accept this token (HTTP {}).",
                    status.as_u16()
                );
            }
            let first = body["result"].as_array().and_then(|a| a.first()).cloned();
            Ok(VerifiedKey {
                account_id: first
                    .as_ref()
                    .and_then(|a| a["id"].as_str())
                    .map(str::to_string),
                account_name: first
                    .as_ref()
                    .and_then(|a| a["name"].as_str())
                    .map(str::to_string),
            })
        }
        _ => bail!("This provider is set up by hand."),
    }
}

#[cfg(test)]
mod tests {
    use super::{LlmProvider, find_key};

    #[test]
    fn recognises_keys_only_for_their_provider() {
        let groq = format!("gsk_{}", "a1B2".repeat(13));
        assert_eq!(
            find_key(LlmProvider::Groq, &format!("  {groq}\n")),
            Some(groq.clone())
        );
        assert_eq!(find_key(LlmProvider::Gemini, &groq), None);
        let gemini = format!("AIza{}", "Sy-_0".repeat(7));
        assert_eq!(find_key(LlmProvider::Gemini, &gemini), Some(gemini));
        let cf = format!("cfut_{}", "Ab1".repeat(16));
        assert_eq!(find_key(LlmProvider::Cloudflare, &cf), Some(cf));
        assert_eq!(
            find_key(LlmProvider::Cloudflare, "just some copied sentence"),
            None
        );
    }
}
