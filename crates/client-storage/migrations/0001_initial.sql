CREATE TABLE environments (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  color TEXT,
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE workspaces (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  active_environment_id TEXT REFERENCES environments(id) ON DELETE SET NULL
);

CREATE TABLE collections (
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE folders (
  id TEXT PRIMARY KEY,
  collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  parent_id TEXT REFERENCES folders(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE requests (
  id TEXT PRIMARY KEY,
  collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  folder_id TEXT REFERENCES folders(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  method TEXT NOT NULL,
  url TEXT NOT NULL,
  spec_json TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE secrets (
  id TEXT PRIMARY KEY,
  nonce BLOB NOT NULL,
  ciphertext BLOB NOT NULL
);

-- workspace_id NULL: global. environment_id NULL: tüm ortamlar.
CREATE TABLE variables (
  id TEXT PRIMARY KEY,
  workspace_id TEXT REFERENCES workspaces(id) ON DELETE CASCADE,
  environment_id TEXT REFERENCES environments(id) ON DELETE CASCADE,
  key TEXT NOT NULL,
  value TEXT,
  secret_id TEXT REFERENCES secrets(id),
  enabled INTEGER NOT NULL DEFAULT 1,
  CHECK ((value IS NULL) <> (secret_id IS NULL))
);

CREATE TABLE tabs (
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  request_id TEXT REFERENCES requests(id) ON DELETE SET NULL,
  draft_json TEXT,
  is_active INTEGER NOT NULL DEFAULT 0,
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE history (
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  request_id TEXT REFERENCES requests(id) ON DELETE SET NULL,
  request_json TEXT NOT NULL,
  status INTEGER,
  error TEXT,
  duration_ms INTEGER,
  size_bytes INTEGER,
  response_headers_json TEXT,
  body_path TEXT,
  created_at INTEGER NOT NULL
);

CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

-- SQLite'ta NULL'lar birbirinden farklı sayıldığı için COALESCE gerekir.
CREATE UNIQUE INDEX ux_variables_scope
  ON variables (COALESCE(workspace_id, ''), COALESCE(environment_id, ''), key);
CREATE INDEX ix_collections_workspace ON collections (workspace_id, sort_order);
CREATE INDEX ix_folders_collection ON folders (collection_id, parent_id, sort_order);
CREATE INDEX ix_requests_collection ON requests (collection_id, folder_id, sort_order);
CREATE INDEX ix_history_workspace ON history (workspace_id, created_at DESC);
