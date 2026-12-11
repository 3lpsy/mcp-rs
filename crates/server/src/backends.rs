use anyhow::Result;
use mcp_config::Config;
use mcp_routes_mcp::Catalog;
use std::sync::Arc;

pub async fn open(cfg: &Config) -> Result<Arc<Catalog>> {
    let state = &cfg.storage.workspace_root;
    let opts = &cfg.backends;
    let mut backends = Vec::new();
    if opts.filesystem.enabled {
        backends.push(mcp_backend_filesystem::backend(&opts.filesystem, state));
    }
    if opts.memory.enabled {
        backends.push(mcp_backend_memory::backend(&opts.memory, state));
    }
    if opts.k8s.enabled {
        backends.push(mcp_backend_k8s::backend(&opts.k8s).await?);
    }
    if opts.litellm.enabled {
        backends.push(mcp_backend_litellm::backend(&opts.litellm)?);
    }
    if opts.prometheus.enabled {
        backends.push(mcp_backend_prometheus::backend(&opts.prometheus)?);
    }
    if opts.rustical.enabled {
        backends.push(mcp_backend_rustical::backend(&opts.rustical)?);
    }
    if opts.searxng.enabled {
        backends.push(mcp_backend_searxng::backend(&opts.searxng)?);
    }
    if opts.openobserve.enabled {
        backends.push(mcp_backend_openobserve::backend(&opts.openobserve)?);
    }
    if opts.time.enabled {
        backends.push(mcp_backend_time::backend(&opts.time)?);
    }
    Ok(Catalog::new(backends)?)
}
