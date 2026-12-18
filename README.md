<p align="center">
  <img src="docs/brand/app-icon.svg" width="96" height="96" alt="Clipwraith logo">
</p>

<h1 align="center">Clipwraith</h1>

<p align="center">A clipboard manager for Windows that remembers everything you copy, except what it shouldn't.</p>

---

Clipwraith keeps a searchable history of what you copy and pastes it back with
one keystroke. Passwords, API keys, tokens and other secrets are meant to be
recognised, kept out of storage and wiped from the clipboard after a while,
without ever blocking normal copy and paste.

> **Status: early development (Milestone 1 of 4).** The basics work: text
> history, popup, search and paste. Secret protection comes in Milestone 2.
> Until then the history is kept in memory only and is gone when you quit.

## Features

Available now:

- Clipboard monitoring through `AddClipboardFormatListener` (no polling), text only
- History of the last 200 entries in memory, duplicates move to the top
- Source app per entry (process name)
- Popup with **Ctrl+Shift+V** at the mouse cursor, fuzzy search, filters for text and links
- Fully keyboard driven: Enter pastes into the app you came from
- Tray icon with menu
- Content marked by password managers is ignored

Planned:

- Secret detection (known token formats, Luhn/IBAN checks, entropy), masking, auto-wipe after 2 minutes
- Encrypted SQLite history protected by Windows DPAPI
- Images, files, pinning, settings window
- Transformations, link cleaning, autostart, retention rules

## Installation

There are no releases yet. Development builds (MSI and NSIS installer) are
attached to each successful [CI run](https://github.com/Slide789/clipwraith/actions/workflows/ci.yml)
as the artifact `clipwraith-windows-<commit>`.

Requires Windows 10 or 11 (64-bit) with the WebView2 runtime, which ships with
Windows 11 and is installed automatically if missing.

## Usage

| Key | Action |
|---|---|
| Ctrl+Shift+V | Open or close the popup |
| ↑ / ↓, Page Up / Page Down | Move the selection |
| Enter | Paste into the previous app |
| Shift+Enter | Paste as plain text |
| 1 – 9 | Paste entry 1 – 9 (while the search box is empty) |
| Del | Delete the selected entry |
| Ctrl+Tab | Next filter |
| Esc | Close |

## What Clipwraith never stores

- **Anything on disk, yet.** Milestone 1 keeps the history in memory only.
- **Content that password managers mark as private** (`ExcludeClipboardContentFromMonitorProcessing`,
  `CanIncludeInClipboardHistory = 0`, `CanUploadToCloudClipboard = 0`).
- **Very large copies** (over 1 MB of text) are skipped instead of recorded.
- **Nothing leaves your PC.** Clipwraith makes no network connections and has no telemetry.

From Milestone 2 on, detected secrets are kept in RAM only, shown masked, never
written to disk, never logged and never added to the search index.

## Development

Stack: [Tauri 2](https://tauri.app) (Rust) with a Svelte 5 + TypeScript frontend.

```
crates/clipwraith-core   platform-independent logic (history, search), unit tested on any OS
src-tauri                Tauri app; Windows code lives behind #[cfg(windows)]
src                      Svelte frontend (popup)
docs                     design spec, brand assets, mockups, test guides
```

Prerequisites on Windows: Rust (stable), Node.js 22, and the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm install
npm run tauri dev      # run the app with hot reload
npm run tauri build    # build MSI and NSIS installers
```

Checks that CI runs:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings   # Windows; on Linux use -p clipwraith-core
cargo test --workspace
npm run lint && npm run check && npm test
```

The design system is documented in [docs/DESIGN.md](docs/DESIGN.md).

## License

[MIT](LICENSE)
