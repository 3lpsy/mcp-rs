use super::tokens::{CodeRequest, RefreshRotation, Tokens, is_valid_verifier, issue};
use crate::credentials::scopes_text;
use crate::identifiers::token;
use crate::workspaces::visible;
use crate::{AuditOutcome, Store, opaque_id, secret_hash, unix_time};
use crate::{IdentityError, error::ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use mcp_orm::{CredentialKind, TokenKind, credential as c, token as t};
use sea_orm::{ActiveModelTrait, EntityTrait, IntoActiveModel, Set};
use sha2::{Digest, Sha256};

impl Store {
    pub async fn authorize(&self, req: CodeRequest) -> Result<String, IdentityError> {
        let scopes = scopes_text(&req.scopes)?;
        ensure(
            req.expires_at.is_none_or(|e| e > unix_time()),
            "Invalid expiry",
        )?;
        let tx = self.begin_write().await?;
        visible(&tx, &req.owner, &req.workspace).await?;
        let id = opaque_id()?;
        let now = unix_time();
        c::Entity::insert(c::ActiveModel {
            id: Set(id.clone()),
            owner: Set(req.owner.clone()),
            workspace: Set(req.workspace.clone()),
            kind: Set(CredentialKind::Grant),
            label: Set(req.label),
            scopes: Set(scopes.clone()),
            client: Set(Some(req.client)),
            resource: Set(Some(req.resource)),
            created: Set(now),
            expires: Set(req.expires_at),
            offline: Set(req.offline),
            ..Default::default()
        })
        .exec(&tx)
        .await?;
        crate::scopes::insert(&tx, self.sealer(), &id, &scopes, req.linked).await?;
        let (raw, digest) = token("mcpc_")?;
        t::Entity::insert(t::ActiveModel {
            digest: Set(digest),
            credential: Set(id.clone()),
            kind: Set(TokenKind::Code),
            expires: Set(Some(now + 300)),
            redirect: Set(Some(req.redirect)),
            challenge: Set(Some(req.challenge)),
            ..Default::default()
        })
        .exec(&tx)
        .await?;
        crate::audit::record(
            &tx,
            &req.owner,
            Some(&req.workspace),
            Some(&id),
            "grant/authorize",
            AuditOutcome::Allowed,
        )
        .await?;
        tx.commit().await?;
        Ok(raw)
    }
    pub async fn exchange(
        &self,
        raw: &str,
        client: &str,
        resource: &str,
        proof: Option<(&str, &str)>,
        rotation: RefreshRotation,
    ) -> Result<Option<Tokens>, IdentityError> {
        self.exchange_for_resource(raw, client, Some(resource), proof, rotation)
            .await
    }
    pub async fn exchange_for_resource(
        &self,
        raw: &str,
        client: &str,
        resource: Option<&str>,
        proof: Option<(&str, &str)>,
        rotation: RefreshRotation,
    ) -> Result<Option<Tokens>, IdentityError> {
        if raw.is_empty() || raw.len() > 512 {
            return Ok(None);
        }
        let tx = self.begin_write().await?;
        let now = unix_time();
        let Some((token, grant)) =
            mcp_queries::active_credential(&tx, &secret_hash(raw), now).await?
        else {
            return Ok(None);
        };
        let expected = if proof.is_some() {
            TokenKind::Code
        } else {
            TokenKind::Refresh
        };
        if token.kind != expected
            || grant.kind != CredentialKind::Grant
            || grant.client.as_deref() != Some(client)
            || resource.is_some_and(|id| grant.resource.as_deref() != Some(id))
        {
            return Ok(None);
        }
        if let Some((redirect, verifier)) = proof {
            let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
            if !is_valid_verifier(verifier)
                || token.redirect.as_deref() != Some(redirect)
                || token.challenge.as_deref() != Some(&challenge)
            {
                return Ok(None);
            }
        }
        if token.consumed.is_some() {
            // A consumed code or refresh token presented again means one was copied: end the grant.
            let (id, owner, workspace) = (
                grant.id.clone(),
                grant.owner.clone(),
                grant.workspace.clone(),
            );
            tracing::warn!(grant = %id, "replayed grant token; grant revoked");
            let mut replayed = grant.into_active_model();
            replayed.revoked = Set(Some(now));
            replayed.update(&tx).await?;
            crate::scopes::forget(&tx, &id).await?;
            let op = "grant/replay";
            crate::audit::record(
                &tx,
                &owner,
                Some(&workspace),
                Some(&id),
                op,
                AuditOutcome::Denied,
            )
            .await?;
            tx.commit().await?;
            return Ok(None);
        }
        let reuse_refresh = expected == TokenKind::Refresh && rotation == RefreshRotation::Reuse;
        let reused_refresh = if reuse_refresh {
            Some(raw)
        } else {
            let mut claimed = token.into_active_model();
            claimed.consumed = Set(Some(now));
            claimed.update(&tx).await?;
            None
        };
        let tokens = issue(&tx, &grant, now, reused_refresh).await?;
        tx.commit().await?;
        Ok(Some(tokens))
    }
}
