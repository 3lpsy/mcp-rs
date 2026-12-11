use crate::{IdentityError, error::ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};
use sha2::{Digest, Sha256};

/// Seals linked upstream credentials so a copy of the database alone cannot use them.
pub struct Sealer(LessSafeKey);

impl Sealer {
    /// Derives the AES-256-GCM key from a high-entropy secret kept outside the database.
    pub fn new(secret: &str) -> Result<Self, IdentityError> {
        ensure(
            (32..=4096).contains(&secret.len()) && !secret.chars().any(char::is_control),
            "The link key needs at least 32 characters",
        )?;
        let mut hash = Sha256::new();
        hash.update(b"mcp-link-key\0");
        hash.update(secret.as_bytes());
        let key = UnboundKey::new(&AES_256_GCM, &hash.finalize())
            .map_err(|_| IdentityError::Invalid("Invalid link key"))?;
        Ok(Self(LessSafeKey::new(key)))
    }
    pub(crate) fn seal(&self, binding: &str, secret: &str) -> Result<String, IdentityError> {
        let mut nonce = [0; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| IdentityError::Unavailable("Randomness unavailable"))?;
        let mut data = secret.as_bytes().to_vec();
        self.0
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(binding.as_bytes()),
                &mut data,
            )
            .map_err(|_| IdentityError::Unavailable("Seal failed"))?;
        let mut out = nonce.to_vec();
        out.extend_from_slice(&data);
        Ok(URL_SAFE_NO_PAD.encode(out))
    }
    /// Fails for a blob sealed under another key or bound to another credential, backend or scope.
    pub(crate) fn open(&self, binding: &str, sealed: &str) -> Result<String, IdentityError> {
        let bytes = URL_SAFE_NO_PAD.decode(sealed)?;
        ensure(
            bytes.len() > NONCE_LEN && bytes.len() <= 4096,
            "Invalid sealed value",
        )?;
        let (nonce, data) = bytes.split_at(NONCE_LEN);
        let nonce = Nonce::try_assume_unique_for_key(nonce)
            .map_err(|_| IdentityError::Invalid("Invalid nonce"))?;
        let mut data = data.to_vec();
        let plain = self
            .0
            .open_in_place(nonce, Aad::from(binding.as_bytes()), &mut data)
            .map_err(|_| IdentityError::Invalid("Sealed value rejected"))?;
        Ok(String::from_utf8(plain.to_vec())?)
    }
}

/// Binds a sealed value to its credential, its backend and the scope document consented with it.
pub(crate) fn binding(credential: &str, backend: &str, document: &str) -> String {
    let document = hex::encode(Sha256::digest(document.as_bytes()));
    format!("mcp-scope\0{credential}\0{backend}\0{document}")
}

#[cfg(test)]
mod tests {
    use super::{Sealer, binding};

    #[test]
    fn sealed_values_open_only_for_their_key_and_binding() {
        let sealer = Sealer::new(&"k".repeat(40)).unwrap();
        let sealed = sealer
            .seal(&binding("a", "rustical", "{}"), "app-token")
            .unwrap();
        assert!(!sealed.contains("app-token"));
        assert_eq!(
            sealer
                .open(&binding("a", "rustical", "{}"), &sealed)
                .unwrap(),
            "app-token"
        );
        assert!(
            sealer
                .open(&binding("b", "rustical", "{}"), &sealed)
                .is_err()
        );
        assert!(
            sealer
                .open(&binding("a", "rustical", "{\"items\":[]}"), &sealed)
                .is_err()
        );
        let other = Sealer::new(&"j".repeat(40)).unwrap();
        assert!(
            other
                .open(&binding("a", "rustical", "{}"), &sealed)
                .is_err()
        );
        assert!(Sealer::new("short").is_err());
    }
}
