use anyhow::Context;
use serde_json::Value;
use std::{net::SocketAddrV4, path::Path};

pub(crate) fn bound_port(root: &Path) -> anyhow::Result<Option<u16>> {
    // The capture is capped at 64 KiB and the writer may still be appending its last line.
    let bytes = std::fs::read(root.join("stdout.log")).context("cannot inspect server startup")?;
    for line in bytes
        .split_inclusive(|b| *b == b'\n')
        .filter(|l| l.ends_with(b"\n"))
    {
        let Ok(event) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if event["target"] == "mcp_server" && event["message"] == "listening" {
            let address = event["address"]
                .as_str()
                .and_then(|s| s.parse::<SocketAddrV4>().ok())
                .filter(|a| *a.ip() == std::net::Ipv4Addr::LOCALHOST && a.port() != 0)
                .context("server announced an invalid loopback listener")?;
            return Ok(Some(address.port()));
        }
    }
    Ok(None)
}

pub(crate) fn startup_error(root: &Path) -> &'static str {
    let bytes = std::fs::read(root.join("stderr.log")).unwrap_or_default();
    let error = String::from_utf8_lossy(&bytes);
    if error.contains("Address already in use") {
        "listener address in use"
    } else if error.contains("database is locked") {
        "SQLite busy"
    } else if error.contains("Resource temporarily unavailable") {
        "OS resource unavailable"
    } else if error.contains("Permission denied") {
        "permission denied"
    } else {
        "unclassified startup error"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_only_the_childs_complete_loopback_listener_event() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("stdout.log");
        let record = |target, address| {
            serde_json::json!({
                "target": target, "message":"listening", "address":address
            })
            .to_string()
        };
        let child = record("mcp_server", "127.0.0.1:12480");
        let data = format!("{}\n{child}", record("other", "127.0.0.1:9001"));
        std::fs::write(&path, &data).unwrap();
        assert_eq!(bound_port(root.path()).unwrap(), None);
        std::fs::write(&path, format!("{data}\n")).unwrap();
        assert_eq!(bound_port(root.path()).unwrap(), Some(12480));
        for invalid in ["127.0.0.1:0", "0.0.0.0:2000", "192.0.2.1:2000"] {
            std::fs::write(&path, format!("{}\n", record("mcp_server", invalid))).unwrap();
            assert!(bound_port(root.path()).is_err());
        }
    }

    #[test]
    fn reports_only_known_failure_categories() {
        let root = tempfile::tempdir().unwrap();
        let stderr = root.path().join("stderr.log");
        std::fs::write(&stderr, "private runtime detail").unwrap();
        assert_eq!(startup_error(root.path()), "unclassified startup error");
        std::fs::write(stderr, "private runtime detail: Address already in use").unwrap();
        assert_eq!(startup_error(root.path()), "listener address in use");
    }
}
