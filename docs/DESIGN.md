# Clipwraith Design

Status: **Approved (Phase 0). Direction F ("Acrylic glass"), logo 1 ("Clipboard ghost").**

This document is the single source of truth for how Clipwraith looks and feels. All UI in later milestones uses these tokens and components. Static mockups live in [`docs/mockups/`](mockups/); `f-acrylic.html` is the reference, `d-light.html` shows the light theme.

## 1. Principles

- **Native first.** Clipwraith should feel like part of Windows 11: Fluent spacing, rounded corners, real Mica/Acrylic window backgrounds, Segoe UI Variable.
- **The ghost is the accent, not the decoration.** One cold cyan accent, one ghost-shaped logo. No gradients inside the UI, no emoji.
- **Secrets look different at a glance.** Everything secret uses the amber family, monospace text and a countdown ring. Nothing else in the UI uses amber.
- **Never in the way.** Copy and paste are never blocked; the popup opens instantly and closes on Esc or focus loss.
- **Keyboard first.** Every action has a key; mouse is optional.

## 2. Theme

- Follows the Windows app mode (light or dark) by default. Setting: *System / Dark / Light*.
- Dark is the primary theme; light is derived from it (see `d-light.html`).
- Respects Windows "Transparency effects" off: then all translucent surfaces fall back to their solid colour.
- Respects "Animation effects" off (`prefers-reduced-motion`).
- High-contrast mode: fall back to system colours (`Canvas`, `CanvasText`, `Highlight`), no translucency.

## 3. Colour tokens

Names are used as CSS custom properties (`--cw-…`) in the frontend.

### Dark (default)

| Token | Value | Use |
|---|---|---|
| `surface-window` | `rgba(28,30,38,.58)` over Acrylic, solid fallback `#1B1C21` | Popup, settings window |
| `surface-flyout` | `rgba(32,34,42,.62)`, fallback `#202127` | Toast, tray menu |
| `surface-card` | `rgba(255,255,255,.05)`, fallback `#22242B` | Setting rows |
| `surface-nav` | `rgba(0,0,0,.18)`, fallback `#18191D` | Settings sidebar |
| `surface-input` | `#24262D` | Search box |
| `surface-hover` | `#26282F` | Row hover, active nav item |
| `surface-button` | `#2A2C33` | Secondary buttons |
| `border-window` | `rgba(255,255,255,.10)` | Window outline |
| `border-control` | `#34363F` / `#3A3C45` | Inputs, chips, secondary buttons |
| `text-primary` | `#ECEDF1` | Main text |
| `text-secondary` | `#C3C5CD` | Body text in toasts, chip labels |
| `text-muted` | `#A3A6B0` | Section labels, captions |
| `text-subtle` | `#9497A2` | Meta lines, key hints (≥ 4.5:1 on window) |
| `accent` | `#7FE7E0` (ghost cyan) | Focus line, selection, primary button, toggles |
| `accent-soft` | accent at 15 % (`#7FE7E026`) | Selected chip / row background (12 %) |
| `on-accent` | `#0F1013` | Text and knobs on accent |
| `secret` | `#F5B544` (amber) | Masked text, ghost icon, countdown ring, border of revealed secret |
| `secret-bg` | `#2A2419` | Secret row background |
| `secret-icon-bg` | `#3A2F1A` | Icon tile behind ghost |
| `secret-track` | `#4A3D22` | Countdown ring track |
| `secret-meta` | `#C9B48A` | "GitHub token · deletes in 1:42" |
| `secret-revealed` | `#FFE2A8` | Plain text while holding |
| `expired-text` | `#8D909B` | Wiped secret placeholder |
| `expired-border` | `#4A4C55` dashed | Wiped secret placeholder |
| `danger` | `#FF7A7A` | Real errors only (e.g. DB unreadable) |

### Light

Same token names. Accent becomes darker so it passes contrast on white.

