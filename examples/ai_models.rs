//! Lists the chat models each AI key from `.env` can use, best first, as the AI
//! Providers screen does after a key is saved.
//!
//! ```text
//! cargo run --example ai_models
//! ```
//!
//! Uses an in-memory database, so nothing is saved.

use syndicate::ai::{drafting::load_provider_accounts, models};
use syndicate::db::Database;
use syndicate::dev_env;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dev_env::load();
    let db = Database::open_in_memory()?;
    let master_key = "example-only-master-key-not-stored";
    dev_env::import_secrets(&db, master_key);
    let raw = std::env::args().any(|a| a == "--raw");
    let mut seen = std::collections::HashSet::new();
    for account in load_provider_accounts(&db, Some(master_key)) {
        if !seen.insert(account.provider) {
            continue;
        }
        let started = std::time::Instant::now();
        if raw {
            match models::fetch_model_ids(&account).await {
                Ok(ids) => println!(
                    "{} raw ({}): {}",
                    account.provider.as_str(),
                    ids.len(),
                    ids.join(", ")
                ),
                Err(e) => println!("{}: {e:#}", account.provider.as_str()),
            }
            continue;
        }
        match models::list_chat_models(&account).await {
            Ok(list) => {
                let client = reqwest::Client::new();
                for model in list.iter().take(3) {
                    println!(
                        "  try {model}: {}",
                        models::probe_error(&client, &account, model)
                            .await
                            .map(|e| e.chars().take(240).collect::<String>())
                            .unwrap_or_else(|| "answers".into())
                    );
                }
                println!(
                    "{} ({:.1}s): {} chat models, best first:\n  {}",
                    account.provider.as_str(),
                    started.elapsed().as_secs_f32(),
                    list.len(),
                    list.join("\n  ")
                )
            }
            Err(error) => println!("{}: {error:#}", account.provider.as_str()),
        }
    }
    Ok(())
}
