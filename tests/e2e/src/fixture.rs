use anyhow::{Context, Result};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tower_http::services::ServeDir;

#[derive(Clone)]
struct Site {
    monitoring: bool,
    linked: bool,
    index: Arc<String>,
    submissions: Arc<Mutex<Vec<(String, String)>>>,
}
pub struct Fixture {
    pub base: String,
    pub submissions: Arc<Mutex<Vec<(String, String)>>>,
    task: tokio::task::JoinHandle<()>,
}
impl Fixture {
    pub async fn start() -> Result<Self> {
        Self::serve(false, false).await
    }
    pub async fn with_monitoring(monitoring: bool) -> Result<Self> {
        Self::serve(monitoring, false).await
    }
    /// Consent offers a linked `rustical` scope whose upstream approves at once.
    pub async fn with_links() -> Result<Self> {
        Self::serve(false, true).await
    }
    async fn serve(monitoring: bool, linked: bool) -> Result<Self> {
        let root = std::env::var_os("MCP_BROWSER_WEB_ROOT")
            .map_or_else(|| PathBuf::from("dist/management"), PathBuf::from);
        let index = Arc::new(
            std::fs::read_to_string(root.join("index.html"))
                .context("browser requires the original web bundle")?,
        );
        let submissions = Arc::new(Mutex::new(vec![]));
        let site = Site {
            monitoring,
            linked,
            index,
            submissions: submissions.clone(),
        };
        let app = Router::new()
            .route("/manage/{area}", get(shell).post(action))
            .route("/manage/{area}/{id}/{verb}", axum::routing::post(action))
            .route("/manage/links/{backend}", axum::routing::post(action))
            .route("/oauth/consent", get(shell).post(action))
            .route("/api/manage/{area}", get(data))
            .nest_service("/manage/assets", ServeDir::new(root));
        let app = if monitoring {
            app.route("/manage/assets/vendor/openobserve-rum.js", get(monitor_spy))
        } else {
            app
        }
        .with_state(site);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let base = format!("http://{}", listener.local_addr()?);
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Ok(Self {
            base,
            submissions,
            task,
        })
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}
async fn shell(State(s): State<Site>) -> Response {
    ([
    (header::CONTENT_SECURITY_POLICY,"default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; connect-src 'self'; form-action 'self'; base-uri 'none'"),
    (header::CACHE_CONTROL,"no-store"),
],Html(s.index.as_str().to_owned())).into_response()
}
/// A stand-in SDK: records the loader's calls and, as the SDK does, hands uncaught errors to beforeSend.
const MONITOR_SPY: &str = concat!(
    "globalThis.fixtureCalls=[];globalThis.fixtureSent=[];globalThis.O2_RUM={",
    "init(c){globalThis.fixtureOptions=c;addEventListener('error',v=>{",
    "const e={type:'error',view:{url:location.href},context:{},",
    "error:{source:'source',type:v.error?.name,message:v.message,stack:v.error?.stack}};",
    "if(c.beforeSend(e,{}))fixtureSent.push(e)})},",
    "setUser(u){fixtureCalls.push(['user',u.id])},",
    "setTrackingConsent(v){fixtureCalls.push(['consent',v])},",
    "clearUser(){},stopSession(){},",
    "addError(e,c){fixtureCalls.push(['error',e.message,c])}};",
);
async fn monitor_spy() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/javascript")], MONITOR_SPY)
}
async fn data(State(s): State<Site>, Path(area): Path<String>) -> Response {
    let workspace = json!({"id":"default1","name":"Default","is_default":true});
    let token = json!({"csrf":"synthetic-csrf","request_id":"synthetic-once"});
    let cred = json!({"id":"testKey","label":"Demo key","owner":"Fixture operator","workspace_name":"Default","scopes":["time"],"created_at":1,"expires_at":null,"revoked_at":null});
    let data: Value = match area.as_str() {
        "keys" => {
            json!({"keys":[{"credential":cred,"is_seeded":true}],"workspaces":[workspace],"scopes":["time","memory"],"now":42,"token":token})
        }
        "workspaces" => {
            json!({"workspaces":[{"choice":workspace,"owner":"Fixture operator","active_keys":1,"active_grants":0}],"token":token})
        }
        "grants" => json!({"grants":[],"csrf":"synthetic-csrf","now":42}),
        "logs" => {
            json!({"rows":[{"at":42,"operation":"read_clock","outcome":"allowed","owner":null,"workspace":null,"credential":null}]})
        }
        "consent" if s.linked => {
            json!({"client_id":"sample","client_name":"Example client","scopes":["time","rustical"],"linked":["rustical"],"workspaces":[workspace],"token":token})
        }
        "consent" => {
            json!({"client_id":"sample","client_name":"Example client","scopes":["time","memory"],"workspaces":[workspace],"token":token})
        }
        "link" if s.linked => {
            json!({"backend":"rustical","credential_name":"MCP server 0a1b2c3d","account":"alex","offers":[
            {"label":"Personal","owner":null,"kinds":[["events","write"],["tasks","write"]]},
            {"label":"Family","owner":"family","kinds":[["events","read"]]}]})
        }
        "rum" if s.monitoring => {
            json!({"enabled":true, "organization_identifier":"fixture", "client_token":"fixture-only", "env":"test", "user_id":"0123456789abcdef0123456789abcdef"})
        }
        "rum" => json!({"enabled":false}),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    Json(json!({"data":data,"meta":{}})).into_response()
}
async fn action(State(s): State<Site>, uri: axum::http::Uri, body: String) -> Response {
    let values = url::form_urlencoded::parse(body.as_bytes()).collect::<Vec<_>>();
    if !values
        .iter()
        .any(|(k, v)| k == "csrf" && v == "synthetic-csrf")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let path = uri.path();
    s.submissions.lock().unwrap().push((path.into(), body));
    if path == "/manage/keys" {
        return Json(
            json!({"data":{"label":"Browser fixture","key":"fixture-display-value"},"meta":{}}),
        )
        .into_response();
    }
    if path == "/oauth/consent" {
        return Html("Decision recorded").into_response();
    }
    if path.starts_with("/manage/links/") {
        return Json(json!({"data":{"link_id":"link1","login_url":"https://approve.example/flow"},"meta":{}}))
            .into_response();
    }
    Json(json!({"data":{},"meta":{}})).into_response()
}
