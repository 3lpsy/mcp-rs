use crate::{
    HandlerError,
    denial::{Denial, Refusal},
    error::ensure,
    forms::Fields,
    http::{cookie, problem, redirect, set_cookie},
    state::{App, Login, Session, insert_evicting, room},
};
use axum::{
    extract::{RawQuery, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use mcp_identity::{random_secret, secret_hash, unix_time, user_id};
use mcp_trace_context::{Operation, operation};

const SESSION: &str = "__Host-mcp-session";
const LOGIN: &str = "__Host-mcp-login";
/// One cookie per pending authorization, so authorizations started in parallel in one browser
/// do not displace each other.
pub(crate) fn consent_cookie(request_id: &str) -> String {
    format!("__Host-mcp-consent-{request_id}")
}

/// The operator's session from its cookie, with the operator role checked upstream again.
pub(crate) async fn session(app: &App, headers: &HeaderMap) -> Result<Option<Session>, Refusal> {
    operation(Operation::AuthSession, signed_in(app, headers)).await
}

async fn signed_in(app: &App, headers: &HeaderMap) -> Result<Option<Session>, Refusal> {
    let Some(raw) = cookie(headers, SESSION) else {
        return Ok(None);
    };
    let key = secret_hash(&raw);
    let found = app
        .edit(|s| Ok(s.sessions.get(&key).cloned()))
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if let Some(ref session) = found
        && let Err(error) = app
            .0
            .oidc
            .ensure_operator(&app.0.cfg, &session.access, &session.subject)
            .await
    {
        let _ = app.edit(|s| Ok(s.sessions.remove(&key)));
        return Err(Denial::of_role(&error).refused());
    }
    Ok(found)
}
pub(crate) async fn authenticated(
    app: &App,
    headers: &HeaderMap,
    target: &str,
) -> Result<Session, Box<Response>> {
    match session(app, headers).await {
        Ok(Some(s)) => Ok(s),
        Ok(None) => Err(Box::new(login(app, target).await)),
        Err(refusal) => Err(Box::new(refusal.page())),
    }
}
async fn login(app: &App, target: &str) -> Response {
    let attempt = async {
        let state = random_secret()?;
        let handle = random_secret()?;
        let nonce = random_secret()?;
        let verifier = random_secret()?;
        let url = app
            .0
            .oidc
            .login_url(&app.0.cfg, &state, &nonce, &verifier)
            .await?;
        let req = Login {
            handle: secret_hash(&handle),
            nonce,
            verifier,
            target: target.to_owned(),
            expires: unix_time() + 600,
        };
        app.edit(|s| {
            insert_evicting(&mut s.logins, secret_hash(&state), req);
            Ok(())
        })?;
        let mut res = redirect(url.as_str());
        set_cookie(&mut res, LOGIN, &handle, 600);
        Ok::<_, HandlerError>(res)
    }
    .await;
    attempt.unwrap_or_else(|_| problem(StatusCode::SERVICE_UNAVAILABLE))
}
pub async fn callback(
    State(app): State<App>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    let result = async {
        let f = Fields::parse(query.as_deref().unwrap_or("").as_bytes())
            .map_err(|_| StatusCode::BAD_REQUEST)?;
        let state = f.one("state").map_err(|_| StatusCode::BAD_REQUEST)?;
        let code = f.one("code").map_err(|_| StatusCode::BAD_REQUEST)?;
        if f.optional("iss")
            .map_err(|_| StatusCode::BAD_REQUEST)?
            .is_some_and(|iss| iss != app.0.cfg.issuer.as_str().trim_end_matches('/'))
        {
            return Err(Denial::SignInIssuer.refused());
        }
        let handle = cookie(&headers, LOGIN).ok_or(StatusCode::BAD_REQUEST)?;
        let key = secret_hash(state);
        let login = app
            .edit(|s| {
                ensure(
                    s.logins
                        .get(&key)
                        .is_some_and(|v| v.handle == secret_hash(&handle)),
                    "Invalid browser binding",
                )?;
                s.logins
                    .remove(&key)
                    .ok_or(HandlerError::Invalid("Missing login"))
            })
            .map_err(|_| Denial::SignInBinding.refused())?;
        let identity = app
            .0
            .oidc
            .exchange(&app.0.cfg, code, &login)
            .await
            .map_err(|error| match Denial::of_role(&error) {
                Denial::NotOperator => Denial::NotOperator.refused(),
                _ => Denial::SignInExchange.refused(),
            })?;
        let token = random_secret().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let csrf = random_secret().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let owner = user_id(
            app.0.cfg.issuer.as_str().trim_end_matches('/'),
            &identity.subject,
        );
        let expiry = identity.expires - unix_time();
        if expiry <= 0 {
            return Err(Denial::SignInExchange.refused());
        }
        app.0
            .store
            .remember_user(&owner, &identity.name)
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        app.0
            .store
            .workspaces(&owner)
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let prior = cookie(&headers, SESSION);
        let session = Session {
            owner,
            subject: identity.subject,
            csrf,
            access: identity.access,
            expires: identity.expires,
        };
        app.edit(|s| {
            room(s.sessions.len())?;
            if let Some(prior) = prior {
                s.sessions.remove(&secret_hash(&prior));
            }
            s.sessions.insert(secret_hash(&token), session);
            Ok(())
        })
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let mut res = redirect(&login.target);
        set_cookie(&mut res, SESSION, &token, expiry);
        set_cookie(&mut res, LOGIN, "", 0);
        Ok::<_, Refusal>(res)
    }
    .await;
    result.unwrap_or_else(Refusal::page)
}
