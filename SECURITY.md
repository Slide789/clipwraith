# Security Policy

Clipwraith handles everything you copy, including passwords and API keys, so
security reports are very welcome.

## Supported versions

Clipwraith is pre-1.0. Only the latest build from the default branch receives
fixes.

## Reporting a vulnerability

Please **do not open a public issue** for security problems. Use GitHub's
private vulnerability reporting instead:
[Report a vulnerability](https://github.com/Slide789/clipwraith/security/advisories/new).

Include what you did, what happened, and the Clipwraith and Windows versions.
You will get an answer within a week.

## Design guarantees

These are treated as security bugs if broken:

- Clipwraith makes **no network connections** and sends no telemetry.
- Content marked `ExcludeClipboardContentFromMonitorProcessing` is never recorded;
  content marked `CanIncludeInClipboardHistory = 0` or `CanUploadToCloudClipboard = 0`
  is treated as a secret.
- Detected secrets are never written to disk, logs or the search index.
- The stored history is encrypted (XChaCha20-Poly1305) with a key protected by
  Windows DPAPI; no clipboard content is stored in plain form.
