use crate::common::start_oidc_time;
use anyhow::{Context, Result};
use mcp_identity::{CodeRequest, RefreshRotation, Store};
use serde_json::{Value, json};

const ORIGIN: &str = "https://localhost";
const PATHS: [&str; 4] = ["/mcp", "/mcp/", "/mcp-time", "/mcp-time/"];

async fn issue(store: &Store, resource: &str) -> Result<String> {
    let owner = mcp_identity::user_id("https://identity.example", "user");
    let workspace = store
        .workspaces(&owner)
        .await?
        .pop()
        .context("default workspace")?
        .id;
    let redirect = "http://localhost:8008/cb";
    let code = store
        .authorize(CodeRequest {
            owner,
            workspace,
            scopes: vec!["time".into()],
            client: "client".into(),
            label: "Fixture".into(),
            resource: resource.into(),
            redirect: redirect.into(),
            challenge: "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM".into(),
            expires_at: None,
            offline: false,
            linked: Vec::new(),
        })
        .await?;
    let proof = (redirect, "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
    Ok(store
        .exchange(
            &code,
            "client",
            resource,
            Some(proof),
            RefreshRotation::Rotate,
        )
        .await?
        .context("access token")?
        .access_token)
}

#[tokio::test]
async fn challenge_metadata_and_token_audience_match_each_real_route() -> Result<()> {
    let server = start_oidc_time().await?;
    let db = server.store().await?;
    let client = mcp_transport_client::http_client_builder()
        .no_proxy()
        .build()?;
    let transport = format!("http://127.0.0.1:{}", server.port);
    let list = |path: &str| {
        client.post(format!("{transport}{path}"))
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2026-07-28")
            .header("mcp-method", "tools/list")
            .json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{
                "io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}))
    };
    for path in PATHS {
        let unauthorized = list(path).send().await?;
        assert_eq!(unauthorized.status(), 401);
        let metadata = format!("/.well-known/oauth-protected-resource{path}");
        let challenge = format!("Bearer resource_metadata=\"{ORIGIN}{metadata}\"");
        assert_eq!(
            unauthorized.headers()["www-authenticate"],
            challenge.as_str()
        );
        let body: Value = client
            .get(format!("{transport}{metadata}"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        assert_eq!(body["resource"], format!("{ORIGIN}{path}"));
        assert_eq!(body["scopes_supported"], json!(["time"]));
        let token = issue(&db, body["resource"].as_str().unwrap()).await?;
        let result: Value = list(path)
            .bearer_auth(&token)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        assert!(
            result["result"]["tools"]
                .as_array()
                .context("tools")?
                .iter()
                .any(|t| t["name"] == "get_current_time")
        );
        for other in PATHS.into_iter().filter(|p| p != &path) {
            assert_eq!(
                list(other).bearer_auth(&token).send().await?.status(),
                401,
                "{path} token at {other}"
            );
        }
        assert_eq!(
            list(&format!("{path}?api_key={token}"))
                .send()
                .await?
                .status(),
            401
        );
    }
    let other_origin = issue(&db, "https://other.example/mcp").await?;
    assert_eq!(
        list("/mcp")
            .bearer_auth(other_origin)
            .send()
            .await?
            .status(),
        401
    );
    assert_eq!(list("/mcp-memory/").send().await?.status(), 404);
    Ok(())
}
