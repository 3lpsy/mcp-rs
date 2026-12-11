use crate::LinkedScope;
use crate::identifiers::token;
use crate::{IdentityError, error::ensure};
use mcp_orm::{TokenKind, credential as c, token as t};
use sea_orm::{ConnectionTrait, EntityTrait, Set};

/// Whether exchanging a refresh token rotates it into a new single-use token or reuses it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RefreshRotation {
    #[default]
    Rotate,
    Reuse,
}

pub struct CodeRequest {
    pub owner: String,
    pub workspace: String,
    pub scopes: Vec<String>,
    pub client: String,
    pub label: String,
    pub resource: String,
    pub redirect: String,
    pub challenge: String,
    pub expires_at: Option<i64>,
    pub offline: bool,
    /// Resource scopes of linked backends among `scopes`.
    pub linked: Vec<LinkedScope>,
}
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in: i64,
    pub scope: String,
}
pub fn is_valid_verifier(value: &str) -> bool {
    (43..=128).contains(&value.len())
        && value
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || matches!(v, b'-' | b'_' | b'~' | b'.'))
}
async fn issue_token(
    db: &impl ConnectionTrait,
    id: &str,
    kind: TokenKind,
    prefix: &str,
    expires: Option<i64>,
) -> Result<String, IdentityError> {
    let (raw, digest) = token(prefix)?;
    t::Entity::insert(t::ActiveModel {
        digest: Set(digest),
        credential: Set(id.into()),
        kind: Set(kind),
        expires: Set(expires),
        ..Default::default()
    })
    .exec(db)
    .await?;
    Ok(raw)
}
pub(super) async fn issue(
    db: &impl ConnectionTrait,
    grant: &c::Model,
    now: i64,
    reused_refresh: Option<&str>,
) -> Result<Tokens, IdentityError> {
    let until = grant.expires.unwrap_or(i64::MAX).min(now + 3600);
    ensure(until > now, "Grant expired")?;
    let access_token = issue_token(db, &grant.id, TokenKind::Access, "mcpa_", Some(until)).await?;
    let refresh_token = match (grant.offline, reused_refresh) {
        (true, Some(raw)) => Some(raw.to_owned()),
        (true, None) => {
            Some(issue_token(db, &grant.id, TokenKind::Refresh, "mcpr_", grant.expires).await?)
        }
        (false, _) => None,
    };
    let scope = if grant.offline {
        format!("{} offline_access", grant.scopes)
    } else {
        grant.scopes.clone()
    };
    Ok(Tokens {
        access_token,
        refresh_token,
        expires_in: until - now,
        scope,
    })
}
