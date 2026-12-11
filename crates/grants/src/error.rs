/// A grant rule the input or a stored scope broke; the text names the rule, never the value.
#[derive(Debug, thiserror::Error)]
pub enum GrantError {
    #[error("{0}")]
    Invalid(&'static str),
}

/// Why an upstream link step failed. A backend's `Linker` reports its own refusals with it.
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("{0}")]
    Invalid(&'static str),
    /// The upstream's own message, or the status it answered with.
    #[error("{0}")]
    Upstream(String),
    #[error(transparent)]
    Grant(#[from] GrantError),
    #[error(transparent)]
    Reply(#[from] serde_json::Error),
}

pub(crate) fn ensure(ok: bool, rule: &'static str) -> Result<(), GrantError> {
    if ok {
        Ok(())
    } else {
        Err(GrantError::Invalid(rule))
    }
}
