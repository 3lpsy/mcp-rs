// Only the browser build calls the loader; the host build keeps these for its tests.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use mcp_wire::RumConfigData;
use serde_json::{Value, json};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

/// The bundle ships the pinned SDK here, under the management UI's own assets.
pub(crate) const BUNDLE_URL: &str = "/manage/assets/vendor/openobserve-rum.js";
const SERVICE: &str = "mcp-management";

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(module = "/src/rum.js")]
extern "C" {
    fn rum_start(config: JsValue, bundle_url: &str, options: JsValue);
    fn rum_set_user(id: &str);
    pub(crate) fn rum_report_error(
        kind: &str,
        target: &str,
        message: &str,
        fields: &str,
        file: &str,
        line: u32,
        column: u32,
    ) -> bool;
}

/// Starts monitoring for the signed-in operator when the server's settings enable it.
pub fn start(config: &RumConfigData) {
    #[cfg(target_arch = "wasm32")]
    if let Some((loader, user)) = loader_config(config)
        && web_sys::window().is_some_and(|window| window.is_secure_context())
        && let (Ok(loader), Ok(options)) = (
            js_sys::JSON::parse(&loader.to_string()),
            js_sys::JSON::parse("{}"),
        )
    {
        rum_start(loader, BUNDLE_URL, options);
        rum_set_user(&user);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = config;
}

/// The loader's settings and the operator's id, or `None` while monitoring is off or no one is signed in.
pub(crate) fn loader_config(config: &RumConfigData) -> Option<(Value, String)> {
    if !config.enabled {
        return None;
    }
    let user = user_uuid(config.user_id.as_deref()?)?;
    let loader = json!({
        "site": "",
        "organization": config.organization_identifier.as_deref()?,
        "client_token": config.client_token.as_deref()?,
        "service": SERVICE,
        "env": config.env.as_deref()?,
        "version": env!("CARGO_PKG_VERSION"),
        "session_sample_rate": 100,
    });
    Some((loader, user))
}

/// The 32-hex account id in the UUID form the loader accepts as a user id.
pub(crate) fn user_uuid(id: &str) -> Option<String> {
    let is_hex = id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    is_hex.then(|| {
        format!(
            "{}-{}-{}-{}-{}",
            &id[..8],
            &id[8..12],
            &id[12..16],
            &id[16..20],
            &id[20..]
        )
    })
}
