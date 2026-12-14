//! Turns harvested articles into Review Gate drafts.
//!
//! For each active niche, articles that were discovered by that niche and have no draft yet
//! are rewritten through the `rewrite` task's provider chain (for example
//! Groq -> Gemini -> local Ollama). Each provider is tried with every ready account in the
//! pool before falling through to the next one. Every call is logged to `api_usage`.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use anyhow::Result;
use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::ai::pool::{AccountPool, ProviderAccount};
use crate::ai::prompts::{build_niche_rewrite_system_prompt, build_user_prompt};
use crate::ai::runner::{ChatMessage, ChatRequest, execute_chat_completion};
use crate::db::Database;
use crate::domain::{
    ApiUsageRecord, DraftCandidate, LlmProvider, LlmTaskSettings, NewDraft, Niche,
};

const REWRITE_TASK: &str = "rewrite";
const DEFAULT_OLLAMA_BASE_URL: &str = "http://localhost:11434/v1";
const DEFAULT_OLLAMA_MODEL: &str = "llama3.2";
const DEFAULT_GROQ_MODEL: &str = "llama-3.3-70b-versatile";
const DEFAULT_GEMINI_MODEL: &str = "gemini-2.5-flash-lite";
const DEFAULT_CLOUDFLARE_MODEL: &str = "@cf/meta/llama-3.3-70b-instruct-fp8-fast";
const DEFAULT_DRAFTS_PER_NICHE: usize = 10;
const THIN_SOURCE_CHARS: usize = 200;
const MAX_DRAFT_HASHTAGS: usize = 4;
const RATE_LIMIT_COOLDOWN_SECS: u64 = 60;
/// Local models on CPU are slow; never give Ollama less than this.
const MIN_OLLAMA_TIMEOUT_SECS: u64 = 180;

/// Summary of one drafting pass, shown in the desktop status bar.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DraftingReport {
    pub niches_checked: usize,
    pub candidates: usize,
    pub drafted: usize,
    pub failed: usize,
    /// True when the run stopped because no provider could draft an article.
    pub stopped_early: bool,
    pub last_error: Option<String>,
}

/// Builds the account list: the implicit keyless local Ollama account, plus every active
/// vault secret that decrypts with `master_key`. Secrets that fail to decrypt are skipped.
pub fn load_provider_accounts(db: &Database, master_key: Option<&str>) -> Vec<ProviderAccount> {
    let ollama_base = db
        .get_setting("ai.ollama_base_url")
        .ok()
        .flatten()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_OLLAMA_BASE_URL.to_string());

    let mut accounts = vec![ProviderAccount {
        id: None,
        provider: LlmProvider::Ollama,
        label: "local".to_string(),
        api_key: String::new(),
        account_id: None,
        base_url_override: Some(ollama_base),
        usage_count: 0,
    }];

    let Some(master_key) = master_key else {
        return accounts;
    };
    for secret in db.list_ai_secrets().unwrap_or_default() {
        if secret.provider == LlmProvider::Ollama {
            continue; // Local Ollama is keyless and configured through settings.
        }
        if secret
            .rate_limit_reset_at
            .is_some_and(|until| until > chrono::Utc::now().timestamp_millis())
        {
            continue; // Still cooling down from an earlier HTTP 429.
        }
        let api_key = match crate::crypto::decrypt_envelope(&secret.envelope_data, master_key) {
            Ok(key) => key,
            Err(error) => {
                tracing::warn!(secret = secret.secret_name, error = %error, "skipping AI key that does not decrypt");
                continue;
            }
        };
        let ext: serde_json::Value = secret
            .ext_data
            .as_deref()
            .and_then(|raw| serde_json::from_str(raw).ok())
            .unwrap_or_default();
        accounts.push(ProviderAccount {
            id: Some(secret.id),
            provider: secret.provider,
            label: secret.secret_name,
            api_key,
            account_id: ext["account_id"].as_str().map(str::to_string),
            base_url_override: ext["base_url"].as_str().map(str::to_string),
            usage_count: secret.usage_count,
        });
    }
    accounts
}

