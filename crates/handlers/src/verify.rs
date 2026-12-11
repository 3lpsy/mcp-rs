use crate::{
    HandlerError,
    config::Settings,
    error::ensure,
    oidc::{Discovery, Provider, fetch},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use mcp_trace_context::{Operation, Unit};

use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
struct Header {
    alg: String,
    kid: String,
    crit: Option<Vec<String>>,
}
#[derive(Deserialize)]
struct Key {
    kty: String,
    kid: Option<String>,
    alg: Option<String>,
    #[serde(rename = "use")]
    purpose: Option<String>,
    n: Option<String>,
    e: Option<String>,
}
#[derive(Deserialize)]
struct KeySet {
    keys: Vec<Key>,
}
#[derive(Deserialize)]
struct Claims {
    iss: String,
    sub: String,
    aud: Value,
    azp: Option<String>,
    iat: i64,
    exp: i64,
    nbf: Option<i64>,
    nonce: String,
    at_hash: Option<String>,
}
pub(crate) struct Identity {
    pub subject: String,
    pub expires: i64,
}
pub(crate) async fn id_token(
    provider: &Provider,
    ends: &Discovery,
    cfg: &Settings,
    token: &str,
    nonce: &str,
    access: &str,
) -> Result<Identity, HandlerError> {
    ensure(token.len() <= 32_768, "Invalid ID token")?;
    let mut parts = token.split('.');
    let (Some(header), Some(payload), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(HandlerError::Invalid("Invalid ID token"));
    };
    let head: Header = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(header)?)?;
    ensure(
        head.alg == "RS256" && !head.kid.is_empty() && head.crit.as_ref().is_none_or(Vec::is_empty),
        "Unsupported signature",
    )?;
    let set: KeySet = fetch(
        Unit::new(Operation::OidcJwks),
        provider.http.get(ends.jwks_uri.clone()),
    )
    .await?;
    let mut keys = set.keys.iter().filter(|k| {
        k.kid.as_ref() == Some(&head.kid)
            && k.kty == "RSA"
            && k.alg.as_deref().is_none_or(|a| a == "RS256")
            && k.purpose.as_deref().is_none_or(|p| p == "sig")
    });
    let key = keys
        .next()
        .ok_or(HandlerError::Invalid("Unknown signing key"))?;
    ensure(keys.next().is_none(), "Ambiguous signing key")?;
    let n = URL_SAFE_NO_PAD.decode(key.n.as_deref().unwrap_or(""))?;
    let e = URL_SAFE_NO_PAD.decode(key.e.as_deref().unwrap_or(""))?;
    RsaPublicKeyComponents { n: &n, e: &e }
        .verify(
            &RSA_PKCS1_2048_8192_SHA256,
            format!("{header}.{payload}").as_bytes(),
            &URL_SAFE_NO_PAD.decode(signature)?,
        )
        .map_err(|_| HandlerError::Invalid("Invalid signature"))?;
    let c: Claims = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload)?)?;
    let now = mcp_identity::unix_time();
    let addresses = match &c.aud {
        Value::String(s) => vec![s.as_str()],
        Value::Array(v) => v
            .iter()
            .map(|s| s.as_str().ok_or(HandlerError::Invalid("Invalid audience")))
            .collect::<Result<_, HandlerError>>()?,
        _ => return Err(HandlerError::Invalid("Invalid audience")),
    };
    ensure(
        c.iss == cfg.issuer.as_str().trim_end_matches('/')
            && addresses.contains(&cfg.client_id.as_str())
            && c.azp.as_ref().is_none_or(|v| v == &cfg.client_id)
            && (addresses.len() == 1 || c.azp.as_ref() == Some(&cfg.client_id)),
        "Unexpected token issuer or audience",
    )?;
    ensure(
        c.exp > now
            && c.iat <= now + 60
            && c.nbf.is_none_or(|v| v <= now + 60)
            && !c.sub.is_empty()
            && c.sub.len() <= 255
            && c.nonce == nonce,
        "Invalid token claims",
    )?;
    if let Some(v) = c.at_hash {
        ensure(
            v == URL_SAFE_NO_PAD.encode(&Sha256::digest(access.as_bytes())[..16]),
            "Invalid access token binding",
        )?;
    }
    Ok(Identity {
        subject: c.sub,
        expires: c.exp,
    })
}
