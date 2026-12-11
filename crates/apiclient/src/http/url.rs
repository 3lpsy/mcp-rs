use crate::ApiRequest;

/// Origin without a trailing slash; request paths carry their own leading slash.
pub(crate) fn base(base_url: &str) -> String {
    base_url.trim_end_matches('/').to_owned()
}

pub(crate) fn url(base: &str, request: &ApiRequest) -> String {
    match request.query.as_deref() {
        Some(query) if !query.is_empty() => format!("{base}{}?{query}", request.path),
        _ => format!("{base}{}", request.path),
    }
}
