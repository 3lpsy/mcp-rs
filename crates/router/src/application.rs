use axum::Router;
use mcp_routes_mcp::{Catalog, RpcRoutes};
use std::sync::Arc;

/// Every route the server answers. With `tracing` on, each request but the health probe is
/// one server span named by its route template, around the credential check and the handler.
pub fn application(
    rpc: RpcRoutes,
    catalog: Arc<Catalog>,
    access: mcp_routes::Access,
    management: Option<mcp_handlers::App>,
    tracing: bool,
) -> Router {
    let protected = mcp_routes::protect(rpc.routes(catalog), access);
    let app = RpcRoutes::health().merge(protected);
    let app = match management {
        Some(app_state) => app.merge(mcp_routes::management(app_state)),
        None => app,
    };
    app.layer(axum::middleware::from_fn_with_state(
        tracing,
        mcp_telemetry::trace_request,
    ))
}
