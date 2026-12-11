use std::collections::BTreeMap;

use crate::{BrowserMonitoring, Config, ConfigError};

const BASE: &str = r#"
[server]
bind = "127.0.0.1:8000"
public_origin = "https://mcp.example.org/"

[storage]
workspace_root = "/var/lib/mcp/workspaces"
database = "/var/lib/mcp/identity.db"
"#;

fn parse(extra: &str, env: &[(&str, &str)]) -> Result<Config, ConfigError> {
    let env: BTreeMap<String, String> = env
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    Config::parse(&format!("{BASE}{extra}"), &|key| env.get(key).cloned())
}

#[test]
fn tracing_is_off_and_unread_by_default() {
    let config = parse("", &[]).unwrap();
    assert!(!config.tracing.enabled);
    assert_eq!(config.tracing.sample_rate, 0.1);
    assert_eq!(config.tracing.service_name, "mcp-rs");
    assert_eq!(config.tracing.describe(), "off");
    assert_eq!(config.server.slow_query_ms, 200);
    assert_eq!(config.server.slow_outbound_ms, 30_000);
}

#[test]
fn the_environment_overrides_the_tracing_table_key_by_key() {
    let file = r#"
[telemetry.tracing]
enabled = false
endpoint = "https://collector.example.org/v1/traces"
service_name = "from-file"
"#;
    let config = parse(
        file,
        &[
            ("MCP_TRACING_ENABLED", "true"),
            ("MCP_TRACING_SAMPLE_RATE", "1"),
            ("MCP_TRACING_ENVIRONMENT", "staging"),
            // A blank variable counts as unset.
            ("MCP_TRACING_SERVICE_NAME", " "),
        ],
    )
    .unwrap();
    assert!(config.tracing.enabled);
    assert_eq!(
        config.tracing.endpoint,
        "https://collector.example.org/v1/traces"
    );
    assert_eq!(config.tracing.sample_rate, 1.0);
    assert_eq!(config.tracing.service_name, "from-file");
    assert_eq!(config.tracing.environment, "staging");
}

#[test]
fn an_enabled_exporter_refuses_a_bad_endpoint_without_echoing_it() {
    for (key, value) in [
        (
            "MCP_TRACING_ENDPOINT",
            "http://collector.example.org/v1/traces",
        ),
        (
            "MCP_TRACING_ENDPOINT",
            "https://user:planted@collector.example.org/",
        ),
        (
            "MCP_TRACING_ENDPOINT",
            "https://collector.example.org/?token=planted",
        ),
        ("MCP_TRACING_SAMPLE_RATE", "1.5"),
        ("MCP_TRACING_SAMPLE_RATE", "planted"),
        ("MCP_TRACING_SERVICE_NAME", "planted name"),
    ] {
        let env = [
            ("MCP_TRACING_ENABLED", "true"),
            (
                "MCP_TRACING_ENDPOINT",
                "https://collector.example.org/v1/traces",
            ),
            (key, value),
        ];
        let error = parse("", &env).err().expect(value).to_string();
        assert!(!error.contains("planted"), "{error}");
    }
}

#[test]
fn the_old_flat_telemetry_keys_are_refused() {
    assert!(parse("[telemetry]\nenabled = true\n", &[]).is_err());
}

#[test]
fn startup_accepts_only_browser_settings_the_browser_can_use() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("browser-token");
    let max_token = "a".repeat(128);
    std::fs::write(&path, format!("{max_token}\n")).unwrap();
    let mut config = BrowserMonitoring {
        enabled: true,
        organization_identifier: "example_org-1".into(),
        client_token_file: Some(path.clone()),
        env: "staging.eu".into(),
    };
    assert_eq!(
        config.public().unwrap().client_token.as_deref(),
        Some(max_token.as_str())
    );
    config.organization_identifier = "dotted.org".into();
    assert!(config.public().is_err());
    config.organization_identifier = "example".into();
    for env in ["Staging", "-staging"] {
        config.env = env.into();
        assert!(config.public().is_err());
    }
    config.env = "staging.eu".into();
    for token in ["a".repeat(129), "token=123".into()] {
        std::fs::write(&path, token).unwrap();
        assert!(config.public().is_err());
    }
}

#[test]
fn the_environment_alone_configures_tracing_and_the_slow_thresholds() {
    let config = parse(
        "",
        &[
            ("MCP_TRACING_ENABLED", "true"),
            (
                "MCP_TRACING_ENDPOINT",
                "https://collector.example.org/v1/traces",
            ),
            ("MCP_LOG_SLOW_QUERY_MS", "50"),
            ("MCP_LOG_SLOW_OUTBOUND_MS", "0"),
        ],
    )
    .unwrap();
    assert!(config.tracing.enabled);
    assert_eq!(
        config.tracing.endpoint,
        "https://collector.example.org/v1/traces"
    );
    assert_eq!(config.server.slow_query_ms, 50);
    assert_eq!(config.server.slow_outbound_ms, 0);
    assert!(parse("", &[("MCP_LOG_SLOW_QUERY_MS", "soon")]).is_err());
}
