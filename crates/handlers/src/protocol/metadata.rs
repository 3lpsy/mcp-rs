use crate::{http::problem, state::App};
use axum::{
    extract::{OriginalUri, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

pub async fn metadata(State(app): State<App>) -> Response {
    let c = &app.0.cfg;
    let mut scopes = c.scopes.iter().cloned().collect::<Vec<_>>();
    scopes.push("offline_access".into());
    axum::Json(json!({"issuer":c.origin,"authorization_response_iss_parameter_supported":true,"authorization_endpoint":format!("{}/oauth/authorize",c.origin),"token_endpoint":format!("{}/oauth/token",c.origin),"revocation_endpoint":format!("{}/oauth/revoke",c.origin),"response_types_supported":["code"],"grant_types_supported":["authorization_code","refresh_token"],"token_endpoint_auth_methods_supported":["none"],"revocation_endpoint_auth_methods_supported":["none"],"code_challenge_methods_supported":["S256"],"scopes_supported":scopes})).into_response()
}
pub async fn resource(State(app): State<App>, OriginalUri(uri): OriginalUri) -> Response {
    const PREFIX: &str = "/.well-known/oauth-protected-resource";
    let cfg = &app.0.cfg;
    let path = uri.path().strip_prefix(PREFIX).unwrap_or("");
    let Some(resource) = cfg
        .resources
        .path(if path.is_empty() { "/mcp" } else { path })
    else {
        return problem(StatusCode::NOT_FOUND);
    };
    let scopes = cfg.scopes_for(&resource);
    axum::Json(json!({"resource":resource.id,"authorization_servers":[cfg.origin],"scopes_supported":scopes,"bearer_methods_supported":["header"]})).into_response()
}
