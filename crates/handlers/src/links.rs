//! Upstream account links: started from a management page, polled by it, used once at issue.
use crate::{
    HandlerError, api,
    error::ensure,
    forms::Fields,
    manage::post_session,
    state::{App, Link, Session, room},
};
use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use mcp_grants::{Access, Choice, Offer, Scope, select};
use mcp_identity::{LinkedScope, opaque_id, unix_time};
use mcp_trace_context::{Operation, operation_result};
use mcp_wire::{LinkData, LinkOffer, LinkStarted};

/// Upstream approval pages expire sooner; this only bounds how long a finished link waits.
const TTL: i64 = 900;

pub async fn begin(
    State(app): State<App>,
    Path(backend): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let s = match post_session(&app, &headers).await {
        Ok(s) => s,
        Err(refusal) => return api::failure(refusal.status()),
    };
    let Some(linker) = app.0.cfg.linkers.get(&backend).cloned() else {
        return api::failure(StatusCode::NOT_FOUND);
    };
    let result = operation_result(Operation::LinkBegin, async {
        let f = Fields::form(&headers, &body)?;
        ensure(f.one("csrf")? == s.csrf, "Invalid CSRF")?;
        // A short tag tells this link's upstream credential apart from the others.
        let name = format!("MCP server {}", &opaque_id()?[..8]);
        let begun = linker.begin(&name).await?;
        let id = opaque_id()?;
        app.edit(|st| {
            room(st.links.len())?;
            let link = Link {
                owner: s.owner.clone(),
                backend: backend.clone(),
                name,
                state: begun.state,
                linked: None,
                offers: Vec::new(),
                expires: unix_time() + TTL,
            };
            st.links.insert(id.clone(), link);
            Ok(())
        })?;
        let started = LinkStarted {
            link_id: id,
            login_url: begun.login_url,
        };
        Ok::<_, HandlerError>(api::success(started, None))
    })
    .await;
    result.unwrap_or_else(|_| api::failure(StatusCode::BAD_GATEWAY))
}

fn offer(o: &Offer) -> LinkOffer {
    LinkOffer {
        label: o.label.clone(),
        owner: o.owner.clone(),
        kinds: o
            .kinds
            .iter()
            .map(|(k, a)| (k.clone(), a.word().into()))
            .collect(),
    }
}

fn view(app: &App, id: &str, owner: &str) -> Result<Option<LinkData>, HandlerError> {
    app.edit(|st| {
        Ok(st
            .links
            .get(id)
            .filter(|l| l.owner == owner)
            .map(|l| LinkData {
                backend: l.backend.clone(),
                credential_name: l.name.clone(),
                account: l.linked.as_ref().map(|k| k.account.clone()),
                offers: l.offers.iter().map(offer).collect(),
            }))
    })
}

/// Polls upstream until the user approves, then lists what the linked account can grant.
pub(crate) async fn status(app: &App, s: &Session, f: &Fields) -> Result<Response, StatusCode> {
    operation_result(Operation::LinkPoll, poll(app, s, f)).await
}

async fn poll(app: &App, s: &Session, f: &Fields) -> Result<Response, StatusCode> {
    let id = f.one("id").map_err(|_| StatusCode::BAD_REQUEST)?;
    let unavailable = |_| StatusCode::SERVICE_UNAVAILABLE;
    let pending = app
        .edit(|st| {
            Ok(st.links.get(id).filter(|l| l.owner == s.owner).map(|l| {
                let pending = (l.backend.clone(), l.state.clone(), l.name.clone());
                (pending, l.linked.is_some())
            }))
        })
        .map_err(unavailable)?
        .ok_or(StatusCode::NOT_FOUND)?;
    if let ((backend, state, credential_name), false) = pending {
        let linker = app
            .0
            .cfg
            .linkers
            .get(&backend)
            .cloned()
            .ok_or(StatusCode::NOT_FOUND)?;
        let found = match linker.poll(&state).await {
            Ok(None) => {
                return Ok(api::success(
                    LinkData {
                        backend,
                        credential_name,
                        account: None,
                        offers: Vec::new(),
                    },
                    None,
                ));
            }
            Ok(Some(linked)) => linker.offers(&linked).await.map(|offers| (linked, offers)),
            Err(e) => Err(e),
        };
        app.edit(|st| {
            match (found, st.links.get_mut(id)) {
                (Ok((linked, offers)), Some(link)) => {
                    link.linked = Some(linked);
                    link.offers = offers;
                }
                // A concurrent poll may already have finished this link.
                (Err(_), Some(link)) if link.linked.is_some() => {}
                _ => {
                    st.links.remove(id);
                }
            }
            Ok(())
        })
        .map_err(unavailable)?;
    }
    let data = view(app, id, &s.owner)
        .map_err(unavailable)?
        .ok_or(StatusCode::GONE)?;
    Ok(api::success(data, None))
}

fn choices(f: &Fields, backend: &str) -> Result<Vec<Choice>, HandlerError> {
    let mut out = Vec::new();
    for value in f.repeated(&format!("access.{backend}")) {
        let mut parts = value.splitn(3, '.');
        let (Some(index), Some(kind), Some(level)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err(HandlerError::Invalid("Invalid access choice"));
        };
        if let Some(access) = Access::choice(level)? {
            out.push(Choice {
                offer: index.parse()?,
                kind: kind.to_owned(),
                access,
            });
        }
    }
    Ok(out)
}

/// Links taken for a submit; `restore` returns them when the store write fails, so a retry
/// reuses the approved upstream credential instead of leaving it orphaned.
pub(crate) struct Taken(Vec<(String, Link)>);
impl Taken {
    pub(crate) fn restore(self, app: &App) {
        let _ = app.edit(|st| {
            st.links.extend(self.0);
            Ok(())
        });
    }
}

/// The resource scope of every linked backend among `scopes`; each needs its own approved link.
pub(crate) fn linked_scopes(
    app: &App,
    owner: &str,
    scopes: &[String],
    f: &Fields,
) -> Result<(Vec<LinkedScope>, Taken), HandlerError> {
    let mut wanted = Vec::new();
    for backend in app.0.cfg.linkers.keys().filter(|b| scopes.contains(b)) {
        wanted.push((
            backend,
            f.one(&format!("link.{backend}"))?,
            choices(f, backend)?,
        ));
    }
    // Every link is checked before any is taken, so a refused form leaves them all in place.
    app.edit(|st| {
        let mut out = Vec::new();
        for (backend, id, choices) in &wanted {
            let link = st
                .links
                .get(*id)
                .filter(|l| l.owner == owner && &l.backend == *backend)
                .ok_or(HandlerError::Invalid("Unknown link"))?;
            let linked = (link.linked.clone()).ok_or(HandlerError::Invalid("Link not approved"))?;
            let scope = Scope {
                account: linked.account.clone(),
                credential_name: Some(link.name.clone()),
                items: select(&link.offers, choices)?,
            };
            out.push(LinkedScope {
                backend: (*backend).clone(),
                scope,
                linked,
            });
        }
        let taken = (wanted.iter())
            .filter_map(|(_, id, _)| st.links.remove(*id).map(|l| (id.to_string(), l)))
            .collect();
        Ok((out, Taken(taken)))
    })
}
