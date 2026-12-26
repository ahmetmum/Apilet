<p align="right"><a href="README.md">Türkçe</a> | <b>English</b></p>

<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" alt="Apilet logo">
</p>

<h1 align="center">Apilet</h1>

<p align="center">
  A lightweight, fully offline desktop alternative to Postman.<br>
  No account, no sign-in, no sync, no telemetry.
</p>

![Apilet: collections, environment picker, request and response](docs/ekran-en.jpg)

![Apilet: window that turns a request into C# code, with the token masked](docs/ekran-kod-en.jpg)

![Apilet: Docs tab with the descriptions and field types from Swagger](docs/ekran-belge-en.jpg)

<sub>The 0.10.0 interface with sample data: the main window, the code generation window and the Docs tab. The interface is in English and Turkish; choose the language in the top bar.</sub>

## Why Apilet?

- **Your data stays on your computer.** The app makes only the requests you start; it has no update checks and no remote resources. The one exception is the [WebView2 note](#known-limitations) below.
- **It fits corporate networks.** It supports Kerberos with your Windows session, the Windows certificate store, an additional CA file and proxies.
- **Secrets are encrypted.** Tokens and passwords are stored with AES-256-GCM, and the master key is kept in the operating system's vault.

## Features

| Area | What you get |
|---|---|
| Requests | Parameters, headers, and JSON, text, form and multipart bodies |
| Authentication | Basic, Bearer, API key, Kerberos |
| Organization | Workspaces, collections, folders, tabs, history, search with `Ctrl+K` |
| Variables | `{{variable}}`, color-coded environments, global and workspace layers, secret variables |
| Import | Apilet collection, OpenAPI 3.x, Swagger 2.0 (JSON), Postman Collection v2.1, cURL |
| Docs | Descriptions, field types and example responses from OpenAPI and Swagger; a warning when a value does not fit the type |
| Export | A single collection or a JSON backup of all data; secrets are not written |
| Code generation | cURL, C# (HttpClient, RestSharp, Flurl), Java (HttpClient, OkHttp, Apache HttpClient 5), Python (requests, httpx, aiohttp), Node.js (fetch, axios, got); secrets are masked unless you ask for them |
| Data folder | The folder for all data can be chosen in Settings |
| AI (optional) | Explains errors and generates sample request data with your own OpenAI-compatible server; off until you enter an address |
| Language | English and Turkish interface; the first launch follows the system language |
| Inspection | A console that shows the headers and timings of every step and masks secrets |

## Download

Apilet 0.10.0, 64-bit Windows:

| Package | Size | When to use it |
|---|---|---|
| [Standard installer](https://github.com/ahmetmum/Apilet/releases/download/v0.10.0/Apilet_0.10.0_x64-setup.exe) | about 6 MB | With internet access. WebView2 is downloaded from Microsoft and installed only if the computer does not have it |
| [Offline installer](https://github.com/ahmetmum/Apilet/releases/download/v0.10.0/Apilet_0.10.0_x64-offline-setup.exe) | about 290 MB | Without internet access. WebView2 is included in the package |

Windows 11 and most up-to-date Windows 10 computers already have WebView2; the standard installer then downloads nothing. If WebView2 cannot be installed, setup stops and offers to open Microsoft's download page.

The package is not signed, so Windows SmartScreen may show a warning. The SHA-256 hash and release notes are on the [Releases](https://github.com/ahmetmum/Apilet/releases/tag/v0.10.0) page.

## Building from source

Requirements: Windows, [Rust](https://rustup.rs) (MSVC), Visual Studio C++ Build Tools, Node.js LTS.

```
npm ci
npx tauri dev
```

Installer:

```
npx tauri build                                                  # standard, about 6 MB
npx tauri build --config src-tauri/tauri.offline.conf.json       # offline, about 290 MB
```

The package is created under `target/release/bundle/nsis/`. Both commands use the same file name, so move the first package if you build both. Building requires internet access; the installed app works without it.

## Checks

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run typecheck
npm test
```

## Architecture

All HTTP traffic goes through Rust; the interface only calls Tauri commands.

```
crates/
  client-core/      models, variable resolution, import
  client-http/      sending requests, redirects, cancellation
  client-auth/      Basic, Bearer, API key, Kerberos
  client-storage/   SQLite, secret encryption, backup
src-tauri/          thin command layer and packaging
src/                React interface
```

Technologies: Rust, Tauri 2, Reqwest, SQLite, React, TypeScript, Tailwind, CodeMirror 6. Design decisions are in [ROADMAP.en.md](ROADMAP.en.md).

## Known limitations

- It is currently tested only on Windows. The architecture is cross-platform, but the Linux build has not been tried yet.
- Kerberos has yet to be tested against a real domain service.
- NTLM is deliberately not supported; if the server asks for it, a clear error is shown.
- WebView2 itself may connect to Microsoft addresses at startup. See [ROADMAP.en.md](ROADMAP.en.md#known-exception-webview2-connection) for details.

## Documentation

- [Wiki](https://github.com/ahmetmum/Apilet/wiki/Home-en): usage pages in Turkish and English
- [Technical guide](docs/guide.html) ([Türkçe](docs/kilavuz.html)): architecture, topology, installation and usage. Download the file and open it in a browser.
- [Roadmap](ROADMAP.en.md): design decisions, database schema and phases

## License

[MIT](LICENSE)
