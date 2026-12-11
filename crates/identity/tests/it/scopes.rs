use mcp_grants::{Access, Item, Linked, Scope};
use mcp_identity::{LinkedScope, Sealer, Store, user_id};
use tempfile::tempdir;

fn calendar_scope() -> LinkedScope {
    let item = Item {
        id: "me/personal".into(),
        label: "Personal".into(),
        access: [("events".into(), Access::Read)].into(),
    };
    LinkedScope {
        backend: "rustical".into(),
        scope: Scope {
            account: "me".into(),
            credential_name: None,
            items: vec![item],
        },
        linked: Linked::new("me", "upstream-app-token").unwrap(),
    }
}

async fn issue(db: &Store, owner: &str, scopes: &[&str], linked: Vec<LinkedScope>) -> String {
    let ws = db.workspaces(owner).await.unwrap().pop().unwrap().id;
    let form = db.form_token(owner, "key").await.unwrap();
    let scopes = scopes.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    db.issue_key(owner, &ws, "Calendar", &scopes, None, &form, linked)
        .await
        .unwrap()
}

#[tokio::test]
async fn resource_scopes_bind_to_their_credential_and_die_with_it() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("scopes");
    let db = Store::open(&path)
        .await
        .unwrap()
        .with_sealer(Sealer::new(&"s".repeat(40)).unwrap());
    let owner = user_id("https://identity.example", "subject");

    // Existing credentials and keys without a link carry no resource scope.
    let plain = issue(&db, &owner, &["time", "rustical"], vec![]).await;
    let p = db.authenticate(&plain).await.unwrap().unwrap();
    assert!(p.is_allowed("rustical") && p.grants.is_empty());

    let raw = issue(&db, &owner, &["rustical"], vec![calendar_scope()]).await;
    let p = db.authenticate(&raw).await.unwrap().unwrap();
    let grant = &p.grants["rustical"];
    assert_eq!(grant.secret(), "upstream-app-token");
    assert!(grant.is_allowed("me/personal", "events", Access::Read));
    assert!(!grant.is_allowed("me/personal", "events", Access::Write));
    assert!(!grant.is_allowed("me/personal", "tasks", Access::Read));

    let rows = db.credentials(&owner, "key", None).await.unwrap();
    let row = rows.iter().find(|c| c.id == p.credential_id).unwrap();
    assert_eq!(row.resources[0].0, "rustical");
    assert_eq!(row.resources[0].1.items[0].label, "Personal");

    // The sealed copy is useless without the key, and revocation discards it.
    let keyless = Store::open(&path).await.unwrap();
    let p2 = keyless.authenticate(&raw).await.unwrap().unwrap();
    assert!(p2.grants.is_empty());
    db.revoke(&owner, &p.credential_id, "key").await.unwrap();
    assert!(db.authenticate(&raw).await.unwrap().is_none());
    let rows = db.credentials(&owner, "key", None).await.unwrap();
    let row = rows.iter().find(|c| c.id == p.credential_id).unwrap();
    assert!(row.resources.is_empty());
}

#[tokio::test]
async fn a_resource_scope_needs_its_backend_and_a_link_key() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("scopes");
    let owner = user_id("https://identity.example", "subject");
    let db = Store::open(&path).await.unwrap();
    let ws = db.workspaces(&owner).await.unwrap().pop().unwrap().id;
    let scopes = vec!["rustical".to_owned()];
    let form = db.form_token(&owner, "key").await.unwrap();
    let keyless = db
        .issue_key(
            &owner,
            &ws,
            "No key",
            &scopes,
            None,
            &form,
            vec![calendar_scope()],
        )
        .await;
    assert!(keyless.is_err());
    let db = db.with_sealer(Sealer::new(&"s".repeat(40)).unwrap());
    let form = db.form_token(&owner, "key").await.unwrap();
    let time = vec!["time".to_owned()];
    let unrelated = db
        .issue_key(
            &owner,
            &ws,
            "Elsewhere",
            &time,
            None,
            &form,
            vec![calendar_scope()],
        )
        .await;
    assert!(unrelated.is_err());
}
