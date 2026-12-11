use mcp_identity::{AuditOutcome, Store, service_id, unix_time, user_id};
use tempfile::tempdir;

#[tokio::test]
async fn seed_survives_without_environment_and_stays_revoked_when_reseeded() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("identity.sqlite");
    let owner = user_id("https://identity.example", "household");
    let other = service_id("household");
    let secret = "mock-import-key";
    let scopes = vec!["memory".to_owned()];
    let db = Store::open(&path).await.unwrap();
    db.seed_named(&owner, "Memory importer", secret, &scopes)
        .await
        .unwrap();
    let p = db.authenticate(secret).await.unwrap().unwrap();
    assert!(p.is_api_key);
    assert!(p.resource.is_none());
    assert_eq!(p.user_id, owner);
    assert!(p.is_allowed("memory"));
    assert!(!p.is_allowed("filesystem"));
    assert_eq!(p.workspace_id, db.workspaces(&owner).await.unwrap()[0].id);
    assert!(db.seed(&other, secret, &scopes).await.is_err());
    drop(db);
    let db = Store::open(&path).await.unwrap();
    assert!(db.authenticate(secret).await.unwrap().is_some());
    assert!(db.revoke(&other, &p.credential_id, "key").await.is_err());
    db.revoke(&owner, &p.credential_id, "key").await.unwrap();
    assert!(db.authenticate(secret).await.unwrap().is_none());
    drop(db);
    let db = Store::open(&path).await.unwrap();
    assert!(db.authenticate(secret).await.unwrap().is_none());
    db.seed_named(&owner, "Memory importer", secret, &scopes)
        .await
        .unwrap();
    assert!(db.authenticate(secret).await.unwrap().is_none());
    db.seed_named(&owner, "Memory importer", "rotated-import-key", &scopes)
        .await
        .unwrap();
    let rotated = db
        .authenticate("rotated-import-key")
        .await
        .unwrap()
        .unwrap();
    assert_ne!(rotated.credential_id, p.credential_id);
    assert_eq!(rotated.workspace_id, p.workspace_id);
}

#[tokio::test]
async fn issued_keys_bind_to_owned_workspaces_and_each_form_is_used_once() {
    let dir = tempdir().unwrap();
    let db = Store::open(&dir.path().join("state")).await.unwrap();
    let owner = user_id("https://identity.example", "one");
    let stranger = user_id("https://identity.example", "two");
    let default = db.workspaces(&owner).await.unwrap().pop().unwrap();
    let form = db.form_token(&owner, "workspace").await.unwrap();
    let named = db.create_workspace(&owner, "Travel", &form).await.unwrap();
    assert!(
        db.create_workspace(&owner, "Duplicate", &form)
            .await
            .is_err()
    );
    let forged = db.form_token(&stranger, "key").await.unwrap();
    let scopes = vec!["time".to_owned()];
    assert!(
        db.issue_key(
            &stranger,
            &named,
            "Cannot cross",
            &scopes,
            None,
            &forged,
            vec![]
        )
        .await
        .is_err()
    );
    let form = db.form_token(&owner, "key").await.unwrap();
    let raw = db
        .issue_key(
            &owner,
            &named,
            "Clock",
            &scopes,
            Some(unix_time() + 300),
            &form,
            vec![],
        )
        .await
        .unwrap();
    assert!(
        db.issue_key(&owner, &named, "Duplicate", &scopes, None, &form, vec![])
            .await
            .is_err()
    );
    let p = db.authenticate(&raw).await.unwrap().unwrap();
    assert_eq!(p.workspace_id, named);
    db.audit(&p, "time/tools/call/get_time", AuditOutcome::Allowed)
        .await
        .unwrap();
    assert!(db.audit_page(&stranger, None).await.unwrap().is_empty());
    assert!(
        db.audit_page(&owner, None)
            .await
            .unwrap()
            .iter()
            .any(|r| r.operation == "time/tools/call/get_time")
    );
    assert!(
        db.audit(&p, "raw arguments are forbidden", AuditOutcome::Error)
            .await
            .is_err()
    );
    assert!(
        db.rename_workspace(&stranger, &named, "Wrong")
            .await
            .is_err()
    );
    db.rename_workspace(&owner, &named, "Trips").await.unwrap();
    assert_eq!(
        db.authenticate(&raw).await.unwrap().unwrap().workspace_id,
        named
    );
    assert!(db.archive_workspace(&owner, &default.id).await.is_err());
    assert!(db.archive_workspace(&owner, &named).await.is_err());
    db.revoke(&owner, &p.credential_id, "key").await.unwrap();
    db.archive_workspace(&owner, &named).await.unwrap();
    assert!(
        db.credentials(&stranger, "key", Some(&named))
            .await
            .is_err()
    );
    let form = db.form_token(&owner, "workspace").await.unwrap();
    assert_ne!(
        named,
        db.create_workspace(&owner, "Trips", &form).await.unwrap()
    );
    assert!(db.authenticate(&raw).await.unwrap().is_none());
}

#[tokio::test]
async fn operator_lists_all_owners_and_audits_cross_owner_revocation() {
    let db = Store::open(std::path::Path::new(":memory:")).await.unwrap();
    let operator = user_id("https://id.example", "admin");
    let service = service_id("worker");
    db.remember_user(&service, "Worker").await.unwrap();
    db.remember_user(&operator, "Operator").await.unwrap();
    db.seed(&service, "example-value", &["time".into()])
        .await
        .unwrap();
    let p = db.authenticate("example-value").await.unwrap().unwrap();
    let records = db.operator_credentials("key", None).await.unwrap();
    assert_eq!(records[0].owner, "Worker");
    assert!(
        db.credentials(&operator, "key", None)
            .await
            .unwrap()
            .is_empty()
    );
    db.operator_revoke(&operator, &p.credential_id, "key")
        .await
        .unwrap();
    assert!(db.authenticate("example-value").await.unwrap().is_none());
    let logs = db.operator_audit_page(None).await.unwrap();
    assert_eq!(logs[0].owner, "Operator");
    assert_eq!(logs[0].operation, "key/revoke");
    assert_eq!(logs[0].credential.as_deref(), Some("Imported key"));
}

#[tokio::test]
async fn conflicting_startup_seeds_roll_back_the_entire_batch() {
    let temp = tempdir().unwrap();
    let db = Store::open(&temp.path().join("auth")).await.unwrap();
    let owner = service_id("fixture");
    let scopes = vec!["time".to_owned()];
    let seed = |label: &str, key: &str| {
        mcp_identity::SeedCredential::new(&owner, label, key, &scopes).unwrap()
    };
    assert!(
        db.seed_many(vec![
            seed("One", "first"),
            seed("Two", "second"),
            seed("Collision", "first")
        ])
        .await
        .is_err()
    );
    assert!(db.authenticate("first").await.unwrap().is_none());
    assert!(db.authenticate("second").await.unwrap().is_none());
}

#[tokio::test]
async fn requests_without_a_credential_write_one_audit_row_a_minute() {
    let temp = tempdir().unwrap();
    let db = Store::open(&temp.path().join("auth")).await.unwrap();
    for _ in 0..100 {
        db.audit_anonymous("credential/check", AuditOutcome::Denied)
            .await
            .unwrap();
    }
    let logs = db.operator_audit_page(None).await.unwrap();
    let denials = logs
        .iter()
        .filter(|r| r.operation == "credential/check")
        .count();
    assert_eq!(denials, 1);
}
