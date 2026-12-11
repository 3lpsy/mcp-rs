#[path = "router/fixtures.rs"]
mod fixtures;
#[path = "router/resources.rs"]
mod resources;
use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use fixtures::{app, app_with_scopes};
use serde_json::Value;
use tower::ServiceExt;

#[tokio::test]
async fn cli_must_request_registered_callback_resource_and_pkce() {
    let app = app().await;
    let res = app
        .clone()
        .oneshot(
            Request::get("/.well-known/oauth-protected-resource/mcp")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let metadata: Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(metadata["resource"], "https://mcp.example/mcp");
    let valid = "response_type=code&code_challenge_method=S256&code_challenge=RNhLfz38P9x2qxL4DSkj9GbN8fWMppmt5Yq4rcdQkxU&client_id=public-client&redirect_uri=http://127.0.0.1:5002/callback&resource=https://mcp.example/mcp&scope=memory";
    for (invalid, failed_check) in [
        (
            valid.replace("5002", "6002"),
            "redirect_uri is not registered for this client.",
        ),
        (
            valid.replace(
                "resource=https://mcp.example",
                "resource=https://other.example",
            ),
            "resource does not name an MCP endpoint of this server.",
        ),
        (
            valid.replace("/mcp&scope", "/mcp%20&scope"),
            "resource contains whitespace.",
        ),
        (
            valid.replace("S256", "plain"),
            "code_challenge_method must be S256.",
        ),
        (
            valid.replace("RNhL", "RN.L"),
            "code_challenge is not a 43-character S256 value.",
        ),
        (
            valid.replace("scope=memory", "scope=k8s"),
            "scope names a backend this resource does not offer.",
        ),
        (
            valid.replace("client_id=public-client", "client_id=unknown"),
            "client_id is not registered.",
        ),
        (
            format!("{valid}&client_id=public-client"),
            "client_id is repeated.",
        ),
        (
            valid.replace("response_type=code&", ""),
            "response_type is missing.",
        ),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::get(format!("/oauth/authorize?{invalid}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert!(!response.headers().contains_key("location"));
        let error: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(error["error"], "invalid_request");
        // The description names the check and repeats no request value.
        assert_eq!(error["error_description"], failed_check);
    }
    let res = app
        .oneshot(
            Request::get(format!("/oauth/authorize?{valid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    let location = res.headers()["location"].to_str().unwrap();
    let request_id = location.strip_prefix("/oauth/consent?request_id=").unwrap();
    let cookie = res.headers()["set-cookie"].to_str().unwrap();
    assert!(cookie.starts_with(&format!("__Host-mcp-consent-{request_id}=")));
    assert!(
        cookie.contains("HttpOnly") && cookie.contains("Secure") && cookie.contains("SameSite=Lax")
    );
}
#[tokio::test]
async fn management_and_consent_writes_require_a_same_origin_operator_session() {
    let app = app().await;
    for target in [
        "/manage/keys",
        "/manage/workspaces",
        "/manage/grants/unknown/revoke",
        "/oauth/consent",
    ] {
        for origin in ["https://other.example", "https://mcp.example"] {
            let request = Request::builder()
                .method(Method::POST)
                .uri(target)
                .header("origin", origin)
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("decision=allow&csrf=none&request_id=none"))
                .unwrap();
            assert_eq!(
                app.clone().oneshot(request).await.unwrap().status(),
                StatusCode::FORBIDDEN
            );
        }
    }
    let invalid = Request::get("/oauth/consent").body(Body::empty()).unwrap();
    assert_eq!(
        app.oneshot(invalid).await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn disabled_backends_keep_management_available_and_reject_grants() {
    let app = app_with_scopes(vec![]).await;
    let home = app
        .clone()
        .oneshot(Request::get("/manage").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(home.status(), StatusCode::SEE_OTHER);
    assert_eq!(home.headers()["location"], "/manage/keys");
    let request = "/oauth/authorize?response_type=code&code_challenge_method=S256&code_challenge=RNhLfz38P9x2qxL4DSkj9GbN8fWMppmt5Yq4rcdQkxU&client_id=public-client&redirect_uri=http://127.0.0.1:5002/callback&resource=https://mcp.example/mcp";
    for scope in ["", "&scope=memory", "&scope=offline_access"] {
        let res = app
            .clone()
            .oneshot(
                Request::get(format!("{request}{scope}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn fallback_oauth_paths_apply_the_same_authorization_and_token_checks() {
    let app = app().await;
    let query = "response_type=code&code_challenge_method=S256&code_challenge=RNhLfz38P9x2qxL4DSkj9GbN8fWMppmt5Yq4rcdQkxU&client_id=public-client&redirect_uri=http://127.0.0.1:5002/callback&resource=https://mcp.example/mcp";
    for (query, status) in [
        (query.to_owned(), StatusCode::SEE_OTHER),
        (query.replace("5002", "6002"), StatusCode::BAD_REQUEST),
    ] {
        let request = Request::get(format!("/authorize?{query}"))
            .body(Body::empty())
            .unwrap();
        assert_eq!(app.clone().oneshot(request).await.unwrap().status(), status);
    }
    for path in ["/oauth/token", "/token"] {
        let request = Request::post(path)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(
                "grant_type=refresh_token&client_id=public-client&refresh_token=unknown",
            ))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let error: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(error["error"], "invalid_grant");
    }
}

#[tokio::test]
async fn token_errors_name_the_failed_check() {
    let app = app().await;
    for (form, code) in [
        (
            "grant_type=refresh_token&client_id=unknown&refresh_token=x",
            "invalid_client",
        ),
        (
            "grant_type=password&client_id=public-client",
            "unsupported_grant_type",
        ),
        (
            "grant_type=refresh_token&client_id=public-client",
            "invalid_request",
        ),
    ] {
        let request = Request::post("/oauth/token")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(form))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let error: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(error["error"], code, "{form}");
    }
}
