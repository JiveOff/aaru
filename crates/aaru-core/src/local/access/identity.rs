//! How a tool knows that it speaks to the same Aaru as before. See "Is it the same Aaru?" in
//! `docs/http.md`.
//!
//! One secret for each installation, and from it a key pair for each tool: two tools cannot
//! find out that they have the same player by comparing what they got.

use anyhow::{Context, Result, anyhow};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64;
use ed25519_dalek::{Signer as _, SigningKey};
use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;

use super::Source;

/// Signed before the challenge, so that a signature is good for nothing else.
const PREFIX: &str = "aaru-identity-v1";

/// The secret of this installation. Never logged, nor shown.
pub struct Master([u8; 32]);

impl Master {
    pub fn new() -> Result<Self> {
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|e| anyhow!("no random numbers: {e}"))?;
        Ok(Self(bytes))
    }

    pub fn from_text(text: &str) -> Result<Self> {
        // Without the source: it may quote the secret.
        let bytes = BASE64.decode(text.trim()).ok();
        let bytes = bytes.and_then(|bytes| bytes.try_into().ok());
        bytes.map(Self).context("not a secret of Aaru")
    }

    pub fn to_text(&self) -> String {
        BASE64.encode(self.0)
    }

    /// The same as before for a tool that lost its access and asks again.
    pub(super) fn key_for(&self, source: &Source, name: &str) -> SigningKey {
        let (kind, tool) = match source {
            Source::Site(site) => ("site", site.as_str()),
            Source::Program(_) => ("program", name),
        };
        let mut hmac = Hmac::<Sha256>::new_from_slice(&self.0).expect("any length is good");
        for part in [PREFIX, "\n", kind, "\n", tool] {
            hmac.update(part.as_bytes());
        }
        SigningKey::from_bytes(&hmac.finalize().into_bytes().into())
    }
}

/// The public key, which is all that a tool needs to check.
pub(super) fn of(key: &SigningKey) -> String {
    BASE64.encode(key.verifying_key().as_bytes())
}

pub(super) fn sign(key: &SigningKey, challenge: &str) -> String {
    BASE64.encode(key.sign(signed(&of(key), challenge).as_bytes()).to_bytes())
}

fn signed(identity: &str, challenge: &str) -> String {
    format!("{PREFIX}\n{identity}\n{challenge}")
}

/// Long enough to never come twice, and on one line.
pub fn is_challenge(text: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
    (16..=128).contains(&text.len()) && text.bytes().all(plain)
}

/// Whether the Aaru with this identity signed this challenge.
#[cfg(test)]
pub fn is_signed(identity: &str, challenge: &str, signature: &str) -> bool {
    let check = || {
        let key: [u8; 32] = BASE64.decode(identity).ok()?.try_into().ok()?;
        let signature: [u8; 64] = BASE64.decode(signature).ok()?.try_into().ok()?;
        let key = ed25519_dalek::VerifyingKey::from_bytes(&key).ok()?;
        let message = signed(identity, challenge);
        key.verify_strict(message.as_bytes(), &signature.into())
            .ok()
    };
    check().is_some()
}
