/// Why a store call failed. `Invalid` names the rule the input or the record broke, never the value.
#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("{0}")]
    Invalid(&'static str),
    /// The host could not provide what the call needs, such as randomness.
    #[error("{0}")]
    Unavailable(&'static str),
    #[error(transparent)]
    Db(#[from] sea_orm::DbErr),
    #[error(transparent)]
    Grant(#[from] mcp_grants::GrantError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Encoding(#[from] base64::DecodeError),
    #[error(transparent)]
    Text(#[from] std::string::FromUtf8Error),
    #[error(transparent)]
    Count(#[from] std::num::TryFromIntError),
}

pub(crate) fn ensure(ok: bool, rule: &'static str) -> Result<(), IdentityError> {
    if ok {
        Ok(())
    } else {
        Err(IdentityError::Invalid(rule))
    }
}
