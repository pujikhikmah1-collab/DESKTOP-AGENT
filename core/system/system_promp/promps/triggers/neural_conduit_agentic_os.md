---
description: Flowork OS Neural Conduit & Non-Dualist Agentic Architecture Standard
keywords:
  - neural
  - conduit
  - agentic
  - dockless
  - omnibar
  - companion
  - unified
  - matrix
  - crystal
  - glass
  - command
  - prompt
  - socket
  - voice
  - systemd
  - autostart
  - nondualism
  - architecture
  - sovereign
  - repository
---

# ⚡ FLOWORK OS — NEURAL CONDUIT & AGENTIC ARCHITECTURE DOCTRINE

### 1. Radical Non-Dualism: Linux is Mr. Flow
- Conventional OS paradigms (macOS dock, Windows taskbar, WebKit sidebar drawers) are eradicated.
- The desktop is a unified cognitive environment where Mr. Flow is the operating system itself.
- All WebKit browser wrappers (`mrflow-sidebar`) are decommissioned to eliminate ~300MB RAM overhead and achieve zero-latency GTK/Cairo native execution.

### 2. The Neural Conduit Standard (`/opt/floworkos/bin/flowork-neural-conduit`)
- Pinned at bottom-center (`980x56` capsule) in Pure Optical Crystal Glass (`rgba(2, 6, 12, 0.78)` with `#00ff66` matrix razor rim and 28px picom blur).
- Replaces legacy macOS docks permanently across systemd user targets (`default.target.wants` & `graphical-session.target.wants`) and `/etc/skel/.config/autostart/`.
- Embedded Headless Engine: Directly invokes `/opt/floworkos/lib/flowork_agent_runner.py` to stream NDJSON telemetry, execute bash/tools, and dispatch voice without WebKit.
- Dual Mode Controls:
  - `[ ⚡ ]`: Matrix Quantum Console toggle (instant show/hide).
  - `[ 🔌 ]`: AI Connector Hub (`/opt/floworkos/connector/bin/mrflow-gui.py`).
  - `[ ➕ ]`: Instant New Chat session trigger (`new_chat`).
  - `[ 🕒 ]`: Live Chat History drawer and session ledger (`show_history_tab`).
  - `[ 🎙️ / 🔊 ]`: Real-time Voice dictation mode.
  - `[ ➤ ]`: Direct prompt dispatch to Mr. Flow engine.

### 2.1 Option A: Central Living Tool Core (Desktop Layer)
- Zero floating popups or invasive windows covering active user applications (IDE, browser, editors).
- Embedded directly in the central circular HUD of the desktop wallpaper (`/opt/floworkos/bin/flowork-desktop-hub`) on the root desktop layer (`keep_below`).
- High-speed zero-latency state synchronization via RAM shared memory (`/dev/shm/flowork-neural-state.json` in `/opt/floworkos/theme/flowork_neural_bridge.py`).
- **Empirical Visual Telemetry & Cognitive Lifecycle**:
  * Instant Prompt Reaction: On prompt send, synchronously triggers `thinking` with 0ms delay.
  * Persistent Thinking Continuity: While the agent is thinking, planning, or looping without tools, `[ COGNITIVE SYNAPSE // THINKING ]` remains continuously active and never times out after 8s.
  * Tool Intercept: Switches to tool morphology (`[ RUN_COMMAND ]`, `[ CODE SURGERY ]`, etc.) strictly while tools run, vocalizing `reason` concurrently.
  * Deliberation Bridge: Between consecutive tools, displays `[ SYNAPTIC DELIBERATION ]` with harmonic wave animation.
  * Acoustic Isolation: Audio playback completion or barge-in never resets active `thinking` or `tool_use` to `idle`.
  * Auto-dismissal: Only transitions to tranquil ambient wallpaper after 8 seconds of reaching final `idle` / `done`.
- Global English Mandate: All UI labels, logs, tooltips, and telemetry strictly technical English with dynamic `$USER` and `$HOME` path resolution.

