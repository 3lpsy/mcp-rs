use super::fixtures::{app, router_with_clients, router_with_store};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    response::Response,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use mcp_identity::{CodeRequest, Store, user_id};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

const ORIGIN: &str = "https://mcp.example";
const REDIRECT: &str = "http://127.0.0.1:5002/callback";
const CHALLENGE: &str = "RNhLfz38P9x2qxL4DSkj9GbN8fWMppmt5Yq4rcdQkxU";

async fn get(app: &Router, path: &str) -> Response {
    app.clone()
        .oneshot(
            Request::get(path)
                .header("host", "untrusted.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}
async fn body(response: Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
}
async fn request_consent(app: &Router, resource: &str, scope: Option<&str>) -> Response {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.extend_pairs([
        ("response_type", "code"),
        ("client_id", "public-client"),
        ("redirect_uri", REDIRECT),
        ("code_challenge_method", "S256"),
        ("code_challenge", CHALLENGE),
        ("resource", resource),
    ]);
    if let Some(s) = scope {
        query.append_pair("scope", s);
    }
    get(app, &format!("/oauth/authorize?{}", query.finish())).await
}

#[tokio::test]
async fn aggregate_and_enabled_aliases_publish_their_exact_resource_and_scopes() {
    let app = app().await;
    for (path, scopes) in [
        ("/mcp", json!(["memory", "time"])),
        ("/mcp/", json!(["memory", "time"])),
        ("/mcp-time", json!(["time"])),
        ("/mcp-time/", json!(["time"])),
        ("/mcp-memory", json!(["memory"])),
        ("/mcp-memory/", json!(["memory"])),
    ] {
        let metadata = get(
            &app,
            &format!("/.well-known/oauth-protected-resource{path}"),
        )
        .await;
        assert_eq!(metadata.status(), StatusCode::OK);
        let metadata = body(metadata).await;
        let id = format!("{ORIGIN}{path}");
        assert_eq!(metadata["resource"], id);
        assert_eq!(metadata["authorization_servers"], json!([ORIGIN]));
        assert_eq!(metadata["scopes_supported"], scopes);
        for scope in [None, scopes[0].as_str()] {
            assert_eq!(
                request_consent(&app, &id, scope).await.status(),
                StatusCode::SEE_OTHER
            );
        }
    }
    for path in [
        "/mcp-k8s/",
        "/mcp-time//",
        "/mcp-time/sub",
        "/mcp-%74ime",
        "/mcp-time/../mcp",
    ] {
        assert_eq!(
            get(
                &app,
                &format!("/.well-known/oauth-protected-resource{path}")
            )
            .await
            .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            request_consent(&app, &format!("{ORIGIN}{path}"), None)
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
    }
    for id in [
        "https://other.example/mcp-time",
        "https://mcp.example/mcp-time?extra",
        "https://mcp.example/mcp-time#fragment",
    ] {
        assert_eq!(
            request_consent(&app, id, None).await.status(),
            StatusCode::BAD_REQUEST
        );
    }
    for scope in ["memory", "time memory", "offline_access"] {
        assert_eq!(
            request_consent(&app, &format!("{ORIGIN}/mcp-time/"), Some(scope))
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
    }
}

async fn redeem_as(
    app: &Router,
    client_id: &str,
    grant_type: &str,
    raw: &str,
    verifier: &str,
    resource: Option<&str>,
) -> Response {
    let mut form = url::form_urlencoded::Serializer::new(String::new());
    form.extend_pairs([("grant_type", grant_type), ("client_id", client_id)]);
    if grant_type == "authorization_code" {
        form.extend_pairs([
            ("code", raw),
            ("redirect_uri", REDIRECT),
            ("code_verifier", verifier),
        ]);
    } else {
        form.append_pair("refresh_token", raw);
    }
    if let Some(id) = resource {
        form.append_pair("resource", id);
    }
    let request = Request::post("/oauth/token")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(form.finish()))
        .unwrap();
    app.clone().oneshot(request).await.unwrap()
}

async fn redeem(
    app: &Router,
    grant_type: &str,
    raw: &str,
    verifier: &str,
    resource: Option<&str>,
) -> Response {
    redeem_as(app, "public-client", grant_type, raw, verifier, resource).await
}

#[tokio::test]
async fn code_and_refresh_keep_their_consented_alias_with_or_without_a_resource_parameter() {
    let store = Store::open(std::path::Path::new(":memory:")).await.unwrap();
    let app = router_with_store(store.clone(), vec!["time".into(), "memory".into()]);
    let owner = user_id("https://issuer.example", "subject");
    let workspace = store.workspaces(&owner).await.unwrap().pop().unwrap().id;
    let verifier = "fixture".repeat(8);
    let id = format!("{ORIGIN}/mcp-time/");
    for explicit in [Some(id.as_str()), None] {
        let code = store
            .authorize(CodeRequest {
                owner: owner.clone(),
                workspace: workspace.clone(),
                scopes: vec!["time".into()],
                client: "public-client".into(),
                label: "Test".into(),
                resource: id.clone(),
                redirect: REDIRECT.into(),
                challenge: URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
                expires_at: None,
                offline: true,
                linked: Vec::new(),
            })
            .await
            .unwrap();
        let mut raw = code;
        for kind in ["authorization_code", "refresh_token"] {
            for wrong in ["/mcp", "/mcp/", "/mcp-time", "/mcp-memory/", "/mcp-k8s/"] {
                let response = redeem(
                    &app,
                    kind,
                    &raw,
                    &verifier,
                    Some(&format!("{ORIGIN}{wrong}")),
                )
                .await;
                assert_eq!(response.status(), StatusCode::BAD_REQUEST);
                // A resource this server does not serve is a bad target, not a dead grant.
                let expected = if wrong == "/mcp-k8s/" {
                    "invalid_target"
                } else {
                    "invalid_grant"
                };
                assert_eq!(body(response).await["error"], expected);
            }
            let correct = redeem(&app, kind, &raw, &verifier, explicit).await;
            assert_eq!(correct.status(), StatusCode::OK);
            let tokens = body(correct).await;
            let principal = store
                .authenticate(tokens["access_token"].as_str().unwrap())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(principal.resource.as_deref(), Some(id.as_str()));
            assert!(principal.is_allowed("time"));
            assert!(!principal.is_allowed("memory"));
            raw = tokens["refresh_token"].as_str().unwrap().to_owned();
        }
    }
}

#[tokio::test]
async fn token_endpoint_honors_per_client_refresh_rotation_setting() {
    let store = Store::open(std::path::Path::new(":memory:")).await.unwrap();
    let rotating: mcp_handlers::PublicClient = serde_json::from_value(json!({
        "id": "rotating-client",
        "name": "Rotating CLI",
        "redirect_uris": [REDIRECT],
    }))
    .unwrap();
    let reusable: mcp_handlers::PublicClient = serde_json::from_value(json!({
        "id": "shared-client",
        "name": "Shared CLI",
        "redirect_uris": [REDIRECT],
        "rotate_refresh_tokens": false,
    }))
    .unwrap();
    assert!(rotating.rotate_refresh_tokens);
    assert!(!reusable.rotate_refresh_tokens);
    let app = router_with_clients(store.clone(), vec!["time".into()], vec![rotating, reusable]);
    let owner = user_id("https://issuer.example", "subject");
    let workspace = store.workspaces(&owner).await.unwrap().pop().unwrap().id;
    let verifier = "fixture".repeat(8);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let resource = format!("{ORIGIN}/mcp-time/");

    let shared_code = store
        .authorize(CodeRequest {
            owner: owner.clone(),
            workspace: workspace.clone(),
            scopes: vec!["time".into()],
            client: "shared-client".into(),
            label: "Shared".into(),
            resource: resource.clone(),
            redirect: REDIRECT.into(),
            challenge: challenge.clone(),
            expires_at: None,
            offline: true,
            linked: Vec::new(),
        })
        .await
        .unwrap();
    let initial = redeem_as(
        &app,
        "shared-client",
        "authorization_code",
        &shared_code,
        &verifier,
        Some(&resource),
    )
    .await;
    assert_eq!(initial.status(), StatusCode::OK);
    let initial = body(initial).await;
    let shared_refresh = initial["refresh_token"].as_str().unwrap().to_owned();
    let first_refresh = redeem_as(
        &app,
        "shared-client",
        "refresh_token",
        &shared_refresh,
        &verifier,
        None,
    )
    .await;
    assert_eq!(first_refresh.status(), StatusCode::OK);
    let first_refresh = body(first_refresh).await;
    let second_refresh = redeem_as(
        &app,
        "shared-client",
        "refresh_token",
        &shared_refresh,
        &verifier,
        None,
    )
    .await;
    assert_eq!(second_refresh.status(), StatusCode::OK);
    let second_refresh = body(second_refresh).await;
    assert_eq!(first_refresh["refresh_token"], shared_refresh);
    assert_eq!(second_refresh["refresh_token"], shared_refresh);
    assert_ne!(
        first_refresh["access_token"],
        second_refresh["access_token"]
    );
    for tokens in [&initial, &first_refresh, &second_refresh] {
        assert!(
            store
                .authenticate(tokens["access_token"].as_str().unwrap())
                .await
                .unwrap()
                .is_some()
        );
    }

    let rotating_code = store
        .authorize(CodeRequest {
            owner,
            workspace,
            scopes: vec!["time".into()],
            client: "rotating-client".into(),
            label: "Rotating".into(),
            resource: resource.clone(),
            redirect: REDIRECT.into(),
            challenge,
            expires_at: None,
            offline: true,
            linked: Vec::new(),
        })
        .await
        .unwrap();
    let issued = redeem_as(
        &app,
        "rotating-client",
        "authorization_code",
        &rotating_code,
        &verifier,
        Some(&resource),
    )
    .await;
    assert_eq!(issued.status(), StatusCode::OK);
    let issued = body(issued).await;
    let old_refresh = issued["refresh_token"].as_str().unwrap().to_owned();
    let rotated = redeem_as(
        &app,
        "rotating-client",
        "refresh_token",
        &old_refresh,
        &verifier,
        None,
    )
    .await;
    assert_eq!(rotated.status(), StatusCode::OK);
    let rotated = body(rotated).await;
    let new_refresh = rotated["refresh_token"].as_str().unwrap().to_owned();
    assert_ne!(new_refresh, old_refresh);
    let replayed = redeem_as(
        &app,
        "rotating-client",
        "refresh_token",
        &old_refresh,
        &verifier,
        None,
    )
    .await;
    assert_eq!(replayed.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body(replayed).await["error"], "invalid_grant");
    assert!(
        store
            .authenticate(rotated["access_token"].as_str().unwrap())
            .await
            .unwrap()
            .is_none()
    );
    let dead = redeem_as(
        &app,
        "rotating-client",
        "refresh_token",
        &new_refresh,
        &verifier,
        None,
    )
    .await;
    assert_eq!(dead.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body(dead).await["error"], "invalid_grant");
}
