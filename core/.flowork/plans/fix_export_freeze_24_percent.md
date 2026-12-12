# FIX PLAN: Kamidi Mastering Pro Export Freeze at 24%

## 1. Problem Diagnosis
During single and batch mastering export in Kamidi Mastering Pro, the export progress bar freezes at ~24-25%.
Inspection of system logs and runtime telemetry reveals:
- WebKit2GTK IPC message size bottleneck: Audio files rendered as 24-bit WAV PCM generate 50MB - 100MB of binary data.
- In `tauri_bridge_polyfill.js`, `fs.writeFile` attempts to serialize the entire 60-100MB buffer into a massive string via `String.fromCharCode` and `btoa()`, then transmits it over WebKit IPC message handler `postMessage`.
- WebKit2GTK internal IPC message buffer has an upper limit (16-32MB). Attempting to send an 80MB string over IPC stalls the WebProcess, triggering a GLib WatchDog timeout trap (`WatchDogQueue[127197] trap int3 in libglib-2.0.so`).
- This causes the renderer process to freeze right when writing the rendered WAV begins (at ~24-25% in batch mode, or right after renderMaster).

## 2. Proposed Solution
1. **Chunked Streaming File Writer (Zero IPC Choke):**
   - Update `backend.py` to support `write_file_chunk` with an append mode (`first: True/False`).
   - Update `tauri_bridge_polyfill.js` `fs.writeFile` to slice data exceeding 256KB into safe 256KB chunks.
   - Stream chunks sequentially over `callBackend("write_file_chunk", ...)` so no single IPC payload exceeds ~350KB.
   - Emit live progress events during file writing so the progress bar smoothly glides through the write phase without freezing.

2. **Add Missing Polyfill Aliases:**
   - Add `readBinaryFile` and `writeBinaryFile` aliases to `window.__TAURI__.fs`.

3. **Kill Legacy Orphan Kamidi Process:**
   - Cleanly terminate outdated PID 52695 and ensure single-instance execution.

## 3. Implementation Steps
1. Edit `bin/backend.py` to add `write_file_chunk` handler.
2. Edit `gui/js/tauri_bridge_polyfill.js` to implement chunked binary streaming in `fs.writeFile`.
3. Verify chunked writing with 50MB test payload in WebKit2GTK achieving Exit Code 0.
4. Stage and commit changes to git repo, regenerate OTA manifests, and push upstream.
