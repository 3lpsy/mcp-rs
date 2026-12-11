use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use mcp_identity::{RefreshRotation, Store, secret_hash, unix_time, user_id};
use mcp_orm::{
    CredentialKind, TokenKind, audit as a, credential as c, form_request as f, owner, token as t,
    workspace as w,
};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait, PaginatorTrait,
    QueryFilter, Set, SqlxSqliteConnector, Statement,
    sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};
use sha2::{Digest, Sha256};
use std::path::Path;
use tempfile::tempdir;

const DEFAULT: &str = "11111111111111111111111111111111";
const TEAM: &str = "22222222222222222222222222222222";
const KEY: &str = "33333333333333333333333333333333";
const GRANT: &str = "44444444444444444444444444444444";
const RESOURCE: &str = "https://mcp.example/mcp-memory/";
const REDIRECT: &str = "http://127.0.0.1:8000/callback";
const VERIFIER: &str = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJK";

async fn open_legacy(path: &Path) -> DatabaseConnection {
    let opts = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opts)
        .await
        .unwrap();
    let db = SqlxSqliteConnector::from_sqlx_sqlite_pool(pool);
    db.execute_unprepared(include_str!("../fixtures/v0_4_0.sql"))
        .await
        .unwrap();
    db
}
async fn populate_legacy(db: &DatabaseConnection, user: &str) {
    owner::Entity::insert(owner::ActiveModel {
        id: Set(user.into()),
        label: Set("Operator".into()),
    })
    .exec(db)
    .await
    .unwrap();
    for (id, name, default) in [(DEFAULT, "Default", true), (TEAM, "Team", false)] {
        w::Entity::insert(w::ActiveModel {
            id: Set(id.into()),
            owner: Set(user.into()),
            name: Set(name.into()),
            is_default: Set(default),
            archived: Set(false),
        })
        .exec(db)
        .await
        .unwrap();
    }
    for (id, kind, workspace, seeded) in [
        (KEY, CredentialKind::Key, DEFAULT, true),
        (GRANT, CredentialKind::Grant, TEAM, false),
    ] {
        c::Entity::insert(c::ActiveModel {
            id: Set(id.into()),
            owner: Set(user.into()),
            workspace: Set(workspace.into()),
            kind: Set(kind),
            label: Set("Existing credential".into()),
            scopes: Set("memory".into()),
            seeded: Set(seeded),
            client: Set((!seeded).then(|| "client".into())),
            resource: Set((!seeded).then(|| RESOURCE.into())),
            offline: Set(!seeded),
            created: Set(100),
            ..Default::default()
        })
        .exec(db)
        .await
        .unwrap();
    }
    for (raw, kind, id) in [
        ("legacy-key", TokenKind::Key, KEY),
        ("legacy-access", TokenKind::Access, GRANT),
        ("legacy-refresh", TokenKind::Refresh, GRANT),
        ("legacy-code", TokenKind::Code, GRANT),
    ] {
        let code = kind == TokenKind::Code;
        t::Entity::insert(t::ActiveModel {
            digest: Set(secret_hash(raw)),
            credential: Set(id.into()),
            kind: Set(kind),
            expires: Set(Some(unix_time() + 86400)),
            redirect: Set(code.then(|| REDIRECT.into())),
            challenge: Set(
                code.then(|| URL_SAFE_NO_PAD.encode(Sha256::digest(VERIFIER.as_bytes())))
            ),
            ..Default::default()
        })
        .exec(db)
        .await
        .unwrap();
    }
    a::Entity::insert(a::ActiveModel {
        id: Set(1234),
        at: Set(101),
        owner: Set(user.into()),
        workspace: Set(Some(TEAM.into())),
        credential: Set(Some(GRANT.into())),
        operation: Set("grant/authorize".into()),
        outcome: Set("allowed".into()),
    })
    .exec(db)
    .await
    .unwrap();
    f::Entity::insert(f::ActiveModel {
        digest: Set(secret_hash("existing-form")),
        owner: Set(user.into()),
        purpose: Set("workspace".into()),
        expires: Set(unix_time() + 86400),
    })
    .exec(db)
    .await
    .unwrap();
}
#[tokio::test]
async fn adopts_live_0_4_credentials_and_replays_migrations_without_changing_identities() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("identity.sqlite");
    let user = user_id("https://issuer.example", "member");
    let legacy = open_legacy(&path).await;
    populate_legacy(&legacy, &user).await;
    legacy.close().await.unwrap();
    let (first, second) = tokio::join!(Store::open(&path), Store::open(&path));
    let db = first.unwrap();
    let also = second.unwrap();
    let key = db.authenticate("legacy-key").await.unwrap().unwrap();
    assert_eq!(
        (key.credential_id.as_str(), key.workspace_id.as_str()),
        (KEY, DEFAULT)
    );
    let access = also.authenticate("legacy-access").await.unwrap().unwrap();
    assert_eq!(
        (
            access.credential_id.as_str(),
            access.workspace_id.as_str(),
            access.resource.as_deref()
        ),
        (GRANT, TEAM, Some(RESOURCE))
    );
    assert!(
        db.exchange(
            "legacy-refresh",
            "client",
            "https://mcp.example/mcp",
            None,
            RefreshRotation::Rotate,
        )
        .await
        .unwrap()
        .is_none()
    );
    let tokens = db
        .exchange(
            "legacy-code",
            "client",
            RESOURCE,
            Some((REDIRECT, VERIFIER)),
            RefreshRotation::Rotate,
        )
        .await
        .unwrap()
        .unwrap();
    assert!(
        also.authenticate(&tokens.access_token)
            .await
            .unwrap()
            .is_some()
    );
    let events = db.operator_audit_page(None).await.unwrap();
    assert_eq!(
        (
            events[0].id,
            events[0].owner.as_str(),
            events[0].workspace.as_deref()
        ),
        (1234, "Operator", Some("Team"))
    );
    // A rejected duplicate name must roll back form consumption.
    assert!(
        db.create_workspace(&user, "tEAm", "existing-form")
            .await
            .is_err()
    );
    db.create_workspace(&user, "New", "existing-form")
        .await
        .unwrap();
    assert!(
        also.create_workspace(&user, "Again", "existing-form")
            .await
            .is_err()
    );
    let (left, right) = tokio::join!(
        db.exchange(
            "legacy-refresh",
            "client",
            RESOURCE,
            None,
            RefreshRotation::Rotate,
        ),
        also.exchange(
            "legacy-refresh",
            "client",
            RESOURCE,
            None,
            RefreshRotation::Rotate,
        )
    );
    let mut issued = [left.unwrap(), right.unwrap()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    assert_eq!(issued.len(), 1);
    assert!(
        db.authenticate(&issued.pop().unwrap().access_token)
            .await
            .unwrap()
            .is_none()
    );
    let rows = db.credentials(&user, "key", None).await.unwrap();
    assert!(rows[0].is_seeded);
    let schema = mcp_migrations::connect(&path).await.unwrap();
    let history = schema
        .query_all_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT version FROM seaql_migrations ORDER BY version",
        ))
        .await
        .unwrap();
    let names = history
        .iter()
        .map(|r| r.try_get::<String>("", "version").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "m20261119_000001_identity_baseline",
            "m20261119_000002_identity_page_indexes",
            "m20261124_000003_credential_scopes"
        ]
    );
    assert_eq!(c::Entity::find().count(&schema).await.unwrap(), 2);
    assert!(
        t::Entity::find()
            .filter(t::Column::Digest.eq("legacy-key"))
            .one(&schema)
            .await
            .unwrap()
            .is_none()
    );
    let malformed = c::ActiveModel {
        id: Set("bad".into()),
        owner: Set("another-owner".into()),
        workspace: Set(TEAM.into()),
        kind: Set(CredentialKind::Key),
        label: Set("Foreign".into()),
        scopes: Set("memory".into()),
        created: Set(unix_time()),
        ..Default::default()
    };
    assert!(c::Entity::insert(malformed).exec(&schema).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fresh_databases_open_concurrently_in_wal() {
    let dir = tempdir().unwrap();
    let mut opens = tokio::task::JoinSet::new();
    for i in 0..16 {
        let path = dir.path().join(format!("fresh-{i}.sqlite"));
        opens.spawn(async move { mcp_migrations::connect(&path).await });
    }
    while let Some(opened) = opens.join_next().await {
        let db = opened.unwrap().unwrap();
        let mode = db
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "PRAGMA journal_mode",
            ))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(mode.try_get::<String>("", "journal_mode").unwrap(), "wal");
        let sync = db
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "PRAGMA synchronous",
            ))
            .await
            .unwrap()
            .unwrap();
        // 1 is NORMAL.
        assert_eq!(sync.try_get::<i32>("", "synchronous").unwrap(), 1);
    }
}
