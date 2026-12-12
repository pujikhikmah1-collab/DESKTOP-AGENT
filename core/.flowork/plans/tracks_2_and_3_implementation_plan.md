# Implementation Plan: Track 2 (App Remix Engine) & Track 3 (FlowFS Screen Memory)

## 1. Track 2: Instant App "Remix" Engine (`flowpkg remix`)
### Objective
Enable instantaneous inspection, customization, and agentic modification of any installed Craft app or `.flowapp` package via `flowpkg remix <target>`.

### Implementation Details
- File: `/opt/floworkos/bin/flowpkg`
- Add `p_remix = sub.add_parser("remix", ...)`
- Add `remix_package(target, prompt=None, inspect_only=False, apply_changes=False)`:
  - Resolves target (installed app in `/opt/floworkos/apps/<target>` or `.flowapp` file).
  - Inspects `app.json` / `manifest.json`, WebKit GUI (`ui/index.html`), and Python backend (`bin/backend.py`).
  - Supports `--inspect` to output components, entrypoints, and sandboxing rules.
  - Supports staging to `/tmp/flowork_remix/<app_id>` for safe experimentation.
  - Dispatches `app.remix` event to Flowork Neural Bus.
  - Supports `--apply` to test with `craft-app test` and re-register.

## 2. Track 3: FlowFS Screen Memory & Omnisearch
### Objective
Transform FlowFS and `flowork-ambient-eye` into a visual and contextual memory engine where desktop snapshots and active window states are indexed and searchable.

### Implementation Details
- File: `/opt/floworkos/connector/flowfs_core.py`
  - Add `flow_screen_memory` SQLite table: `(id, timestamp, window_title, app_class, screenshot_path, extracted_text, embedding)`.
  - Add `index_screen_capture(screenshot_path, window_title, app_class, text="")`: computes 128-dim embedding and persists record.
  - Add `search_screen_memory(query, limit=5)`: performs cosine similarity on stored screen memory embeddings.
- File: `/opt/floworkos/bin/flowork-ambient-eye`
  - On capture, extract active window title and class, invoke `flowfs_core.index_screen_capture()`.
- File: `/opt/floworkos/bin/flowfs-search`
  - Add `--screen` CLI flag to query screen memory and display matching snapshots, timestamps, and window titles.

## 3. Verification Plan
- Empirically verify `flowpkg remix` on an existing app (e.g. `crypto-radar`).
- Empirically trigger `flowork-ambient-eye` capture and verify it indexes into `flow_screen_memory`.
- Empirically run `flowfs-search --screen "radar"` and confirm exit code 0 and matched memory records.
