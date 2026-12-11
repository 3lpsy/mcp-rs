use axum::http::{StatusCode, header};
use axum::{
    Router,
    extract::{Request, State},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use mcp_backend_shared::TenantCtx;
use mcp_identity::{AuditOutcome, Resource, ResourceRoutes, Store};
use mcp_trace_context::{Operation, operation_result};

#[derive(Clone)]
pub struct Access {
    pub store: Store,
    pub grants: crate::litellm_grants::LiteLlmGrants,
    pub resources: Option<ResourceRoutes>,
}

pub fn protect(app: Router, access: Access) -> Router {
    app.route_layer(middleware::from_fn_with_state(access, authorize))
}

fn credential(req: &Request) -> Option<String> {
    let mut values = url::form_urlencoded::parse(req.uri().query().unwrap_or_default().as_bytes())
        .filter(|(k, _)| k == "api_key");
    let key = values.next();
    if values.next().is_some() {
        return None;
    }
    let header = req.headers().get_all(header::AUTHORIZATION);
    if header.iter().count() > 1 || (key.is_some() && header.iter().next().is_some()) {
        return None;
    }
    if let Some(value) = header.iter().next() {
        let (scheme, value) = value.to_str().ok()?.split_once(' ')?;
        return (scheme.eq_ignore_ascii_case("Bearer")
            && !value.is_empty()
            && value.len() <= 4096
            && !value.contains(char::is_whitespace))
        .then(|| value.to_owned());
    }
    let (_, value) = key?;
    (!value.is_empty() && value.len() <= 4096 && !value.chars().any(char::is_control))
        .then(|| value.into_owned())
}

async fn authorize(State(access): State<Access>, mut request: Request, next: Next) -> Response {
    let resource = match &access.resources {
        Some(routes) => match routes.path(request.uri().path()) {
            Some(resource) => Some(resource),
            None => return StatusCode::NOT_FOUND.into_response(),
        },
        None => None,
    };
    let Some(key) = credential(&request) else {
        return challenge(&access, resource.as_ref()).await;
    };
    let checked = operation_result(Operation::AuthCredential, access.store.authenticate(&key));
    let principal = match checked.await {
        Ok(Some(p))
            if p.is_accepted_for(
                resource.as_ref().map(|r| r.id.as_str()),
                request.headers().contains_key(header::AUTHORIZATION),
            ) =>
        {
            p
        }
        Ok(_) => return challenge(&access, resource.as_ref()).await,
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    if let Some(scope) = request.uri().path().trim_matches('/').strip_prefix("mcp-")
        && !principal.is_allowed(scope)
    {
        let _ = access
            .store
            .audit(&principal, "route/access", AuditOutcome::Denied)
            .await;
        return (
            StatusCode::FORBIDDEN,
            [(
                header::WWW_AUTHENTICATE,
                format!(
                    "Bearer error=\"insufficient_scope\", scope=\"{scope}\"{}",
                    resource.as_ref().map_or_else(String::new, |r| format!(
                        ", resource_metadata=\"{}\"",
                        r.metadata_url
                    ))
                ),
            )],
        )
            .into_response();
    }
    let tenant = match TenantCtx::new(
        &principal.user_id,
        &principal.workspace_id,
        principal.scopes.clone(),
        access.grants.for_credential(&key, &principal.credential_id),
    ) {
        Ok(v) => v.with_grants(principal.grants.clone()),
        Err(_) => return StatusCode::FORBIDDEN.into_response(),
    };
    if remove_credentials(&mut request).is_err() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    request
        .extensions_mut()
        .insert(mcp_routes_mcp::RequestAudit::new(access.store, principal));
    request.extensions_mut().insert(tenant);
    next.run(request).await
}

async fn challenge(access: &Access, resource: Option<&Resource>) -> Response {
    let _ = access
        .store
        .audit_anonymous("credential/check", AuditOutcome::Denied)
        .await;

    (
        StatusCode::UNAUTHORIZED,
        [(
            header::WWW_AUTHENTICATE,
            resource.map_or_else(
                || "Bearer realm=\"mcp\"".to_owned(),
                |r| format!("Bearer resource_metadata=\"{}\"", r.metadata_url),
            ),
        )],
    )
        .into_response()
}

// HTTP instrumentation and individual tools only receive the authenticated principal.
fn remove_credentials(request: &mut Request) -> Result<(), axum::http::uri::InvalidUri> {
    request.headers_mut().remove(header::AUTHORIZATION);
    request.headers_mut().remove(header::COOKIE);
    request
        .extensions_mut()
        .remove::<axum::extract::OriginalUri>();
    *request.uri_mut() = request.uri().path().parse()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removes_raw_credentials_before_tool_dispatch() {
        let mut request = Request::builder()
            .uri("/mcp?api_key=private-value")
            .header(header::AUTHORIZATION, "Bearer private-value")
            .header(header::COOKIE, "session=private-value")
            .body(axum::body::Body::empty())
            .unwrap();
        request.extensions_mut().insert(axum::extract::OriginalUri(
            "/mcp?api_key=private-value".parse().unwrap(),
        ));
        remove_credentials(&mut request).unwrap();
        assert_eq!(request.uri(), "/mcp");
        assert!(request.headers().is_empty());
        assert!(
            request
                .extensions()
                .get::<axum::extract::OriginalUri>()
                .is_none()
        );
    }
}