/// Runs one drafting pass across all active niches.
pub async fn run_drafting_once(
    db: &Database,
    pool: &AccountPool,
    master_key: Option<&str>,
) -> Result<DraftingReport> {
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .build()?;
    let accounts = load_provider_accounts(db, master_key);
    let per_niche = db
        .get_setting("ai.drafts_per_niche_per_run")?
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(DEFAULT_DRAFTS_PER_NICHE);

    let mut report = DraftingReport::default();
    for niche in db.list_niches()?.into_iter().filter(|n| n.is_active) {
        report.niches_checked += 1;
        let settings = db
            .llm_task_settings(Some(&niche.id), REWRITE_TASK)?
            .filter(|s| !s.chain.is_empty())
            .unwrap_or_else(default_rewrite_settings);
        let settings = LlmTaskSettings {
            chain: effective_chain(&settings.chain),
            ..settings
        };

        for candidate in db.list_draft_candidates(&niche.id, per_niche)? {
            report.candidates += 1;
            match draft_candidate(&client, db, pool, &accounts, &niche, &settings, &candidate).await
            {
                Ok(draft) => {
                    if db.insert_draft(&draft)?.is_some() {
                        report.drafted += 1;
                    }
                }
                Err(error) => {
                    report.failed += 1;
                    report.last_error = Some(error);
                    // Every provider failed for this article; the rest would most
                    // likely fail the same way, so stop instead of waiting on timeouts.
                    report.stopped_early = true;
                    return Ok(report);
                }
            }
        }
    }
    Ok(report)
}

fn default_rewrite_settings() -> LlmTaskSettings {
    LlmTaskSettings {
        task: REWRITE_TASK.to_string(),
        chain: Vec::new(),
        temperature: 0.65,
        max_tokens: 2048,
        timeout_seconds: 30.0,
    }
}

/// Orders a provider chain so free-tier cloud providers always run first and local
/// Ollama is only ever the last resort. Configured cloud entries keep their order; any of
/// Groq, Gemini and Cloudflare that are missing are appended with default models, then
/// the local Ollama entry (configured model, or the default) goes last.
pub fn effective_chain(configured: &[(LlmProvider, String)]) -> Vec<(LlmProvider, String)> {
    let mut chain: Vec<(LlmProvider, String)> = configured
        .iter()
        .filter(|(p, _)| *p != LlmProvider::Ollama)
        .cloned()
        .collect();
    for (provider, model) in [
        (LlmProvider::Groq, DEFAULT_GROQ_MODEL),
        (LlmProvider::Gemini, DEFAULT_GEMINI_MODEL),
        (LlmProvider::Cloudflare, DEFAULT_CLOUDFLARE_MODEL),
    ] {
        if !chain.iter().any(|(p, _)| *p == provider) {
            chain.push((provider, model.to_string()));
        }
    }
    let local_model = configured
        .iter()
        .find(|(p, _)| *p == LlmProvider::Ollama)
        .map(|(_, m)| m.clone())
        .unwrap_or_else(|| DEFAULT_OLLAMA_MODEL.to_string());
    chain.push((LlmProvider::Ollama, local_model));
    chain
}

