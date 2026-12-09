//! The challenge-response auth between the bot and the agent.
//!
//! The bot sends a random nonce. The agent answers with HMAC-SHA256 of the
//! nonce, keyed with the shared secret. The bot compares in constant time.

use std::fmt;

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// The minimum length of the shared secret, in bytes.
pub const MIN_SECRET_LEN: usize = 32;

/// The error for a secret that is too short.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    #[error("the shared secret must have at least {MIN_SECRET_LEN} bytes, it has {0}")]
    SecretTooShort(usize),
}

/// The shared secret. Its `Debug` output does not show the bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Vec<u8>);

impl Secret {
    /// Makes a secret from bytes. It refuses fewer than 32 bytes.
    pub fn new(bytes: Vec<u8>) -> Result<Secret, AuthError> {
        if bytes.len() < MIN_SECRET_LEN {
            return Err(AuthError::SecretTooShort(bytes.len()));
        }
        Ok(Secret(bytes))
    }

    /// Makes a secret from the UTF-8 bytes of a text.
    pub fn from_text(text: &str) -> Result<Secret, AuthError> {
        Secret::new(text.as_bytes().to_vec())
    }

    fn mac(&self) -> HmacSha256 {
        HmacSha256::new_from_slice(&self.0).expect("HMAC accepts a key of any length")
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Secret(<{} bytes>)", self.0.len())
    }
}

/// Returns 32 random bytes as 64 hex characters.
pub fn new_nonce() -> String {
    let bytes: [u8; 32] = rand::random();
    hex::encode(bytes)
}

/// Returns HMAC-SHA256 of the nonce as hex.
pub fn sign(secret: &Secret, nonce: &str) -> String {
    let mut mac = secret.mac();
    mac.update(nonce.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

/// Checks an HMAC in constant time. Bad hex gives false.
pub fn verify(secret: &Secret, nonce: &str, hmac_hex: &str) -> bool {
    let Ok(tag) = hex::decode(hmac_hex) else {
        return false;
    };
    let mut mac = secret.mac();
    mac.update(nonce.as_bytes());
    mac.verify_slice(&tag).is_ok()
}
