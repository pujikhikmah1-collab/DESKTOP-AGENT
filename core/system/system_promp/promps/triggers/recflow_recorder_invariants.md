# RECFLOW SCREEN RECORDER & IPC INVARIANTS

## 1. Context & Activation Scope
Active when configuring, modifying, or troubleshooting RecFlow screen recorder (`/opt/floworkos/apps/recflow/`), its WebKit IPC bridge, native GTK header, FFmpeg GPU NVENC/CPU recording engine, or state transitions.

## 2. Mandatory Behavioral Invariants
- **Two-Way IPC Contract**: The WebKit message handler (`floworkBridge`) transmits `{ action: "execute", reqId, payload }`. The native GTK wrapper in `bin/app.py` must forward calls to `backend.execute(payload)` and return responses via `window['_flowork_cb_' + reqId](data)`.
- **Action Aliases**: `backend.py` must support both short and canonical action names (`start`/`start_recording`, `stop`/`stop_recording`, `list`/`list_recordings`).
- **Visual State Divergence**:
  - STOP/IDLE State: Perfect red circle (`border-radius: 50%`) with smooth white inner circle and "KLIK UNTUK REKAM" label.
  - RECORDING State: Pulsing Obsidian squircle (`border-radius: 22px`, red border `3px solid #ff3366`) with solid white/red STOP square icon (`■`) and animated "SEDANG MEREKAM (KLIK STOP)" label.
- **Hardware Acceleration**: Automatically detect NVIDIA NVENC (`h264_nvenc`) before falling back to VAAPI or `libx264`.

## 3. Strict Prohibitions
- Never execute DOM mousemove window dragging; dragging is strictly reserved for native GTK `begin_move_drag`.
- Never use unverified DOM element queries (`getElementById('gpuText')`) without null guards.
- Never lose active FFmpeg process handles; window close must cleanly trigger `stop_recording()`.
