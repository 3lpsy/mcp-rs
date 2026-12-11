/// HTTP methods used by the management and consent API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }
}

/// One HTTP request carried by a [`crate::Transport`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiRequest {
    pub method: Method,
    pub path: String,
    /// Route template with dynamic identifiers redacted as `{id}`, for failure grouping.
    pub route: String,
    pub query: Option<String>,
    pub content_type: Option<&'static str>,
    pub body: Option<String>,
}

impl ApiRequest {
    pub fn new(method: Method, path: impl Into<String>) -> Self {
        let path = path.into();
        let route = path.clone();
        Self {
            method,
            path,
            route,
            query: None,
            content_type: None,
            body: None,
        }
    }

    pub fn with_route(mut self, route: impl Into<String>) -> Self {
        self.route = route.into();
        self
    }

    pub fn with_query(mut self, query: impl Into<String>) -> Self {
        let query = query.into();
        if !query.is_empty() {
            self.query = Some(query);
        }
        self
    }

    pub fn with_form_body(mut self, body: impl Into<String>) -> Self {
        self.content_type = Some("application/x-www-form-urlencoded");
        self.body = Some(body.into());
        self
    }
}

/// One raw HTTP response returned by a [`crate::Transport`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiResponse {
    pub status: u16,
    pub body: String,
}

/// Whether `value` is a safe identifier segment for workspace, credential, request or link IDs.
pub fn is_valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Whether `value` is a valid pagination cursor query value.
pub fn is_valid_cursor(value: &str) -> bool {
    !value.is_empty() && value.len() <= 512 && !value.chars().any(char::is_control)
}
