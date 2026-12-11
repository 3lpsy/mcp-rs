use serde_json::json;

use super::frames::{decode, ensure_tools};

#[test]
fn mcp_json_and_sse_require_version_exact_rpc_id_success_and_result() {
    for bytes in [
        br#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{}]}}"#.as_slice(),
        b"event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[{}]}}\n",
    ] {
        assert_eq!(
            decode(bytes, 2).unwrap()["tools"].as_array().unwrap().len(),
            1
        );
        assert!(decode(bytes, 1).is_err());
    }
    for bytes in [
        br#"{"jsonrpc":"2.0","id":2,"error":{"message":"rejected"}}"#.as_slice(),
        br#"{"jsonrpc":"2.0","id":2}"#,
        br#"{"id":2,"result":{}}"#,
        br#"{"jsonrpc":"1.0","id":2,"result":{}}"#,
        br#"{"jsonrpc":2,"id":2,"result":{}}"#,
        b"data: {\"jsonrpc\":\"1.0\",\"id\":2,\"result\":{}}\n",
        b"event: message\n",
    ] {
        assert!(decode(bytes, 2).is_err());
    }
}

#[test]
fn time_tools_cannot_satisfy_another_backend_case() {
    let time = json!({"tools":[{"name":"get_current_time"},{"name":"convert_time"}]});
    for backend in crate::request::CASES {
        assert_eq!(
            ensure_tools(&time, backend).is_ok(),
            backend == "time",
            "{backend}"
        );
    }
    assert!(ensure_tools(&json!({"tools":[]}), "time").is_err());
}
