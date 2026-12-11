# MCP operator and OAuth routes

Mount this router on the configured HTTPS public origin. MCP clients discover the local
authorization server from the protected-resource metadata for their exact endpoint.
Each enabled `/mcp-<backend>` endpoint offers its own backend scope. The aggregate
`/mcp` endpoint offers all enabled scopes. A trailing slash is part of the resource
identifier. Register each public client’s ID and exact callback URLs. Clients send
their resource URI and S256 PKCE challenge with the authorization request. Codes
and refresh tokens stay bound to that URI. Clients can request `offline_access`
when they also request backend access.

Sign-in uses the configured Zitadel client, its secret and its project ID from mounted
files. Register `/auth/oidc/callback` on this server's origin with the provider. The
client must support confidential authorization-code flow, S256 and RS256 ID tokens.
UserInfo must include the configured operator role under the exact project-specific
role claim. Management and consent recheck the subject and role before showing data
or accepting a form.

The operator can inspect and revoke credentials across users and read the sanitized
audit feed. Key issuance and grant consent bind to a workspace owned by the signed-in
user. The browser stores a short-lived Secure HttpOnly session cookie. A restart drops
browser sessions and unfinished approvals. Durable credentials and accepted grants
remain in SQLite. PKCE codes are single-use; refresh tokens rotate by default unless a client sets
`rotate_refresh_tokens = false`, and reuse of a consumed credential revokes its grant.

Access tokens expire within one hour and before the grant deadline. Selecting a lifetime
applies to the grant as a whole. Use the Grants page or revocation endpoint to cancel it
immediately. Grant issuance requires the project role, and removing a browser session’s
role prevents further management and consent.

Pages send `Referrer-Policy: no-referrer`. The consent page sends `same-origin` instead,
because a browser posts a form with `Origin: null` under `no-referrer` and every form post
must carry this server's origin. A refused browser request gets a 403 page that states its
cause, and the server logs a warning with a stable `cause` field: `submission_origin`,
`no_session`, `role_missing`, `role_unconfirmed`, `sign_in_issuer`, `sign_in_binding` or
`sign_in_exchange`.

A rejected authorization request answers `invalid_request` with an `error_description`
that names the failed check and repeats no request value. The server logs it with
`cause=authorize_invalid`.

`/authorize` and `/token` reach the same handlers as `/oauth/authorize` and `/oauth/token`,
for clients that cannot read the metadata and fall back to the default OAuth paths.
