use std::path::Path;

use mcp_wire::RumConfigData;
use sha2::{Digest, Sha256};

use crate::{
    report::{ClientError, ErrorKind},
    rum::{BUNDLE_URL, loader_config, user_uuid},
};

/// The loader, its test and the SDK pin are the RUM contract's reviewed copies (v3). The loader
/// differs from the shared one in one line, which adds this server's key prefixes.
const CONTRACT: [(&str, &str); 4] = [
    (
        "src/rum.js",
        "36d6773abd3beb57f87369dc454061c1593a299ef75a602de684da8b78c4648e",
    ),
    (
        "tests/rum.test.mjs",
        "fc6513838217f6a2b3e95b6bb783c06dee2bfccbab725c3dd4a573a27babfbb4",
    ),
    (
        "rum-sdk.toml",
        "e8471d8af2ecfb71d8fe9d3133cf52e0f2d56fde6a27fd34b412c1bbacfb1a3e",
    ),
    (
        "fetch-rum-sdk.sh",
        "b6b6e179508503cfe624f2331e730fcb0c0fc741fae52dc69a8f1d6974d8074f",
    ),
];

fn read(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn contract_files_keep_their_pins() {
    assert_eq!(BUNDLE_URL, "/manage/assets/vendor/openobserve-rum.js");
    for (path, pin) in CONTRACT {
        let digest = hex::encode(Sha256::digest(read(path).as_bytes()));
        assert_eq!(digest, pin, "{path} changed; review it and re-pin");
    }
}

/// Monitoring is opt-in by runtime configuration only: no committed file of the web UI holds a
/// deployment's organization or token, or starts the loader by itself.
#[test]
fn no_committed_file_of_the_web_ui_turns_monitoring_on() {
    for path in ["src/rum.rs", "../app/index.html", "../app/bootstrap.js"] {
        let source = read(path);
        for needle in [
            "client_token\": \"",
            "organization\": \"",
            "rum_start(\"",
            "O2_RUM.init",
        ] {
            assert!(!source.contains(needle), "{path} holds `{needle}`");
        }
    }
}

fn enabled() -> RumConfigData {
    RumConfigData {
        enabled: true,
        organization_identifier: Some("example".into()),
        client_token: Some("example-token".into()),
        env: Some("test".into()),
        user_id: Some("0123456789abcdef0123456789abcdef".into()),
    }
}

#[test]
fn the_loader_starts_only_when_enabled_for_a_signed_in_operator() {
    assert!(loader_config(&RumConfigData::default()).is_none());
    assert!(
        loader_config(&RumConfigData {
            enabled: false,
            ..enabled()
        })
        .is_none()
    );
    assert!(
        loader_config(&RumConfigData {
            user_id: None,
            ..enabled()
        })
        .is_none()
    );
    assert!(
        loader_config(&RumConfigData {
            client_token: None,
            ..enabled()
        })
        .is_none()
    );
    let (config, user) = loader_config(&enabled()).expect("enabled");
    assert_eq!(user, "01234567-89ab-cdef-0123-456789abcdef");
    assert_eq!(config["organization"], "example");
    assert_eq!(config["service"], "mcp-management");
    assert_eq!(config["site"], "");
    assert_eq!(config["session_sample_rate"], 100);
}

#[test]
fn only_a_32_hex_account_id_becomes_a_user() {
    for id in [
        "",
        "0123",
        "0123456789ABCDEF0123456789abcdef",
        "someone@example.test",
    ] {
        assert_eq!(user_uuid(id), None, "{id}");
    }
}

/// A failed request reaches the loader with its real cause; the loader redacts and groups it.
#[test]
fn a_failed_request_reports_its_request_and_the_answer() {
    let body = r#"{"error":{"code":"forbidden","message":"Workspace ws1 is archived"}}"#;
    let url = "/manage/workspaces/0123456789abcdef0123456789abcdef/archive?cursor=c42";
    let error = ClientError {
        kind: ErrorKind::Server,
        target: "mcp_webui_apiclient::failure",
        message: "POST /manage/workspaces/{id}/archive returned 403: Workspace ws1 is archived",
        http_method: Some("POST"),
        http_status: Some(403),
        url: Some(url),
        server_error: Some(body),
        ..Default::default()
    };
    assert_eq!(
        error.fields(),
        serde_json::json!({"http_method": "POST", "http_status": 403, "url": url, "server_error": body})
    );
}
