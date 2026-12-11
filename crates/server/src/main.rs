mod backends;
mod shutdown;
mod startup;

use anyhow::{Context, Result};
use mcp_config::Config;
use std::{path::PathBuf, time::Duration};

fn config_path() -> Result<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next(), args.next()) {
        (None, None, None) => Ok("/etc/mcp/config.toml".into()),
        (Some(flag), Some(path), None) if flag == "--config" => Ok(path.into()),
        _ => anyhow::bail!("usage: mcp-server [--config PATH]"),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::read(&config_path()?)?;
    let _ = mcp_transport_client::tls_provider().install_default();
    mcp_logging::init_tracing("mcp-server", &config.server.log_level)?;
    mcp_trace_context::set_slow_query_threshold(Duration::from_millis(config.server.slow_query_ms));
    mcp_trace_context::set_slow_outbound_threshold(Duration::from_millis(
        config.server.slow_outbound_ms,
    ));
    // Before anything worth a span: the provider is installed here, or never.
    let mut telemetry = mcp_telemetry::TracingRuntime::new(
        &config.tracing,
        env!("CARGO_PKG_VERSION"),
        option_env!("MCP_SOURCE_REVISION"),
    )
    .map_err(anyhow::Error::msg)?;
    tracing::info!(tracing = %config.tracing.describe(), "trace export");
    let result = run(config, telemetry.is_enabled()).await;
    telemetry.shutdown();
    result
}
async fn run(config: Config, telemetry: bool) -> Result<()> {
    let catalog = backends::open(&config).await?;
    let scopes = catalog.scopes().map(str::to_owned).collect::<Vec<_>>();
    let linkers = catalog.linkers();
    let store = startup::store(&config, !linkers.is_empty()).await?;
    let access = startup::access(&store, &config, &scopes, &linkers).await?;
    let management = startup::management(store.clone(), &config, scopes, linkers)?;
    let lifecycle = mcp_listener::Lifecycle::default();
    let rpc =
        mcp_routes_mcp::RpcRoutes::new(config.server.public_origin.parse()?, lifecycle.clone());
    let app = mcp_router::application(rpc, catalog, access, management, telemetry);
    let listener = tokio::net::TcpListener::bind(config.server.bind)
        .await
        .context("bind server")?;
    tracing::info!(address=%listener.local_addr()?,"listening");
    mcp_listener::run(
        listener,
        app,
        lifecycle,
        shutdown::shutdown_signal(),
        Default::default(),
    )
    .await?;
    Ok(())
}
