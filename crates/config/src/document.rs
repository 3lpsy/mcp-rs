use crate::{
    BrowserMonitoring, ConfigError, Filesystem, Kubernetes, LiteLlm, Memory, OpenObserve,
    Prometheus, Rustical, Searxng, Time, TracingSettings,
    error::ensure,
    tracing::{Lookup, TelemetryFile},
};
use serde::Deserialize;
use std::{
    fs::File,
    io::Read,
    net::SocketAddr,
    path::{Path, PathBuf},
};
use url::Url;

/// The validated configuration: the file, with `MCP_TRACING_*` over `[telemetry.tracing]`.
pub struct Config {
    pub auth: crate::Auth,
    pub server: Server,
    pub storage: Storage,
    pub backends: Backends,
    pub tracing: TracingSettings,
    pub rum: BrowserMonitoring,
}

/// The TOML file as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    #[serde(default)]
    auth: crate::Auth,
    server: Server,
    storage: Storage,
    #[serde(default)]
    backends: Backends,
    #[serde(default)]
    telemetry: TelemetryFile,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    pub bind: SocketAddr,
    pub public_origin: String,
    #[serde(default = "info")]
    pub log_level: String,
    /// A database statement at least this slow is logged as a warning; 0 never warns.
    #[serde(default = "slow_query_ms")]
    pub slow_query_ms: u64,
    /// An outbound call at least this slow is logged as a warning; 0 never warns.
    #[serde(default = "slow_outbound_ms")]
    pub slow_outbound_ms: u64,
}

fn info() -> String {
    "info".into()
}

fn slow_query_ms() -> u64 {
    200
}

fn slow_outbound_ms() -> u64 {
    30_000
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Storage {
    pub workspace_root: PathBuf,
    pub database: PathBuf,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Backends {
    pub filesystem: Filesystem,
    pub k8s: Kubernetes,
    pub litellm: LiteLlm,
    pub memory: Memory,
    pub openobserve: OpenObserve,
    pub prometheus: Prometheus,
    pub rustical: Rustical,
    pub searxng: Searxng,
    pub time: Time,
}

impl Config {
    pub fn read(path: &Path) -> Result<Self, ConfigError> {
        let mut input = String::new();
        File::open(path)?
            .take(256 * 1024 + 1)
            .read_to_string(&mut input)?;
        ensure(input.len() <= 256 * 1024, "config exceeds 256 KiB")?;
        Self::parse(&input, &|key| std::env::var(key).ok())
    }

    /// Reads one file's text with the environment `env` answers for the overrides.
    pub(crate) fn parse(input: &str, env: Lookup<'_>) -> Result<Self, ConfigError> {
        let document: Document = toml::from_str(input).map_err(|e| ConfigError::Toml(e.span()))?;
        let mut server = document.server;
        server.slow_query_ms = slow_override(env, "MCP_LOG_SLOW_QUERY_MS", server.slow_query_ms)?;
        server.slow_outbound_ms =
            slow_override(env, "MCP_LOG_SLOW_OUTBOUND_MS", server.slow_outbound_ms)?;
        let config = Self {
            auth: document.auth,
            server,
            storage: document.storage,
            backends: document.backends,
            tracing: crate::tracing::resolve(document.telemetry.tracing, env)?,
            rum: document.telemetry.rum,
        };
        ensure(
            config.storage.workspace_root.is_absolute() && config.storage.database.is_absolute(),
            "storage paths must be absolute",
        )?;
        let origin = Url::parse(&config.server.public_origin)?;
        ensure(
            origin.scheme() == "https"
                && origin.host_str().is_some()
                && origin.username().is_empty()
                && origin.password().is_none()
                && origin.query().is_none()
                && origin.fragment().is_none()
                && origin.path() == "/",
            "public_origin must be an HTTPS origin",
        )?;
        config.backends.validate_limits()?;
        Ok(config)
    }
}

pub fn secret(path: Option<&Path>) -> Result<String, ConfigError> {
    let path = path
        .filter(|p| p.is_absolute())
        .ok_or(ConfigError::Invalid("absolute secret file required"))?;
    let mut value = String::new();
    File::open(path)?
        .take(64 * 1024 + 1)
        .read_to_string(&mut value)?;
    ensure(value.len() <= 64 * 1024, "secret file exceeds 64 KiB")?;
    let value = value.trim_end_matches(['\r', '\n']);
    ensure(
        !value.is_empty() && !value.chars().any(char::is_control),
        "invalid secret file",
    )?;
    Ok(value.to_owned())
}

pub fn upstream(value: &str) -> Result<String, ConfigError> {
    let url = Url::parse(value)?;
    ensure(
        matches!(url.scheme(), "http" | "https")
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "upstream requires an HTTP(S) URL without credentials, query or fragment",
    )?;
    Ok(value.trim_end_matches('/').to_owned())
}

/// A slow-log threshold, from its `MCP_LOG_SLOW_*_MS` variable when set over the file's.
fn slow_override(env: Lookup<'_>, key: &'static str, file: u64) -> Result<u64, ConfigError> {
    Ok(crate::tracing::choose(env, key, Some(file))?.unwrap_or(file))
}
