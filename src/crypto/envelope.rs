//! AES-GCM-256 DEK/KEK envelope encryption and SHA-256 helpers.
//!
//! Wire-compatible with Echosphere's `v1-aes-gcm` JSON envelope (`src/utils/crypto.ts`)
//! so encrypted secrets can be rotated or migrated cleanly at $0 cost.

use aes_gcm::{
    Aes256Gcm,
    aead::{Aead, KeyInit},
};
use anyhow::{Context, Result, bail};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CipherPart {
    pub ciphertext: String,
    pub iv: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvelopePayload {
    pub version: String,
    pub dek: CipherPart,
    pub secret: CipherPart,
}

/// Computes lowercase hex-encoded SHA-256 digest of input text (e.g. `url_origin -> url_hash`).
pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Masks an API key or Facebook token for safe display in UI and logs.
pub fn mask_credential(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "none".to_string();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 6 {
        return "***".to_string();
    }
    if chars.len() <= 10 {
        let head: String = chars[..2].iter().collect();
        let tail: String = chars[chars.len() - 2..].iter().collect();
        return format!("{head}...{tail}");
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}...{tail}")
}

fn derive_kek(master_key: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(master_key.as_bytes());
    hasher.finalize().into()
}

fn random_iv() -> [u8; 12] {
    rand::random()
}

fn random_dek() -> [u8; 32] {
    rand::random()
}

fn decode_iv(encoded: &str) -> Result<[u8; 12]> {
    BASE64
        .decode(encoded)?
        .try_into()
        .map_err(|raw: Vec<u8>| anyhow::anyhow!("expected 12 bytes, got {}", raw.len()))
}

/// Encrypts a plaintext secret using an ephemeral 256-bit DEK wrapped by the master KEK.
pub fn encrypt_envelope(secret_plaintext: &str, master_key: &str) -> Result<String> {
    if master_key.is_empty() {
        bail!("master key cannot be empty");
    }

    let kek_bytes = derive_kek(master_key);
    let dek_bytes = random_dek();

    let dek_cipher = Aes256Gcm::new(&dek_bytes.into());
    let secret_iv = random_iv();
    let secret_ciphertext = dek_cipher
        .encrypt(&secret_iv.into(), secret_plaintext.as_bytes())
        .map_err(|err| anyhow::anyhow!("failed to encrypt secret payload: {err}"))?;

    let kek_cipher = Aes256Gcm::new(&kek_bytes.into());
    let dek_iv = random_iv();
    let dek_ciphertext = kek_cipher
        .encrypt(&dek_iv.into(), dek_bytes.as_slice())
        .map_err(|err| anyhow::anyhow!("failed to wrap DEK: {err}"))?;

    let envelope = EnvelopePayload {
        version: "v1-aes-gcm".to_string(),
        dek: CipherPart {
            ciphertext: BASE64.encode(dek_ciphertext),
            iv: BASE64.encode(dek_iv),
        },
        secret: CipherPart {
            ciphertext: BASE64.encode(secret_ciphertext),
            iv: BASE64.encode(secret_iv),
        },
    };

    serde_json::to_string(&envelope).context("failed to serialize envelope JSON")
}

/// Decrypts a `v1-aes-gcm` JSON envelope using the master key.
pub fn decrypt_envelope(envelope_json: &str, master_key: &str) -> Result<String> {
    let envelope: EnvelopePayload =
        serde_json::from_str(envelope_json).context("invalid envelope JSON format")?;

    if envelope.version != "v1-aes-gcm" {
        bail!("unsupported envelope version: {}", envelope.version);
    }

    let kek_bytes = derive_kek(master_key);
    let kek_cipher = Aes256Gcm::new(&kek_bytes.into());

    let dek_iv = decode_iv(&envelope.dek.iv).context("invalid DEK IV")?;
    let dek_ciphertext = BASE64
        .decode(&envelope.dek.ciphertext)
        .context("invalid DEK ciphertext base64")?;

    let raw_dek = kek_cipher
        .decrypt(&dek_iv.into(), dek_ciphertext.as_ref())
        .map_err(|_| anyhow::anyhow!("failed to unwrap DEK: invalid master key or ciphertext"))?;

    let raw_dek: [u8; 32] = raw_dek.try_into().map_err(|raw: Vec<u8>| {
        anyhow::anyhow!("unexpected unwrapped DEK length: {}", raw.len())
    })?;

    let dek_cipher = Aes256Gcm::new(&raw_dek.into());
    let secret_iv = decode_iv(&envelope.secret.iv).context("invalid secret IV")?;
    let secret_ciphertext = BASE64
        .decode(&envelope.secret.ciphertext)
        .context("invalid secret ciphertext base64")?;

    let plain_bytes = dek_cipher
        .decrypt(&secret_iv.into(), secret_ciphertext.as_ref())
        .map_err(|_| anyhow::anyhow!("failed to decrypt secret payload"))?;

    String::from_utf8(plain_bytes).context("decrypted secret is not valid UTF-8")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_envelope_encryption() {
        let master = "local-desktop-master-key-123";
        let secret = "EAAGm0PX4ZCpsBA-example-facebook-token";
        let envelope = encrypt_envelope(secret, master).expect("encrypt");
        assert!(envelope.contains("v1-aes-gcm"));
        let decrypted = decrypt_envelope(&envelope, master).expect("decrypt");
        assert_eq!(decrypted, secret);
    }

    /// Written by the aes-gcm 0.10 build, so keys saved before a crate upgrade stay readable.
    #[test]
    fn reads_secrets_saved_by_earlier_versions() {
        let saved = r#"{"version":"v1-aes-gcm","dek":{"ciphertext":"E/lTmLxSz8C4M0i1Yk7TR4RqDBE7t6k4aMk6htNtV+pPVneSUCl5jeFXQbxA2/Se","iv":"P2xm6sMI/62Os32c"},"secret":{"ciphertext":"qqEHoH7iGsH3r9pwpHvWXxdwuon+i+qsO+uB66Dh87Ol/63IMng=","iv":"Cogyo1qi+uAsvFr0"}}"#;
        assert_eq!(
            decrypt_envelope(saved, "compat-master").unwrap(),
            "old-version-secret ✓"
        );
        let short_iv = saved.replace("Cogyo1qi+uAsvFr0", "Cogy");
        assert!(decrypt_envelope(&short_iv, "compat-master").is_err());
    }

    #[test]
    fn wrong_master_key_fails() {
        let envelope = encrypt_envelope("my-api-key", "correct-key").expect("encrypt");
        assert!(decrypt_envelope(&envelope, "wrong-key").is_err());
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