/// Tries the provider chain for one article and returns the parsed draft, or the last
/// error message when every provider and account failed.
async fn draft_candidate(
    client: &Client,
    db: &Database,
    pool: &AccountPool,
    accounts: &[ProviderAccount],
    niche: &Niche,
    settings: &LlmTaskSettings,
    candidate: &DraftCandidate,
) -> std::result::Result<NewDraft, String> {
    let is_thin = candidate.content.trim().chars().count() < THIN_SOURCE_CHARS;
    let messages = vec![
        ChatMessage {
            role: "system".to_string(),
            content: build_niche_rewrite_system_prompt(niche, is_thin),
        },
        ChatMessage {
            role: "user".to_string(),
            content: build_user_prompt(
                &candidate.title,
                &candidate.content,
                &candidate.source_name,
                Some(&candidate.url),
            ),
        },
    ];

    let mut last_error: Option<String> = None;
    let mut cloud_attempts = 0usize;
    for (provider, model) in &settings.chain {
        let provider_accounts: Vec<ProviderAccount> = accounts
            .iter()
            .filter(|a| a.provider == *provider)
            .cloned()
            .collect();
        for account in pool.select_ready_accounts(&provider_accounts) {
            let mut timeout_secs = settings.timeout_seconds.max(5.0).round() as u64;
            if account.provider == LlmProvider::Ollama {
                timeout_secs = timeout_secs.max(MIN_OLLAMA_TIMEOUT_SECS);
            }
            if account.provider != LlmProvider::Ollama {
                cloud_attempts += 1;
            }
            let request = ChatRequest {
                model: model.clone(),
                messages: messages.clone(),
                temperature: settings.temperature,
                max_tokens: settings.max_tokens,
                // Cloudflare's OpenAI-compatible endpoint rejects `response_format` on
                // some models; the reply parser tolerates prose around the JSON instead.
                json_mode: account.provider != LlmProvider::Cloudflare,
                timeout_secs,
            };

            let started = Instant::now();
            let outcome = execute_chat_completion(client, account, &request).await;
            let latency_ms = started.elapsed().as_millis() as u64;
            let log = |status: &str, tokens: u32, error: Option<&str>| {
                let _ = db.record_api_usage(&ApiUsageRecord {
                    niche_id: Some(&niche.id),
                    provider: account.provider,
                    model,
                    operation: REWRITE_TASK,
                    status,
                    total_tokens: tokens,
                    latency_ms,
                    error_msg: error,
                });
            };

            match outcome {
                Ok(response) => match parse_draft_response(&response.content) {
                    Ok(parsed) => {
                        log("success", response.total_tokens, None);
                        if let Some(id) = account.id {
                            let _ = db.increment_secret_usage(id);
                        }
                        return Ok(NewDraft {
                            canonical_item_id: candidate.canonical_item_id,
                            niche_id: niche.id.clone(),
                            headline: parsed.headline,
                            body: parsed.body,
                            social_hook: parsed.social_hook,
                            engagement_question: parsed.engagement_question,
                            hashtags: normalize_hashtags(
                                &parsed.hashtags,
                                &niche.default_hashtags,
                                MAX_DRAFT_HASHTAGS,
                            ),
                        });
                    }
                    Err(error) => {
                        let message = format!(
                            "{} {model} returned unusable JSON: {error}",
                            provider.as_str()
                        );
                        log("invalid_output", response.total_tokens, Some(&message));
                        last_error = Some(message);
                    }
                },
                Err(error) => {
                    let message = format!("{error:#}");
                    let status = if message.starts_with("rate_limited") {
                        pool.mark_rate_limited(
                            account.provider,
                            &account.label,
                            RATE_LIMIT_COOLDOWN_SECS,
                        );
                        if let Some(id) = account.id {
                            let until = chrono::Utc::now().timestamp_millis()
                                + (RATE_LIMIT_COOLDOWN_SECS as i64) * 1000;
                            let _ = db.set_secret_rate_limit(id, until);
                        }
                        "rate_limited"
                    } else {
                        "error"
                    };
                    log(status, 0, Some(&message));
                    last_error = Some(message);
                }
            }
        }
    }

    let no_keys = "No Groq, Gemini or Cloudflare API keys are available. Add free-tier keys \
                   in AI Providers";
    Err(match (cloud_attempts, last_error) {
        (0, Some(local_error)) => {
            format!("{no_keys}. Local Ollama fallback also failed: {local_error}")
        }
        (0, None) => format!("{no_keys}."),
        (_, Some(error)) => error,
        (_, None) => {
            "Every AI provider is cooling down after rate limits. Try again shortly.".to_string()
        }
    })
}

