use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use mcp_identity::{AuditOutcome, CodeRequest, RefreshRotation, Store, unix_time, user_id};
use mcp_orm::{TokenKind, credential as c, token as t};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, Set};
use sha2::{Digest, Sha256};
use tempfile::tempdir;

#[tokio::test]
async fn codes_bind_client_redirect_pkce_and_resource_and_refresh_reuse_revokes_family() {
    let dir = tempdir().unwrap();
    let db = Store::open(&dir.path().join("oauth")).await.unwrap();
    let owner = user_id("https://identity.example", "subject");
    let ws = db.workspaces(&owner).await.unwrap().pop().unwrap();
    let resource = "https://mcp.example/mcp";
    let redirect = "http://127.0.0.1:8310/callback";
    let verifier = "test_".repeat(10);
    let request = CodeRequest {
        owner: owner.clone(),
        workspace: ws.id.clone(),
        label: "Agent".into(),
        client: "client".into(),
        resource: resource.into(),
        redirect: redirect.into(),
        scopes: vec!["k8s".into()],
        challenge: URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
        expires_at: Some(unix_time() + 600),
        offline: true,
        linked: Vec::new(),
    };
    let code = db.authorize(request).await.unwrap();
    for (client, res, target, proof) in [
        ("other", resource, redirect, verifier.as_str()),
        ("client", "https://other.example/mcp", redirect, &verifier),
        (
            "client",
            resource,
            "http://localhost:8310/callback",
            &verifier,
        ),
        ("client", resource, redirect, "invalid"),
    ] {
        assert!(
            db.exchange(
                &code,
                client,
                res,
                Some((target, proof)),
                RefreshRotation::Rotate,
            )
            .await
            .unwrap()
            .is_none()
        );
    }
    assert!(db.authenticate(&code).await.unwrap().is_none());
    let token = db
        .exchange(
            &code,
            "client",
            resource,
            Some((redirect, &verifier)),
            RefreshRotation::Rotate,
        )
        .await
        .unwrap()
        .unwrap();
    let p = db.authenticate(&token.access_token).await.unwrap().unwrap();
    assert!(p.is_accepted_for(Some(resource), true));
    assert!(!p.is_accepted_for(Some(resource), false));
    assert!(!p.is_accepted_for(Some("https://other.example/mcp"), true));
    assert!(!p.is_accepted_for(None, true));
    assert!(!p.is_api_key);
    assert_eq!(p.resource.as_deref(), Some(resource));
    assert!(p.is_allowed("k8s"));
    assert!(!p.is_allowed("memory"));
    assert_eq!(p.workspace_id, ws.id);
    assert_eq!(p.user_id, owner);
    assert!(token.expires_in <= 600);
    let refresh = token.refresh_token.unwrap();
    assert!(db.authenticate(&refresh).await.unwrap().is_none());
    let rotated = db
        .exchange(&refresh, "client", resource, None, RefreshRotation::Rotate)
        .await
        .unwrap()
        .unwrap();
    assert_ne!(rotated.refresh_token.as_ref().unwrap(), &refresh);
    assert!(
        db.exchange(&refresh, "client", resource, None, RefreshRotation::Rotate)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        db.authenticate(&rotated.access_token)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        db.authenticate(&token.access_token)
            .await
            .unwrap()
            .is_none()
    );
    let logs = db.audit_page(&owner, None).await.unwrap();
    assert!(logs.iter().any(|r| r.operation == "grant/replay"));
}

#[tokio::test]
async fn a_client_revocation_is_audited() {
    let dir = tempdir().unwrap();
    let db = Store::open(&dir.path().join("oauth")).await.unwrap();
    let owner = user_id("https://identity.example", "subject");
    let ws = db.workspaces(&owner).await.unwrap().pop().unwrap();
    let verifier = "test_".repeat(10);
    let redirect = "http://127.0.0.1:8310/callback";
    let resource = "https://mcp.example/mcp";
    let code = db
        .authorize(CodeRequest {
            owner: owner.clone(),
            workspace: ws.id,
            label: "Agent".into(),
            client: "client".into(),
            resource: resource.into(),
            redirect: redirect.into(),
            scopes: vec!["time".into()],
            challenge: URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
            expires_at: None,
            offline: false,
            linked: Vec::new(),
        })
        .await
        .unwrap();
    let tokens = db
        .exchange(
            &code,
            "client",
            resource,
            Some((redirect, &verifier)),
            RefreshRotation::Rotate,
        )
        .await
        .unwrap()
        .unwrap();
    db.revoke_token(&tokens.access_token, "other")
        .await
        .unwrap();
    assert!(
        db.authenticate(&tokens.access_token)
            .await
            .unwrap()
            .is_some()
    );
    db.revoke_token(&tokens.access_token, "client")
        .await
        .unwrap();
    assert!(
        db.authenticate(&tokens.access_token)
            .await
            .unwrap()
            .is_none()
    );
    let logs = db.audit_page(&owner, None).await.unwrap();
    let revocations = logs
        .iter()
        .filter(|r| r.operation == "grant/client-revoke")
        .count();
    assert_eq!(revocations, 1);
}

