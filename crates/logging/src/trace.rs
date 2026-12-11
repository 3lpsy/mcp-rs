use tracing_subscriber::EnvFilter;
use tracing_subscriber::prelude::*;

pub fn init_tracing(
    service: &str,
    level: &str,
) -> Result<(), tracing_subscriber::filter::ParseError> {
    let filter = EnvFilter::try_new(level)?;
    let layer = tracing_subscriber::fmt::layer()
        .json()
        .with_current_span(false)
        .with_target(true)
        .flatten_event(true)
        .event_format(crate::log_context::JsonContext);
    let subscriber = tracing_subscriber::registry().with(filter).with(layer);
    let _ = tracing::subscriber::set_global_default(subscriber);
    tracing::info!(service, "tracing initialized");
    Ok(())
}
