use super::{choices, response::success};
use crate::{
    forms::Fields,
    state::{App, Session},
};
use axum::{http::StatusCode, response::Response};
use mcp_identity::{Credential, CredentialCursor, unix_time};
use mcp_wire::{CredentialRow, FormToken, GrantRow, GrantsData, KeyRow, KeysData, ResourceLine};

const LIMIT: usize = 50;

fn resources(c: &Credential) -> Vec<ResourceLine> {
    let mut out = Vec::new();
    for (backend, scope) in &c.resources {
        out.extend(scope.items.iter().map(|item| {
            ResourceLine {
                backend: backend.clone(),
                account: scope.account.clone(),
                credential_name: scope.credential_name.clone(),
                label: item.label.clone(),
                access: (item.access.iter())
                    .map(|(kind, access)| (kind.clone(), access.word().into()))
                    .collect(),
            }
        }));
    }
    out
}

fn row(c: Credential) -> CredentialRow {
    CredentialRow {
        resources: resources(&c),
        id: c.id,
        label: c.label,
        owner: c.owner,
        workspace_name: c.workspace_name,
        scopes: c.scopes,
        created_at: Some(c.created_at),
        expires_at: c.expires_at,
        revoked_at: c.revoked_at,
    }
}

fn cursor(value: &str) -> Result<CredentialCursor, StatusCode> {
    let (ts, id) = value.split_once('.').ok_or(StatusCode::BAD_REQUEST)?;
    let created_at = ts.parse::<i64>().map_err(|_| StatusCode::BAD_REQUEST)?;
    if created_at < 0
        || id.len() != 32
        || !id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(CredentialCursor {
        created_at,
        id: id.to_owned(),
    })
}

pub(super) async fn list(
    app: &App,
    session: &Session,
    area: &str,
    query: &Fields,
) -> Result<Response, StatusCode> {
    let store = &app.0.store;
    let filter = query
        .optional("workspace_id")
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    if filter.is_some_and(|id| {
        id.len() != 32
            || !id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let after = query
        .optional("cursor")
        .map_err(|_| StatusCode::BAD_REQUEST)?
        .map(cursor)
        .transpose()?;
    let kind = if area == "keys" { "key" } else { "grant" };
    let mut rows = store
        .operator_credentials_page(kind, filter, after.as_ref(), LIMIT)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let more = rows.len() > LIMIT;
    rows.truncate(LIMIT);
    let next = rows
        .last()
        .filter(|_| more)
        .map(|c| format!("{}.{}", c.created_at, c.id));
    let now = unix_time();
    if area == "grants" {
        let grants = rows
            .into_iter()
            .map(|c| GrantRow {
                client_id: c.client_id.clone().unwrap_or_default(),
                credential: row(c),
            })
            .collect();
        return Ok(success(
            GrantsData {
                grants,
                csrf: session.csrf.clone(),
                now,
            },
            next,
        ));
    }
    let keys = rows
        .into_iter()
        .map(|c| KeyRow {
            is_seeded: c.is_seeded,
            credential: row(c),
        })
        .collect();
    let request_id = store
        .form_token(&session.owner, "key")
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let data = KeysData {
        keys,
        workspaces: choices(app, session).await?,
        scopes: app.0.cfg.scopes.iter().cloned().collect(),
        linked: app.0.cfg.linkers.keys().cloned().collect(),
        now,
        token: FormToken {
            csrf: session.csrf.clone(),
            request_id,
        },
    };
    Ok(success(data, next))
}
