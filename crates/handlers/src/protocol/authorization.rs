use crate::{
    browser::consent_cookie,
    forms::Fields,
    http::{oauth_error_described, redirect, set_cookie},
    state::{App, Pending, insert_evicting},
};
use axum::{
    extract::{RawQuery, State},
    response::Response,
};
use mcp_identity::{random_secret, secret_hash, unix_time};

const STORE: &str = "The server could not start the authorization. Try again.";

/// One required parameter, or a description that names it without repeating its value.
fn required<'a>(f: &'a Fields, name: &str) -> Result<&'a str, String> {
    match f.optional(name) {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Err(format!("{name} is missing.")),
        Err(_) => Err(format!("{name} is repeated.")),
    }
}

/// Stores the pending request and sends the browser to consent; an error names the failed check.
fn begin(app: &App, query: &str) -> Result<Response, String> {
    let f = Fields::parse(query.as_bytes()).map_err(|_| "The query is too large.")?;
    let cfg = &app.0.cfg;
    if required(&f, "response_type")? != "code" {
        return Err("response_type must be code.".into());
    }
    if required(&f, "code_challenge_method")? != "S256" {
        return Err("code_challenge_method must be S256.".into());
    }
    let id = required(&f, "resource")?;
    if id.contains(char::is_whitespace) {
        return Err("resource contains whitespace.".into());
    }
    let resource = cfg
        .resources
        .identify(id)
        .ok_or("resource does not name an MCP endpoint of this server.")?;
    let eligible = cfg.scopes_for(&resource);
    let client = cfg
        .clients
        .get(required(&f, "client_id")?)
        .ok_or("client_id is not registered.")?;
    let redirect_uri = required(&f, "redirect_uri")?;
    if !client.redirect_uris.iter().any(|s| s == redirect_uri) {
        return Err("redirect_uri is not registered for this client.".into());
    }
    let challenge = required(&f, "code_challenge")?;
    if challenge.len() != 43
        || !challenge
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err("code_challenge is not a 43-character S256 value.".into());
    }
    let mut offline = false;
    let mut scopes = std::collections::BTreeSet::new();
    if let Some(requested) = f.optional("scope").map_err(|_| "scope is repeated.")? {
        for s in requested.split_whitespace() {
            if s == "offline_access" {
                offline = true;
            } else if eligible.contains(s) {
                scopes.insert(s.to_owned());
            } else {
                return Err("scope names a backend this resource does not offer.".into());
            }
        }
    } else {
        scopes = eligible;
    }
    if scopes.is_empty() {
        return Err("scope requests no backend this resource offers.".into());
    }
    let state = f.optional("state").map_err(|_| "state is repeated.")?;
    let browser = random_secret().map_err(|_| STORE)?;
    let req_id = random_secret().map_err(|_| STORE)?;
    let p = Pending {
        resource: resource.id,
        browser: secret_hash(&browser),
        client: client.id.clone(),
        redirect: redirect_uri.to_owned(),
        state: state.unwrap_or("").to_owned(),
        challenge: challenge.to_owned(),
        scopes: scopes.into_iter().collect(),
        offline,
        expires: unix_time() + 600,
    };
    app.edit(|s| {
        insert_evicting(&mut s.consents, req_id.clone(), p);
        Ok(())
    })
    .map_err(|_| STORE)?;
    let mut res = redirect(&format!("/oauth/consent?request_id={req_id}"));
    set_cookie(&mut res, &consent_cookie(&req_id), &browser, 600);
    Ok(res)
}

pub async fn authorize(State(app): State<App>, RawQuery(query): RawQuery) -> Response {
    begin(&app, query.as_deref().unwrap_or("")).unwrap_or_else(|description| {
        tracing::warn!(
            cause = "authorize_invalid",
            %description,
            "authorization request refused"
        );
        oauth_error_described("invalid_request", &description)
    })
}
