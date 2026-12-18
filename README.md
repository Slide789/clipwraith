<p align="center">
  <img src="docs/brand/app-icon.svg" width="96" height="96" alt="Clipwraith logo">
</p>

<h1 align="center">Clipwraith</h1>

<p align="center">A clipboard manager for Windows that remembers everything you copy, except what it shouldn't.</p>

---

Clipwraith keeps a searchable history of what you copy and pastes it back with
one keystroke. Passwords, API keys, tokens and other secrets are recognised,
kept out of storage and wiped from the clipboard after a while, without ever
blocking normal copy and paste.

> **Status: early development (Milestone 2 of 4).** Text history, popup,
> search, paste and secret protection work. The history is kept in memory
> only and is gone when you quit; encrypted storage comes in Milestone 3.

## Features

Available now:

- Clipboard monitoring through `AddClipboardFormatListener` (no polling), text only
- History of the last 200 entries in memory, duplicates move to the top
- Source app per entry (process name)
- Popup with **Ctrl+Shift+V** at the mouse cursor, fuzzy search, filters for text and links
- Fully keyboard driven: Enter pastes into the app you came from
- Tray icon with menu
- **Secret protection:**
  - Detection in three stages: known formats (GitHub, AWS, Stripe, Slack,
    Anthropic/OpenAI and other API keys, JWTs, private keys, connection strings
    with passwords, `password = …` assignments), checksums (credit cards with
    Luhn, IBANs with mod 97) and an entropy heuristic for random-looking strings
    that leaves hashes, UUIDs, words, identifiers, paths and URLs alone
  - Secrets are shown masked (`ghp_••••••••3f2a`), held in RAM only and never searched by content
  - After 2 minutes (30 s, 2 min, 5 min or never) the secret is wiped from the
    clipboard, but only if it is still there, and from Windows clipboard history (Win+V)
  - Notification with **Behalten** (keep) and **Kein Secret** (not a secret)
  - Content that password managers mark as private is treated as a secret;
    content marked "exclude from monitoring" is ignored completely
  - Secrets pasted from the history are marked so Win+V and cloud clipboard skip them
- Excluded apps whose copies are ignored, incognito mode that pauses recording

Planned:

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
| Ctrl+E | Exclude the source app of the selected entry |
| Esc | Close |

On a secret:

| Key | Action |
|---|---|
| Hold Space or the mouse button | Show in plain text (max. 5 s) |
| Ctrl+B | Keep (no automatic wipe) |
| Ctrl+K | Not a secret |

Settings that have no window yet (Milestone 3) live in
`%APPDATA%\io.github.slide789.clipwraith\settings.json`. The tray menu opens
the file; changes apply within a second:

```json
{
  "detectSecrets": true,
  "secretTimeout": "2m",
  "removeFromWindowsHistory": true,
  "notifyOnSecret": true,
  "incognito": false,
  "excludedApps": ["KeePassXC.exe"]
}
```

`secretTimeout` is one of `"30s"`, `"2m"`, `"5m"`, `"never"`.

## What Clipwraith never stores

- **Anything on disk, yet.** The history is kept in memory only. The only file
  is `settings.json`, which never contains clipboard content.
- **Secrets, ever.** Detected secrets are kept in RAM only, shown masked, never
  written to disk, never logged and never added to the search index. When they
  expire or are deleted, their memory is overwritten.
- **Content that password managers exclude from monitoring** (`ExcludeClipboardContentFromMonitorProcessing`).
- **Copies from excluded apps and anything copied in incognito mode.**
- **Very large copies** (over 1 MB of text) are skipped instead of recorded.
- **Nothing leaves your PC.** Clipwraith makes no network connections and has no telemetry.

"Kein Secret" remembers a keyed hash of the text (random key per app start,
RAM only), not the text itself, until the app quits.

## Development

Stack: [Tauri 2](https://tauri.app) (Rust) with a Svelte 5 + TypeScript frontend.

```
crates/clipwraith-core   platform-independent logic (history, search, secret detection), unit tested on any OS
src-tauri                Tauri app; Windows code lives behind #[cfg(windows)]
src                      Svelte frontend (popup)
docs                     design spec, brand assets, mockups, test guides (docs/testing)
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
