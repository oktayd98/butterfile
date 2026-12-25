# Butterfile

Butterfile is a fast, lightweight SFTP file manager with a built-in terminal. Your server's files and its command line are in one window, over one SSH connection.

![Butterfile with the computer's files on the left, the server's files on the right and a terminal below](docs/screenshot.png)

- **[Download for Windows](https://github.com/oktayd98/butterfile/releases/latest/download/Butterfile-setup-x64.exe)** (64-bit, installs without administrator rights)
- **[Download for macOS](https://github.com/oktayd98/butterfile/releases/latest/download/Butterfile-macos.dmg)** (macOS 14 or later, Apple silicon and Intel)

Neither is signed with a paid certificate yet, so both systems warn when you open it the first time. On Windows, click **More info**, then **Run anyway**. On macOS, try to open the app once, then go to System Settings, Privacy & Security, and click **Open Anyway**.

Butterfile is at an early stage. It works on Windows and macOS, but has been tried on only a few computers. See [what is missing](#what-is-missing) before relying on it.

## Features

- **Files:** browse, upload, download, move, rename, delete, and change permissions. Type or paste a path in the address bar to go straight there. Folders with 50,000 files open and scroll smoothly.
- **Open and edit:** double-click a file on the server to edit text with syntax colors, look at a picture, or play a video or sound, each in its own window.
- **Amazon S3:** open a bucket like a server, or connect to another service with the same interface.
- **Drag and drop:** between your computer and the server, between folders on the server, and to and from Explorer or Finder.
- **Terminal:** opens in the same window, on the same connection.
- **Transfers:** a queue with progress, pause, cancel and retry. If files exist already, you see both dates and sizes and choose: overwrite, overwrite only older files, or skip. A file gets its real name on the server only when it is complete.
- **Servers:** tabs for open connections, and colored groups so that you always see whether you are on production.
- **Themes:** dark, light, or the same as the system.
- **Updates:** new versions are installed by themselves when you close the app. You can turn this off in the settings.
- **Security:** log in with a password, an SSH key, or a one-time code that the server asks for. Secrets are kept in Windows Credential Manager or the macOS Keychain, never in the settings file. A new server's key needs your approval, and the connection stops if the key changes later.

## What is missing

- It was tried with one real server only: OpenSSH 9.0 on the same Windows 11 computer, with Ed25519 and RSA keys. Servers on Linux, servers over the internet, password and one-time code logins to a real server, and Windows 10 have not been tried. Slow connections were only simulated.
- The macOS version was tried on one Mac and worked there, including automatic updates and opening files.
- Deleting on the server is final; there is no trash. The app asks first.
- Changing the permissions of a folder does not change what is inside it.
- Moving never merges folders that have the same name.
- In the panel with your computer's files you cannot create, rename or delete, and it is refreshed with F5 only.
- Only text stored as UTF-8 can be edited, up to 20 MB. Which videos play depends on the system.
- On S3, folders cannot be renamed or moved yet, and neither can files over 5 GB. S3 was tried with one Amazon bucket; other S3 services were not tried.
- FTP and folder synchronization are not part of the first version.

## Contributing

Bug reports, trials on servers we have not tried, and pull requests are welcome.

- **Reporting a problem:** open an [issue](https://github.com/oktayd98/butterfile/issues) with the versions of Butterfile and of Windows or macOS, the server's software if you know it, what you did and what happened. Leave out passwords, private keys and server addresses.
- **Proposing a feature:** open an issue before writing code. [docs/product.md](docs/product.md) describes the scope, the screen layout and the decisions already made.
- **Sending a change:** fork the repository, make a branch from `master`, and open a pull request that says what changes and how you tested it. Keep one subject per pull request.

By sending a change you agree that it is published under the [MIT License](LICENSE), like the rest of Butterfile.

### Setting up

You need Git, [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) 22.12 or later.

- **Windows:** `winget install Git.Git Rustlang.Rustup OpenJS.NodeJS.LTS`, and Visual Studio Build Tools with the "Desktop development with C++" option. WebView2 comes with Windows 11.
- **macOS:** `xcode-select --install`

Then:

```sh
git clone https://github.com/oktayd98/butterfile.git
cd butterfile
npm ci --prefix app
cargo install tauri-cli --version "^2" --locked
cargo tauri dev --features demo-server
```

The last command opens the app with a built-in demo server, so you do not need a server of your own. In this mode settings and passwords are kept in memory only. Leave out `--features demo-server` to use your own servers. The first build takes a long time and uses a few GB.

On Windows, clone into a folder with a short path, such as `C:\src\butterfile`; on long paths the linker hits the 260-character limit.

### Where things are

| Folder | What it holds |
|---|---|
| `crates/butterfile-core` | Connection, SFTP, S3, terminal, transfer queue, settings and password vault |
| `crates/butterfile-dragout` | Dragging files out to Explorer and Finder |
| `crates/butterfile-test-server` | In-memory SSH and S3 servers for the tests and the demo; not part of the product |
| `app/src-tauri` | The desktop shell ([Tauri 2](https://tauri.app)) that connects the core to the UI |
| `app/src` | The UI ([Svelte 5](https://svelte.dev), TypeScript) |
| `app/e2e` | Scripts that drive and measure the app in a real window |
| `docs` | Product decisions, measurements and release notes |
| `web` | The [website](https://oktayd98.github.io/butterfile/) ([Astro](https://astro.build)) |

### Rules for the code

- `butterfile-core` does not depend on Tauri or on the UI.
- Passwords and passphrases go to the system's vault only: never to the settings file, never to a log.
- The file list draws only the visible rows. Low memory use and smooth scrolling come first; [docs/measurements.md](docs/measurements.md) has the numbers.
- Code, comments, documents, commit messages and on-screen text are in English.
- `CLAUDE.md` holds the same kind of rules for AI assistants.

### Before you open a pull request

```sh
cargo test
npm run check --prefix app
```

Add a test for what you change where you can. If you change the UI, also run the window tests that touch it. They work on Windows only, need the demo build, and must run one at a time. The second argument is a folder for screenshots:

```sh
cargo tauri build --no-bundle --features demo-server
node app/e2e/ui.mjs . target/shots
```

`app/e2e/reconnect.mjs` and `app/e2e/safety.mjs` also need `cargo build --release -p butterfile-test-server`. To test against a real server, see the first lines of `crates/butterfile-core/tests/openssh.rs` and `app/e2e/openssh.mjs`.

### Building and releasing

`cargo tauri build --bundles nsis` makes the Windows installer in `target/release/bundle/nsis`. The first run downloads the NSIS packaging tool into `target/.tauri`. On a Mac, `cargo tauri build --bundles dmg` makes the disk image; add `--target universal-apple-darwin` for both processor types.

To publish a release, a maintainer sets the version in `app/src-tauri/tauri.conf.json`, writes `docs/releases/v<version>.md`, and pushes the tag `v<version>`. GitHub then builds and signs both versions and publishes them together. Installed copies find the new version within six hours of use, download it, and install it when they are closed. A version such as `0.3.0-beta.1` becomes a trial release, which the download links do not lead to.

Installed copies accept an update only if it is signed with the project's private key. The key is in the repository secret `TAURI_SIGNING_PRIVATE_KEY`, and never in the repository itself; its public half is `plugins.updater.pubkey` in `app/src-tauri/tauri.conf.json`. **If the private key is lost, installed copies can no longer be updated**, and everyone has to download the next version by hand. GitHub does not show a secret again, so the maintainer keeps a second copy in a password manager. A new pair is made with `npx @tauri-apps/cli signer generate`.

## Where your data is

Saved servers and approved server keys are in `%APPDATA%\app.butterfile\settings.json` on Windows and in `~/Library/Application Support/app.butterfile/settings.json` on macOS. Passwords are in Windows Credential Manager or the macOS Keychain.

While automatic updates are on, Butterfile asks GitHub for the latest version when it starts and every six hours. It sends no other data.

## License

[MIT](LICENSE)
