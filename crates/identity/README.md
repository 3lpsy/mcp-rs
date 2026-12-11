# MCP identity store

SQLite holds workspace ownership, credential digests, scoped OAuth grants and audit metadata.
Pass a database path in a private state directory. All registered keys, code exchanges,
revocation and form consumption use database transactions. Authorization is checked on
each protected request.

`mcp-orm` defines the SQLite entities. `mcp-queries` supplies typed lookups and
cursor-based operator pages. `mcp-migrations` applies ordered schema changes under
a SQLite writer transaction. Opening a 0.4.0 database keeps its IDs, token digests
and grant history. New databases receive the same constraints and indexes.

Users are keyed by OIDC issuer and subject. Local service identities use a separate
namespace. Workspaces have immutable opaque IDs. Renaming a workspace leaves its data
in place. A named workspace can be archived after its active credentials expire or are
revoked. Its ID is never recycled and archiving does not delete files.

Call `seed_named` at process startup for each configured seed. Omitting a seed later
leaves its existing row usable. Revocation takes effect immediately. If its environment
entry still exists at the next startup, the key is re-enabled with the configured scopes.
Remove the environment entry to keep it revoked. A seed cannot change owner or workspace.

The audit log stores registered operation names, timestamps, outcomes and credential,
workspace and owner references. It retains about 50,000 entries. No API key, OAuth token,
tool argument or tool result is stored in that log.
