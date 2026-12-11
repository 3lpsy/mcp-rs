use crate::IdentityError;
use mcp_orm::{TokenKind, credential as c, token as t};
use sea_orm::{
    ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter,
    sea_query::{Condition, Query},
};

/// A consumed refresh token presented again ends its grant; past this age it is deleted and a
/// replay is refused as unknown instead.
const REPLAY_WINDOW: i64 = 30 * 86_400;

/// Deletes grant tokens that can never authenticate again. Key digests stay, so a configured
/// seed still finds its revoked key.
pub(crate) async fn prune_tokens(db: &impl ConnectionTrait, now: i64) -> Result<(), IdentityError> {
    let ended = Query::select()
        .column(c::Column::Id)
        .from(c::Entity)
        .cond_where(
            Condition::any()
                .add(c::Column::Revoked.is_not_null())
                .add(c::Column::Expires.lte(now)),
        )
        .to_owned();
    t::Entity::delete_many()
        .filter(t::Column::Kind.is_in([TokenKind::Code, TokenKind::Access, TokenKind::Refresh]))
        .filter(
            Condition::any()
                .add(t::Column::Expires.lte(now))
                .add(t::Column::Consumed.lte(now - REPLAY_WINDOW))
                .add(t::Column::Credential.in_subquery(ended)),
        )
        .exec(db)
        .await?;
    Ok(())
}
