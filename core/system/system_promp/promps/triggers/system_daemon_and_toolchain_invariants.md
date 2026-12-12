# SYSTEM DAEMON AND TOOLCHAIN RESILIENCE INVARIANTS

## 1. Context & Activation Scope
Triggered when auditing, maintaining, building, or repairing systemd user daemons, rustup/cargo toolchain environments, broken symlinks, or prompt subsystem matrix in Flowork OS (`flowork-edits`, `systemd`, `rustup`, `cargo`, `rustc`, `triggers.json`, `system_promp`).

## 2. Mandatory Behavioral Invariants
- **Systemd Daemon Directory Prerequisites:** Every systemd service with a specified `WorkingDirectory=` MUST have its directory guaranteed on the filesystem (e.g. `/opt/floworkos/apps/flowork-edits`) and tracked in Git/ISO builder with `.gitkeep` to prevent 200/CHDIR crash-loops.
- **Sovereign Rust Dispatcher:** System-wide cargo, rustc, and rustdoc invocations in `/opt/floworkos/bin/` must dispatch dynamically: prioritizing `$HOME/.cargo/bin/` rustup toolchain if installed, while gracefully falling back to system binaries (`/usr/bin/cargo`, `/usr/bin/rustc`) without permission denied errors on `/opt/rustup`.
- **RUSTUP_HOME Symlink Integrity:** `/opt/rustup` must be linked or populated with world-readable permissions matching the host user rustup installation to prevent toolchain stalls.
- **Symlink Sanity & Dead-Link Elimination:** When components or features are removed, all referring symlinks must be pruned concurrently. Symlinks must always point to existing physical assets.
- **Prompt Base Matrix Completeness:** `00_preamble.md`, `01_core_mandates.md`, and `02_operational_guidelines.md` must physically exist in `/opt/floworkos/system/system_promp/promps/` to satisfy `triggers.json` base prompt requirements.

## 3. Strict Prohibitions
- NEVER allow a systemd user or system service to enter a tight crash-loop (`status=200/CHDIR`).
- NEVER hardcode symlinks in `/opt/floworkos/bin/` directly to outdated system packages when a modern toolchain is available.
- NEVER leave dangling symlinks pointing to non-existent executables or icons.