#[tokio::test]
async fn ended_grant_tokens_are_pruned_and_key_digests_stay() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("oauth");
    let db = Store::open(&path).await.unwrap();
    let owner = user_id("https://identity.example", "subject");
    let scopes = vec!["time".to_owned()];
    db.seed_named(&owner, "Importer", "seeded-secret", &scopes)
        .await
        .unwrap();
    let key = db.authenticate("seeded-secret").await.unwrap().unwrap();
    db.revoke(&owner, &key.credential_id, "key").await.unwrap();
    let ws = db.workspaces(&owner).await.unwrap().pop().unwrap();
    let verifier = "test_".repeat(10);
    let redirect = "http://127.0.0.1:8310/callback";
    let resource = "https://mcp.example/mcp";
    let code = db
        .authorize(CodeRequest {
            owner: owner.clone(),
            workspace: ws.id,
            label: "Agent".into(),
            client: "client".into(),
            resource: resource.into(),
            redirect: redirect.into(),
            scopes,
            challenge: URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
            expires_at: None,
            offline: true,
            linked: Vec::new(),
        })
        .await
        .unwrap();
    let tokens = db
        .exchange(
            &code,
            "client",
            resource,
            Some((redirect, &verifier)),
            RefreshRotation::Rotate,
        )
        .await
        .unwrap()
        .unwrap();
    let p = db
        .authenticate(&tokens.access_token)
        .await
        .unwrap()
        .unwrap();
    db.revoke_token(&tokens.access_token, "client")
        .await
        .unwrap();
    // The prune runs with every 128th audit row.
    for _ in 0..128 {
        db.audit(&p, "time/tools/call/get_time", AuditOutcome::Allowed)
            .await
            .unwrap();
    }
    let conn = mcp_migrations::connect(&path).await.unwrap();
    let kinds: Vec<TokenKind> = (t::Entity::find().all(&conn).await.unwrap().into_iter())
        .map(|t| t.kind)
        .collect();
    assert_eq!(kinds, vec![TokenKind::Key]);
    db.seed_named(&owner, "Importer", "seeded-secret", &["time".into()])
        .await
        .unwrap();
    assert!(db.authenticate("seeded-secret").await.unwrap().is_none());
}

