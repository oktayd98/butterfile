# Butterfile

An SFTP file manager and terminal for Windows and macOS. The Windows version is in development; adding servers, browsing, moving, uploading and downloading files, and the terminal work. The app is in English only.

**Download for Windows:** [Butterfile-setup-x64.exe](https://github.com/oktayd98/butterfile/releases/latest/download/Butterfile-setup-x64.exe). What has not been tested yet is in the [release notes](https://github.com/oktayd98/butterfile/releases/latest).

## Setting up a new computer

1. Install Git, Rust and Node.js (on Windows: `winget install Git.Git`, `winget install Rustlang.Rustup` and `winget install OpenJS.NodeJS.LTS`).
2. On Windows, install Visual Studio Build Tools with the "Desktop development with C++" option. Windows 11 comes with WebView2. On macOS, run `xcode-select --install` instead.
3. Clone the repository into a folder with a short path, such as `C:\src\butterfile`. On long paths the Windows linker hits the 260-character limit.
4. Install the Tauri command: `cargo install tauri-cli --version "^2" --locked`
5. Download the UI packages: `npm install --prefix app`
6. Run `cargo test` for the tests and `cargo tauri dev` to open the app. The first build takes a long time and uses a few GB.

To try the app without a real server, start it with its built-in demo server. In this mode settings and passwords are kept in memory only:

```powershell
cargo tauri dev --features demo-server
```

Release build (`target/release/butterfile.exe`):

```powershell
cargo tauri build --no-bundle
```

Windows installer (`target/release/bundle/nsis`). It installs for the current user without administrator rights. The first run downloads the NSIS packaging tool into `target/.tauri`:

```powershell
cargo tauri build --bundles nsis
```

To publish a release, set the version in `app/src-tauri/tauri.conf.json`, write `docs/releases/v<version>.md`, and push the tag `v<version>`. GitHub then builds the installer and publishes it (`.github/workflows/release.yml`).

Saved servers and approved host keys are in `%APPDATA%\app.butterfile\settings.json`; passwords are in Windows Credential Manager. The project has not been built or tried on macOS yet.

## What is where

- `CLAUDE.md`: project rules for Claude
- `docs/product.md`: scope, screen layout and decisions
- `docs/measurements.md`: memory and speed measurements
- `crates/butterfile-core`: connection, SFTP, terminal, transfer queue, local folders, settings and password vault. Does not depend on Tauri
- `crates/butterfile-dragout`: dragging to Explorer
- `crates/butterfile-test-server`: in-memory demo server; not part of the product
- `app/src-tauri`: Tauri shell, `app/src`: Svelte UI
- `app/e2e`: scripts that drive and measure the app in a real window

The prototype, the first measurements and the design sources are in a separate repository: `oktayd98/butterfile-prototype`.

## Open points (December 23, 2026)

- All decisions in `docs/product.md` are approved. Decision 12 (macOS window) is not built yet.
- Tauri 2 is approved. Dragging to Finder on macOS has not been tried; if it fails, the decision is reviewed.
- Work started with Svelte; the user has not explicitly approved it.
- Moving within the server never merges folders with the same name; it stops before moving anything.
- The installer is not signed, so Windows is expected to warn about it when it is downloaded from the internet. Installing with it works on Windows 11.
- Deleting on the server is final; there is no trash. The app always asks first.
- Creating, renaming and deleting work on the server only, not in the panel with the computer's files.
- A paused job keeps its place among the two jobs that run at the same time.
- The panel with the computer's files does not follow changes made by other apps; F5 refreshes it.
- A real server was tried only on the same computer: OpenSSH 9.0 from Git for Windows, logging in with Ed25519 and RSA keys. A distant server, a password login on OpenSSH and OpenSSH on Linux have not been tried; slow links were only simulated.
  To run these tests against another server, see the first lines of `crates/butterfile-core/tests/openssh.rs` and `app/e2e/openssh.mjs`.
- The trademark and the domain name have not been registered.
