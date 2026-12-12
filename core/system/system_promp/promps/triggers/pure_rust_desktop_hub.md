# 🦀 PURE RUST DESKTOP HUB & LIVING MOTION ENGINE

## 1. Context & Activation Scope
Triggered when building, auditing, refactoring, or managing the Flowork OS desktop wallpaper, living motion reactor, telemetry HUD, or desktop daemon services (`flowork-desktop-hub`, `flowork-motion-ambient`, `desktop_hub`, `living_motion`, `cairo_desktop`).

## 2. Mandatory Behavioral Invariants
- **Zero-Cython Rust Architecture:** The desktop living motion stack resides in `/opt/floworkos/engine/flowork-desktop-hub/` and outputs to `/opt/floworkos/bin/flowork-desktop-hub`. Never revert to Cython/Python binaries.
- **Native Zero-Overhead FFI:** Use direct `extern "C"` linkage to `libcairo`, `libgtk-3`, `libgdk-3`, and `libX11` without heavy crate build overhead.
- **Root Wallpaper Pass-Through:** Always clear the GTK window canvas with `CAIRO_OPERATOR_CLEAR` + `cairo_paint()` before rendering overlay elements (`CAIRO_OPERATOR_OVER`). Never draw near-opaque fills over the configured desktop wallpaper.
- **Floating Transparent Telemetry Panels:** Render auxiliary desktop HUD metrics (such as Router Status and audio telemetry) floating transparently over the root wallpaper without enclosing card panels or opaque fill boxes.
- **Dual-State Circular Reactor Core:** The central reactor features seamless dual-state crossfading: at idle, it renders the iconic cyan/blue radial gradient sphere, glowing perimeter ring, and crisp `FLOWORKOS.COM` sovereign branding; during active tool execution, it smoothly crossfades into the Living Emerald Matrix Telemetry Core with circular clipping (`cairo_clip`), streaming live tool code, diffs, terminal commands, scanlines, and status badges inside `r = 86.0`.
- **Resource Footprint Guard:** Keep the adaptive 5/10 FPS schedule and measure CPU/RSS under systemd before making fixed footprint claims.
- **Process Management:** Always declare `KillMode=process` in desktop systemd service units.

## 3. Strict Prohibitions
- NEVER reintroduce CPython, PyGObject, or GIL-locked runtimes into desktop background motion daemons.
- NEVER draw blocking or opaque backgrounds that cover cockpit glass art or user desktop icons.
