use crate::{IdentityError, error::ensure};
use crate::{Principal, Store, unix_time};
use mcp_orm::audit as a;
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering::Relaxed};
#[derive(Clone, Copy)]
pub enum AuditOutcome {
    Allowed,
    Denied,
    Error,
}
impl AuditOutcome {
    fn word(self) -> &'static str {
        match self {
            Self::Allowed => "allowed",
            Self::Denied => "denied",
            Self::Error => "error",
        }
    }
}
pub struct AuditEntry {
    pub owner: String,
    pub id: i64,
    pub at: i64,
    pub operation: String,
    pub outcome: AuditOutcome,
    pub workspace: Option<String>,
    pub credential: Option<String>,
}

pub(crate) async fn record(
    db: &impl ConnectionTrait,
    owner: &str,
    workspace: Option<&str>,
    credential: Option<&str>,
    operation: &str,
    outcome: AuditOutcome,
) -> Result<(), IdentityError> {
    ensure(
        !operation.is_empty()
            && operation.len() <= 128
            && operation
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'.')),
        "Invalid audit operation",
    )?;
    let result = a::Entity::insert(a::ActiveModel {
        at: Set(unix_time()),
        owner: Set(owner.into()),
        workspace: Set(workspace.map(str::to_owned)),
        credential: Set(credential.map(str::to_owned)),
        operation: Set(operation.into()),
        outcome: Set(outcome.word().into()),
        ..Default::default()
    })
    .exec(db)
    .await?;
    if result.last_insert_id % 128 == 0 {
        a::Entity::delete_many()
            .filter(a::Column::Id.lte(result.last_insert_id - 50_000))
            .exec(db)
            .await?;
        crate::retention::prune_tokens(db, unix_time()).await?;
    }
    Ok(())
}
impl Store {
    pub async fn audit(
        &self,
        principal: &Principal,
        operation: &str,
        outcome: AuditOutcome,
    ) -> Result<(), IdentityError> {
        let tx = self.begin_write().await?;
        record(
            &tx,
            &principal.user_id,
            Some(&principal.workspace_id),
            Some(&principal.credential_id),
            operation,
            outcome,
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
    /// Writes at most one row a minute and logs how many requests it stands for.
    pub async fn audit_anonymous(
        &self,
        operation: &str,
        outcome: AuditOutcome,
    ) -> Result<(), IdentityError> {
        let Some(count) = self.2.take_due(unix_time()) else {
            return Ok(());
        };
        tracing::warn!(count, operation, "requests without a valid credential");
        let tx = self.begin_write().await?;
        record(&tx, "", None, None, operation, outcome).await?;
        tx.commit().await?;
        Ok(())
    }
    pub async fn audit_page(
        &self,
        owner: &str,
        before: Option<i64>,
    ) -> Result<Vec<AuditEntry>, IdentityError> {
        self.page(Some(owner), before).await
    }
    pub async fn operator_audit_page(
        &self,
        before: Option<i64>,
    ) -> Result<Vec<AuditEntry>, IdentityError> {
        self.page(None, before).await
    }
    async fn page(
        &self,
        owner: Option<&str>,
        before: Option<i64>,
    ) -> Result<Vec<AuditEntry>, IdentityError> {
        Ok(mcp_queries::audit_page(&self.0, owner, before)
            .await?
            .into_iter()
            .map(|row| AuditEntry {
                id: row.id,
                at: row.at,
                owner: row.owner_label.unwrap_or(row.owner),
                operation: row.operation,
                outcome: match row.outcome.as_str() {
                    "allowed" => AuditOutcome::Allowed,
                    "denied" => AuditOutcome::Denied,
                    _ => AuditOutcome::Error,
                },
                workspace: row.workspace_name,
                credential: row.credential_label,
            })
            .collect())
    }
}

/// Counts requests without a credential, so they cannot flush the audit log or hold the
/// writer one row at a time.
#[derive(Default)]
pub(crate) struct Denials {
    pending: AtomicU64,
    written: AtomicI64,
}
impl Denials {
    /// The requests counted since the last row, when a minute has passed since it.
    fn take_due(&self, now: i64) -> Option<u64> {
        self.pending.fetch_add(1, Relaxed);
        let last = self.written.load(Relaxed);
        let is_due = now - last >= 60
            && self
                .written
                .compare_exchange(last, now, Relaxed, Relaxed)
                .is_ok();
        is_due.then(|| self.pending.swap(0, Relaxed))
    }
}
