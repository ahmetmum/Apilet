[Türkçe](ROADMAP.md) | **English**

# Apilet Roadmap

This is a translation. If the two versions differ, the [Turkish version](ROADMAP.md) is authoritative.

## 1. Folder structure

```
crates/
  client-core/      # models, variable resolution, error types
  client-http/      # HttpEngine, Reqwest implementation, redirects, cancellation
  client-auth/      # Basic, Bearer, API key, Kerberos (SSPI)
  client-storage/   # rusqlite, migrations, repositories, secret encryption
src-tauri/          # Tauri commands, application state, packaging
src/
  app/              # layout, theme, shortcuts
  features/
    workspaces/  collections/  request/  response/
    environments/  history/  settings/
  shared/
    i18n/           # t() and the English dictionary
    ipc/            # the single invoke point and generated types
    ui/             # shared components
```

Dependency direction: `src-tauri` -> `client-http`, `client-auth`, `client-storage` -> `client-core`.

## 2. Core decisions

| Topic | Decision |
|---|---|
| Main data source | SQLite in WAL mode, with a separate writer thread |
| Identifiers | UUID v7, TEXT |
| Request content | `spec_json`, which contains a `version` field |
| Large responses | Anything over 1 MB streams to a temporary file; the UI reads it in chunks |
| Redirects | Reqwest's own handling is off; we follow the chain ourselves |
| TLS | Windows certificate store, optional additional CA file; verification can be turned off per request |
| Secrets | AES-256-GCM; the master key is in the operating system's vault |
| WebView2 | Two packages: standard (`embedBootstrapper`, downloaded from Microsoft if missing) and offline (`offlineInstaller`) |
| Language | Turkish and English, without a new dependency. The source text is Turkish: `t("…")` with `shared/i18n/en.ts` in React, `tr!("…", "…")` in Rust |
| HTML preview | Sandboxed iframe with scripts disabled |

### Variable precedence

From highest to lowest:

1. Workspace, specific to the selected environment
2. Workspace, all environments
3. Global, specific to the selected environment
4. Global, all environments

A disabled variable is ignored and the value from the next layer down applies. A value can
refer to another variable; a cycle produces an error. Unresolved variables are listed
together and the request is not sent.

### Secrets

Windows Credential Manager accepts 2560 bytes per entry, which is too small for long JWTs.
It therefore holds only a master key. Secrets are encrypted with that key using AES-256-GCM
and kept in the `secrets` table. Every record uses a new nonce.

### Kerberos

- The current Windows session is used; no password is requested.
- SSPI `Negotiate` package; the connection is pinned to HTTP/1.1.
- The default SPN is `HTTP/<host>` and can be changed per request.
- The generated token is checked before it is sent; if it contains `NTLMSSP`, the request is stopped.
- Delegation is off by default.
- The interface reserves a place for channel binding.
- On systems other than Windows, a "not supported" error is returned.

## 3. Database schema

```sql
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

-- workspace_id NULL: global. environment_id NULL: all environments.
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

-- SQLite treats NULLs as distinct, so COALESCE is needed.
CREATE UNIQUE INDEX ux_variables_scope
  ON variables (COALESCE(workspace_id, ''), COALESCE(environment_id, ''), key);
CREATE INDEX ix_collections_workspace ON collections (workspace_id, sort_order);
CREATE INDEX ix_folders_collection ON folders (collection_id, parent_id, sort_order);
CREATE INDEX ix_requests_collection ON requests (collection_id, folder_id, sort_order);
CREATE INDEX ix_history_workspace ON history (workspace_id, created_at DESC);
```

`PRAGMA foreign_keys = ON` is run on every connection. The application cleans up orphaned
`secrets` records and body files that have dropped out of history.

## 4. Phases

### Phase 1: Skeleton

- [x] Cargo workspace, four crates, Tauri 2 and React project
- [x] Type generation with ts-rs and a sample end-to-end command
- [x] Migration infrastructure and the first schema
- [x] Variable resolution function
- [x] Empty application layout, dark and light themes
- [x] Strict CSP, the minimum Tauri permissions needed, bundled fonts and icons
- [x] Offline Windows installer

**Acceptance:**
- Tests pass for the four layers in section 2, disabled variables, missing variables and cycles.
- Migrations run without problems on an empty database and on the second launch.
- The package installs and opens on a Windows machine with no internet access.
- Startup time and idle memory (including WebView2 processes) are measured and recorded below.

