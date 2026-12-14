//! Resolves the master key that wraps every vault secret (AI keys, Facebook Page tokens).
//!
//! `SYNDICATE_MASTER_KEY` wins when set. Otherwise a random 256-bit key is generated once
//! and stored in Syndicate's local app-data folder, so the vault works without setup.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use rand::RngCore;

pub const MASTER_KEY_ENV: &str = "SYNDICATE_MASTER_KEY";
pub const MASTER_KEY_FILE: &str = "vault.key";

/// Where the active master key came from, for display in the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MasterKeySource {
    Environment,
    LocalFile(PathBuf),
}

impl MasterKeySource {
    pub fn describe(&self) -> String {
        match self {
            Self::Environment => format!("{MASTER_KEY_ENV} environment variable"),
            Self::LocalFile(path) => format!("local key file {}", path.display()),
        }
    }
}

/// Returns the master key and its source, creating the local key file on first use.
pub fn resolve_master_key(data_dir: &Path) -> Result<(String, MasterKeySource)> {
    if let Some(key) = std::env::var(MASTER_KEY_ENV)
        .ok()
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
    {
        return Ok((key, MasterKeySource::Environment));
    }
    let path = data_dir.join(MASTER_KEY_FILE);
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let key = existing.trim().to_string();
        if !key.is_empty() {
            return Ok((key, MasterKeySource::LocalFile(path)));
        }
    }
    std::fs::create_dir_all(data_dir)
        .with_context(|| format!("failed to create {}", data_dir.display()))?;
    let mut raw = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut raw);
    let key = BASE64.encode(raw);
    // create_new: never overwrite a key another process wrote in the meantime,
    // because that would orphan every secret encrypted with it.
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => {
            use std::io::Write as _;
            file.write_all(key.as_bytes())
                .with_context(|| format!("failed to write {}", path.display()))?;
            Ok((key, MasterKeySource::LocalFile(path)))
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let key = std::fs::read_to_string(&path)?.trim().to_string();
            anyhow::ensure!(
                !key.is_empty(),
                "vault key file {} is empty",
                path.display()
            );
            Ok((key, MasterKeySource::LocalFile(path)))
        }
        Err(error) => Err(error).with_context(|| format!("failed to create {}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_key_once_and_reuses_it() {
        if std::env::var(MASTER_KEY_ENV).is_ok() {
            return; // Environment override would mask the file behaviour.
        }
        let dir = std::env::temp_dir().join(format!("syndicate-vault-{}", uuid::Uuid::new_v4()));
        let (first, source) = resolve_master_key(&dir).unwrap();
        assert!(matches!(source, MasterKeySource::LocalFile(_)));
        assert_eq!(BASE64.decode(&first).unwrap().len(), 32);
        let (second, _) = resolve_master_key(&dir).unwrap();
        assert_eq!(first, second);
        let _ = std::fs::remove_dir_all(dir);
    }
}
