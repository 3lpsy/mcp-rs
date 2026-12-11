//! Wire schema for `uishot` fixture bundles.

use std::collections::BTreeMap;

use mcp_wire_meta::{ApiError, ErrorCode, ErrorResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Current `uishot` fixture schema version.
pub const SCHEMA_VERSION: u32 = 1;

/// Full fixture bundle emitted by `--all` or no arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FixtureBundle {
    pub schema_version: u32,
    pub base_path: String,
    pub scenarios: BTreeMap<String, Scenario>,
}

/// One mocked browser state and its API route responses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scenario {
    pub description: String,
    pub cookies: BTreeMap<String, String>,
    pub local_storage: BTreeMap<String, String>,
    pub clock_epoch_ms: i64,
    pub routes: Vec<Route>,
    pub sse: Vec<SseEvent>,
}

/// One mocked HTTP response serialized from a real `mcp-wire` + `mcp-wire-meta` envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub method: String,
    pub path: String,
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Value,
}

impl Route {
    /// Builds a 200 JSON GET route wrapping `data` in `mcp_wire_meta::Response`.
    pub fn get_ok<T: Serialize>(path: impl Into<String>, data: T) -> Self {
        Self::get_paged(path, data, None)
    }

    /// Builds a 200 JSON GET route with an optional pagination cursor in `meta`.
    pub fn get_paged<T: Serialize>(
        path: impl Into<String>,
        data: T,
        next_cursor: Option<String>,
    ) -> Self {
        let body = serde_json::to_value(Response::paged(data, next_cursor))
            .expect("wire response types serialize to JSON");
        Self {
            method: "GET".to_owned(),
            path: path.into(),
            status: 200,
            headers: json_headers(),
            body,
        }
    }

    /// Builds an error JSON GET route matching the server's `ErrorResponse` contract.
    pub fn get_error(
        path: impl Into<String>,
        status: u16,
        code: ErrorCode,
        message: impl Into<String>,
    ) -> Self {
        Self::error("GET", path, status, code, message)
    }

    /// Builds a 200 JSON POST route wrapping `data` in `mcp_wire_meta::Response`.
    pub fn post_ok<T: Serialize>(path: impl Into<String>, data: T) -> Self {
        let body = serde_json::to_value(Response::new(data))
            .expect("wire response types serialize to JSON");
        Self {
            method: "POST".to_owned(),
            path: path.into(),
            status: 200,
            headers: json_headers(),
            body,
        }
    }

    /// Builds an error JSON POST route matching the server's `ErrorResponse` contract.
    pub fn post_error(
        path: impl Into<String>,
        status: u16,
        code: ErrorCode,
        message: impl Into<String>,
    ) -> Self {
        Self::error("POST", path, status, code, message)
    }

    fn error(
        method: &str,
        path: impl Into<String>,
        status: u16,
        code: ErrorCode,
        message: impl Into<String>,
    ) -> Self {
        let envelope = ErrorResponse {
            error: ApiError {
                code,
                message: message.into(),
            },
        };
        let body = serde_json::to_value(envelope).expect("error envelope serializes to JSON");
        Self {
            method: method.to_owned(),
            path: path.into(),
            status,
            headers: json_headers(),
            body,
        }
    }
}

/// One mocked server-sent event; empty for `mcp-rs`, which uses request/response APIs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SseEvent {
    pub path: String,
    pub event: String,
    pub data: Value,
    pub delay_ms: u64,
}

fn json_headers() -> BTreeMap<String, String> {
    BTreeMap::from([("content-type".to_owned(), "application/json".to_owned())])
}
