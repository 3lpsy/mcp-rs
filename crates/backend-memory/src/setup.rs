use crate::server;
use mcp_backend_shared::Backend;
use std::sync::Arc;

pub fn backend(opts: &mcp_config::Memory, root: &std::path::Path) -> Backend {
    let config = server::Config {
        data_root: root.to_owned(),
        max_graph_bytes: opts.max_graph_bytes,
        max_entities: opts.max_entities,
        max_relations: opts.max_relations,
        max_observations: opts.max_observations,
        max_names: opts.max_names,
        max_string: opts.max_string_chars,
        max_query: opts.max_query_chars,
        locks: Default::default(),
    };
    Backend::new(
        "memory",
        server::definitions(),
        server::MemoryServer::new(Arc::new(config)),
    )
}
