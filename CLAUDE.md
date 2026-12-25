# Butterfile

Butterfile is an SFTP file manager and terminal for Windows and macOS. The name is written "Butterfile" in the UI and `butterfile` in code and package names. Scope and screen layout: `docs/product.md`. Read it before starting a feature; everything under "Decisions" is approved, do not change it without asking the user.

## Language

- Talk to the user in Turkish.
- Everything in the repository is in English: commit messages, branch and tag names, pull requests, file names, code, comments and documents.
- The app itself is English only: every on-screen text, error message and the installer (decided by the user on December 23, 2026). Text that comes from the operating system must not appear in another language either.
- The only exception is test data that checks Turkish letters.

## Technology

- Core: Rust. `russh` + `russh-sftp` for SFTP and SSH. S3 is our own small client on `reqwest`, which the updater uses anyway; there is no AWS SDK.
- UI: Tauri 2 (approved on December 23, 2026). `xterm.js` for the terminal view. GPUI is reconsidered only if the macOS trial fails.
- UI framework: Svelte 5 and Vite, in `app/src`. The user has not explicitly approved it yet. For speed, the rows of the file list are drawn by hand, not by Svelte (`FileList.svelte`).

## Design

- The design sources and the prototype are in the `oktayd98/butterfile-prototype` repository; do not copy them here.
- Canvas: https://claude.ai/artifact/MP8QC2UQaK6iBLm8ZimYuC. Build the screens whose names start with "Seçilen yön" and "Durum". Logo 2 (the letter B) was chosen; Logo 1 and 3 are there only for comparison. A, B and C are there only for comparison.
- Neutral gray UI, in a dark and a light theme (the user asked for the light one on December 25, 2026). All colors are variables in `app/src/app.css`; do not write color values into components. Color only identifies the server group: active tab, address bar, terminal line, server list and drop target. Buttons, selection and progress bars do not use the group color.
- Font: Segoe UI on Windows, San Francisco on macOS (the system font).

## Architecture

- Connection, transfer queue and credential code lives in a separate Rust library that does not depend on Tauri. This code must not change if the UI changes.
- The terminal and file operations share the same SSH connection.
- The file list draws only the visible rows.

## Security

- Passwords, key passphrases and S3 secret keys are stored only in Windows Credential Manager or macOS Keychain; they are never written to the settings file or to logs.
- The user approves the host key on the first connection. If it changes later, the connection is stopped and the user is warned.
