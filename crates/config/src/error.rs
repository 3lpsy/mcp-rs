use std::ops::Range;

/// Why the configuration cannot be used. `Invalid` names the broken rule, never the value.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("invalid TOML configuration at bytes {0:?}")]
    Toml(Option<Range<usize>>),
    #[error("{0}")]
    Telemetry(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Url(#[from] url::ParseError),
}

pub(crate) fn ensure(ok: bool, rule: &'static str) -> Result<(), ConfigError> {
    if ok {
        Ok(())
    } else {
        Err(ConfigError::Invalid(rule))
    }
}
