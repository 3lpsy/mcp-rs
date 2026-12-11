use super::entities::{CreateEntitiesArgs, create_entities};
use super::storage::load;
use crate::graph::Entity;
use crate::server::Config;
use mcp_backend_shared::TenantCtx;
use std::sync::Arc;

fn cfg_with(tmp: &std::path::Path) -> Arc<Config> {
    Arc::new(Config {
        data_root: tmp.to_path_buf(),
        max_graph_bytes: 1024 * 1024,
        max_entities: 64,
        max_relations: 64,
        max_observations: 64,
        max_names: 64,
        max_string: 4096,
        max_query: 512,
        locks: dashmap::DashMap::new(),
    })
}

fn tenant(s: &str) -> TenantCtx {
    TenantCtx::new(
        &mcp_backend_shared::sha256_hex(s)[..32],
        &"0".repeat(32),
        Default::default(),
        Default::default(),
    )
    .unwrap()
}

#[tokio::test]
async fn create_then_read() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = cfg_with(dir.path());
    let t = tenant("k1");
    let _ = create_entities(
        &cfg,
        &t,
        CreateEntitiesArgs {
            entities: vec![Entity {
                name: "alice".into(),
                entity_type: "person".into(),
                observations: vec!["loves rust".into()],
            }],
        },
    )
    .await
    .unwrap();
    let g = load(&cfg, &t).await.unwrap();
    assert_eq!(g.entities.len(), 1);
    assert_eq!(g.entities[0].name, "alice");
}

#[tokio::test]
async fn tenants_isolated() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = cfg_with(dir.path());
    let a = tenant("aaa");
    let b = tenant("bbb");
    let _ = create_entities(
        &cfg,
        &a,
        CreateEntitiesArgs {
            entities: vec![Entity {
                name: "secret".into(),
                entity_type: "thing".into(),
                observations: vec![],
            }],
        },
    )
    .await
    .unwrap();
    let g = load(&cfg, &b).await.unwrap();
    assert!(g.entities.is_empty());
}
