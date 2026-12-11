use anyhow::Result;
use axum::{Json, Router, routing::get};
use serde_json::json;
use tokio::{net::TcpListener, task::JoinHandle};

pub(crate) struct Upstream {
    pub port: u16,
    worker: JoinHandle<std::io::Result<()>>,
}

impl Upstream {
    pub async fn start() -> Result<Self> {
        let routes = Router::new()
            .route("/api/v1/namespaces/fixture/pods", get(async || Json(json!({"kind":"PodList","apiVersion":"v1","items":[]}))))
            .route("/api/v1/labels", get(async || Json(json!({"status":"success","data":["runtime_label"]}))))
            .route("/search", get(async || Json(json!({"query":"runtime","results":[{"title":"Runtime fixture","url":"https://example.invalid/fixture","content":"fixture"}]}))));
        let socket = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let port = socket.local_addr()?.port();
        let worker = tokio::spawn(async move { axum::serve(socket, routes).await });
        Ok(Self { port, worker })
    }
}

impl Drop for Upstream {
    fn drop(&mut self) {
        self.worker.abort();
    }
}