**Status (2026-12-24):** Everything except the third criterion was verified. The package was
built, installed and opened on the development machine; it has not yet been tried on a machine
without WebView2 and internet access. The phase is complete once that test is done.

### Phase 2: Requests, responses and Kerberos

- [x] `HttpEngine`, method, URL, parameters and headers
- [x] JSON, text, form and multipart bodies
- [x] Cancellation, timeout, redirect chain
- [x] Response: status, time, size, headers, JSON and raw views
- [x] Streaming large responses to a file and reading them in chunks
- [x] Proxy, Windows certificate store, additional CA
- [x] Basic, Bearer, API key
- [x] Kerberos: a small trial program first, then integration

**Acceptance:**
- Success, timeout, cancellation and redirect tests pass against a local test server.
- `Authorization` is not sent when redirected to a different origin.
- A 50 MB response does not freeze the interface.
- Kerberos returns `200` from a real internal service on a domain-joined machine.
- On a fallback to NTLM, the request stops with a clear error.

Nothing is saved in this phase; credentials are held only in memory.

**Status (2026-12-24):** All criteria were verified except Kerberos returning `200` from a real
internal service. That test was not possible because the development machine is not joined to a
domain; the phase is complete once it is done. Token generation can be tried on its own with
`cargo run -p client-auth --example negotiate -- HTTP/<host>`.

- 50 MB response (local server, release): downloaded in 0.4 s; the longest frame gap was
  37 ms while loading and 26 ms while moving between chunks.
- NTLM fallback was tried with real SSPI on a machine outside a domain: nothing was sent to the server.
- Known limitation: automatic configuration scripts (PAC) in the system proxy settings are not supported.

### Phase 3: Persistence

- [x] Secret encryption (completed before saving)
- [x] Creating, changing and deleting workspaces
- [x] Collection, folder and request tree; drag-and-drop ordering
- [x] Restoring tabs and unsaved drafts
- [x] History and a retention limit
- [x] Console: the flow of requests in the session; for every step, the headers actually sent and
      the DNS, connection, TLS, waiting and download times. Kept only in memory, with secrets masked
- [x] Turning off SSL verification per request (on by default)
- [x] JSON backup and restore (excluding secrets)

**Acceptance:**
- Tabs and drafts come back after the application is forcibly closed.
- Restoring a backup into an empty database produces the same tree.
- The test secret does not appear as plain text in the database, history, logs or backup.
- The console shows every step of a redirected request with its outgoing headers and timings;
  credentials appear masked.

**Status (2026-12-24):** All four acceptance criteria were verified in the real application with a
release build: the process was forcibly terminated, every file in the data folder was scanned for
the secret, and the backup was restored into an empty database. The SSL option was added later and
verified with automated tests. Dragging with a mouse in the real application and the Phase 3
memory measurement have not been done yet.

- The master key is in Windows Credential Manager (`Apilet`), or in Secret Service on Linux. If group policy has turned off Credential Manager on Windows, the key is kept in the `master.key` file next to the database, encrypted for the user account (DPAPI); administrator rights are not needed.
  Secrets are encrypted with AES-256-GCM. If the vault is unavailable, records containing secrets
  are not written and an error is shown.
- Fields treated as secrets: auth values, user information in the URL, and header, parameter and
  form fields whose names look like secrets (`token`, `cookie`, `api-key`, `password`...).
- Known limitation: a password typed into a JSON or text body cannot be recognized; it is saved
  as plain text with the request.
- Known limitation: a value in a header or parameter whose name does not look like a secret is
  also plain text.
- Credentials are not written to history. Response bodies up to 1 MB are stored encrypted under
  `bodies/`; larger ones are not saved. The default limit is 500 records per workspace.
- Drafts are saved every 300 ms; at most that much is lost on a forced close.

### Phase 4: Environments and variables

- [x] Global environments and their colors
- [x] Global and workspace variables, secret variables
- [x] `{{variable}}` in URL, header, body and auth fields
- [x] Showing the value and its layer on hover
- [x] Remembering the selected environment per workspace

**Acceptance:**
- A workspace value overrides a global value with the same name.
- With an unresolved variable, the request is not sent and the missing names are listed.

**Status (2026-12-24):** The acceptance criteria were verified with automated tests. Not yet tried
in the real application window.

