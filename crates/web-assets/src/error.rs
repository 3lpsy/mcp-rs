/// Why the appended web bundle cannot be served. `Invalid` names the broken rule.
#[derive(Debug, thiserror::Error)]
pub enum BundleError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("read the standalone web bundle")]
    Trailer(#[source] Box<BundleError>),
    /// The first load's failure, kept as text because every later read reports it again.
    #[error("{0}")]
    Cached(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Manifest(#[from] serde_json::Error),
    #[error(transparent)]
    Text(#[from] std::str::Utf8Error),
    #[error(transparent)]
    Number(#[from] std::num::ParseIntError),
    #[error(transparent)]
    Size(#[from] std::num::TryFromIntError),
    #[error(transparent)]
    Footer(#[from] std::array::TryFromSliceError),
}

pub(crate) fn ensure(ok: bool, rule: &'static str) -> Result<(), BundleError> {
    if ok {
        Ok(())
    } else {
        Err(BundleError::Invalid(rule))
    }
}
