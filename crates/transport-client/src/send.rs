use std::fmt;
use std::future::Future;

use mcp_trace_context::{Unit, note_peer, note_status, traceparent};

/// What an outbound call's log line may name of where it went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Peer {
    /// The host only: the path carries a tenant, a calendar or a page someone asked for.
    Host,
    /// The host and the path, for a fixed API path that holds nothing private.
    HostAndPath,
}

/// Why an exchange did not give its caller a value.
#[derive(Debug)]
pub enum Exchange<E> {
    /// No response arrived: connect, TLS, timeout or a broken stream. The error has no URL.
    Unsent(reqwest::Error),
    /// The caller's `read` refused the response or its body.
    Read(E),
}

/// What the unit's closing line says. Never the caller's own error text, which may quote a
/// tenant, a path or what the upstream answered.
enum Failure<E> {
    Unsent(reqwest::Error),
    Read(E),
}

impl<E> fmt::Display for Failure<E> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsent(error) => write!(out, "{error}"),
            Self::Read(_) => {
                out.write_str("the response was refused or its body could not be used")
            }
        }
    }
}

/// Sends one upstream request as the outbound `unit` and runs `read` on its response inside
/// the same unit, so the span holds the body's bounded read too. The span names the
/// destination kind, the line the peer, and a peer the operator runs that reads `traceparent`
/// is handed the trace. A transport error or an `Err` from `read` fails the span; a status the
/// operation does not expect is warned about on the line whatever `read` makes of it.
pub async fn exchange<T, E, F, Fut>(
    unit: Unit,
    request: reqwest::RequestBuilder,
    peer: Peer,
    read: F,
) -> Result<T, Exchange<E>>
where
    F: FnOnce(reqwest::Response) -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    let is_propagated = unit.operation().is_propagated();
    let call = async move {
        let (client, request) = request.build_split();
        let mut request = request.map_err(|error| Failure::Unsent(error.without_url()))?;
        let url = request.url();
        if let Some(host) = url.host_str() {
            let host = match url.port() {
                Some(port) => format!("{host}:{port}"),
                None => host.to_owned(),
            };
            note_peer(&host, (peer == Peer::HostAndPath).then_some(url.path()));
        }
        if is_propagated && let Some(parent) = traceparent().and_then(|value| value.parse().ok()) {
            request.headers_mut().insert("traceparent", parent);
        }
        let response = client
            .execute(request)
            .await
            .map_err(|error| Failure::Unsent(error.without_url()))?;
        note_status(response.status().as_u16());
        read(response).await.map_err(Failure::Read)
    };
    unit.run_result(call)
        .await
        .map_err(|failure| match failure {
            Failure::Read(error) => Exchange::Read(error),
            Failure::Unsent(error) => Exchange::Unsent(error),
        })
}
