# AUDIO SPECTRUM VISUALIZER & LOW-LATENCY CAPTURE INVARIANTS

## 1. Context & Activation Scope
Triggered when developing, modifying, or troubleshooting the desktop audio spectrum visualizer (`flowork-audio-spectrum`, `flowork-bottom-spectrum`), PipeWire/PulseAudio sink monitor capture, low-latency audio streaming, reboot persistence, or desktop layer transparency in Flowork OS.

## 2. Mandatory Behavioral Invariants
- **Low-Latency Parec Streaming:** Always pass `--latency-msec=20` to `parec` when capturing sink monitors or audio sources. Omitting it causes PipeWire to buffer audio chunks for up to 2000ms, stalling real-time FFT analysis and causing phantom idle detection.
- **Dynamic Sink Resolution & Auto-Recovery:** The spectrum daemon must dynamically resolve `pactl get-default-sink` to track active playback devices (e.g. YouTube, media players, USB/analog switching) and auto-reconnect if the sound server restarts or changes endpoints.
- **Generic User Session Systemd Units:** Define user units under `default.target` with `%t` runtime specifiers (`Environment=PULSE_SERVER=unix:%t/pulse/native`, `Environment=XDG_RUNTIME_DIR=%t`). Never hardcode developer UIDs (`1001`) or bind exclusively to `graphical-session.target`.
- **Translucent Cyber Crystal Aesthetic (Samar & Slender):** Maintain delicate, slender crystal pillars (`BAR_WIDTH <= 7.0`, `BAR_GAP >= 9.0`, `global_alpha <= 0.42`) anchored strictly to the desktop background layer (`Gdk.WindowTypeHint.DESKTOP`, `set_keep_below(True)`) with an empty `cairo.Region()` input mask for 100% click-through.
- **Measured Screen Placement:** In the green-screen desktop layout, size and position the bottom spectrum relative to the measured screen face rather than the physical monitor edge.
- **ISO Builder & Skel Inclusion:** Synchronize daemon and UI service units across `/etc/xdg/systemd/user/`, `/etc/skel/.config/systemd/user/default.target.wants/`, and `/opt/floworkos/iso-builder/build-live-iso.sh`.

## 3. Strict Prohibitions
- NEVER run `parec` without `--latency-msec=20` in real-time visualizer loops.
- NEVER render solid, thick, or opaque visualizer bars that block wallpapers, icons, or desktop menus.
- NEVER hardcode developer UIDs in systemd service definitions.
