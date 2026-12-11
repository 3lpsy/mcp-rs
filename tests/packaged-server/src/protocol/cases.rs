use super::{
    PRIMARY, Protocol, SECOND,
    frames::{ensure_tools, frame},
};
use anyhow::{Result, ensure};
use reqwest::StatusCode;
use serde_json::json;

impl Protocol {
    pub(super) async fn ensure_call(&self, backend: &str, path: &str) -> Result<()> {
        let (tool, args) = match backend {
            "filesystem" => (
                "write_file",
                json!({"session_id":"runtime","path":"example.txt","content":"owner-one-marker"}),
            ),
            "memory" => (
                "create_entities",
                json!({"entities":[{"name":"owner-one-marker","entityType":"fixture","observations":[]}]}),
            ),
            "time" => ("get_current_time", json!({"timezone":"America/Chicago"})),
            "k8s" => ("pods_list", json!({"namespace":"fixture"})),
            "litellm" => ("list_my_keys", json!({})),
            "prometheus" => ("list_label_names", json!({})),
            "searxng" => ("search", json!({"query":"runtime"})),
            "openobserve" => {
                // Exercise its real tool validator while keeping the HTTPS upstream offline.
                self.rejected_call(
                    path,
                    PRIMARY,
                    "list_streams",
                    json!({"limit":0}),
                    "limit must be between",
                )
                .await?;
                return Ok(());
            }
            _ => anyhow::bail!("unknown runtime backend"),
        };
        let result = self.call(path, PRIMARY, tool, args).await?;
        match backend {
            "prometheus" => ensure!(
                result.to_string().contains("runtime_label"),
                "missing mock label"
            ),
            "searxng" => ensure!(
                result.to_string().contains("Runtime fixture"),
                "missing mock search result"
            ),
            _ => {}
        }
        Ok(())
    }

    pub(super) async fn ensure_isolation(&self) -> Result<()> {
        let list = self.rpc("/mcp", SECOND, "tools/list", json!({})).await?;
        for scope in crate::request::CASES {
            ensure!(
                ensure_tools(&list, scope).is_ok() == matches!(scope, "filesystem" | "memory"),
                "limited key saw another scope"
            );
        }
        let primary = self.call("/mcp", PRIMARY, "read_graph", json!({})).await?;
        let second = self.call("/mcp", SECOND, "read_graph", json!({})).await?;
        ensure!(
            primary.to_string().contains("owner-one-marker")
                && !second.to_string().contains("owner-one-marker"),
            "workspace graph isolation failed"
        );
        let args = json!({"session_id":"runtime","path":"example.txt"});
        let first = self
            .call("/mcp", PRIMARY, "read_file", args.clone())
            .await?;
        ensure!(
            first.to_string().contains("owner-one-marker"),
            "own file missing"
        );
        self.rejected_call(
            "/mcp",
            SECOND,
            "read_file",
            args,
            "file not found: example.txt",
        )
        .await?;

        let hidden = self
            .rejected_call(
                "/mcp",
                SECOND,
                "get_current_time",
                json!({}),
                "unknown tool",
            )
            .await?;
        let unknown = self
            .rejected_call(
                "/mcp",
                SECOND,
                "missing_runtime_tool",
                json!({}),
                "unknown tool",
            )
            .await?;
        ensure!(
            hidden == unknown,
            "unknown and out-of-scope tools gave different responses"
        );

        let (status, _) = self
            .request(
                "/mcp-time/",
                Some(frame("tools/list", json!({}), 5)),
                Some(SECOND),
            )
            .await?;
        ensure!(
            status == StatusCode::FORBIDDEN,
            "dedicated out-of-scope route did not return 403"
        );
        Ok(())
    }
    async fn rejected_call(
        &self,
        path: &str,
        key: &str,
        tool: &str,
        arguments: serde_json::Value,
        expected: &str,
    ) -> Result<(StatusCode, serde_json::Value)> {
        const ID: u64 = 4;
        let (status, bytes) = self
            .request(
                path,
                Some(frame(
                    "tools/call",
                    json!({"name": tool, "arguments":arguments}),
                    ID,
                )),
                Some(key),
            )
            .await?;
        let reply: serde_json::Value = serde_json::from_slice(&bytes)?;
        ensure!(
            reply["jsonrpc"] == "2.0" && reply["id"] == ID,
            "wrong error response identity"
        );
        let matches = if let Some(error) = reply.get("error") {
            matches!(status, StatusCode::OK | StatusCode::BAD_REQUEST)
                && reply.get("result").is_none()
                && error["code"] == -32602
                && error["message"]
                    .as_str()
                    .is_some_and(|text| text.contains(expected))
        } else {
            status == StatusCode::OK
                && reply["result"]["isError"] == true
                && reply["result"]["content"].as_array().is_some_and(|parts| {
                    parts.iter().any(|v| {
                        v["type"] == "text"
                            && v["text"]
                                .as_str()
                                .is_some_and(|text| text.contains(expected))
                    })
                })
        };
        ensure!(
            matches && !reply.to_string().contains("owner-one-marker"),
            "unexpected tool denial"
        );
        Ok((status, reply))
    }
}