| Token | Value |
|---|---|
| `surface-window` | `rgba(251,251,252,.72)`, fallback `#FBFBFC` |
| `surface-flyout` | `#FFFFFF` |
| `surface-card` | `#F3F4F7` |
| `surface-nav` | `#F3F4F6` |
| `surface-input` | `#FFFFFF` |
| `surface-hover` | `#EAEDF1` |
| `surface-button` | `#F1F2F5` |
| `border-window` | `#DADDE3` |
| `border-control` | `#CDD1D8` / `#C9CDD4` |
| `text-primary` | `#1A1B1F` |
| `text-secondary` | `#3A3D45` |
| `text-muted` | `#5A5E69` |
| `text-subtle` | `#5F636E` |
| `accent` | `#087F79` (petrol) |
| `on-accent` | `#FFFFFF` |
| `secret` | `#8F5A00` |
| `secret-bg` | `#FFF4DC` |
| `secret-icon-bg` | `#FCE7B8` |
| `secret-track` | `#F2D9A6` |
| `secret-meta` | `#7A5A1E` |
| `secret-revealed` | `#6B4500` |
| `expired-text` / `expired-border` | `#6A6E78` / `#B8BCC4` |

### App badges

When a source app has no icon, show a 28 px tile with its initial on a pastel colour derived from the process name hash (`#FFB38A`, `#8AB8FF`, `#B9A6FF`, `#FFD978`, `#9FE3A8`, `#E6A8D8`, `#C3C5CD`), text `#101114`.

## 4. Shape and spacing

| Token | Value |
|---|---|
| `radius-window` | 12 px |
| `radius-control` | 7 px (rows, buttons, inputs, cards) |
| `radius-pill` | 999 px (chips, toggles) |
| Spacing scale | 2, 4, 6, 8, 10, 12, 14, 16, 22, 28 px |
| Window shadow | `0 16px 48px rgba(0,0,0,.45)` (light: `rgba(30,40,60,.14)`) |
| Flyout shadow | `0 12px 32px rgba(0,0,0,.4)` |
| Min. touch target | 32 px in popup (desktop density), 34 px buttons |

## 5. Typography

| Role | Font | Size / weight |
|---|---|---|
| UI text | Segoe UI Variable Text, fallback Segoe UI, system-ui | 14 px / 400 |
| Row title | same | 13.5 px |
| Meta, captions | same | 12 px |
| Key hints | same | 11.5 px |
| Section label | same, uppercase, letter-spacing .08em | 12 px |
| Settings heading | Segoe UI Variable Display | 22 px / 600 |
| Code, secrets, hashes | Cascadia Mono, fallback Consolas, ui-monospace | 13.5 px (rows), 12.5 px (preview) |

Both fonts ship with Windows 11, nothing is bundled. Text in rows is one line with ellipsis.

## 6. Components

### 6.1 Popup (main view)

- Opens with **Ctrl+Shift+V** (configurable) at the mouse cursor, kept fully on the current monitor. Option: centre of screen.
- Size 380 × ~480 px; about 8 visible rows. Optional preview pane (Tab or →) widens it to 660 px (see `e-preview-pane.html`).
- Structure top to bottom: search field (36 px, focused on open, 2 px accent bottom line) → filter chips (*Alle, Text, Bilder, Links, Dateien, Angeheftet*, 26 px) → list → key-hint footer.
- **Row:** 28 px app badge/icon, title (one line, mono for code), meta line (`type · app · relative time`), shortcut digit 1–9 on the right. Selected row: `accent-soft` background. Pinned rows show "Angeheftet" in the meta line.
- **Keys:** ↑/↓ move, Enter pastes into the previous app, Shift+Enter pastes as plain text, 1–9 paste directly, Ctrl+P pin, Del delete, Esc close, typing filters (fuzzy).

### 6.2 Secret row

- Background `secret-bg`, amber ghost icon on `secret-icon-bg`.
- Masked text: first 4 characters of a known prefix (or first 2), then `••••••••`, then the last 4 characters. Example `ghp_••••••••3f2a`. Unknown types: `••••••••` + last 2.
- Meta: `<Type> · löscht in m:ss`. Type names: GitHub-Token, AWS-Key, Stripe-Key, Slack-Token, API-Key, JWT, Private Key, Verbindungs-String, Passwort, Kreditkarte, IBAN. Kept secrets: `<Type> · behalten`; timeout "Nie": `<Type> · wird nie gespeichert` (no ring).
- Countdown ring: 22 px, stroke 2.5 px, `secret` on `secret-track`, starts full and drains clockwise from 12 o'clock.
- **Actions:** Behalten (Ctrl+B) and Kein Secret (Ctrl+K) appear as clickable key hints in the footer while a secret is selected (inline buttons crowded the masked text).
- **Hold to reveal:** press and hold the mouse button (≥ 200 ms, release does not paste) or Space (search box empty) on the selected row. Shows plain text in `secret-revealed` with an amber 1 px border and an eye icon, for as long as held, max 5 s, then masks again. Never revealed by hover.
- **Expired:** row turns into a dashed placeholder (`AKIA••••••••••••`, "verweht · gelöscht") for 10 s, then disappears.

