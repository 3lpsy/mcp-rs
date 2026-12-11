use crate::{Catalog, catalog::Gateway, observed::Observed};
use axum::{
    Router,
    extract::Request,
    middleware::{Next, from_fn},
    response::{IntoResponse, Response},
    routing::get,
};
use mcp_listener::Lifecycle;
use rmcp::{
    ServerHandler,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
    },
};
use std::sync::Arc;

pub struct RpcRoutes {
    lifecycle: Lifecycle,
    origin: url::Url,
}

impl RpcRoutes {
    pub fn new(origin: url::Url, lifecycle: Lifecycle) -> Self {
        Self { lifecycle, origin }
    }
    pub fn health() -> Router {
        Router::new().route(
            "/healthz",
            get(|| async { axum::Json(serde_json::json!({"ok":true})) }),
        )
    }
    pub fn routes(&self, catalog: Arc<Catalog>) -> Router {
        let mut app = Router::new();
        for scope in std::iter::once(None).chain(catalog.scopes().map(Some)) {
            let path = scope.map_or_else(|| "/mcp".into(), |s| format!("/mcp-{s}"));
            let gateway = Gateway {
                catalog: catalog.clone(),
                scope,
            };
            let route = self.endpoint(move || gateway.clone());
            app = app
                .route(&path, axum::routing::any_service(route.clone()))
                .route(&format!("{path}/"), axum::routing::any_service(route));
        }
        app
    }

    pub(crate) fn endpoint<S: ServerHandler, F: Fn() -> S + Send + Sync + 'static>(
        &self,
        factory: F,
    ) -> Router {
        let hosts = [
            "localhost",
            "127.0.0.1",
            "::1",
            self.origin.host_str().unwrap_or_default(),
        ];
        let config = StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_stateless_protocol_metadata_required(true)
            .with_json_response(true)
            .with_allowed_hosts(hosts)
            .with_allowed_origins([self.origin.origin().ascii_serialization()])
            .enforce_origin_validation()
            .with_max_request_body_bytes(16 * 1024 * 1024)
            .with_cancellation_token(self.lifecycle.token());
        let lifecycle = self.lifecycle.clone();
        let service: StreamableHttpService<Observed<S>, NeverSessionManager> =
            StreamableHttpService::new(
                move || Observed::new(factory(), lifecycle.clone()),
                Default::default(),
                config,
            );
        Router::new()
            .fallback_service(service)
            .layer(from_fn(modern))
    }

    #[cfg(test)]
    pub(crate) fn test(lifecycle: Lifecycle) -> Self {
        Self {
            lifecycle,
            origin: "https://localhost".parse().unwrap(),
        }
    }
}

// The handlers have no legacy sessions, handshakes or client notifications.
async fn modern(mut req: Request, next: Next) -> Response {
    if req.method() != http::Method::POST {
        return (
            http::StatusCode::METHOD_NOT_ALLOWED,
            [(http::header::ALLOW, "POST")],
        )
            .into_response();
    }
    let headers = req.headers();
    let versions = headers.get_all("mcp-protocol-version");
    let methods = headers.get_all("mcp-method");
    let requested = versions
        .iter()
        .next()
        .and_then(|v| v.to_str().ok())
        .filter(|v| v.len() <= 32 && v.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
    let error = if versions.iter().count() != 1 || requested != Some("2026-07-28") {
        Some((
            http::StatusCode::BAD_REQUEST,
            -32022,
            "Unsupported MCP protocol version",
            Some(serde_json::json!({"requested":requested,"supported":["2026-07-28"]})),
        ))
    } else if methods.iter().count() != 1 || headers.contains_key("mcp-session-id") {
        Some((
            http::StatusCode::BAD_REQUEST,
            -32020,
            "Expected one stateless MCP method",
            None,
        ))
    } else if methods.iter().next().is_some_and(|value| {
        !matches!(
            value.as_bytes(),
            b"server/discover" | b"tools/call" | b"tools/list"
        )
    }) {
        Some((
            http::StatusCode::NOT_FOUND,
            -32601,
            "Method not found",
            None,
        ))
    } else {
        None
    };
    if let Some((status, code, message, data)) = error {
        return protocol_error(req, status, code, message, data).await;
    }
    let cancellation = tokio_util::sync::CancellationToken::new();
    let _guard = cancellation.clone().drop_guard();
    req.extensions_mut().insert(cancellation);
    next.run(req).await
}

async fn protocol_error(
    req: Request,
    status: http::StatusCode,
    code: i32,
    message: &'static str,
    data: Option<serde_json::Value>,
) -> Response {
    #[derive(serde::Deserialize)]
    struct Envelope {
        #[serde(default)]
        id: serde_json::Value,
    }
    let Ok(body) = axum::body::to_bytes(req.into_body(), 16 * 1024 * 1024).await else {
        return http::StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let id = serde_json::from_slice::<Envelope>(&body)
        .ok()
        .map(|e| e.id)
        .filter(|id| id.is_string() || id.is_number());
    let mut error = serde_json::json!({"code":code,"message":message});
    if let Some(data) = data {
        error["data"] = data;
    }
    (
        status,
        axum::Json(serde_json::json!({"jsonrpc":"2.0","id":id,"error":error})),
    )
        .into_response()
}