/// Draft fields extracted from an LLM's JSON reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedDraft {
    pub headline: String,
    pub body: String,
    pub social_hook: Option<String>,
    pub engagement_question: Option<String>,
    pub hashtags: Vec<String>,
}

#[derive(Deserialize)]
struct RawDraft {
    #[serde(default)]
    headline: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    social_hook: Option<String>,
    #[serde(default)]
    engagement_question: Option<String>,
    #[serde(default)]
    hashtags: serde_json::Value,
}

/// Parses an LLM reply into draft fields. Tolerates Markdown code fences, `<think>` blocks,
/// and prose around the JSON object, and hashtags given as an array or a single string.
pub fn parse_draft_response(content: &str) -> std::result::Result<ParsedDraft, String> {
    let json = extract_json_object(content).ok_or("no JSON object found in reply")?;
    let raw: RawDraft = serde_json::from_str(json).map_err(|e| e.to_string())?;

    let headline = raw.headline.trim().to_string();
    let body = raw.body.trim().to_string();
    if headline.is_empty() {
        return Err("missing headline".to_string());
    }
    if body.is_empty() {
        return Err("missing body".to_string());
    }
    let clean = |value: Option<String>| {
        value
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let hashtags = match raw.hashtags {
        serde_json::Value::Array(items) => items
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        serde_json::Value::String(text) => {
            text.split([',', ' ', '\n']).map(str::to_string).collect()
        }
        _ => Vec::new(),
    };

    Ok(ParsedDraft {
        headline,
        body,
        social_hook: clean(raw.social_hook),
        engagement_question: clean(raw.engagement_question),
        hashtags,
    })
}

fn extract_json_object(content: &str) -> Option<&str> {
    // Reasoning models served through Ollama may prepend a <think>...</think> block.
    let content = match content.rfind("</think>") {
        Some(end) => &content[end + "</think>".len()..],
        None => content,
    };
    let start = content.find('{')?;
    let end = content.rfind('}')?;
    (end > start).then(|| &content[start..=end])
}

/// Cleans model-suggested hashtags: strips `#` and inner whitespace, drops duplicates and
/// the niche's configured defaults (which the publisher adds itself), and caps the count.
pub fn normalize_hashtags(raw: &[String], defaults: &[String], max: usize) -> Vec<String> {
    let mut seen: HashSet<String> = defaults
        .iter()
        .map(|t| t.trim().trim_start_matches('#').to_lowercase())
        .collect();
    let mut out = Vec::new();
    for tag in raw {
        let cleaned: String = tag
            .trim()
            .trim_start_matches('#')
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '#' && *c != ',')
            .collect();
        if cleaned.is_empty() || !seen.insert(cleaned.to_lowercase()) {
            continue;
        }
        out.push(cleaned);
        if out.len() >= max {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn parses_fenced_json_with_think_block() {
        let reply = "<think>plan {not json}</think>\n```json\n{\"headline\":\" New jobs \",\
                     \"body\":\"Body text\",\"social_hook\":\"\",\"engagement_question\":\"Applying?\",\
                     \"hashtags\":[\"#Jobs\",\"Career\"]}\n```";
        let parsed = parse_draft_response(reply).unwrap();
        assert_eq!(parsed.headline, "New jobs");
        assert_eq!(parsed.social_hook, None);
        assert_eq!(parsed.engagement_question.as_deref(), Some("Applying?"));
        assert_eq!(parsed.hashtags, vec!["#Jobs", "Career"]);
    }

    #[test]
    fn cloud_providers_run_first_and_local_ollama_last() {
        let configured = vec![
            (LlmProvider::Ollama, "qwen2.5".to_string()),
            (LlmProvider::Gemini, "gemini-x".to_string()),
            (LlmProvider::Groq, "groq-x".to_string()),
        ];
        let chain = effective_chain(&configured);
        let providers: Vec<LlmProvider> = chain.iter().map(|(p, _)| *p).collect();
        assert_eq!(
            providers,
            vec![
                LlmProvider::Gemini,
                LlmProvider::Groq,
                LlmProvider::Cloudflare,
                LlmProvider::Ollama
            ]
        );
        assert_eq!(chain[0].1, "gemini-x");
        assert_eq!(chain[2].1, DEFAULT_CLOUDFLARE_MODEL);
        assert_eq!(chain[3].1, "qwen2.5");
        assert_eq!(effective_chain(&[]).last().unwrap().1, DEFAULT_OLLAMA_MODEL);
    }

    #[test]
    fn rejects_replies_without_body() {
        assert!(parse_draft_response("{\"headline\":\"Only\"}").is_err());
        assert!(parse_draft_response("I cannot help with that").is_err());
    }

    #[test]
    fn hashtag_string_and_normalization() {
        let parsed = parse_draft_response(
            "{\"headline\":\"H\",\"body\":\"B\",\"hashtags\":\"#BD Jobs, #career #BD\"}",
        )
        .unwrap();
        let tags = normalize_hashtags(&parsed.hashtags, &["#bd".to_string()], 4);
        assert_eq!(tags, vec!["Jobs", "career"]);
        let many: Vec<String> = (0..10).map(|i| format!("tag {i}")).collect();
        assert_eq!(normalize_hashtags(&many, &[], 4).len(), 4);
        assert_eq!(normalize_hashtags(&many, &[], 4)[0], "tag0");
    }

    /// Serves one canned OpenAI-compatible reply per connection on a local port.
    async fn fake_llm_server(reply_content: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 4096];
                    // Read headers, then the declared body length.
                    loop {
                        let n = socket.read(&mut chunk).await.unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&chunk[..n]);
                        let text = String::from_utf8_lossy(&buf);
                        if let Some(header_end) = text.find("\r\n\r\n") {
                            let len = text[..header_end]
                                .lines()
                                .find_map(|l| {
                                    l.to_ascii_lowercase()
                                        .strip_prefix("content-length:")
                                        .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                                })
                                .unwrap_or(0);
                            if buf.len() >= header_end + 4 + len {
                                break;
                            }
                        }
                    }
                    let body = serde_json::json!({
                        "choices": [{"message": {"role": "assistant", "content": reply_content}}],
                        "usage": {"total_tokens": 42}
                    })
                    .to_string();
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        format!("http://{addr}/v1")
    }

    fn seed_article(db: &Database, niche_id: &str, url: &str, content: &str) {
        let hash = crate::crypto::sha256_hex(url);
        db.save_canonical_item(
            url,
            &hash,
            "Example News",
            "Raw title",
            "Clean title",
            Some(content),
            None,
            None,
            Some("direct"),
            "enriched",
        )
        .unwrap();
        db.link_item_to_niche(&hash, niche_id, "google_news")
            .unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn drafts_linked_articles_through_ollama_fallback() {
        let db = Database::open_in_memory().unwrap();
        let niche = db.list_niches().unwrap().remove(0);
        let base = fake_llm_server(
            "{\"headline\":\"Drafted headline\",\"body\":\"Drafted body\",\
             \"social_hook\":\"Hook\",\"engagement_question\":\"Q?\",\"hashtags\":[\"Jobs\"]}",
        )
        .await;
        db.set_setting("ai.ollama_base_url", &base, "string")
            .unwrap();

        seed_article(
            &db,
            &niche.id,
            "https://example.com/a",
            "A long enough article body.",
        );
        // An article from another niche (or none) must not be drafted for this niche.
        let other_hash = crate::crypto::sha256_hex("https://example.com/unlinked");
        db.save_canonical_item(
            "https://example.com/unlinked",
            &other_hash,
            "X",
            "T",
            "T",
            Some("Body"),
            None,
            None,
            None,
            "enriched",
        )
        .unwrap();

        // Cloud providers come first, but with no vault keys only the local fallback runs.
        let pool = AccountPool::new();
        let report = run_drafting_once(&db, &pool, None).await.unwrap();
        assert_eq!(report.candidates, 1, "{report:?}");
        assert_eq!(report.drafted, 1, "{report:?}");
        assert!(!report.stopped_early);

        let drafts = db
            .list_drafts(Some(crate::domain::DraftStatus::Drafted), 10)
            .unwrap();
        assert_eq!(drafts.len(), 1);
        assert_eq!(drafts[0].headline, "Drafted headline");
        assert_eq!(drafts[0].hashtags, vec!["Jobs"]);
        assert_eq!(drafts[0].social_hook.as_deref(), Some("Hook"));
        assert_eq!(drafts[0].source_url, "https://example.com/a");

        // A second pass has nothing left to draft.
        let again = run_drafting_once(&db, &pool, None).await.unwrap();
        assert_eq!(again.candidates, 0);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stops_and_reports_when_output_is_unusable() {
        let db = Database::open_in_memory().unwrap();
        let niche = db.list_niches().unwrap().remove(0);
        let base = fake_llm_server("Sorry, I can't do that.").await;
        db.set_setting("ai.ollama_base_url", &base, "string")
            .unwrap();
        seed_article(&db, &niche.id, "https://example.com/a", "Body one");
        seed_article(&db, &niche.id, "https://example.com/b", "Body two");

        let report = run_drafting_once(&db, &AccountPool::new(), None)
            .await
            .unwrap();
        assert_eq!(report.drafted, 0);
        assert_eq!(report.failed, 1);
        assert!(report.stopped_early);
        let error = report.last_error.unwrap();
        assert!(error.contains("unusable JSON"), "{error}");
        assert!(
            error.starts_with("No Groq, Gemini or Cloudflare API keys"),
            "{error}"
        );
        // The article stays a candidate so the next run retries it.
        assert_eq!(db.list_draft_candidates(&niche.id, 10).unwrap().len(), 2);
    }

    #[test]
    fn vault_keys_join_the_pool_only_with_master_key() {
        let db = Database::open_in_memory().unwrap();
        db.save_ai_secret(
            LlmProvider::Groq,
            "groq-1",
            "gsk_secret_value",
            "master",
            None,
        )
        .unwrap();
        assert_eq!(load_provider_accounts(&db, None).len(), 1);
        assert_eq!(load_provider_accounts(&db, Some("wrong")).len(), 1);
        let accounts = load_provider_accounts(&db, Some("master"));
        assert_eq!(accounts.len(), 2);
        assert_eq!(accounts[1].provider, LlmProvider::Groq);
        assert_eq!(accounts[1].api_key, "gsk_secret_value");

        // A persisted 429 cooldown keeps the key out of the pool until it expires.
        let id = accounts[1].id.unwrap();
        let future = chrono::Utc::now().timestamp_millis() + 60_000;
        db.set_secret_rate_limit(id, future).unwrap();
        assert_eq!(load_provider_accounts(&db, Some("master")).len(), 1);
        db.set_secret_rate_limit(id, 0).unwrap();
        assert!(db.set_ai_secret_active(id, false).unwrap());
        assert_eq!(load_provider_accounts(&db, Some("master")).len(), 1);
        let summaries = db.list_ai_key_summaries().unwrap();
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].masked_id, "gsk_...alue");
        assert!(!summaries[0].is_active);
        assert!(db.delete_ai_secret(id).unwrap());
        assert!(db.list_ai_key_summaries().unwrap().is_empty());
    }
}
