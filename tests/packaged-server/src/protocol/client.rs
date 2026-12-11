use anyhow::{Context, ensure};
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use std::time::Duration;

use super::frames::{VERSION, decode, ensure_tools, frame};

pub(crate) const PRIMARY: &str = "runtime-fixture-primary-key-0000000001";
pub(crate) const SECOND: &str = "runtime-fixture-second-key-00000000002";
const MAX_RESPONSE: usize = 1024 * 1024;
pub(crate) struct Protocol {
    client: Client,
    port: u16,
}
impl Protocol {
    pub fn new(port: u16) -> anyhow::Result<Self> {
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(2))
            .build()
            .context("cannot prepare fixture HTTP client")?;
        Ok(Self { client, port })
    }
    pub(super) async fn request(
        &self,
        path: &str,
        body: Option<Value>,
        key: Option<&str>,
    ) -> anyhow::Result<(StatusCode, Vec<u8>)> {
        let url = format!("http://127.0.0.1:{}{path}", self.port);
        let mut request = if let Some(body) = body {
            let method = body["method"]
                .as_str()
                .context("fixture RPC method missing")?;
            let mut req = self
                .client
                .post(url)
                .json(&body)
                .header("MCP-Protocol-Version", VERSION)
                .header("Mcp-Method", method);
            if method == "tools/call" {
                req = req.header(
                    "Mcp-Name",
                    body["params"]["name"]
                        .as_str()
                        .context("fixture tool missing")?,
                );
            }
            req
        } else {
            self.client.get(url)
        };
        request = request.header("Accept", "application/json, text/event-stream");
        if let Some(key) = key {
            request = request.bearer_auth(key);
        }
        let mut response = request
            .send()
            .await
            .map_err(|_| anyhow::anyhow!("fixture HTTP request failed"))?;
        let status = response.status();
        ensure!(
            response
                .content_length()
                .is_none_or(|size| size <= MAX_RESPONSE as u64),
            "fixture response exceeds its bound"
        );
        let mut bytes = vec![];
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| anyhow::anyhow!("fixture HTTP body failed"))?
        {
            ensure!(
                chunk.len() <= MAX_RESPONSE - bytes.len(),
                "fixture response exceeds its bound"
            );
            bytes.extend_from_slice(&chunk);
        }
        Ok((status, bytes))
    }
    pub async fn is_healthy(&self) -> bool {
        self.request("/healthz", None, None)
            .await
            .is_ok_and(|(status, _)| status == StatusCode::OK)
    }
    pub async fn ensure_management(&self) -> anyhow::Result<()> {
        let (status, body) = self.request("/api/manage/keys", None, None).await?;
        ensure!(
            status == StatusCode::UNAUTHORIZED,
            "operator API admitted an anonymous request"
        );
        let envelope: Value = serde_json::from_slice(&body)?;
        ensure!(
            envelope.pointer("/error/code") == Some(&json!("unauthorized")),
            "unexpected operator API denial"
        );
        let (status, body) = self
            .request("/manage/assets/bootstrap.js", None, None)
            .await?;
        ensure!(
            status == StatusCode::OK && std::str::from_utf8(&body)?.contains("./management.js"),
            "shipped server did not serve its bundled bootstrap"
        );
        Ok(())
    }
    pub async fn ensure_protocol(&self) -> anyhow::Result<()> {
        let (status, _) = self
            .request("/mcp", Some(frame("tools/list", json!({}), 1)), None)
            .await?;
        ensure!(
            status == StatusCode::UNAUTHORIZED,
            "server admitted anonymous MCP request"
        );
        self.rpc("/mcp", PRIMARY, "server/discover", json!({}))
            .await?;
        let all = self.rpc("/mcp", PRIMARY, "tools/list", json!({})).await?;
        for backend in crate::request::CASES {
            ensure_tools(&all, backend)?;
            let path = format!("/mcp-{backend}/");
            let list = self.rpc(&path, PRIMARY, "tools/list", json!({})).await?;
            for name in crate::request::CASES {
                ensure!(
                    ensure_tools(&list, name).is_ok() == (name == backend),
                    "dedicated route advertised the wrong backends"
                );
            }
            self.ensure_call(backend, &path)
                .await
                .with_context(|| format!("tool call for {backend}"))?;
        }
        self.ensure_isolation().await
    }

    pub(super) async fn rpc(
        &self,
        path: &str,
        key: &str,
        method: &str,
        params: Value,
    ) -> anyhow::Result<Value> {
        let (status, bytes) = self
            .request(path, Some(frame(method, params, 2)), Some(key))
            .await?;
        ensure!(
            status == StatusCode::OK,
            "authenticated MCP request failed ({status})"
        );
        decode(&bytes, 2)
    }

    pub(super) async fn call(
        &self,
        path: &str,
        key: &str,
        name: &str,
        args: Value,
    ) -> anyhow::Result<Value> {
        let result = self
            .rpc(
                path,
                key,
                "tools/call",
                json!({"name":name,"arguments":args}),
            )
            .await?;
        ensure!(
            result["isError"] != true
                && result["content"].as_array().is_some_and(|v| !v.is_empty()),
            "tool returned an error or no content"
        );
        Ok(result)
    }
}
