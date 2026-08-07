//! Container entrypoint: exec the server binary named by `MCP_BIN`.
//! The runtime image is distroless (no shell), so dispatch happens here.

use std::env;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

const BINS: &[&str] = &[
    "mcp-filesystem",
    "mcp-k8s",
    "mcp-litellm",
    "mcp-memory",
    "mcp-prometheus",
    "mcp-searxng",
    "mcp-time",
];

fn main() {
    let bin = env::var("MCP_BIN").unwrap_or_default();
    if !BINS.contains(&bin.as_str()) {
        eprintln!("MCP_BIN must be one of: {} (got {bin:?})", BINS.join(", "));
        std::process::exit(64);
    }
    // Servers sit next to the launcher, so the image layout is the only contract.
    let dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/usr/local/bin"));
    let err = Command::new(dir.join(&bin)).exec();
    eprintln!("exec {bin}: {err}");
    std::process::exit(1);
}
