use crate::sealer::{Sealer, binding};
use crate::{IdentityError, error::ensure};
use mcp_grants::{Grant, Linked, Scope};
use mcp_orm::{credential as c, credential_scope as s, token as t};
use sea_orm::{
    ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set,
    sea_query::{Condition, Query},
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Mutex;

/// A backend resource scope chosen at consent, with the linked account it acts as.
pub struct LinkedScope {
    pub backend: String,
    pub scope: Scope,
    pub linked: Linked,
}

pub(crate) async fn insert(
    db: &impl ConnectionTrait,
    sealer: Option<&Sealer>,
    credential: &str,
    scopes: &str,
    linked: Vec<LinkedScope>,
) -> Result<(), IdentityError> {
    // Runs before this credential's rows exist, so its own scope is never pruned.
    prune(db, crate::unix_time()).await?;
    if linked.is_empty() {
        return Ok(());
    }
    let sealer = sealer.ok_or(IdentityError::Invalid("Linked backends need a link key"))?;
    for item in linked {
        ensure(
            scopes.split_whitespace().any(|s| s == item.backend)
                && item.scope.account == item.linked.account,
            "Resource scope without its backend",
        )?;
        item.scope.ensure_valid()?;
        let document = serde_json::to_string(&item.scope)?;
        let bound = binding(credential, &item.backend, &document);
        s::Entity::insert(s::ActiveModel {
            credential: Set(credential.into()),
            backend: Set(item.backend.clone()),
            secret: Set(sealer.seal(&bound, item.linked.secret())?),
            document: Set(document),
        })
        .exec(db)
        .await?;
    }
    Ok(())
}

/// A row that fails to parse or open grants nothing, so that backend stays denied.
pub(crate) async fn grants(
    db: &impl ConnectionTrait,
    sealer: Option<&Sealer>,
    credential: &str,
) -> Result<BTreeMap<String, Grant>, IdentityError> {
    let rows = s::Entity::find()
        .filter(s::Column::Credential.eq(credential))
        .all(db)
        .await?;
    let Some(sealer) = sealer else {
        return Ok(BTreeMap::new());
    };
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let bound = binding(credential, &row.backend, &row.document);
            let opened = serde_json::from_str::<Scope>(&row.document)
                .ok()
                .zip(sealer.open(&bound, &row.secret).ok())
                .and_then(|(scope, secret)| Grant::new(scope, secret).ok());
            if opened.is_none() {
                warn_once(credential, &row.backend);
            }
            Some((row.backend, opened?))
        })
        .collect())
}

/// Credentials already reported, so a link key change logs each one once rather than per request.
static WARNED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn warn_once(credential: &str, backend: &str) {
    let Ok(mut seen) = WARNED.lock() else {
        return;
    };
    if seen.len() < 4096 && seen.insert(credential.to_owned()) {
        tracing::warn!(
            credential,
            backend,
            "a linked scope does not open; if the link key changed, the client must authorize again"
        );
    }
}

/// Resource scopes for display; secrets are never read here.
pub(crate) async fn summaries(
    db: &impl ConnectionTrait,
    credentials: Vec<String>,
) -> Result<HashMap<String, Vec<(String, Scope)>>, IdentityError> {
    let mut out = HashMap::<String, Vec<(String, Scope)>>::new();
    if credentials.is_empty() {
        return Ok(out);
    }
    for row in s::Entity::find()
        .filter(s::Column::Credential.is_in(credentials))
        .all(db)
        .await?
    {
        if let Ok(scope) = serde_json::from_str::<Scope>(&row.document) {
            out.entry(row.credential)
                .or_default()
                .push((row.backend, scope));
        }
    }
    Ok(out)
}

/// Drops the sealed tokens of credentials that can never act again: revoked, expired, or left
/// with no live token, such as a grant whose authorization code was never exchanged.
pub(crate) async fn prune(db: &impl ConnectionTrait, now: i64) -> Result<(), IdentityError> {
    let live = Query::select()
        .column(t::Column::Credential)
        .from(t::Entity)
        .cond_where(
            Condition::all().add(t::Column::Consumed.is_null()).add(
                Condition::any()
                    .add(t::Column::Expires.is_null())
                    .add(t::Column::Expires.gt(now)),
            ),
        )
        .to_owned();
    let dead = Query::select()
        .column(c::Column::Id)
        .from(c::Entity)
        .cond_where(
            Condition::any()
                .add(c::Column::Revoked.is_not_null())
                .add(c::Column::Expires.lte(now))
                .add(c::Column::Id.not_in_subquery(live)),
        )
        .to_owned();
    s::Entity::delete_many()
        .filter(s::Column::Credential.in_subquery(dead))
        .exec(db)
        .await?;
    Ok(())
}

/// Revocation discards the sealed upstream credential with the grant.
pub(crate) async fn forget(
    db: &impl ConnectionTrait,
    credential: &str,
) -> Result<(), IdentityError> {
    s::Entity::delete_many()
        .filter(s::Column::Credential.eq(credential))
        .exec(db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{grants, prune};
    use crate::{CodeRequest, LinkedScope, Sealer, Store, unix_time, user_id};
    use mcp_grants::{Access, Item, Linked, Scope};

    fn linked() -> LinkedScope {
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

    async fn is_sealed(db: &Store, credential: &str) -> bool {
        !grants(&db.0, db.sealer(), credential)
            .await
            .unwrap()
            .is_empty()
    }

    #[tokio::test]
    async fn prune_drops_tokens_of_expired_keys_and_unexchanged_codes_only() {
        let dir = tempfile::tempdir().unwrap();
        let db = Store::open(&dir.path().join("prune"))
            .await
            .unwrap()
            .with_sealer(Sealer::new(&"s".repeat(40)).unwrap());
        let owner = user_id("https://identity.example", "subject");
        let ws = db.workspaces(&owner).await.unwrap().pop().unwrap().id;
        let scopes = vec!["rustical".to_owned()];
        let now = unix_time();
        let mut keys = Vec::new();
        for expires in [None, Some(now + 60)] {
            let form = db.form_token(&owner, "key").await.unwrap();
            let raw = db
                .issue_key(
                    &owner,
                    &ws,
                    "Calendar",
                    &scopes,
                    expires,
                    &form,
                    vec![linked()],
                )
                .await
                .unwrap();
            keys.push(db.authenticate(&raw).await.unwrap().unwrap().credential_id);
        }
        let code = CodeRequest {
            owner: owner.clone(),
            workspace: ws,
            scopes,
            client: "client".into(),
            label: "Client".into(),
            resource: "https://mcp.example/mcp".into(),
            redirect: "https://client.example/callback".into(),
            challenge: "c".repeat(43),
            expires_at: None,
            offline: false,
            linked: vec![linked()],
        };
        db.authorize(code).await.unwrap();
        let grant = db.credentials(&owner, "grant", None).await.unwrap()[0]
            .id
            .clone();
        for id in [&keys[0], &keys[1], &grant] {
            assert!(is_sealed(&db, id).await);
        }
        // Past the key's expiry and the code's lifetime.
        prune(&db.0, now + 301).await.unwrap();
        assert!(is_sealed(&db, &keys[0]).await);
        assert!(!is_sealed(&db, &keys[1]).await);
        assert!(!is_sealed(&db, &grant).await);
    }
}
