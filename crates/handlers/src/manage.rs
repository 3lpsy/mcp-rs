use crate::api;
use crate::{
    HandlerError,
    browser::{authenticated, session},
    denial::{Denial, Refusal},
    error::ensure,
    forms::{Fields, duration},
    http::{html, problem, redirect, same_origin},
    state::{App, Session},
};
use axum::response::IntoResponse;
use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use mcp_trace_context::{Operation, operation_result};

/// The session behind a form post: this site's own page sent it and the operator role still holds.
pub(crate) async fn post_session(app: &App, headers: &HeaderMap) -> Result<Session, Refusal> {
    if same_origin(headers, &app.0.cfg.origin).is_err() {
        // Request headers are untrusted: log a bounded copy, which holds no credential.
        let sent = |name: &str| {
            let value = headers.get(name).and_then(|v| v.to_str().ok());
            value.map(|v| v.chars().take(128).collect::<String>())
        };
        tracing::warn!(
            cause = Denial::Submission.cause(),
            origin = ?sent("origin"),
            sec_fetch_site = ?sent("sec-fetch-site"),
            "browser request refused"
        );
        return Err(Refusal::Denied(Denial::Submission));
    }
    match session(app, headers).await? {
        Some(session) => Ok(session),
        None => Err(Denial::NoSession.refused()),
    }
}
pub async fn page(
    State(app): State<App>,
    Path(area): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !matches!(area.as_str(), "keys" | "grants" | "workspaces" | "logs") {
        return problem(StatusCode::NOT_FOUND);
    }
    match authenticated(&app, &headers, &format!("/manage/{area}")).await {
        Ok(_) => shell(None),
        Err(response) => *response,
    }
}

pub(crate) fn shell(callback: Option<&str>) -> Response {
    let Ok(bytes) = mcp_web_assets::shell() else {
        return problem(StatusCode::SERVICE_UNAVAILABLE);
    };
    let Ok(body) = std::str::from_utf8(&bytes) else {
        return problem(StatusCode::SERVICE_UNAVAILABLE);
    };
    match callback {
        Some(uri) => crate::http::consent_html(body.to_owned(), uri),
        None => html(body.to_owned()),
    }
}

pub async fn asset(request: HeaderMap, Path(path): Path<String>) -> Response {
    if path == "clear-reveal.js" {
        return ([("content-type","text/javascript"),("x-content-type-options","nosniff")],
            "addEventListener('pagehide',()=>document.getElementById('issued-key')?.replaceChildren());").into_response();
    }
    let Some(asset) = mcp_web_assets::get(&path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Browsers revalidate on each page load and get 304 until a release changes the file.
    let headers = [
        ("content-type", asset.mime),
        ("x-content-type-options", "nosniff"),
        ("cache-control", "no-cache"),
        ("etag", asset.etag),
    ];
    if is_fresh(&request, asset.etag) {
        (StatusCode::NOT_MODIFIED, headers).into_response()
    } else {
        (headers, asset.bytes).into_response()
    }
}

/// Whether the browser already holds the file `etag` names.
fn is_fresh(request: &HeaderMap, etag: &str) -> bool {
    (request.get_all(axum::http::header::IF_NONE_MATCH).iter())
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|tag| tag.trim() == etag)
}

fn completed(json: bool, target: &str) -> Response {
    if json {
        api::success((), None)
    } else {
        redirect(target)
    }
}
fn rejected(json: bool, refusal: Refusal) -> Response {
    if json {
        api::failure(refusal.status())
    } else {
        refusal.page()
    }
}

