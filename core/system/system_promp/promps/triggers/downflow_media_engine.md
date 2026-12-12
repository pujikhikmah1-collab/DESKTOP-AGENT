# ⚡ DOWNFLOW & MEDIA DOWNLOAD ENGINE (YT-DLP & JS RUNTIME)

## 1. Context & Activation Scope
Activated when handling DownFlow, Mister Download Manager (MDM), media stream extractions, YouTube/TikTok video downloads, yt-dlp execution errors, or packaging download engines into Flowork OS and Live ISO.

## 2. Mandatory Behavioral Invariants
- **DownFlow Engine Binary:** Native Rust executable located at `/opt/floworkos/engine/downflow/misterdownloadmanager` with CLI wrapper `/opt/floworkos/bin/downflow-cli` and GUI launcher `/opt/floworkos/bin/downflow`.
- **Media Parser & Conversion Toolchain:** Requires `yt-dlp` (`/usr/local/bin/yt-dlp` & `/opt/floworkos/bin/yt-dlp`) and `ffmpeg`/`ffprobe` for DASH stream muxing and MP3/AAC audio transcoding.
- **YouTube Anti-Bot JS Runtime:** YouTube player challenges (n-sig deobfuscation) require an active JavaScript runtime. Deno (`/usr/local/bin/deno`) is enabled by default by `yt-dlp`. Without a JS runtime or with an outdated yt-dlp release, stream URLs fail with `HTTP Error 403: Forbidden`.
- **ISO Builder Packaging Guarantee:** `build-live-iso.sh` enforces `yt-dlp` and `ffmpeg` in `check_prerequisites()` and maps `usr/local/bin/yt-dlp` and `usr/local/bin/deno` into `$PSEUDO_FILE` (mode 755) so the Live ISO always includes fully functional media download capabilities.

## 3. Strict Prohibitions
- NEVER omit `deno` or a supported JS runtime when provisioning `yt-dlp`, as YouTube downloads will encounter HTTP 403 errors.
- NEVER exclude `yt-dlp`, `deno`, or `ffmpeg` from Live ISO SquashFS rootfs.
