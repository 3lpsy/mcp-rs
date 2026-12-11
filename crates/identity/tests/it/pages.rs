use mcp_identity::{CredentialCursor, Store, user_id};
use tempfile::tempdir;

#[tokio::test]
async fn page_cursor_is_exclusive_and_preserves_credential_and_workspace_filters() {
    let dir = tempdir().unwrap();
    let db = Store::open(&dir.path().join("pages")).await.unwrap();
    let user = user_id("https://issuer.example", "one");
    let scopes = vec!["memory".into()];
    let seeds = (0..6)
        .map(|i| {
            mcp_identity::SeedCredential::new(
                &user,
                &format!("Key {i}"),
                &format!("seed-{i}"),
                &scopes,
            )
            .unwrap()
        })
        .collect();
    db.seed_many(seeds).await.unwrap();
    let ws = db.workspaces(&user).await.unwrap().pop().unwrap();
    let records = db.operator_credentials("key", Some(&ws.id)).await.unwrap();
    let mut ids = Vec::new();
    let mut cursor = None;
    loop {
        let mut page = db
            .operator_credentials_page("key", Some(&ws.id), cursor.as_ref(), 2)
            .await
            .unwrap();
        assert!(page.len() <= 3);
        let more = page.len() > 2;
        page.truncate(2);
        let last = page.last().unwrap();
        cursor = Some(CredentialCursor {
            created_at: last.created_at,
            id: last.id.clone(),
        });
        ids.extend(page.into_iter().map(|r| r.id));
        if !more {
            break;
        }
    }
    assert_eq!(ids, records.into_iter().map(|r| r.id).collect::<Vec<_>>());
    assert!(
        db.operator_credentials_page("grant", Some(&ws.id), None, 2)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        db.operator_credentials_page("key", None, None, 101)
            .await
            .is_err()
    );
}