#[tokio::test]
async fn reusable_refresh_tokens_mint_access_without_rotation_while_codes_stay_single_use() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("oauth");
    let db = Store::open(&path).await.unwrap();
    let owner = user_id("https://identity.example", "subject");
    let ws = db.workspaces(&owner).await.unwrap().pop().unwrap();
    let resource = "https://mcp.example/mcp";
    let redirect = "http://127.0.0.1:8310/callback";
    let verifier = "test_".repeat(10);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let authorize = |expires_at: Option<i64>| CodeRequest {
        owner: owner.clone(),
        workspace: ws.id.clone(),
        label: "Agent".into(),
        client: "shared-cli".into(),
        resource: resource.into(),
        redirect: redirect.into(),
        scopes: vec!["time".into()],
        challenge: challenge.clone(),
        expires_at,
        offline: true,
        linked: Vec::new(),
    };

    let code = db
        .authorize(authorize(Some(unix_time() + 600)))
        .await
        .unwrap();
    let initial = db
        .exchange(
            &code,
            "shared-cli",
            resource,
            Some((redirect, &verifier)),
            RefreshRotation::Reuse,
        )
        .await
        .unwrap()
        .unwrap();
    let refresh = initial.refresh_token.clone().unwrap();

    let first = db
        .exchange(
            &refresh,
            "shared-cli",
            resource,
            None,
            RefreshRotation::Reuse,
        )
        .await
        .unwrap()
        .unwrap();
    let second = db
        .exchange(
            &refresh,
            "shared-cli",
            resource,
            None,
            RefreshRotation::Reuse,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first.refresh_token.as_deref(), Some(refresh.as_str()));
    assert_eq!(second.refresh_token.as_deref(), Some(refresh.as_str()));
    assert_ne!(initial.access_token, first.access_token);
    assert_ne!(first.access_token, second.access_token);
    assert!(first.expires_in <= 600 && second.expires_in <= 600);
    for access in [
        &initial.access_token,
        &first.access_token,
        &second.access_token,
    ] {
        assert!(db.authenticate(access).await.unwrap().is_some());
    }

    let conn = mcp_migrations::connect(&path).await.unwrap();
    let refresh_rows = t::Entity::find()
        .filter(t::Column::Kind.eq(TokenKind::Refresh))
        .all(&conn)
        .await
        .unwrap();
    assert_eq!(refresh_rows.len(), 1);
    assert!(refresh_rows[0].consumed.is_none());

    // Wrong client or resource fails without revoking the reusable refresh token.
    assert!(
        db.exchange(
            &refresh,
            "other-cli",
            resource,
            None,
            RefreshRotation::Reuse
        )
        .await
        .unwrap()
        .is_none()
    );
    assert!(
        db.exchange(
            &refresh,
            "shared-cli",
            "https://other.example/mcp",
            None,
            RefreshRotation::Reuse,
        )
        .await
        .unwrap()
        .is_none()
    );
    assert!(
        db.exchange(
            &refresh,
            "shared-cli",
            resource,
            None,
            RefreshRotation::Reuse,
        )
        .await
        .unwrap()
        .is_some()
    );

    // Revoking the grant immediately blocks reuse and existing access tokens.
    let grant_id = db
        .authenticate(&second.access_token)
        .await
        .unwrap()
        .unwrap()
        .credential_id;
    db.revoke(&owner, &grant_id, "grant").await.unwrap();
    assert!(
        db.exchange(
            &refresh,
            "shared-cli",
            resource,
            None,
            RefreshRotation::Reuse,
        )
        .await
        .unwrap()
        .is_none()
    );
    assert!(
        db.authenticate(&second.access_token)
            .await
            .unwrap()
            .is_none()
    );

    // Grant expiry blocks reuse even when the refresh token was never consumed.
    let exp_code = db
        .authorize(authorize(Some(unix_time() + 600)))
        .await
        .unwrap();
    let exp_tokens = db
        .exchange(
            &exp_code,
            "shared-cli",
            resource,
            Some((redirect, &verifier)),
            RefreshRotation::Reuse,
        )
        .await
        .unwrap()
        .unwrap();
    let exp_grant_id = db
        .authenticate(&exp_tokens.access_token)
        .await
        .unwrap()
        .unwrap()
        .credential_id;
    let mut expired = c::Entity::find_by_id(exp_grant_id)
        .one(&conn)
        .await
        .unwrap()
        .unwrap()
        .into_active_model();
    expired.expires = Set(Some(unix_time() - 1));
    expired.update(&conn).await.unwrap();
    assert!(
        db.exchange(
            exp_tokens.refresh_token.as_deref().unwrap(),
            "shared-cli",
            resource,
            None,
            RefreshRotation::Reuse,
        )
        .await
        .unwrap()
        .is_none()
    );

    // Authorization codes remain single-use and replay revokes the grant even under Reuse.
    let replay_code = db.authorize(authorize(None)).await.unwrap();
    let replay_tokens = db
        .exchange(
            &replay_code,
            "shared-cli",
            resource,
            Some((redirect, &verifier)),
            RefreshRotation::Reuse,
        )
        .await
        .unwrap()
        .unwrap();
    assert!(
        db.exchange(
            &replay_code,
            "shared-cli",
            resource,
            Some((redirect, &verifier)),
            RefreshRotation::Reuse,
        )
        .await
        .unwrap()
        .is_none()
    );
    assert!(
        db.authenticate(&replay_tokens.access_token)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        db.exchange(
            replay_tokens.refresh_token.as_deref().unwrap(),
            "shared-cli",
            resource,
            None,
            RefreshRotation::Reuse,
        )
        .await
        .unwrap()
        .is_none()
    );
    let logs = db.audit_page(&owner, None).await.unwrap();
    assert!(logs.iter().any(|r| r.operation == "grant/replay"));

    // A refresh token already consumed under Rotate stays rejected if replayed under Reuse.
    let switched_code = db.authorize(authorize(None)).await.unwrap();
    let switched_initial = db
        .exchange(
            &switched_code,
            "shared-cli",
            resource,
            Some((redirect, &verifier)),
            RefreshRotation::Rotate,
        )
        .await
        .unwrap()
        .unwrap();
    let old_refresh = switched_initial.refresh_token.unwrap();
    let rotated = db
        .exchange(
            &old_refresh,
            "shared-cli",
            resource,
            None,
            RefreshRotation::Rotate,
        )
        .await
        .unwrap()
        .unwrap();
    assert!(
        db.exchange(
            &old_refresh,
            "shared-cli",
            resource,
            None,
            RefreshRotation::Reuse,
        )
        .await
        .unwrap()
        .is_none()
    );
    assert!(
        db.authenticate(&rotated.access_token)
            .await
            .unwrap()
            .is_none()
    );
}
