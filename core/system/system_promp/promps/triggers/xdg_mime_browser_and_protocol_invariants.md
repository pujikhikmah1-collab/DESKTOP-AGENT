<!-- FLOWORKOS.COM - PROPRIETARY SOVEREIGN DIRECTIVE -->
# 🌐 XDG MIME BROWSER, URL SCHEMES, AND VS CODE AUTHENTICATION INVARIANTS

## 1. Context & Activation Scope
Activated when handling XDG default applications, MIME type mappings, browser protocol routing (`http`, `https`), OAuth / external authentication redirects (e.g. Visual Studio Code sign-in / GitHub auth), or packaging download utilities into Flowork OS.

## 2. Mandatory Architectural Invariants
- **Web Browser Scheme Ownership:** Only certified web browsers (Google Chrome `google-chrome.desktop`) may claim and handle `x-scheme-handler/http`, `x-scheme-handler/https`, `text/html`, and `default-web-browser`.
- **Download Accelerator Invariant:** Download utilities (such as DownFlow / Mister Download Manager) must strictly register ONLY torrent and magnet protocols (`MimeType=application/x-bittorrent;x-scheme-handler/magnet;`). DownFlow must NEVER declare `x-scheme-handler/http` or `x-scheme-handler/https` in its `.desktop` file; doing so corrupts the system fallback table and intercepts general browser launches, including IDE authentication flows.
- **IDE Scheme Callbacks:** Visual Studio Code (`code.desktop`) must declare `x-scheme-handler/vscode;x-scheme-handler/vscode-insiders;` in its `MimeType` field so browser-based OAuth flows (GitHub, Microsoft, Copilot) can successfully redirect back to the editor via `vscode://` URIs.
- **System Binary Resolvability:** Launchers in `/usr/share/applications/` and `/usr/bin/` must have valid corresponding binaries or symlinks (e.g. `/usr/bin/google-chrome-stable` pointing to `/usr/local/bin/google-chrome-stable` or `/opt/google/chrome/google-chrome`, and `/usr/bin/code` pointing to `/usr/local/bin/code`).
- **ISO Builder Packaging Guarantee:** `build-live-iso.sh` and `/etc/skel/.config/mimeapps.list` must preserve Google Chrome as default web browser and prevent any download manager from overriding web URL schemes.

## 3. Strict Prohibitions
- NEVER add `x-scheme-handler/http` or `x-scheme-handler/https` to download manager desktop definitions.
- NEVER delete or misroute `x-scheme-handler/vscode` callbacks away from `code.desktop`.
- NEVER leave `xdg-settings get default-web-browser` resolving to non-browser applications.
