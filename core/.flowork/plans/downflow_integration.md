# ⚡ DownFlow (Mister Download Manager) Integration Plan

## 1. Objective
Integrate `anefzaoui/misterdownloadmanager` (v0.5.2) as **DownFlow** (`downflow`), the official sovereign download & torrent manager of Flowork OS. The application is built in pure Rust, providing multi-segmented parallel downloading, native BitTorrent/magnet link support, browser integration, CLI automation, and an MCP server for Mr. Flow AI agent control.

## 2. Key Files & Architecture
- **Canonical App Directory:** `/opt/floworkos/apps/downflow/`
  - `misterdownloadmanager` (Core GUI executable)
  - `misterdownloadmanager-cli` (Command-line automation engine)
  - `misterdownloadmanager-mcp` (Model Context Protocol AI interface)
  - `misterdownloadmanager-nmhost` (Native messaging host)
  - `extension-chromium/` (Browser extension)
- **Launchers & Symlinks:**
  - `/opt/floworkos/bin/downflow` -> `/usr/local/bin/downflow`
  - `/opt/floworkos/bin/downflow-cli` -> `/usr/local/bin/downflow-cli`
  - `/opt/floworkos/bin/downflow-mcp` -> `/usr/local/bin/downflow-mcp`
  - `/usr/local/bin/misterdownloadmanager` (Alias)
- **Branding & Desktop Integration:**
  - `/opt/floworkos/icons/downflow.png`
  - `/opt/floworkos/apps/downflow.desktop` -> `/usr/share/applications/downflow.desktop`
- **Catalog & Pipeline:**
  - Entry in `/opt/floworkos/apps/apps.json`
  - Sync rules in `/home/awenkaudico/Downloads/github uploader/upload-flowork-os.sh`

## 3. Implementation Steps
1. **Directory Setup & Artifact Extraction:**
   - Create `/opt/floworkos/apps/downflow/`.
   - Extract `MisterDownloadManager-0.5.2-linux-x86_64.tar.gz` into the canonical directory.
   - Set executable permissions (`chmod +x`) on all binaries.
2. **Icon & Desktop Entry Creation:**
   - Extract official icon from extension icons (`icon-128.png`) to `/opt/floworkos/icons/downflow.png`.
   - Write `/opt/floworkos/apps/downflow.desktop` with categories `Flowork;Network;FileTransfer;`.
   - Sync to `/usr/share/applications/` and update desktop database.
3. **Sovereign Launchers:**
   - Author `/opt/floworkos/bin/downflow` (wrapper with X11/Wayland display fallback and detached execution support).
   - Author `/opt/floworkos/bin/downflow-cli` and `/opt/floworkos/bin/downflow-mcp`.
   - Symlink all to `/usr/local/bin/`.
4. **App Catalog Registration:**
   - Register DownFlow in `/opt/floworkos/apps/apps.json`.
5. **Agent MCP Integration:**
   - Register `downflow-mcp` into `/opt/floworkos/mcp/` so Mr. Flow can execute downloads programmatically.
6. **Empirical Verification:**
   - Launch DownFlow GUI detached via `flowork-launch downflow`.
   - Verify window with `wmctrl -l`.
   - Capture empirical desktop screenshot.
7. **Upstream GitHub Distribution:**
   - Add DownFlow sync rules to `upload-flowork-os.sh`.
   - Run upload pipeline with 0 secret leaks and verify git push.
