//! OpenAI-compatible chat completion runner across Local Ollama, Groq, Gemini, and Cloudflare AI.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::ai::pool::ProviderAccount;
use crate::domain::LlmProvider;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub temperature: f32,
    pub max_tokens: u32,
    pub json_mode: bool,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone)]
pub struct ChatResponse {
    pub content: String,
    pub provider: LlmProvider,
    pub model: String,
    pub total_tokens: u32,
}

/// Resolves the OpenAI-compatible `/chat/completions` URL for zero-cost providers.
pub fn provider_chat_endpoint(account: &ProviderAccount) -> String {
    if let Some(custom) = account
        .base_url_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return format!("{}/chat/completions", custom.trim_end_matches('/'));
    }

    match account.provider {
        LlmProvider::Ollama => "http://localhost:11434/v1/chat/completions".to_string(),
        LlmProvider::Groq => "https://api.groq.com/openai/v1/chat/completions".to_string(),
        LlmProvider::Gemini => {
            "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions".to_string()
        }
        LlmProvider::Cloudflare => {
            let acc_id = account.account_id.as_deref().unwrap_or("cf-default");
            format!("https://api.cloudflare.com/client/v4/accounts/{acc_id}/ai/v1/chat/completions")
        }
        LlmProvider::Openai | LlmProvider::Custom => {
            "https://api.openai.com/v1/chat/completions".to_string()
        }
    }
}

/// Executes a chat completion request against an account in the pool.
pub async fn execute_chat_completion(
    client: &Client,
    account: &ProviderAccount,
    req: &ChatRequest,
) -> Result<ChatResponse> {
    let endpoint = provider_chat_endpoint(account);
    let mut payload = serde_json::json!({
        "model": req.model,
        "messages": req.messages,
        "temperature": req.temperature,
        "max_tokens": req.max_tokens,
    });

    if req.json_mode {
        payload["response_format"] = serde_json::json!({ "type": "json_object" });
    }

    let mut builder = client
        .post(&endpoint)
        .timeout(Duration::from_secs(req.timeout_secs.max(5)))
        .json(&payload);

    if !account.api_key.trim().is_empty() {
        builder = builder.bearer_auth(account.api_key.trim());
    }

    let resp = builder
        .send()
        .await
        .with_context(|| format!("network error calling {}", account.provider.as_str()))?;

    let status = resp.status();
    if status.as_u16() == 429 {
        bail!("rate_limited: HTTP 429 from {}", account.provider.as_str());
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .context("invalid JSON response from LLM endpoint")?;

    if !status.is_success() {
        bail!(
            "provider {} returned HTTP {}: {}",
            account.provider.as_str(),
            status,
            body
        );
    }

    let content = body["choices"][0]["message"]["content"]
        .as_str()
        .map(str::to_string)
        .context("LLM response missing choices[0].message.content")?;

    let total_tokens = body["usage"]["total_tokens"].as_u64().unwrap_or(0) as u32;

    Ok(ChatResponse {
        content,
        provider: account.provider,
        model: req.model.clone(),
        total_tokens,
    })
}
