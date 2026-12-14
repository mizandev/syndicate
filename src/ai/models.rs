//! Each provider's current model list: fetched with the person's own key, narrowed to
//! models that write text (no speech, image, embedding or safety-filter models) and
//! ranked so the best general model comes first. The first one is used until the person
//! picks another on the AI Providers screen.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use regex::Regex;

use crate::ai::pool::ProviderAccount;
use crate::db::Database;
use crate::domain::LlmProvider;

/// Providers whose model can be chosen, in drafting order (local Ollama last).
pub const CHOOSABLE: [LlmProvider; 5] = [
    LlmProvider::Groq,
    LlmProvider::Gemini,
    LlmProvider::Cloudflare,
    LlmProvider::Custom,
    LlmProvider::Ollama,
];

fn choice_key(provider: LlmProvider) -> String {
    format!("ai.model.{}", provider.as_str())
}
fn chosen_by_key(provider: LlmProvider) -> String {
    format!("ai.model_set_by.{}", provider.as_str())
}
fn list_key(provider: LlmProvider) -> String {
    format!("ai.models.{}", provider.as_str())
}

/// The model in use for each provider that has one chosen (by the person or by rank).
pub fn model_choices(db: &Database) -> HashMap<LlmProvider, String> {
    CHOOSABLE
        .into_iter()
        .filter_map(|p| {
            db.get_setting(&choice_key(p))
                .ok()
                .flatten()
                .map(|m| m.trim().to_string())
                .filter(|m| !m.is_empty())
                .map(|m| (p, m))
        })
        .collect()
}

/// The last fetched model list of each provider, best first.
pub fn saved_model_lists(db: &Database) -> HashMap<LlmProvider, Vec<String>> {
    CHOOSABLE
        .into_iter()
        .filter_map(|p| {
            let raw = db.get_setting(&list_key(p)).ok().flatten()?;
            let list: Vec<String> = serde_json::from_str(&raw).ok()?;
            (!list.is_empty()).then_some((p, list))
        })
        .collect()
}

/// True when the person picked the model, so a new list does not replace it.
pub fn chosen_by_user(db: &Database, provider: LlmProvider) -> bool {
    db.get_setting(&chosen_by_key(provider))
        .ok()
        .flatten()
        .is_some_and(|v| v == "user")
}

/// Saves the person's choice. `None` goes back to the best model on the list.
pub fn choose_model(db: &Database, provider: LlmProvider, model: Option<&str>) -> Result<()> {
    match model.map(str::trim).filter(|m| !m.is_empty()) {
        Some(model) => {
            db.set_setting(&choice_key(provider), model, "string")?;
            db.set_setting(&chosen_by_key(provider), "user", "string")?;
        }
        None => {
            db.set_setting(&chosen_by_key(provider), "auto", "string")?;
            if let Some(best) = saved_model_lists(db)
                .remove(&provider)
                .and_then(|l| l.into_iter().next())
            {
                db.set_setting(&choice_key(provider), &best, "string")?;
            }
        }
    }
    Ok(())
}

/// Saves a freshly fetched list and, unless the person picked one that is still listed,
/// uses its best model. Returns the model in use.
pub fn save_model_list(
    db: &Database,
    provider: LlmProvider,
    list: &[String],
) -> Result<Option<String>> {
    if list.is_empty() {
        return Ok(model_choices(db).remove(&provider));
    }
    db.set_setting(&list_key(provider), &serde_json::to_string(list)?, "json")?;
    let current = model_choices(db).remove(&provider);
    let keep = chosen_by_user(db, provider) && current.as_ref().is_some_and(|m| list.contains(m));
    if keep {
        return Ok(current);
    }
    db.set_setting(&choice_key(provider), &list[0], "string")?;
    db.set_setting(&chosen_by_key(provider), "auto", "string")?;
    Ok(Some(list[0].clone()))
}

/// What a model-list refresh found, per provider.
#[derive(Debug, Default, Clone)]
pub struct ModelRefresh {
    pub updated: Vec<(LlmProvider, usize, Option<String>)>,
    pub failed: Vec<(LlmProvider, String)>,
}

