use crate::identifiers::{label, token};
use crate::store::take_form;
use crate::workspaces::{ensure_default, visible};
use crate::{
    AuditOutcome, LinkedScope, Principal, Store, opaque_id, secret_hash, unix_time, validate_scopes,
};
use crate::{IdentityError, error::ensure};
use mcp_orm::{CredentialKind, TokenKind, credential as c, token as t};
use sea_orm::{ActiveModelTrait, ConnectionTrait, EntityTrait, IntoActiveModel, Set};
use std::collections::BTreeSet;

pub(crate) fn scopes_text(scopes: &[String]) -> Result<String, IdentityError> {
    Ok(validate_scopes(scopes)?
        .into_iter()
        .collect::<Vec<_>>()
        .join(" "))
}
pub(crate) fn split_scopes(text: String) -> BTreeSet<String> {
    text.split_whitespace().map(str::to_owned).collect()
}
struct NewKey<'a> {
    owner: &'a str,
    workspace: &'a str,
    name: &'a str,
    scopes: &'a str,
    expires: Option<i64>,
    digest: &'a str,
    seeded: bool,
}
async fn insert_key(
    db: &impl ConnectionTrait,
    key: NewKey<'_>,
    linked: (Option<&crate::Sealer>, Vec<LinkedScope>),
) -> Result<(), IdentityError> {
    let NewKey {
        owner,
        workspace,
        name,
        scopes,
        expires,
        digest,
        seeded,
    } = key;
    visible(db, owner, workspace).await?;
    let id = opaque_id()?;
    c::Entity::insert(c::ActiveModel {
        id: Set(id.clone()),
        owner: Set(owner.into()),
        workspace: Set(workspace.into()),
        kind: Set(CredentialKind::Key),
        label: Set(name.into()),
        seeded: Set(seeded),
        scopes: Set(scopes.into()),
        created: Set(unix_time()),
        expires: Set(expires),
        ..Default::default()
    })
    .exec(db)
    .await?;
    t::Entity::insert(t::ActiveModel {
        digest: Set(digest.into()),
        credential: Set(id.clone()),
        kind: Set(TokenKind::Key),
        expires: Set(expires),
        ..Default::default()
    })
    .exec(db)
    .await?;
    crate::scopes::insert(db, linked.0, &id, scopes, linked.1).await?;
    crate::audit::record(
        db,
        owner,
        Some(workspace),
        Some(&id),
        "key/create",
        AuditOutcome::Allowed,
    )
    .await
}

pub struct SeedCredential {
    owner: String,
    name: String,
    digest: String,
    scopes: String,
}
impl SeedCredential {
    pub fn new(
        owner: &str,
        name: &str,
        key: &str,
        scopes: &[String],
    ) -> Result<Self, IdentityError> {
        ensure(
            !key.is_empty() && key.len() <= 4096 && !key.chars().any(char::is_control),
            "Invalid seed key",
        )?;
        Ok(Self {
            owner: owner.into(),
            name: label(name)?.into(),
            digest: secret_hash(key),
            scopes: scopes_text(scopes)?,
        })
    }
    async fn apply(self, db: &impl ConnectionTrait) -> Result<(), IdentityError> {
        let Self {
            owner,
            name,
            digest,
            scopes,
        } = self;
        let workspace = ensure_default(db, &owner).await?;
        if let Some(c) = mcp_queries::seed_credential(db, &digest).await? {
            ensure(
                c.owner == owner
                    && c.workspace == workspace
                    && c.seeded
                    && c.kind == CredentialKind::Key,
                "Conflicting seed identity",
            )?;
            // A revocation is final: a configured seed never restores its key, and a new secret
            // issues a new key.
            if c.revoked.is_some() {
                tracing::warn!(credential = %c.id, "configured seed names a revoked key");
                return Ok(());
            }
            if c.label != name || c.scopes != scopes {
                let id = c.id.clone();
                let mut changes = c.into_active_model();
                changes.label = Set(name);
                changes.scopes = Set(scopes);
                changes.update(db).await?;
                crate::audit::record(
                    db,
                    &owner,
                    Some(&workspace),
                    Some(&id),
                    "key/seed",
                    AuditOutcome::Allowed,
                )
                .await?;
            }
            return Ok(());
        }
        let key = NewKey {
            owner: &owner,
            workspace: &workspace,
            name: &name,
            scopes: &scopes,
            expires: None,
            digest: &digest,
            seeded: true,
        };
        insert_key(db, key, (None, Vec::new())).await
    }
}
impl Store {
    /// Active startup seeds can restore their explicit grant on the next process launch.
    pub async fn seed(
        &self,
        owner: &str,
        key: &str,
        scopes: &[String],
    ) -> Result<(), IdentityError> {
        self.seed_named(owner, "Imported key", key, scopes).await
    }
    pub async fn seed_named(
        &self,
        owner: &str,
        name: &str,
        key: &str,
        scopes: &[String],
    ) -> Result<(), IdentityError> {
        self.seed_many(vec![SeedCredential::new(owner, name, key, scopes)?])
            .await
    }
    pub async fn seed_many(&self, seeds: Vec<SeedCredential>) -> Result<(), IdentityError> {
        if seeds.is_empty() {
            return Ok(());
        }
        let tx = self.begin_write().await?;
        let mut seen = BTreeSet::new();
        for seed in seeds {
            ensure(seen.insert(seed.digest.clone()), "Duplicate seed")?;
            seed.apply(&tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }
    /// `linked` carries the resource scopes of linked backends among `scopes`.
    #[allow(clippy::too_many_arguments)]
    pub async fn issue_key(
        &self,
        owner: &str,
        workspace: &str,
        name: &str,
        scopes: &[String],
        expires: Option<i64>,
        request: &str,
        linked: Vec<LinkedScope>,
    ) -> Result<String, IdentityError> {
        let name = label(name)?;
        let scopes = scopes_text(scopes)?;
        ensure(expires.is_none_or(|d| d > unix_time()), "Invalid expiry")?;
        let tx = self.begin_write().await?;
        take_form(&tx, owner, "key", request).await?;
        let (raw, digest) = token("mcpk_")?;
        let key = NewKey {
            owner,
            workspace,
            name,
            scopes: &scopes,
            expires,
            digest: &digest,
            seeded: false,
        };
        insert_key(&tx, key, (self.sealer(), linked)).await?;
        tx.commit().await?;
        Ok(raw)
    }
    pub async fn authenticate(&self, raw: &str) -> Result<Option<Principal>, IdentityError> {
        if raw.is_empty() || raw.len() > 4096 {
            return Ok(None);
        }
        let Some((token, credential)) =
            mcp_queries::active_credential(&self.0, &secret_hash(raw), unix_time()).await?
        else {
            return Ok(None);
        };
        if token.consumed.is_some()
            || !matches!(
                (token.kind, credential.kind),
                (TokenKind::Key, CredentialKind::Key) | (TokenKind::Access, CredentialKind::Grant)
            )
        {
            return Ok(None);
        }
        let grants = crate::scopes::grants(&self.0, self.sealer(), &credential.id).await?;
        Ok(Some(Principal {
            grants,
            is_api_key: token.kind == TokenKind::Key,
            resource: credential.resource,
            user_id: credential.owner,
            workspace_id: credential.workspace,
            credential_id: credential.id,
            scopes: split_scopes(credential.scopes),
        }))
    }
}
