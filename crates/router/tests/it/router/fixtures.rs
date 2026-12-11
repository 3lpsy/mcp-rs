use mcp_handlers::{App, Config, PublicClient};
use mcp_identity::Store;
use std::fs;
use tempfile::tempdir;

pub async fn app() -> axum::Router {
    app_with_scopes(vec!["time".into(), "memory".into()]).await
}
pub async fn app_with_scopes(scopes: Vec<String>) -> axum::Router {
    router_with_store(
        Store::open(std::path::Path::new(":memory:")).await.unwrap(),
        scopes,
    )
}
pub fn router_with_store(store: Store, scopes: Vec<String>) -> axum::Router {
    router_with_clients(
        store,
        scopes,
        vec![PublicClient {
            id: "public-client".into(),
            name: "Test client".into(),
            redirect_uris: vec!["http://127.0.0.1:5002/callback".into()],
            rotate_refresh_tokens: true,
        }],
    )
}
pub fn router_with_clients(
    store: Store,
    scopes: Vec<String>,
    clients: Vec<PublicClient>,
) -> axum::Router {
    let dir = tempdir().unwrap();
    let cred = dir.path().join("file");
    fs::write(&cred, "fixture").unwrap();
    let cfg = Config {
        public_origin: "https://mcp.example".into(),
        issuer: "https://issuer.example".into(),
        client_id_file: cred.clone(),
        client_secret_file: cred.clone(),
        project_id_file: cred,
        operator_role: "operator".into(),
        scopes,
        linkers: Default::default(),
        clients,
    };
    router(store, cfg).unwrap()
}

fn router(store: mcp_identity::Store, config: Config) -> anyhow::Result<axum::Router> {
    Ok(mcp_routes::management(App::new(
        store,
        config,
        Default::default(),
    )?))
}
