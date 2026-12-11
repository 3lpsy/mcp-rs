use crate::{HandlerError, error::ensure};
use axum::{
    body::Body,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use serde_json::json;
const POLICY: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; style-src 'self'; img-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'";
pub(crate) fn secure(mut response: Response) -> Response {
    for (name, value) in [
        ("cache-control", "no-store"),
        ("referrer-policy", "no-referrer"),
        ("x-content-type-options", "nosniff"),
        ("content-security-policy", POLICY),
    ] {
        response.headers_mut().insert(
            axum::http::header::HeaderName::from_static(name),
            HeaderValue::from_static(value),
        );
    }
    response
}
pub(crate) fn html(body: String) -> Response {
    secure(Html(body).into_response())
}
/// Browser form-action also governs the redirect after the consent form is submitted.
/// Under `no-referrer` a browser sends `Origin: null` with a form post, so this page alone
/// uses `same-origin`, which still sends no referrer to the client callback.
pub(crate) fn consent_html(body: String, callback: &str) -> Response {
    let Ok(url) = url::Url::parse(callback) else {
        return problem(StatusCode::BAD_REQUEST);
    };
    let origin = url.origin().ascii_serialization();
    let policy = POLICY.replace(
        "form-action 'self';",
        &format!("form-action 'self' {origin};"),
    );
    let Ok(value) = HeaderValue::from_str(&policy) else {
        return problem(StatusCode::BAD_REQUEST);
    };
    let mut res = html(body);
    res.headers_mut().insert("content-security-policy", value);
    res.headers_mut()
        .insert("referrer-policy", HeaderValue::from_static("same-origin"));
    res
}

pub(crate) fn problem(status: StatusCode) -> Response {
    let text = match status {
        StatusCode::FORBIDDEN => "The request was refused.",
        StatusCode::CONFLICT => "The record changed or the form was already used.",
        StatusCode::SERVICE_UNAVAILABLE => "The identity service is unavailable.",
        _ => "The request could not be used.",
    };
    notice(status, text)
}
/// An error page; `text` is one of this crate's fixed messages, never request data.
pub(crate) fn notice(status: StatusCode, text: &'static str) -> Response {
    secure(
        (
            status,
            Html(format!("<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>Request failed</title><h1>Request failed</h1><p>{text}</p></html>")),
        )
            .into_response(),
    )
}
pub(crate) fn oauth_error(code: &'static str) -> Response {
    secure((StatusCode::BAD_REQUEST, axum::Json(json!({"error":code}))).into_response())
}
/// `description` names the failed check and must never carry a request value.
pub(crate) fn oauth_error_described(code: &'static str, description: &str) -> Response {
    secure(
        (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({"error":code,"error_description":description})),
        )
            .into_response(),
    )
}
pub fn redirect(target: &str) -> Response {
    let Ok(value) = HeaderValue::from_str(target) else {
        return problem(StatusCode::BAD_REQUEST);
    };
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::SEE_OTHER;
    response.headers_mut().insert(header::LOCATION, value);
    response = secure(response);
    response
        .headers_mut()
        .insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    response
}
pub(crate) fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let mut values = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|s| s.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter(|(key, _)| *key == name);
    let value = values.next()?.1;
    (!value.is_empty() && value.len() < 512 && values.next().is_none()).then(|| value.to_owned())
}
pub(crate) fn set_cookie(resp: &mut Response, name: &str, value: &str, ttl: i64) {
    if let Ok(cookie) = HeaderValue::from_str(&format!(
        "{name}={value}; Path=/; Max-Age={ttl}; Secure; HttpOnly; SameSite=Lax"
    )) {
        resp.headers_mut().append(header::SET_COOKIE, cookie);
    }
}
pub(crate) fn same_origin(headers: &HeaderMap, origin: &str) -> Result<(), HandlerError> {
    let mut values = headers.get_all(header::ORIGIN).iter();
    ensure(
        values.next().and_then(|v| v.to_str().ok()) == Some(origin) && values.next().is_none(),
        "Cross-origin submission",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{consent_html, html};
    #[test]
    fn only_consent_permits_its_registered_form_redirect() {
        let url = "http://127.0.0.1:49321/callback/path";
        let response = consent_html(String::new(), url);
        let policy = response.headers()["content-security-policy"]
            .to_str()
            .unwrap();
        assert!(policy.contains("form-action 'self' http://127.0.0.1:49321;"));
        assert!(!policy.contains("callback/path"));
        assert_eq!(response.headers()["referrer-policy"], "same-origin");
        assert_eq!(
            html(String::new()).headers()["referrer-policy"],
            "no-referrer"
        );
        assert!(
            !html(String::new()).headers()["content-security-policy"]
                .to_str()
                .unwrap()
                .contains("127.0.0.1")
        );
    }
}