- A variable name consists of letters, digits, dots, hyphens and underscores.
- References are also resolved in the proxy address, additional CA path, form and multipart fields.
  Disabled rows are not sent, so a missing variable there does not stop the request.
- Secret values are not sent to the interface; they are masked in tooltips, the console, history and
  error text. A variable named like `token` or `password` is saved as secret even if not marked.
- A field containing only a reference, such as `Bearer {{token}}`, is not treated as a secret; it is
  visible in history and backups.
- History stores the unresolved form of the request; if a record is later opened and sent, the
  values at that moment are used.
- The backup format moved to version 2 (environments and variables); version 1 backups can still be
  restored. Secret variables arrive without values, and requests that use them are not sent until
  the values are entered.

### Phase 5: Import and export

- [x] OpenAPI 3.x and Swagger 2.0, from a file or an intranet address
- [x] Pasting cURL and copying as cURL
- [x] Postman Collection v2.1
- [x] Search with `Ctrl+K`
- [x] Exporting a single collection to a file without secrets and importing it back (added on request, 2026-12-25)
- [x] Turning a request into C#, Java, Python and Node.js code (added on request, 2026-12-26)
- [x] Docs tab: OpenAPI/Swagger descriptions, field types and example responses (added on request, 2026-12-26)
- [x] Warning for values that do not fit the documented type (added on request, 2026-12-26)

**Acceptance:**
- A working collection is created from the `swagger.json` file of a real internal service.
- Unsupported Postman fields (such as scripts) are reported, not silently dropped.

**Status (2026-12-24):** The code is complete. The second criterion was verified with automated
tests. The first was tried only with a local test server (fetching from an address, importing,
sending a request); a test with the `swagger.json` of a real internal service is pending. Not tried
in the real application window, and the Phase 5 memory and startup measurements were not made.

- Only JSON is read; YAML and HTML produce a clear error. No new dependency was added.
- Everything that could not be imported (scripts, unsupported authentication, external `$ref`,
  descriptions) is listed at the end of the import. External `$ref` addresses are not read automatically.
- A collection file (`apilet-collection`, version 1) carries the values that the variables it uses
  have in the selected environment. Secrets and local file paths are not written; this is reported on import.
- The server address is written to the `baseUrl` variable. Existing variables do not change; if the
  name is in use with another value, a new name such as `baseUrl2` is given.
- A path parameter without an example stays as `{{id}}`; the request is not sent until it has a value.
- Tokens and passwords are added as empty secret variables.
- A cURL command is pasted into the URL box (Bash and cmd syntax). The copied command is for Bash;
  secrets are masked unless explicitly requested.
- Code generation is in `client-core/src/codegen`, with three methods per language. Variables are
  resolved and secrets are masked unless explicitly requested. A setting the method does not support
  (such as an additional CA file in Java) is written as a comment at the top of the code.
- The generated code was actually run for 14 sample requests (.NET 11, Java 23, Python 3.15,
  Node.js 26), and the requests that reached a local server were compared. Kerberos code was not tried.
- The documentation is in the `docs_json` column of the request (migration 0002). It travels with the
  collection file and the backup. It is read-only and Markdown is not rendered. At most 200 fields
  per body and 64 KB of example per response are kept. Requests imported earlier have none.
- For a response without a written example, one is generated from the schema and marked as such.
- The type warning covers URL parameters, headers, form fields and JSON bodies; it does not block
  sending. Values that are empty or contain a variable reference are not checked, nor are path parameters.
- General descriptions of the document and its tags, and Postman descriptions, are not imported; this is reported.
- The Docs tab was reviewed in a browser with sample data; it was not tried in the real application window.
- `Ctrl+K` searches names, methods, addresses and folder paths in the open workspace.

### Interface language

- [x] English interface and a language picker in the top bar (added on request, 2026-12-25)

- The first launch picks Turkish if the system language is Turkish and English otherwise, and stores
  the choice.
- Error and import messages produced by Rust also use the selected language. A message already on
  screen is not translated when the language changes.
- Names given by the user and file formats do not depend on the language.
- Text missing from the dictionary is a compile error.
- Both languages were reviewed in a browser with the interface running on sample data; they have not
  been tried in the real application window.

### Window size

- [x] The window opens at the size it was closed with, centred on the screen (added on request, 2026-12-26)

- A window closed while maximized opens maximized; restoring it returns to its previous size.
- The position is not stored. If the stored size does not fit the screen, the window is shrunk to fit.
- The size is kept under the `window` key in the `settings` table; the schema did not change.
- The storage logic is tested; it has not been tried in the real application window.

