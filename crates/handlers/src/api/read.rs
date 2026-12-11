use super::{
    credentials,
    response::{failure, success},
};
use crate::{
    browser::session,
    forms::Fields,
    protocol::binding,
    state::{App, Session},
};
use axum::{
    extract::{Path, RawQuery, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use mcp_identity::{AuditOutcome, Workspace};
use mcp_wire::{
    AuditRow, ConsentData, FormToken, LogsData, WorkspaceChoice, WorkspaceRow, WorkspacesData,
};

fn choice(ws: Workspace) -> WorkspaceChoice {
    WorkspaceChoice {
        id: ws.id,
        name: ws.name,
        is_default: ws.is_default,
    }
}

pub(crate) async fn choices(app: &App, s: &Session) -> Result<Vec<WorkspaceChoice>, StatusCode> {
    Ok(app
        .0
        .store
        .workspaces(&s.owner)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .into_iter()
        .map(choice)
        .collect())
}

pub async fn read(
    State(app): State<App>,
    Path(area): Path<String>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    let result = async {
        let s = session(&app, &headers)
            .await
            .map_err(|refusal| refusal.status())?
            .ok_or(StatusCode::UNAUTHORIZED)?;
        let f = Fields::parse(query.as_deref().unwrap_or("").as_bytes())
            .map_err(|_| StatusCode::BAD_REQUEST)?;
        let store = &app.0.store;
        match area.as_str() {
            "keys" | "grants" => credentials::list(&app, &s, &area, &f).await,
            "workspaces" => {
                let rows = store
                    .workspaces(&s.owner)
                    .await
                    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
                let workspaces = rows
                    .into_iter()
                    .map(|w| WorkspaceRow {
                        active_keys: w.active_keys,
                        active_grants: w.active_grants,
                        owner: s.subject.clone(),
                        choice: choice(w),
                    })
                    .collect();
                let request_id = store
                    .form_token(&s.owner, "workspace")
                    .await
                    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
                Ok(success(
                    WorkspacesData {
                        workspaces,
                        token: FormToken {
                            csrf: s.csrf,
                            request_id,
                        },
                    },
                    None,
                ))
            }
            "logs" => {
                let after = f.optional("cursor").map_err(|_| StatusCode::BAD_REQUEST)?;
                let before = f.optional("before").map_err(|_| StatusCode::BAD_REQUEST)?;
                if after.is_some() && before.is_some() {
                    return Err(StatusCode::BAD_REQUEST);
                }
                let cursor = after
                    .or(before)
                    .map(str::parse::<i64>)
                    .transpose()
                    .map_err(|_| StatusCode::BAD_REQUEST)?;
                if cursor.is_some_and(|i| i <= 0) {
                    return Err(StatusCode::BAD_REQUEST);
                }
                let mut records = store
                    .operator_audit_page(cursor)
                    .await
                    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
                let more = records.len() > 50;
                records.truncate(50);
                let next = records.last().filter(|_| more).map(|r| r.id.to_string());
                let rows = records
                    .into_iter()
                    .map(|a| AuditRow {
                        owner: (!a.owner.is_empty()).then_some(a.owner),
                        at: a.at,
                        operation: a.operation,
                        workspace: a.workspace,
                        credential: a.credential,
                        outcome: match a.outcome {
                            AuditOutcome::Allowed => mcp_wire::AuditOutcome::Allowed,
                            AuditOutcome::Denied => mcp_wire::AuditOutcome::Denied,
                            AuditOutcome::Error => mcp_wire::AuditOutcome::Error,
                        },
                    })
                    .collect();
                Ok(success(LogsData { rows }, next))
            }
            "consent" => {
                let request_id = f.one("request_id").map_err(|_| StatusCode::BAD_REQUEST)?;
                let p = binding(&app, &headers, false, request_id)
                    .map_err(|_| StatusCode::BAD_REQUEST)?;
                let client_name = app.0.cfg.clients.get(&p.client).map(|c| c.name.clone());
                let linked = (p.scopes.iter())
                    .filter(|s| app.0.cfg.linkers.contains_key(*s))
                    .cloned()
                    .collect();
                Ok(success(
                    ConsentData {
                        client_name,
                        client_id: p.client,
                        scopes: p.scopes,
                        linked,
                        workspaces: choices(&app, &s).await?,
                        token: FormToken {
                            csrf: s.csrf,
                            request_id: request_id.to_owned(),
                        },
                    },
                    None,
                ))
            }
            "rum" => Ok(success(monitoring(&app, &s), None)),
            "link" => crate::links::status(&app, &s, &f).await,
            _ => Err(StatusCode::NOT_FOUND),
        }
    }
    .await;
    result.unwrap_or_else(failure)
}

/// The browser monitoring settings, naming the signed-in operator only when monitoring is on.
fn monitoring(app: &App, s: &Session) -> mcp_wire::RumConfigData {
    let mut rum = app.0.rum.clone();
    if rum.enabled {
        rum.user_id = Some(s.owner.clone());
    }
    rum
}