/// Fetches the model list of every provider with a key (or just `only`) and saves it.
pub async fn refresh_model_lists(
    db: &Database,
    accounts: &[ProviderAccount],
    only: Option<LlmProvider>,
) -> ModelRefresh {
    let mut report = ModelRefresh::default();
    let mut done = std::collections::HashSet::new();
    for account in accounts {
        if only.is_some_and(|p| p != account.provider) || !done.insert(account.provider) {
            continue;
        }
        match list_chat_models(account).await {
            Ok(list) => {
                let list = usable_first(db, account, list).await;
                match save_model_list(db, account.provider, &list) {
                    Ok(model) => report.updated.push((account.provider, list.len(), model)),
                    Err(e) => report.failed.push((account.provider, format!("{e:#}"))),
                }
            }
            // No local Ollama is not a problem worth reporting.
            Err(_) if account.provider == LlmProvider::Ollama => {}
            Err(e) => report.failed.push((account.provider, format!("{e:#}"))),
        }
    }
    report
}

/// Tries the best few models with a tiny request, so the one used is one this key can
/// really chat with (some listed models need a paid plan). Models that refuse move to
/// the end; a choice the person made is left alone.
async fn usable_first(
    db: &Database,
    account: &ProviderAccount,
    mut list: Vec<String>,
) -> Vec<String> {
    if chosen_by_user(db, account.provider)
        && model_choices(db)
            .get(&account.provider)
            .is_some_and(|m| list.contains(m))
    {
        return list;
    }
    // Drafting allows a slow model up to about 45 seconds.
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .build()
    else {
        return list;
    };
    let mut refused = Vec::new();
    for _ in 0..list.len().min(3) {
        if probe(&client, account, &list[0]).await {
            break;
        }
        refused.push(list.remove(0));
    }
    list.extend(refused);
    list
}

/// True when `model` answers a two-word chat request with this key.
pub async fn probe(client: &reqwest::Client, account: &ProviderAccount, model: &str) -> bool {
    probe_error(client, account, model).await.is_none()
}

/// Why `model` did not answer a short chat request, or `None` when it did.
pub async fn probe_error(
    client: &reqwest::Client,
    account: &ProviderAccount,
    model: &str,
) -> Option<String> {
    let request = crate::ai::runner::ChatRequest {
        model: model.to_string(),
        messages: vec![crate::ai::ChatMessage {
            role: "user".into(),
            content: "Reply with the word OK.".into(),
        }],
        temperature: 0.0,
        // Reasoning models think before they answer; leave room for that.
        max_tokens: 512,
        json_mode: false,
        timeout_secs: 45,
    };
    crate::ai::execute_chat_completion(client, account, &request)
        .await
        .err()
        .map(|e| format!("{e:#}"))
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()?)
}

/// The text models a key can use, best first.
pub async fn list_chat_models(account: &ProviderAccount) -> Result<Vec<String>> {
    let ids = fetch_model_ids(account).await?;
    Ok(rank_models(account.provider, ids))
}