### First launch

- [x] A four-step drawing of the general flow in the response area (added on request, 2026-12-26)

- Shown only in a workspace with no collections and no history; it goes away with the first request or collection.
- The drawing is in the code and uses the theme colours; no external file is loaded.
- Reviewed in a browser with sample data; it was not tried in the real application window.

### Loading view

- [x] A skeleton while waiting for the response and while the body loads (added on request, 2026-12-26)

- It does not appear for waits under 0.25 seconds, and stays still if reduced motion is turned on.
- It is not used for lists read from the local database.

### Settings and AI

- [x] A settings window and an optional OpenAI-compatible model server (added on request, 2026-12-26)

- AI buttons stay hidden until an address is set. The server is contacted only when the user presses a button.
- "What went wrong?" explains an error message or a 4xx/5xx response. "Generate sample data" suggests parameters
  and a body from the documentation; nothing is written to the request until the user applies it, and the
  request is never sent automatically.
- The outgoing text is shown first. Secret variables, credentials and fields with secret-like names are masked;
  a secret in an ordinarily named field cannot be recognised. At most the first 8,000 characters of the
  response body are included.
- The access key is stored encrypted like other secrets and is never returned to the interface.
- Not tried with a real model server; the flow is tested against a fake OpenAI-compatible server.

### Data folder

- [x] Choosing the folder for all data in Settings (added on request, 2026-12-26)

- The database, `bodies/` and `master.key` (if present) move together; the copy is checked before switching. The
  old database is not deleted; it stays in the old folder as `apilet-old-<time>.db`.
- A database already in the chosen folder is not overwritten or merged; it is opened.
- The choice is kept in `data-folder.txt` in the default folder. If the chosen folder cannot be reached, no empty
  database is created and a clear error is shown. 0.9.0 and earlier do not read this file; they use the default folder.
- Network folders are not accepted: SQLite's WAL mode is not reliable over a network.

### Installation packages

- [x] A small standard package and a separate offline package (added on request, 2026-12-26)

- The standard package is about 6 MB. If WebView2 is missing, the Microsoft installer embedded in the
  package downloads it. That connection is made by the setup program the user runs, not by the app.
- If WebView2 cannot be installed, setup stops and offers to open Microsoft's download page; the page
  opens only if the user agrees (`src-tauri/windows/hooks.nsh`).
- The offline package is built with `src-tauri/tauri.offline.conf.json` and downloads nothing.
- The message was checked with a test installer; installation on a computer without WebView2 was not tried.

### Later

mTLS, cookie management, assertions, WebSocket, gRPC, NTLM, scripts.

## 5. Targets and measurements

The targets are initial estimates, to be updated after the Phase 1 measurement.

| Measurement | Target | Phase 1 | Phase 3 | Phase 5 |
|---|---|---|---|---|
| Window opening | < 1 s | 0.65-0.86 s | | |
| Total idle memory | < 200 MB | 66 MB private / 302 MB total | | |
| Rust process only | < 30 MB | 4 MB private / 24 MB total | | |

Phase 1 measurement: release build, Windows 10 (19045), WebView2 159, 6 launches, memory taken
20 s after launch. The time runs from process start until the window is visible; the first launch
after a reboot was not measured. "Private" is memory the processes do not share; "total" is the sum
of working sets and counts pages shared between processes more than once. The installer is 288 MB,
most of which is the offline WebView2 installer.

### Known exception: WebView2 connection

At startup, the main WebView2 process connects to addresses owned by Microsoft on port 443. The
connection does not go through Chromium's network layer; the most likely source is the Microsoft
sign-in component (`oneauth.dll`). An InPrivate profile, `msLazyLoadOneAuthInWebView` and turning
off sign-in features were tried, and none of them stopped it. It was accepted on 2026-12-24 as an
exception to the "only requests started by the user" rule. Proxy discovery and external name
resolution by the interface were turned off. To block it completely, `msedgewebview2.exe` can be
restricted in the firewall; this also affects other applications that use the same WebView2.

## 6. Development environment

- Windows, Rust (MSVC), Visual Studio C++ Build Tools, Node.js LTS
- The first build needs internet access or an internal mirror for crates.io, npm and Tauri's
  NSIS/WebView2 downloads. It is the installed application that works offline, not the build process.
