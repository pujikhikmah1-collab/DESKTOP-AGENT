# AUTO MUSIC TRACK SPLITTER & ORBITAL HUD NODE INVARIANTS

## 1. Context & Activation Scope
Active when executing audio compilation splitting, playlist slicing, silence gap detection, Popamp playlist generation, or interacting with Orbital Reactor HUD Node 08 (`track_split`).

## 2. Mandatory Behavioral Invariants
- **Engine Isolation (Outside Apps)**: The Rust Track Splitter engine resides in `/opt/floworkos/engine/track_splitter/src/` and its compiled binary is `/opt/floworkos/bin/flowork-track-split-rs`; `/opt/floworkos/bin/flowork-track-split` is the CLI launcher. It is strictly forbidden inside `/opt/floworkos/apps/`.
- **Heavy Asset Boundary**: Any heavy models or Python venvs required for audio processing must live inside `/opt/floworkos/runtime/` (`models/` or `venvs/`), never in git.
- **Media Coverage**: Probe audio streams with FFprobe rather than restricting by extension. Accept audio and video containers; extract the first audio stream from video and write those tracks as MP3. Offer an all-files choice in the picker.
- **Acoustic Silence Detection**: Use native FFmpeg `silencedetect` with lossless stream-copy (`-c copy`) for compatible audio containers; use high-quality MP3 encoding for video and unsupported audio containers.
- **Duration Guard (Anti-False-Split)**: Enforce a minimum segment threshold (default 45s). Shorter silence intervals must be automatically merged into the surrounding track to prevent intra-song breakdown truncation.
- **Deterministic Output & M3U**: Save all split tracks into `$HOME/Music/Splits/<Album_Name>/` alongside an auto-generated `<Album_Name>.m3u` playlist compatible with Popamp.

## 3. Strict Prohibitions
- Never re-encode audio lossily when lossless stream-copy is achievable.
- Never hardcode user home paths; dynamically resolve `$HOME/Music`.
- Never restore `file_manager` to Orbital Node 08; Slot 08 is dedicated to `track_split`.
