use crate::server;
use mcp_backend_shared::Backend;

/// Fails when the configured default time zone is unknown.
pub fn backend(opts: &mcp_config::Time) -> Result<Backend, jiff::Error> {
    jiff::tz::TimeZone::get(&opts.default_timezone)?;
    Ok(Backend::new(
        "time",
        server::definitions(),
        server::TimeServer::new(opts.default_timezone.clone()),
    ))
}