/// Model ids from the provider, already narrowed by what the provider says a model can do.
pub async fn fetch_model_ids(account: &ProviderAccount) -> Result<Vec<String>> {
    let client = client()?;
    let key = account.api_key.trim();
    match account.provider {
        LlmProvider::Gemini => {
            let body: serde_json::Value = client
                .get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000")
                .header("x-goog-api-key", key)
                .send()
                .await?
                .error_for_status()
                .context("Google did not list models")?
                .json()
                .await?;
            Ok(body["models"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| {
                    m["supportedGenerationMethods"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|v| v == "generateContent"))
                })
                .filter_map(|m| m["name"].as_str())
                .map(|n| n.trim_start_matches("models/").to_string())
                .collect())
        }
        LlmProvider::Cloudflare => {
            let Some(account_id) = account.account_id.as_deref() else {
                bail!("the Cloudflare key has no account ID");
            };
            let body: serde_json::Value = client
                .get(format!(
                    "https://api.cloudflare.com/client/v4/accounts/{account_id}/ai/models/search"
                ))
                .query(&[("task", "Text Generation"), ("per_page", "200")])
                .bearer_auth(key)
                .send()
                .await?
                .error_for_status()
                .context("Cloudflare did not list models")?
                .json()
                .await?;
            Ok(body["result"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| {
                    // Skip models Cloudflare marks as retired or about to be.
                    !m["properties"].as_array().is_some_and(|props| {
                        props.iter().any(|p| {
                            p["property_id"].as_str().is_some_and(|id| {
                                id.contains("deprecat") || id.contains("planned_deprecation")
                            })
                        })
                    })
                })
                .filter_map(|m| m["name"].as_str().map(str::to_string))
                .collect())
        }
        _ => {
            let endpoint = crate::ai::runner::provider_chat_endpoint(account);
            let base = endpoint.trim_end_matches("/chat/completions");
            let mut request = client.get(format!("{base}/models"));
            if !key.is_empty() {
                request = request.bearer_auth(key);
            }
            let body: serde_json::Value = request
                .send()
                .await?
                .error_for_status()
                .with_context(|| format!("{} did not list models", account.provider.as_str()))?
                .json()
                .await?;
            Ok(body["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| m["active"].as_bool() != Some(false))
                .filter_map(|m| m["id"].as_str().map(str::to_string))
                .collect())
        }
    }
}

/// Names of models that don't write chat text: speech, images, embeddings, safety
/// classifiers, rerankers and the like.
static NOT_CHAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)whisper|tts|speech|audio|transcri|embed|rerank|guard|safeguard|moderat|classif|image|imagen|vision-only|diffusion|flux|dall|sdxl|stable-|veo|lyria|aqa|bge|clip|detr|resnet|ocr|orpheus|playai|melotts|nova-|live|robotics|computer-use|-native-|learnlm|gemma-3n|deep-research|tool-use-preview|smart-turn|deepgram|aura",
    )
    .unwrap()
});

/// Puts text models in order, best general model first, and drops the rest.
pub fn rank_models(provider: LlmProvider, ids: Vec<String>) -> Vec<String> {
    let mut models: Vec<(i64, String)> = ids
        .into_iter()
        .filter(|id| !NOT_CHAT.is_match(id))
        .map(|id| (score(provider, &id), id))
        .collect();
    models.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    models.dedup_by(|a, b| a.1 == b.1);
    models.into_iter().map(|(_, id)| id).collect()
}

static SIZE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|[-_/:x])(\d+(?:\.\d+)?)b(?:$|[-_.:])").unwrap());
static GEMINI_VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)gemini-(\d+(?:\.\d+)?)").unwrap());
static FAMILY_VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:llama|qwen|mistral|gemma|deepseek|kimi|glm|phi|gpt-oss)[-_]?(\d+(?:\.\d+)?)",
    )
    .unwrap()
});