### 6.3 Notification

- Native Windows toast (respects Do Not Disturb, lands in Notification Center).
- Title: "`<Type>` erkannt". Body: "Wird in 2:00 aus der Zwischenablage gelöscht. Einfügen funktioniert bis dahin normal."
- Buttons: **Behalten** (primary) and **Kein Secret**.
- Implemented with `tauri-winrt-notification` (WinRT toast XML), silent, short duration. Timeout "Nie" shows only **Kein Secret**. Clicking the body opens the popup.

### 6.4 Tray

- Icon: logo silhouette in accent. Incognito: dashed outline, 75 % opacity.
- Menu: Historie öffnen (Strg+⇧+V) · Inkognito-Modus (toggle) · Historie leeren… · Einstellungen · separator · Beenden.
- Implemented menu: Historie öffnen (current hotkey) · Inkognito-Modus · — · Secrets löschen nach ▸ (30 Sekunden, 2 Minuten, 5 Minuten, Nie) · Benachrichtigung bei Secrets · — · Historie leeren… (pinned entries stay) · Einstellungen… · — · Beenden.
- Popup in incognito: dashed banner "Inkognito – Aufzeichnung pausiert" with a **Fortsetzen** button above the search box.

### 6.5 Settings window

- Own window ~ 900 × 600, Acrylic/Mica background, title bar "Clipwraith · Einstellungen".
- Sidebar 190 px: Allgemein, Hotkeys, Secrets, Ausgeschlossene Apps, Speicher, Über. Active item: `surface-hover` + 3 px accent bar.
- Content: page heading, then stacked setting cards (label, optional caption, control on the right).
- Controls: toggle (40 × 20, pill), segmented control (e.g. *30 s · 2 min · 5 min · Nie*), secondary button, list with add/remove for excluded apps.
- Implemented with the system title bar and the solid window surface (no Acrylic), because setting cards need stable contrast. Changes apply immediately (no Save button). Hotkey page: recorder ("Ändern", then press the keys) plus a reference list of all popup keys.
- Image rows show a 28 px thumbnail (cover, 1 px window border) instead of the app badge. Pinned rows show a pin icon in accent before the digit. The footer ends with a gear button that opens the settings (Ctrl+,).

## 7. Logo and app icon

**Chosen: "Clipboard ghost".** A ghost silhouette with a clipboard clip on top; two short text lines act as the face. Files in [`docs/brand/`](brand/):

| File | Use |
|---|---|
| `logo-mark.svg` | Mark in `accent` (dark backgrounds) |
| `logo-mark-light.svg` | Mark in light-theme accent `#087F79` |
| `logo-mark-mono.svg` | `currentColor`, for single-colour contexts |
| `app-icon.svg` | App icon: mark on `#15161A` tile, radius 58/256 |

Rules: single filled shape, no gradients, no extra details, must read at 16 × 16. The clip and the two face lines are cut-outs (transparent), not painted in a background colour. Tray icon in incognito mode: same silhouette as a dashed outline at 75 % opacity. Rejected candidates are on the design canvas for reference.

## 8. Motion

| What | Animation |
|---|---|
| Popup open | 120 ms fade + 4 px slide up, ease-out |
| Popup close | 80 ms fade |
| Row selection | instant (no animation) |
| Secret wiped ("verwehen") | 400 ms: opacity → 0, translateY −6 px, blur 2 px, then collapse height 150 ms |
| Toggles / chips | 120 ms colour transition |

All motion is off when Windows animation effects are off.

## 9. Accessibility

- Text contrast ≥ 4.5:1 in both themes (checked for all tokens above against their surfaces).
- Secret state is never colour-only: icon, monospace masking and the meta text carry it too.
- All controls are real buttons/inputs with accessible names; icon-only buttons have `aria-label`.
- Full keyboard operation; visible focus ring (2 px accent, 2 px offset).

## 10. Implementation notes (Tauri)

- Windows: transparent window plus Tauri's window effects (`acrylic` for popup and flyouts, `mica` for settings). The CSS `rgba` surfaces sit on top of that; CSS `backdrop-filter` alone cannot blur the desktop.
- Tokens live in one `tokens.css`; light theme via `prefers-color-scheme` plus a manual override class.
- Popup is a borderless, always-on-top, non-taskbar window that is shown/hidden rather than recreated, so it opens fast.
