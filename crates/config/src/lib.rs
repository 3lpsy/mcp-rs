mod authentication;
pub use authentication::{Auth, Oidc, PublicClient, Seed};
mod document;
mod error;
mod filesystem;
mod k8s;
mod limits;
mod litellm;
mod memory;
mod openobserve;
mod prometheus;
mod rum;
mod rustical;
mod searxng;
mod time;
mod tracing;

pub use document::{Backends, Config, Server, Storage, secret, upstream};
pub use error::ConfigError;
pub use filesystem::Filesystem;
pub use k8s::Kubernetes;
pub use litellm::LiteLlm;
pub use memory::Memory;
pub use openobserve::OpenObserve;
pub use prometheus::Prometheus;
pub use rum::{BrowserMonitoring, RumError};
pub use rustical::Rustical;
pub use searxng::Searxng;
pub use time::Time;
pub use tracing::TracingSettings;

#[cfg(test)]
mod tests;
