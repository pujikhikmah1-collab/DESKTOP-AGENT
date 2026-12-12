# 🎛️ IMPLEMENTATION PLAN: Native Rust Migration for Kamidi Mastering Pro (v5.0.10)

## 1. Objective
Replace the legacy Python/WebKit wrapper in `/opt/floworkos/apps/kamidi-mastering/` with a high-performance, native Linux executable written in Rust (`kamidi-mastering-bin`). The application will be powered by authentic web and DSP assets surgically extracted from `Kamidi Mastering Pro_5.0.10_x64-setup (1).exe` using the Brotli table reverse-engineering protocol.

---

## 2. Reverse-Engineering Findings & Key Context
- **Binary Source**: `/home/awenk/Downloads/Kamidi Mastering Pro_5.0.10_x64-setup (1).exe` -> `kamidi-mastering-pro-v5.exe` (PE32+ x86_64).
- **Embedded Table Location**: `.rdata` section (Virtual `0x14089f000`, file offset `0x89e200`), table starting at `0x983d48`.
- **Extracted Authentic Assets (31 Files)**:
  - `index.html` (159 KB) & `index_head.html` (174 KB)
  - `css/style.css` (38 KB)
  - `js/app.js` (132 KB), `js/presets.js` (34 KB)
  - `js/engine/AudioEngine.js` (57 KB) & DSP modules (ParametricEQ, MultibandCompressor, Limiter, Clipper, TransientShaper, DynamicEQ, SubBass808, NoiseReduction, DSPNode, FXChain)
  - `js/lufs/` (lufs.js, true-peak.js, k-weighting.js)
  - `fonts/` (Inter, JetBrains Mono) & `img/logo.png`
- **IPC Interface**:
  - `bypass_read_dir_presets`: Scan preset folder and return JSON array of preset filenames.
  - `bypass_read_preset`: Read JSON preset file from disk.
  - `bypass_write_preset`: Write JSON preset file to disk.
  - `bypass_delete_preset`: Remove preset file from disk.
  - `dialog.open` & `dialog.save`: Native GTK file pickers for WAV/MP3/FLAC and exports.
  - `fs.readFile` & `fs.writeFile`: Fast disk I/O.

---

## 3. Implementation Steps

### Phase 1: Purge Legacy Code ("Buang App Lama")
- Back up any custom user presets to `/tmp/kamidi_user_presets_backup/` if existing.
- Remove old Python artifacts: `/opt/floworkos/apps/kamidi-mastering/bin/app.py`, `backend.py`, `tokenize.py`, `__pycache__`.
- Wipe old `gui/` directory and replace it with the clean, extracted `/tmp/kamidi_v5_extracted/` files.

### Phase 2: Native Rust Application Engine (`kamidi-mastering-bin`)
- Develop the native Rust application in `/opt/floworkos/apps/kamidi-mastering/src/`:
  - `src/main.rs`: Pure native Rust executable.
  - Links to `libgtk-3.so.0` and `libwebkit2gtk-4.1.so.0` using zero-dependency dynamic C-FFI bindings.
  - Embeds WebKit UserContentManager script message handlers (`window.webkit.messageHandlers.kamidi_ipc.postMessage(...)`) and provides a zero-lag polyfill for `window.__TAURI__.dialog`, `window.__TAURI__.fs`, and `window.__TAURI__.core.invoke`.
  - Implements:
    - Native file dialogs via GTK `GtkFileChooserDialog` (`open_files`, `save_file`, `select_folder`).
    - Direct disk I/O (`read_file_base64`, `write_file_bytes`, preset operations).
    - WebKit performance tuning according to Sovereign Doctrine: Software compositor fallback prevention, hardware acceleration policy alignment, and 30 FPS visualizer throttling.

### Phase 3: Build & Verification
- Compile native Rust executable:
  ```bash
  rustc --release -O -C opt-level=3 /opt/floworkos/apps/kamidi-mastering/src/main.rs \
    -o /opt/floworkos/apps/kamidi-mastering/bin/kamidi-mastering-bin \
    -L /opt/floworkos/apps/kamidi-mastering/lib -lgtk-3 -lwebkit2gtk-4.1 -lgobject-2.0 -lglib-2.0
  ```
- Update launcher script `/opt/floworkos/bin/kamidi-mastering` to directly execute `/opt/floworkos/apps/kamidi-mastering/bin/kamidi-mastering-bin`.
- Update desktop entry `/usr/share/applications/kamidi-mastering.desktop` and `/opt/floworkos/apps/kamidi-mastering.desktop`.

### Phase 4: Validation & Visual Inspection
- Run headless health check: `/opt/floworkos/bin/kamidi-mastering --check-health`.
- Launch application on `DISPLAY=:0`.
- Verify X11 window mapping with `wmctrl -l`.
- Capture empirical screenshot via `take_screenshot` to verify pixel-perfect GUI rendering.

---

## 4. Verification & Testing
- **Exit Code 0 Verification**: The Rust binary must compile cleanly with `Exit Code 0`.
- **IPC Verification**: File dialogs and preset loading must respond in <50ms without hanging or blocking the event loop.
- **Process Memory Profile**: Memory footprint reduced compared to old Python+Node hybrid stack.
