use std::{future::Future, net::SocketAddr, time::Duration};

use axum::{Router, extract::ConnectInfo, http::Request};
use hyper::body::Incoming;
use hyper_util::{rt::TokioIo, server::conn::auto::Builder, service::TowerToHyperService};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use crate::Lifecycle;

pub struct ShutdownBudget {
    pub drain: Duration,
    pub cancellation: Duration,
}

impl Default for ShutdownBudget {
    fn default() -> Self {
        Self {
            drain: Duration::from_secs(5),
            cancellation: Duration::from_secs(2),
        }
    }
}

/// The router with each request's `ConnectInfo`, which decides whether a `traceparent` is trusted.
fn with_peer(
    router: Router,
    peer: SocketAddr,
) -> impl tower::Service<
    Request<Incoming>,
    Response = axum::response::Response,
    Error = std::convert::Infallible,
    Future: Send,
> + Clone {
    tower::util::MapRequest::new(router, move |mut request: Request<Incoming>| {
        request.extensions_mut().insert(ConnectInfo(peer));
        request
    })
}

pub async fn run(
    mut listener: TcpListener,
    app: Router,
    lifecycle: Lifecycle,
    shutdown: impl Future<Output = ()>,
    budget: ShutdownBudget,
) -> std::io::Result<()> {
    let drain = CancellationToken::new();
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            biased;
            _ = &mut shutdown => break,
            (stream, peer) = axum::serve::Listener::accept(&mut listener) => {
                let router = with_peer(app.clone(), peer);
                let executor = lifecycle.clone();
                let stopping = drain.clone();
                lifecycle.spawn(async move {
                    let mut builder = Builder::new(executor);
                    builder.http2().enable_connect_protocol();
                    let connection = builder.serve_connection_with_upgrades(
                        TokioIo::new(stream), TowerToHyperService::new(router),
                    );
                    tokio::pin!(connection);
                    tokio::select! {
                        result = &mut connection => { let _ = result; },
                        _ = stopping.cancelled() => {
                            connection.as_mut().graceful_shutdown();
                            let _ = connection.await;
                        }
                    }
                });
            }
        }
    }
    // No new connection or protocol child may survive forced cancellation and tracker closure.
    drop(listener);
    drop(app);
    drain.cancel();
    if tokio::time::timeout(budget.drain, lifecycle.wait())
        .await
        .is_err()
    {
        tracing::warn!("HTTP shutdown drain deadline reached");
    }
    lifecycle.cancel();
    tokio::time::timeout(budget.cancellation, lifecycle.wait())
        .await
        .map_err(|_| {
            tracing::error!(
                unfinished_scopes = lifecycle.pending(),
                "HTTP cancellation deadline reached"
            );
            std::io::Error::other("HTTP cancellation did not finish within its deadline")
        })?;
    Ok(())
}
