use crate::{
    HandlerError,
    browser::{authenticated, consent_cookie},
    error::ensure,
    forms::{Fields, duration},
    http::{cookie, oauth_error, problem, redirect, set_cookie},
    state::{App, Pending},
};
use axum::{
    body::Bytes,
    extract::{RawQuery, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use mcp_identity::{CodeRequest, secret_hash};
use mcp_trace_context::{Operation, operation_result};
use url::Url;

fn return_to(
    p: &Pending,
    request_id: &str,
    field: &str,
    value: &str,
    issuer: &str,
) -> Result<Response, HandlerError> {
    let mut url = Url::parse(&p.redirect)?;
    url.query_pairs_mut()
        .append_pair(field, value)
        .append_pair("iss", issuer);
    if !p.state.is_empty() {
        url.query_pairs_mut().append_pair("state", &p.state);
    }
    let mut res = redirect(url.as_str());
    set_cookie(&mut res, &consent_cookie(request_id), "", 0);
    Ok(res)
}
/// The pending authorization `request_id` names, when this browser holds its cookie.
pub(crate) fn binding(
    app: &App,
    headers: &HeaderMap,
    take: bool,
    request_id: &str,
) -> Result<Pending, HandlerError> {
    ensure(
        (1..=64).contains(&request_id.len())
            && (request_id.bytes()).all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
        "Invalid request ID",
    )?;
    let secret = cookie(headers, &consent_cookie(request_id))
        .ok_or(HandlerError::Invalid("Missing browser"))?;
    app.edit(|st| {
        let pending = st
            .consents
            .get(request_id)
            .filter(|p| p.browser == secret_hash(&secret))
            .cloned()
            .ok_or(HandlerError::Invalid("Unknown authorization"))?;
        if take {
            st.consents.remove(request_id);
        }
        Ok(pending)
    })
}
pub async fn show(
    State(app): State<App>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    let found = Fields::parse(query.as_deref().unwrap_or("").as_bytes()).and_then(|f| {
        let id = f.one("request_id")?.to_owned();
        binding(&app, &headers, false, &id).map(|p| (id, p))
    });
    let Ok((request_id, pending)) = found else {
        return oauth_error("invalid_request");
    };
    let target = format!("/oauth/consent?request_id={request_id}");
    match authenticated(&app, &headers, &target).await {
        Ok(_) => crate::manage::shell(Some(&pending.redirect)),
        Err(response) => *response,
    }
}
pub async fn decide(State(app): State<App>, headers: HeaderMap, body: Bytes) -> Response {
    let s = match crate::manage::post_session(&app, &headers).await {
        Ok(s) => s,
        Err(refusal) => return refusal.page(),
    };
    let origin = &app.0.cfg.origin;
    let result = async {
        let f = Fields::form(&headers, &body)?;
        ensure(f.one("csrf")? == s.csrf, "Invalid form")?;
        let request_id = f.one("request_id")?;
        let p = binding(&app, &headers, false, request_id)?;
        // The form is checked before the request is taken, so a refused one can be sent again.
        let allowed = match f.one("decision")? {
            "deny" => None,
            "allow" => {
                let scopes = f.repeated("scope");
                ensure(
                    !scopes.is_empty() && scopes.iter().all(|s| p.scopes.contains(s)),
                    "Unrequested scope",
                )?;
                let workspace = f.one("workspace_id")?.to_owned();
                let expires_at = duration(f.one("duration")?)?;
                let (linked, taken) = crate::links::linked_scopes(&app, &s.owner, scopes, &f)?;
                Some((scopes, workspace, expires_at, linked, taken))
            }
            _ => return Err(HandlerError::Invalid("Unknown decision")),
        };
        let p = match binding(&app, &headers, true, request_id) {
            Ok(p) => p,
            Err(e) => {
                if let Some((.., taken)) = allowed {
                    taken.restore(&app);
                }
                return Err(e);
            }
        };
        let Some((scopes, workspace, expires_at, linked, taken)) = allowed else {
            return return_to(&p, request_id, "error", "access_denied", origin);
        };
        let req = CodeRequest {
            owner: s.owner,
            workspace,
            scopes: scopes.to_vec(),
            client: p.client.clone(),
            label: app.0.cfg.clients[&p.client].name.clone(),
            resource: p.resource.clone(),
            redirect: p.redirect.clone(),
            challenge: p.challenge.clone(),
            expires_at,
            offline: p.offline,
            linked,
        };
        // The request is gone now, so a failure still answers the client's redirect.
        match operation_result(Operation::OauthGrant, app.0.store.authorize(req)).await {
            Ok(code) => return_to(&p, request_id, "code", &code, origin),
            Err(e) => {
                taken.restore(&app);
                tracing::warn!(cause = "consent_store", error = %e, "authorization failed");
                return_to(&p, request_id, "error", "server_error", origin)
            }
        }
    }
    .await;
    result.unwrap_or_else(|_| problem(StatusCode::BAD_REQUEST))
}
