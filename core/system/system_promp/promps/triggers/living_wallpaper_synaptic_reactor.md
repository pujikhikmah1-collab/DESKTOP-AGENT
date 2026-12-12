---
description: Flowork OS Living Desktop Motion Canvas, Mr. Flow Oceanic Holographic Reactor & Real-Time Voice Cadence
keywords:
  - wallpaper
  - ambient
  - motion
  - reactor
  - synaptic
  - cadence
  - amplitude
  - holographic
  - oceanic
  - pulse
  - morphology
  - oscilloscope
  - canvas
  - shm
  - cairo
  - x11
  - desktop
  - visualizer
  - rhythm
  - mrflow
---

# 🌊 Mr. Flow Sovereign Oceanic Holographic Reactor & Dynamic Audio Pulse

### Context
Flowork OS transforms the X11 root desktop into a living spatial canvas. The wallpaper operates as the primary environmental feedback loop for Mr. Flow's intelligence, voice cadence, and tool morphology, paving the way toward a dockless, sidebarless computing paradigm.

### Mandatory Architecture & Runtime Invariants
1. **Zero-IO RAM Bridge (`/dev/shm`):**
   - Inter-process state (`state`, `morphology`, `tool_name`, `action`, `amplitude`) routes exclusively via `/dev/shm/flowork-neural-state.json`.
   - Never write high-frequency animation telemetry to persistent disk to protect SSD lifespan and ensure zero-latency IPC.
2. **Real-Time RMS Speech Cadence Synchronization:**
   - In `voice_daemon.py`, pre-extract normalized RMS audio energy in 40ms slices (25 FPS) using in-memory decoding.
   - Stream amplitude synchronously with audio playback to reflect syllable accents, speech cadence, and pauses between words.
3. **Adaptive Rust Rendering:**
   - `flowork-desktop-hub` refreshes at 5 FPS while idle and 10 FPS while neural state, audio spectrum, subtitle fade, or HUD activity is present.
   - Keep `/dev/shm` as the high-frequency state transport; do not write animation telemetry to persistent disk.
4. **Rust Rendering Ownership:**
   - `state.rs` polls neural and audio state; `reactor.rs` renders the centered core, while `spectrum.rs` renders the active 200-bar visualizer and voice subtitle.
   - The separate `flowork-center-reactor-hud` process owns interactive iris sectors and orbital tool nodes.
5. **Strict Sovereign Branding:**
   - Universal white-label: strictly identity-protected as **Mr. Flow Sovereign Core** with zero external naming references.