pub async fn create(
    State(app): State<App>,
    Path(area): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let json = api::is_json_accepted(&headers);
    let s = match post_session(&app, &headers).await {
        Ok(s) => s,
        Err(refusal) => return rejected(json, refusal),
    };
    let operation = match area.as_str() {
        "keys" => Operation::ManageKeyCreate,
        "workspaces" => Operation::ManageWorkspaceCreate,
        _ => return rejected(json, StatusCode::CONFLICT.into()),
    };
    let result = operation_result(operation, async {
        let f = Fields::form(&headers, &body)?;
        ensure(f.one("csrf")? == s.csrf, "Invalid CSRF")?;
        let req = f.one("request_id")?;
        match operation {
            Operation::ManageKeyCreate => {
                let name = f.one("label")?;
                let scopes = f.repeated("scope");
                ensure(scopes.iter().all(|s| app.0.cfg.scopes.contains(s)), "Disabled backend")?;
                let (linked, taken) = crate::links::linked_scopes(&app, &s.owner, scopes, &f)?;
                let issued = async {
                    let (workspace, expires) = (f.one("workspace_id")?, duration(f.one("duration")?)?);
                    let key = (app.0.store)
                        .issue_key(&s.owner, workspace, name, scopes, expires, req, linked)
                        .await?;
                    Ok::<_, HandlerError>(key)
                }
                .await;
                if issued.is_err() {
                    taken.restore(&app);
                }
                let key = issued?;
                if json {
                    Ok(api::success(mcp_wire::IssuedKey { label:name.to_owned(), key },None))
                } else {
                    // The store issues URL-safe random keys; escape before emitting any value into HTML.
                    let escaped=key.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;");
                    Ok(html(format!(r#"<!doctype html><html lang="en"><meta charset="utf-8"><title>API key created</title><h1>API key created</h1><p>Copy this key now. It is shown once.</p><pre id="issued-key">{escaped}</pre><a href="/manage/keys">Return to keys</a><script src="/manage/assets/clear-reveal.js"></script></html>"#)))
                }
            }
            Operation::ManageWorkspaceCreate => {
                app.0
                    .store
                    .create_workspace(&s.owner, f.one("name")?, req)
                    .await?;
                Ok(completed(json,"/manage/workspaces"))
            }
            _ => Err(HandlerError::Invalid("Unknown form")),
        }
    }
)
    .await;
    result.unwrap_or_else(|_| rejected(json, StatusCode::CONFLICT.into()))
}
pub async fn edit(
    State(app): State<App>,
    Path((area, id, act)): Path<(String, String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let json = api::is_json_accepted(&headers);
    let s = match post_session(&app, &headers).await {
        Ok(s) => s,
        Err(refusal) => return rejected(json, refusal),
    };
    let operation = match (area.as_str(), act.as_str()) {
        ("keys", "revoke") => Operation::ManageKeyRevoke,
        ("grants", "revoke") => Operation::ManageGrantRevoke,
        ("workspaces", "rename") => Operation::ManageWorkspaceRename,
        ("workspaces", "archive") => Operation::ManageWorkspaceArchive,
        _ => return rejected(json, StatusCode::CONFLICT.into()),
    };
    let result = operation_result(operation, async {
        let f = Fields::form(&headers, &body)?;
        ensure(f.one("csrf")? == s.csrf, "Invalid CSRF")?;
        match operation {
            Operation::ManageKeyRevoke => app.0.store.operator_revoke(&s.owner, &id, "key").await?,
            Operation::ManageGrantRevoke => {
                app.0.store.operator_revoke(&s.owner, &id, "grant").await?
            }
            Operation::ManageWorkspaceRename => {
                app.0
                    .store
                    .rename_workspace(&s.owner, &id, f.one("name")?)
                    .await?
            }
            Operation::ManageWorkspaceArchive => {
                app.0.store.archive_workspace(&s.owner, &id).await?
            }
            _ => return Err(HandlerError::Invalid("Unknown operation")),
        }
        Ok::<_, HandlerError>(completed(json, &format!("/manage/{area}")))
    })
    .await;
    result.unwrap_or_else(|_| rejected(json, StatusCode::CONFLICT.into()))
}

#[cfg(test)]
mod tests {
    use super::is_fresh;
    use axum::http::HeaderMap;

    #[test]
    fn a_matching_validator_anywhere_in_the_list_is_fresh() {
        let mut request = HeaderMap::new();
        assert!(!is_fresh(&request, "\"a\""));
        request.insert("if-none-match", "\"b\", \"a\"".parse().unwrap());
        assert!(is_fresh(&request, "\"a\""));
        assert!(!is_fresh(&request, "\"c\""));
    }
}
