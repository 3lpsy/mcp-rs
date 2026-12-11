use crate::{
    HandlerError,
    error::ensure,
    forms::Fields,
    http::{oauth_error, secure},
    state::App,
};
use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use mcp_identity::Tokens;
use mcp_trace_context::{Operation, operation_result};
use serde_json::json;

pub async fn token(State(app): State<App>, headers: HeaderMap, body: Bytes) -> Response {
    match exchange(&app, &headers, &body).await {
        Ok(tokens) => {
            let mut v = json!({"access_token":tokens.access_token,"expires_in":tokens.expires_in,"scope":tokens.scope,"token_type":"Bearer"});
            if let Some(refresh) = tokens.refresh_token {
                v["refresh_token"] = refresh.into();
            }
            secure(axum::Json(v).into_response())
        }
        Err(Refused::Code(code)) => oauth_error(code),
        Err(Refused::Unavailable) => secure(
            (
                StatusCode::SERVICE_UNAVAILABLE,
                axum::Json(json!({"error":"temporarily_unavailable"})),
            )
                .into_response(),
        ),
    }
}

/// Only `invalid_grant` tells a client its code or refresh token is dead; a storage failure
/// answers 503 so the client keeps a refresh token that is still valid.
enum Refused {
    Code(&'static str),
    Unavailable,
}

async fn exchange(app: &App, headers: &HeaderMap, body: &Bytes) -> Result<Tokens, Refused> {
    let invalid = |_| Refused::Code("invalid_request");
    let f = Fields::form(headers, body).map_err(invalid)?;
    let client = f.one("client_id").map_err(invalid)?;
    let Some(registered) = app.0.cfg.clients.get(client) else {
        return Err(Refused::Code("invalid_client"));
    };
    let (raw, proof) = match f.one("grant_type").map_err(invalid)? {
        "authorization_code" => (
            f.one("code").map_err(invalid)?,
            Some((
                f.one("redirect_uri").map_err(invalid)?,
                f.one("code_verifier").map_err(invalid)?,
            )),
        ),
        "refresh_token" => (f.one("refresh_token").map_err(invalid)?, None),
        _ => return Err(Refused::Code("unsupported_grant_type")),
    };
    if f.optional("scope").map_err(invalid)?.is_some() {
        return Err(Refused::Code("invalid_scope"));
    }
    let resource = f.optional("resource").map_err(invalid)?;
    if resource.is_some_and(|id| app.0.cfg.resources.identify(id).is_none()) {
        return Err(Refused::Code("invalid_target"));
    }
    let exchanged = app.0.store.exchange_for_resource(
        raw,
        client,
        resource,
        proof,
        registered.refresh_rotation(),
    );
    match operation_result(Operation::OauthExchange, exchanged).await {
        Ok(Some(tokens)) => Ok(tokens),
        Ok(None) => Err(Refused::Code("invalid_grant")),
        Err(e) => {
            tracing::warn!(cause = "token_store", error = %e, "token exchange failed");
            Err(Refused::Unavailable)
        }
    }
}

pub async fn revoke(State(app): State<App>, headers: HeaderMap, body: Bytes) -> Response {
    let result = async {
        let f = Fields::form(&headers, &body)?;
        let client = f.one("client_id")?;
        ensure(app.0.cfg.clients.contains_key(client), "Unknown client")?;
        let revoked = app.0.store.revoke_token(f.one("token")?, client);
        operation_result(Operation::OauthRevoke, revoked).await?;
        Ok::<_, HandlerError>(())
    }
    .await;
    if result.is_ok() {
        secure(StatusCode::OK.into_response())
    } else {
        oauth_error("invalid_request")
    }
}
