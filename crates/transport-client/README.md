# mcp-transport-client

One HTTP client setup for every upstream call and test client. `http_client_builder` installs
the ring rustls provider and returns a `reqwest` builder; `tls_provider` is that provider,
which the server installs at startup.

`exchange(unit, request, peer, read)` sends one upstream request as an outbound traced unit
and runs `read`, the caller's bounded body read, inside it: a client span naming the destination
kind, one closing log line naming the peer (`Peer::Host`, or `Peer::HostAndPath` for a fixed API
path), and a `traceparent` header only for a destination `Operation::is_propagated` names. A
transport error or an `Err` from `read` fails the span; a status outside 2xx alone is warned
about on the line. The line never carries the caller's error text, and a transport error carries no URL.
