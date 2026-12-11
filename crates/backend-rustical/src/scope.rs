//! Authorization from the credential's resource scope; tool arguments only name what to look up.
use crate::dav::{Account, CalendarRef};
use mcp_backend_shared::{TenantCtx, errors::tool_invalid};
use mcp_grants::{Access, Grant};
use rmcp::{ErrorData, RoleServer, service::RequestContext};

/// The kinds a grant separates; `as_str` is the key in the stored scope.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Events,
    Tasks,
}
pub(crate) const EVENTS: Kind = Kind::Events;
pub(crate) const TASKS: Kind = Kind::Tasks;

impl Kind {
    pub const ALL: [Self; 2] = [Self::Events, Self::Tasks];
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Events => "events",
            Self::Tasks => "tasks",
        }
    }
    pub fn component(self) -> &'static str {
        match self {
            Self::Events => "VEVENT",
            Self::Tasks => "VTODO",
        }
    }
    pub fn noun(self) -> &'static str {
        match self {
            Self::Events => "event",
            Self::Tasks => "task",
        }
    }
}
impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

pub(crate) fn grant(ctx: &RequestContext<RoleServer>) -> Result<Grant, ErrorData> {
    ctx.extensions
        .get::<http::request::Parts>()
        .and_then(|parts| parts.extensions.get::<TenantCtx>())
        .and_then(|tenant| tenant.grant("rustical"))
        .cloned()
        .ok_or_else(|| {
            tool_invalid(
                "this credential has no Rustical calendars; authorize it again and choose calendars",
            )
        })
}

pub(crate) fn account(grant: &Grant) -> Account<'_> {
    Account {
        name: &grant.scope.account,
        secret: grant.secret(),
    }
}

fn not_found(id: &str) -> ErrorData {
    tool_invalid(format!("not found: calendar {id}"))
}

/// A calendar outside the grant reads exactly like one that does not exist.
pub(crate) fn calendar(
    grant: &Grant,
    id: &str,
    kind: Kind,
    needed: Access,
) -> Result<CalendarRef, ErrorData> {
    let item = grant
        .scope
        .items
        .iter()
        .find(|i| i.id == id)
        .ok_or_else(|| not_found(id))?;
    match item.access.get(kind.as_str()) {
        None => Err(tool_invalid(format!(
            "{kind} are not granted for calendar {id}"
        ))),
        Some(have) if *have < needed => Err(tool_invalid(format!(
            "write access to {kind} is not granted for calendar {id}"
        ))),
        Some(_) => CalendarRef::parse(id).ok_or_else(|| not_found(id)),
    }
}

/// Every granted calendar readable for `kind`, or the named ones after the same checks.
pub(crate) fn readable(
    grant: &Grant,
    ids: Option<&[String]>,
    kind: Kind,
) -> Result<Vec<CalendarRef>, ErrorData> {
    match ids {
        Some(ids) if !ids.is_empty() => {
            if ids.len() > mcp_grants::MAX_OFFERS {
                return Err(tool_invalid("too many calendar_ids"));
            }
            // A repeated id would read the same calendar again.
            (ids.iter().collect::<std::collections::BTreeSet<_>>())
                .into_iter()
                .map(|id| calendar(grant, id, kind, Access::Read))
                .collect()
        }
        _ => Ok(grant
            .scope
            .items
            .iter()
            .filter(|i| i.access.contains_key(kind.as_str()))
            .filter_map(|i| CalendarRef::parse(&i.id))
            .collect()),
    }
}
