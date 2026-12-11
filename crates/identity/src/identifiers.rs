use crate::{IdentityError, error::ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::rand::{SecureRandom, SystemRandom};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};
pub fn unix_time() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn random<const N: usize>() -> Result<[u8; N], IdentityError> {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| IdentityError::Unavailable("Randomness unavailable"))?;
    Ok(bytes)
}
pub fn opaque_id() -> Result<String, IdentityError> {
    Ok(hex::encode(random::<16>()?))
}
pub fn random_secret() -> Result<String, IdentityError> {
    Ok(URL_SAFE_NO_PAD.encode(random::<32>()?))
}
pub fn secret_hash(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}
/// Pairwise account ID. The length prefix separates the issuer from its subject.
pub fn service_id(name: &str) -> String {
    user_id("local-service", name)
}
pub fn user_id(issuer: &str, subject: &str) -> String {
    let mut h = Sha256::new();
    h.update((issuer.len() as u64).to_be_bytes());
    h.update(issuer);
    h.update(subject);
    hex::encode(h.finalize())[..32].to_string()
}
pub(crate) fn token(prefix: &str) -> Result<(String, String), IdentityError> {
    let value = format!("{prefix}{}", random_secret()?);
    let digest = secret_hash(&value);
    Ok((value, digest))
}
pub(crate) fn label(value: &str) -> Result<&str, IdentityError> {
    let value = value.trim();
    ensure(
        !value.is_empty() && value.chars().count() <= 100 && !value.chars().any(char::is_control),
        "Invalid label",
    )?;
    Ok(value)
}
pub(crate) fn is_valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|v| v.is_ascii_digit() || matches!(v, b'a'..=b'f'))
}
