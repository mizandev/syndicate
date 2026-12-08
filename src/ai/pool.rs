//! Multi-provider / multi-account rotation pool with HTTP 429 cooldown tracking.
//! Supports zero-cost local Ollama plus rotated free-tier Groq, Gemini, and Cloudflare accounts.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::domain::LlmProvider;

#[derive(Debug, Clone)]
pub struct ProviderAccount {
    pub id: Option<i64>,
    pub provider: LlmProvider,
    pub label: String,
    pub api_key: String,
    pub account_id: Option<String>,
    pub base_url_override: Option<String>,
    pub usage_count: u64,
}

/// In-memory cooldown tracker (`provider:label -> epoch_ms`) paired with SQLite persistence.
#[derive(Default)]
pub struct AccountPool {
    cooldowns_ms: Mutex<HashMap<String, u128>>,
}

impl AccountPool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mark_rate_limited(&self, provider: LlmProvider, label: &str, retry_after_secs: u64) {
        let until = now_ms() + (retry_after_secs as u128 * 1000);
        let mut map = self.cooldowns_ms.lock().expect("cooldown mutex poisoned");
        map.insert(format!("{}:{label}", provider.as_str()), until);
    }

    pub fn is_cooled_down(&self, provider: LlmProvider, label: &str) -> bool {
        let map = self.cooldowns_ms.lock().expect("cooldown mutex poisoned");
        let key = format!("{}:{label}", provider.as_str());
        match map.get(&key) {
            Some(&until) => now_ms() >= until,
            None => true,
        }
    }

    /// Selects active accounts ordered by least `usage_count`, skipping active 429 cooldowns.
    pub fn select_ready_accounts<'a>(
        &self,
        accounts: &'a [ProviderAccount],
    ) -> Vec<&'a ProviderAccount> {
        let mut ready: Vec<&ProviderAccount> = accounts
            .iter()
            .filter(|acc| self.is_cooled_down(acc.provider, &acc.label))
            .collect();
        ready.sort_by_key(|acc| acc.usage_count);
        ready
    }
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
