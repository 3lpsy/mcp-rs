/// Why a handler step failed. Handlers answer with fixed text per status, so this stays inside
/// the server; `Invalid` names the broken rule, never the request value.
#[derive(Debug, thiserror::Error)]
pub enum HandlerError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("{0}")]
    Unavailable(&'static str),
    /// A UserInfo answer without the operator role, as opposed to a lookup that failed.
    #[error("Operator role required")]
    RoleMissing,
    #[error(transparent)]
    Identity(#[from] mcp_identity::IdentityError),
    #[error(transparent)]
    Grant(#[from] mcp_grants::GrantError),
    #[error(transparent)]
    Link(#[from] mcp_grants::LinkError),
    #[error(transparent)]
    Http(#[from] reqwest::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Encoding(#[from] base64::DecodeError),
    #[error(transparent)]
    Url(#[from] url::ParseError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Number(#[from] std::num::ParseIntError),
}

pub(crate) fn ensure(ok: bool, rule: &'static str) -> Result<(), HandlerError> {
    if ok {
        Ok(())
    } else {
        Err(HandlerError::Invalid(rule))
    }
}
