use crate::common::*;

#[tokio::test]
async fn memory_roundtrip() {
    let api_key = "mem-key";
    let srv = start("memory", api_key, serde_json::json!({}))
        .await
        .expect("spawn");
    let client = discover(&srv).await.expect("init");
    let create = call_tool(
        &srv,
        &client,
        "create_entities",
        serde_json::json!({
            "entities": [
                {"name": "alice", "entityType": "person", "observations": ["likes rust"]}
            ]
        }),
    )
    .await
    .expect("create");
    assert!(create.pointer("/result/content").is_some());

    let read = call_tool(&srv, &client, "read_graph", serde_json::json!({}))
        .await
        .expect("read");
    let txt = read
        .pointer("/result/content/0/text")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert!(txt.contains("alice"), "expected alice in graph: {txt}");
}

#[tokio::test]
async fn same_user_sees_the_selected_workspace_across_credentials() -> anyhow::Result<()> {
    use serde_json::json;
    let server = start("memory", "fixture-key", json!({})).await?;
    let client = discover(&server).await?;
    let db = server.store().await?;
    let principal = db.authenticate("fixture-key").await?.unwrap();
    let owner = &principal.user_id;
    let form = db.form_token(owner, "workspace").await?;
    let named = db.create_workspace(owner, "Project", &form).await?;
    let scopes = ["memory".to_owned()];
    let issue = |workspace: String| {
        let db = db.clone();
        let scopes = scopes.clone();
        async move {
            let form = db.form_token(owner, "key").await?;
            db.issue_key(owner, &workspace, "Fixture", &scopes, None, &form, vec![])
                .await
        }
    };
    let sibling = issue(principal.workspace_id.clone()).await?;
    let other = issue(named).await?;
    let written = call_tool(
        &server,
        &client,
        "create_entities",
        json!({"entities":[{"name":"workspace-marker","entityType":"note","observations":[]}]}),
    )
    .await?;
    assert!(written["result"]["content"].is_array());
    for (key, visible) in [(sibling, true), (other, false)] {
        let graph = call_tool_with(&server, &key, &client, "read_graph", json!({})).await?;
        assert_eq!(extract_text(&graph).contains("workspace-marker"), visible);
    }
    Ok(())
}
