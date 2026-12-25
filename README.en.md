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

<sub>Shown with sample data. The interface is in English and Turkish; choose the language in the top bar. The 0.5.1 package is Turkish only; the language choice comes with the next release.</sub>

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
| Export | A single collection, a cURL command, or a JSON backup of all data; secrets are not written |
| Language | English and Turkish interface; the first launch follows the system language |
| Inspection | A console that shows the headers and timings of every step and masks secrets |

## Download

[Apilet 0.5.1 installer](https://github.com/ahmetmum/Apilet/releases/download/v0.5.1/Apilet_0.5.1_x64-setup.exe) (64-bit Windows, about 290 MB)

The package is not signed, so Windows SmartScreen may show a warning. The SHA-256 hash and release notes are on the [Releases](https://github.com/ahmetmum/Apilet/releases/tag/v0.5.1) page.

## Building from source

Requirements: Windows, [Rust](https://rustup.rs) (MSVC), Visual Studio C++ Build Tools, Node.js LTS.

```
npm ci
npx tauri dev
```

Installer:

```
npx tauri build
```

The package is created under `target/release/bundle/nsis/`. It is about 290 MB because it includes the offline WebView2 installer. Building requires internet access; the installed app works without it.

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
- [Technical guide](docs/kilavuz.html): architecture, topology, installation and usage, in Turkish and English. Download the file and open it in a browser.
- [Roadmap](ROADMAP.en.md): design decisions, database schema and phases

## License

[MIT](LICENSE)