/// Higher is better. Gemini: newest Flash first (Pro has almost no free quota, Lite is
/// weaker). Others: bigger and newer general instruction models first.
fn score(provider: LlmProvider, id: &str) -> i64 {
    let lower = id.to_ascii_lowercase();
    let mut score: i64 = 0;
    if provider == LlmProvider::Gemini || lower.contains("gemini") {
        let version = GEMINI_VERSION
            .captures(&lower)
            .and_then(|c| c[1].parse::<f64>().ok())
            .unwrap_or(0.0);
        score += (version * 1000.0) as i64;
        score += if lower.contains("flash-lite") {
            100
        } else if lower.contains("flash") {
            400
        } else if lower.contains("pro") {
            200
        } else {
            0
        };
        // Code names ("gemini-4-argon") and "-latest" aliases change without notice.
        if !(lower.contains("flash") || lower.contains("pro")) || lower.contains("latest") {
            score -= 2500;
        }
        if lower.contains("gemma") || lower.contains("omni") || !lower.starts_with("gemini") {
            score -= 3000;
        }
    } else {
        let size = SIZE
            .captures(&lower)
            .and_then(|c| c[1].parse::<f64>().ok())
            .unwrap_or(0.0)
            .min(1000.0);
        // Diminishing returns: 70b over 8b matters more than 405b over 120b.
        score += ((size + 1.0).ln() * 300.0) as i64;
        let version = FAMILY_VERSION
            .captures(&lower)
            .and_then(|c| c[1].parse::<f64>().ok())
            .unwrap_or(0.0)
            .min(10.0);
        score += (version * 60.0) as i64;
        for (word, bonus) in [
            ("gpt-oss", 500),
            ("kimi", 450),
            ("versatile", 150),
            ("instruct", 120),
            ("chat", 60),
            ("maverick", 80),
            ("scout", 40),
        ] {
            if lower.contains(word) {
                score += bonus;
            }
        }
    }
    for (word, penalty) in [
        ("preview", 150),
        ("exp", 150),
        ("instant", 200),
        ("lora", 400),
        ("awq", 100),
        ("int8", 50),
        ("coder", 250),
        ("math", 400),
        ("reasoning", 50),
        ("tts", 1000),
        ("-mini", 150),
        ("tiny", 300),
        ("small", 150),
    ] {
        if lower.contains(word) {
            score -= penalty;
        }
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn keeps_text_models_and_puts_the_best_first() {
        let groq = rank_models(
            LlmProvider::Groq,
            ids(&[
                "whisper-large-v3",
                "llama-3.1-8b-instant",
                "llama-3.3-70b-versatile",
                "meta-llama/llama-guard-4-12b",
                "playai-tts",
                "openai/gpt-oss-120b",
                "openai/gpt-oss-20b",
            ]),
        );
        assert_eq!(groq[0], "openai/gpt-oss-120b");
        assert!(
            !groq
                .iter()
                .any(|m| m.contains("whisper") || m.contains("guard") || m.contains("tts"))
        );
        assert!(
            groq.iter().position(|m| m == "llama-3.3-70b-versatile")
                < groq.iter().position(|m| m == "llama-3.1-8b-instant")
        );

        let gemini = rank_models(
            LlmProvider::Gemini,
            ids(&[
                "gemini-2.0-flash",
                "gemini-2.5-flash-lite",
                "gemini-2.5-flash",
                "gemini-2.5-pro",
                "gemini-2.5-flash-preview-tts",
                "gemini-embedding-001",
                "gemma-3-27b-it",
            ]),
        );
        assert_eq!(gemini[0], "gemini-2.5-flash");
        assert!(
            !gemini
                .iter()
                .any(|m| m.contains("tts") || m.contains("embedding"))
        );

        let cf = rank_models(
            LlmProvider::Cloudflare,
            ids(&[
                "@cf/meta/llama-3.1-8b-instruct",
                "@cf/meta/llama-3.3-70b-instruct-fp8-fast",
                "@cf/meta/llama-guard-3-8b",
            ]),
        );
        assert_eq!(cf[0], "@cf/meta/llama-3.3-70b-instruct-fp8-fast");
        assert_eq!(cf.len(), 2);
    }

    #[test]
    fn a_users_choice_survives_a_new_list_while_it_is_listed() {
        let db = Database::open_in_memory().unwrap();
        let p = LlmProvider::Groq;
        let first = ids(&["a-70b", "b-8b"]);
        assert_eq!(
            save_model_list(&db, p, &first).unwrap().as_deref(),
            Some("a-70b")
        );
        choose_model(&db, p, Some("b-8b")).unwrap();
        assert_eq!(
            save_model_list(&db, p, &first).unwrap().as_deref(),
            Some("b-8b")
        );
        // Gone from the list: back to the best one.
        let second = ids(&["c-120b", "a-70b"]);
        assert_eq!(
            save_model_list(&db, p, &second).unwrap().as_deref(),
            Some("c-120b")
        );
        choose_model(&db, p, None).unwrap();
        assert!(!chosen_by_user(&db, p));
    }
}
