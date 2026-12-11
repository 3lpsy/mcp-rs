PRAGMA foreign_keys=ON;
PRAGMA journal_mode=WAL;

CREATE TABLE IF NOT EXISTS owners (id TEXT PRIMARY KEY, label TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS workspaces (
  id TEXT PRIMARY KEY, owner TEXT NOT NULL, name TEXT NOT NULL,
  is_default INTEGER NOT NULL DEFAULT 0, archived INTEGER NOT NULL DEFAULT 0,
  UNIQUE(owner,id)
);
CREATE UNIQUE INDEX IF NOT EXISTS workspace_names ON workspaces(owner,name COLLATE NOCASE) WHERE archived=0;
CREATE UNIQUE INDEX IF NOT EXISTS default_workspace ON workspaces(owner) WHERE is_default=1;
CREATE TABLE IF NOT EXISTS credentials (
  id TEXT PRIMARY KEY, owner TEXT NOT NULL, workspace TEXT NOT NULL, kind TEXT NOT NULL CHECK(kind IN ('key','grant')),
  label TEXT NOT NULL, seeded INTEGER NOT NULL DEFAULT 0, scopes TEXT NOT NULL,
  client TEXT, resource TEXT, offline INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, expires INTEGER, revoked INTEGER,
  FOREIGN KEY(owner,workspace) REFERENCES workspaces(owner,id)
);
CREATE INDEX IF NOT EXISTS credentials_by_owner ON credentials(owner,workspace);
CREATE TABLE IF NOT EXISTS tokens (
  digest TEXT PRIMARY KEY, credential TEXT NOT NULL REFERENCES credentials(id),
  kind TEXT NOT NULL CHECK(kind IN ('key','access','refresh','code')),
  expires INTEGER, consumed INTEGER, redirect TEXT, challenge TEXT
);
CREATE INDEX IF NOT EXISTS tokens_by_credential ON tokens(credential);
CREATE TABLE IF NOT EXISTS audit (
  id INTEGER PRIMARY KEY, at INTEGER NOT NULL, owner TEXT NOT NULL, workspace TEXT, credential TEXT,
  operation TEXT NOT NULL, outcome TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS audit_by_owner ON audit(owner,id);
CREATE TABLE IF NOT EXISTS form_requests (
  digest TEXT PRIMARY KEY, owner TEXT NOT NULL, purpose TEXT NOT NULL, expires INTEGER NOT NULL
);
