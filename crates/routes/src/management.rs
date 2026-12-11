use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{get, post},
};
use mcp_handlers::{App, api, browser, links, manage, protocol};

pub fn routes(app: App) -> Router {
    Router::new()
        .route(
            "/.well-known/oauth-authorization-server",
            get(protocol::metadata),
        )
        .route(
            "/.well-known/oauth-protected-resource/{*resource}",
            get(protocol::resource),
        )
        .route(
            "/.well-known/oauth-protected-resource",
            get(protocol::resource),
        )
        .route("/oauth/authorize", get(protocol::authorize))
        .route("/oauth/token", post(protocol::token))
        // A client that cannot read the metadata falls back to these paths on the issuer.
        .route("/authorize", get(protocol::authorize))
        .route("/token", post(protocol::token))
        .route("/oauth/revoke", post(protocol::revoke))
        .route("/oauth/consent", get(protocol::show).post(protocol::decide))
        .route("/auth/oidc/callback", get(browser::callback))
        .route(
            "/manage",
            get(|| async { mcp_handlers::http::redirect("/manage/keys") }),
        )
        .route("/manage/{area}", get(manage::page).post(manage::create))
        .route("/manage/{area}/{id}/{act}", post(manage::edit))
        .route("/manage/links/{backend}", post(links::begin))
        .route("/api/manage/{area}", get(api::read))
        .route("/manage/assets/{*path}", get(manage::asset))
        .layer(DefaultBodyLimit::max(16_384))
        .with_state(app)
}
