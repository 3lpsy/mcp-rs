use std::future::Future;

use crate::{ApiClientError, ApiFailure, ApiRequest, ApiResponse};

/// Carries one request to whatever answers it: HTTP, or an in-memory mock in tests.
pub trait Transport {
    fn send(
        &self,
        request: ApiRequest,
    ) -> impl Future<Output = Result<ApiResponse, ApiClientError>>;

    /// Hears every failed call once, after the error is known. Monitoring reports it; the
    /// default ignores it.
    fn report(&self, _failure: &ApiFailure<'_>) {}
}
