# mcp-orm

SeaORM entities for the credential store: owners, workspaces, credentials (keys and grants),
credential scopes, tokens, pending form requests and the audit log. `begin_write` opens an
immediate SQLite transaction, which takes the writer before reading state used to authorize
or issue a credential.