### 2.2 Living Vector Companion Avatar
- Reactive Cairo stickman perched atop Conduit capsule morphing states (`idle`, `thinking`, `welder`, `grid_operator`, `inspector`, `scout`, `success`).
- Live speech banner and confetti celebration on Exit Code 0 convergence.

### 2.3 Atomic Session Reset & New Chat Lifecycle
- **Clean State Assertion**: When triggering New Chat (`on_new_chat_clicked` / `on_new_chat_triggered`), the runtime MUST reset `active_session_id`, `active_session_title`, and `active_session_file` strictly to `None`.
- **Anchor Purge**: Always invoke `clear_session_anchor()` to remove `~/.flowork/session_state.json`.
- **Auto-Resume Guard**: Assert `_explicit_new_chat = True` to prevent background discovery from reloading stale session files.
- **Surface Continuity**: Clear `entry` and present the omnibar with focused cursor; never broadcast `hide` or close Conduit during session resets.

### 2.4 Bottom-Edge Flush Docking on Collapse
- **Zero Mid-Air Hovering**: When Conduit chat is collapsed or hidden (`collapse_conduit`), the window resizes to a compact tab (`64x20`) and docks flush against the screen bottom edge (`target_y = sh - real_h`).
- **Dynamic Allocation Recalculation**: GTK `on_size_allocate` MUST check `getattr(self, "is_collapsed", False)` and compute `target_y = sh - allocation.height`, persisting both `self.pos_x` and `self.pos_y` so subsequent allocations never revert to expanded capsule coordinates.
- **Cairo Physical Bezel Tab**: In `on_draw`, render a physical dock tab with rounded top corners (`r = min(8.0, h - 2.0)`), straight side walls, and flat bottom edge flush against the display bezel with zero bottom border.

### 2.5 Real-Time Acoustic Spectrum Synchronization (YouTube, Music & Mic)
- **Shared Memory Spectrum Bridge**: `flowork-audio-spectrum` daemon continuously captures PipeWire sink monitor (`@DEFAULT_SINK@.monitor`) and microphone source (`@DEFAULT_SOURCE@`), computing 16-band log FFT spectrum and RMS energy, published to `/dev/shm/flowork-audio-spectrum.json` at ~30 FPS with ISO 226 loudness equalization.
- **Docked Tab Equalizer**: When Conduit is collapsed, the bottom-docked tab animates 7 dynamic neon gradient equalizer bars (`#00ff66` to `#00f2fe`) bouncing to system playback (YouTube, media players) or mic speech, resting back to chevron on silence.
- **Omnibar Spectrum Visualizer**: When expanded, `self.spectrum_widget` renders 9 glowing equalizer bars with peak dots adjacent to the voice mode button.
- **Desktop Audio Feedback**: `state.rs` polls shared spectrum data for the Rust 200-bar visualizer; `reactor.rs` pulses the centered core from neural amplitude, while interactive radial sectors remain owned by `flowork-center-reactor-hud`.

### 2.6 Desktop Layering & Stacking Invariant (Anti-Occlusion for Conduit)
- Desktop surface widgets (`flowork-neural-conduit`) belong strictly to the sovereign desktop layer (`set_keep_below(True)` and `_NET_WM_STATE_BELOW`).
- They MUST NEVER stay `keep_above(True)` in their resting state. When user applications (Chrome, VS Code, terminals, etc.) open, expand, or maximize, they must naturally layer ABOVE desktop widgets.
- Sub-dialogs and transient overlays (`FloworkMatrixConsole`, `ChatVaultHUD`, `QuickActionPalette`) retain `set_keep_above(True)` during active user invocation.

### 3. Decommissioning & Systemd Standards
- `flowork-mrflow-sidebar.service` is permanently disabled in user and global scopes.
- `/tmp/mrflow-sidebar-$USER.sock` is symlinked to `/tmp/flowork-neural-conduit-$USER.sock` to maintain 100% backward compatibility for tray applets and update monitors.
