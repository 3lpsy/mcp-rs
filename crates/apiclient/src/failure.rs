use crate::{ApiClientError, ApiRequest, Method};

/// One failed call as monitoring receives it: method, path, route template, error and raw body.
/// The reporter redacts credentials before sending anywhere.
#[derive(Debug)]
pub struct ApiFailure<'a> {
    pub method: Method,
    pub path: &'a str,
    pub route: &'a str,
    pub query: Option<&'a str>,
    pub error: &'a ApiClientError,
    /// The response body when an HTTP answer arrived.
    pub body: Option<&'a str>,
}

/// Request metadata kept while the request itself is sent through the transport.
pub(crate) struct Sent {
    method: Method,
    path: String,
    route: String,
    query: Option<String>,
}

impl Sent {
    pub(crate) fn of(request: &ApiRequest) -> Self {
        Self {
            method: request.method,
            path: request.path.clone(),
            route: request.route.clone(),
            query: request.query.clone(),
        }
    }

    pub(crate) fn failure<'a>(
        &'a self,
        error: &'a ApiClientError,
        body: Option<&'a str>,
    ) -> ApiFailure<'a> {
        ApiFailure {
            method: self.method,
            path: &self.path,
            route: &self.route,
            query: self.query.as_deref(),
            error,
            body,
        }
    }
}

impl ApiFailure<'_> {
    /// Concrete path with its query string, if any.
    pub fn url(&self) -> String {
        match self.query {
            Some(query) if !query.is_empty() => format!("{}?{query}", self.path),
            _ => self.path.to_owned(),
        }
    }

    /// Error category matching the browser monitoring contract: `server`, `transport` or `local`.
    pub fn kind(&self) -> &'static str {
        match self.error {
            ApiClientError::Api { .. } | ApiClientError::Status(_) => "server",
            ApiClientError::Transport(_) => "transport",
            ApiClientError::Decode(_) | ApiClientError::Request(_) | ApiClientError::Expired => {
                "local"
            }
        }
    }

    /// One-line cause using the redacted route template, suitable for monitoring grouping.
    pub fn summary(&self) -> String {
        let method = self.method.as_str();
        match self.error {
            ApiClientError::Api { status, error } => {
                format!(
                    "{method} {} returned {status}: {}",
                    self.route, error.message
                )
            }
            ApiClientError::Status(status) => {
                format!("{method} {} returned {status}: ", self.route)
            }
            ApiClientError::Transport(cause) => {
                format!("{method} {} failed: {cause}", self.route)
            }
            ApiClientError::Decode(cause) => {
                format!("{method} {} answer unusable: {cause}", self.route)
            }
            ApiClientError::Request(cause) => {
                format!("{method} {} refused: {cause}", self.route)
            }
            ApiClientError::Expired => {
                format!("{method} {} expired", self.route)
            }
        }
    }
}
