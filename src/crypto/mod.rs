pub mod envelope;
pub mod vault;

pub use envelope::{
    EnvelopePayload, decrypt_envelope, encrypt_envelope, mask_credential, sha256_hex,
};
pub use vault::{MasterKeySource, resolve_master_key};
