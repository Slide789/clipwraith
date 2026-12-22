<p align="center">
  <img src="docs/brand/app-icon.svg" width="96" height="96" alt="Clipwraith logo">
</p>

<h1 align="center">Clipwraith</h1>

<p align="center">A clipboard manager for Windows that remembers everything you copy, except what it shouldn't.</p>

---

Clipwraith keeps a searchable history of what you copy (text, links, images
and files) and pastes it back with one keystroke. Passwords, API keys, tokens
and other secrets are recognised, never stored and wiped from the clipboard
after a while, without ever blocking normal copy and paste.

<p align="center">
  <img src="docs/screenshots/popup.png" width="380" alt="Clipwraith popup with a masked GitHub token, an image, a pinned command, files and a link">
  <img src="docs/screenshots/secret-reveal.png" width="380" alt="Holding Space reveals the masked secret">
</p>

## Features

- **History** of text, links, images and files, watched through
  `AddClipboardFormatListener` (no polling), with the source app of each entry
- **Popup** with **Ctrl+Shift+V** (configurable) at the mouse cursor or centred,
  fuzzy search, filters (*Alle, Text, Bilder, Links, Dateien, Angeheftet*),
  fully keyboard driven; Enter pastes into the app you came from
- **Pinning**: pinned entries survive limits, retention and "clear history"
- **Encrypted storage**: the history survives restarts in an encrypted SQLite
  database whose key is protected by Windows DPAPI (bound to your Windows account)
- **Secret protection**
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
- **Transforms**: paste as formatted JSON, Base64 encoded/decoded, upper/lower case or trimmed
- **Link cleaning**: tracking parameters (`utm_*`, `fbclid`, `gclid`, `mc_eid`, …) are removed on copy
- Excluded apps, incognito mode, autostart, retention (1–90 days or forever), size limits
- Settings window: Allgemein, Hotkeys, Secrets, Ausgeschlossene Apps, Speicher, Über
- **Light on memory**: about 30 MB while idle in the tray, a few MB with the
  optional memory saver (Sparmodus). Images are kept in memory only as small
  previews; the full image is read from the encrypted database when pasted.
  A [benchmark](.github/workflows/memory.yml) checks this on every change.

<p align="center">
  <img src="docs/screenshots/settings-secrets.png" width="720" alt="Settings window, Secrets page">
</p>

## Installation

Download the MSI or the setup `.exe` (NSIS, installs per user without admin
rights) from the [releases](https://github.com/Slide789/clipwraith/releases).
The installers are not code-signed yet, so Windows SmartScreen may warn about an
unknown publisher; choose *More info › Run anyway*. To update, install the new
version over the old one; history and settings are kept.

Development builds of every commit are attached to each successful
[CI run](https://github.com/Slide789/clipwraith/actions/workflows/ci.yml) as the
artifact `clipwraith-windows-<commit>`.

Requires Windows 10 or 11 (64-bit) with the WebView2 runtime, which ships with
Windows 11 and is installed automatically if missing.

## Usage

| Key | Action |
|---|---|
| Ctrl+Shift+V | Open or close the popup (change it in Settings › Hotkeys) |
| ↑ / ↓, Page Up / Page Down | Move the selection |
| Enter | Paste into the previous app |
| Shift+Enter | Paste as plain text (files: their paths) |
| 1 – 9 | Paste entry 1 – 9 (while the search box is empty) |
| Ctrl+P | Pin or unpin |
| Del | Delete the selected entry |
| Ctrl+Tab | Next filter |
| Ctrl+E | Exclude the source app of the selected entry |
| Alt+J | Paste as formatted JSON |
| Alt+B / Alt+Shift+B | Paste Base64 encoded / decoded |
| Alt+U / Alt+L | Paste in upper / lower case |
| Alt+T | Paste with whitespace trimmed |
| Ctrl+, | Settings |
| Esc | Close |

On a secret:

| Key | Action |
|---|---|
| Hold Space or the mouse button | Show in plain text (max. 5 s) |
| Ctrl+B | Keep (no automatic wipe) |
| Ctrl+K | Not a secret |

The tray menu has incognito mode, the secret timeout, notifications, "clear
history" (pinned entries stay) and the settings window. Settings are stored in
`%APPDATA%\io.github.slide789.clipwraith\settings.json`.

## What Clipwraith never stores

- **Secrets, ever.** Detected secrets are kept in RAM only, shown masked, never
  written to disk, never logged and never added to the search index. When they
  expire or are deleted, their memory is overwritten. The database refuses them.
- **Anything unencrypted.** The history database
  (`%LOCALAPPDATA%\io.github.slide789.clipwraith\history.db`) encrypts every
  entry's content, source app and image with XChaCha20-Poly1305. Only id, type,
  time and the pin flag are stored in plain form. The key is random and protected
  with Windows DPAPI, so another Windows account or another PC cannot read it.
  Deleted rows are overwritten (`secure_delete`). Saving can be switched off.
- **"Kein Secret" texts.** Only a keyed hash (HMAC-SHA-256) is kept.
- **Content that password managers exclude from monitoring** (`ExcludeClipboardContentFromMonitorProcessing`).
- **Copies from excluded apps and anything copied in incognito mode.**
- **Very large copies** (over the size limits) are skipped instead of recorded.
- **Nothing leaves your PC.** Clipwraith makes no network connections and has no telemetry.

## Development

Stack: [Tauri 2](https://tauri.app) (Rust) with a Svelte 5 + TypeScript frontend.

```
crates/clipwraith-core   platform-independent logic (history, search, secrets, storage, images, transforms), unit tested on any OS
src-tauri                Tauri app; Windows code lives behind #[cfg(windows)]
src                      Svelte frontend (popup and settings window)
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
