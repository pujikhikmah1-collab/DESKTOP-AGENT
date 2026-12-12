# Implementation Plan: Rebranding Engine `craft-app` to `flow-app` & Suffix `*flow` Ecosystem

## 1. Background & Motivation
Currently, application synthesis in Flowork OS uses the `craft-app` CLI (`/opt/floworkos/bin/craft-app`) and creates generic `*craft` names or arbitrary IDs. To strongly integrate with the Flowork OS sovereign brand identity, the generation engine will be transformed into `flow-app`, and all synthesized applications will enforce an auto-suffixed `*flow` identity (e.g. `notesflow`, `diskflow`, `monitorflow`).

## 2. Scope & Key Files
- **Primary Engine Script:**
  - Create `/opt/floworkos/bin/flow-app` (refactored from `craft-app`).
  - Update `sanitize_app_id()` to enforce `*flow` suffix:
    - If `app_id` does not end with `flow`, append `flow` (e.g., `calc` -> `calcflow`, `my-tool` -> `mytoolflow` or `my-toolflow`).
    - Standardize formatting so names and binaries are clean, uniform, and clash-free.
  - Symlink `/opt/floworkos/bin/craft-app` -> `flow-app` for backward compatibility.
  - Symlink `/usr/local/bin/flow-app` -> `/opt/floworkos/bin/flow-app`.
- **Template & Branding Updates:**
  - Update templates in `/opt/floworkos/apps/craft-anything/templates/` (or symlink `/opt/floworkos/apps/flow-app/templates/`).
  - Update Quantum Glass branding in template UI to display `FLOW APP • SOVEREIGN JIT`.
  - Ensure standard aesthetics (Obsidian `#000000`, blur, neon green `#00ff66`, cyan `#00f2fe`).
- **Flowork OS System Prompts & Passive Triggers:**
  - Update `/opt/floworkos/system/system_promp/promps/triggers/app_on_demand_synthesis.md` to reference `flow-app` and the `*flow` naming mandate.
  - Update `/opt/floworkos/system/system_promp/promps/triggers.json` to include `flow-app` keywords and rules.
- **Verification & Testing:**
  - Test `flow-app create testapp --name "Test Flow" --desc "Test app" --icon "🚀"`.
  - Verify that the app is synthesized as `testappflow` in `/opt/floworkos/apps/testappflow`.
  - Verify runner at `/opt/floworkos/bin/testappflow`.
  - Verify `flow-app test testappflow` returns Exit Code 0.
  - Verify backward compatibility: calling `craft-app list` and `flow-app list` both succeed.
  - Clean up test artifacts via `flow-app delete testappflow`.

## 3. Implementation Steps
1. **Develop `flow-app`:**
   - Clone and enhance `/opt/floworkos/bin/craft-app` into `/opt/floworkos/bin/flow-app`.
   - Implement `format_flow_id(raw_id)` logic ensuring ID ends with `flow`.
   - Update descriptions, help text, logs, and metadata tags from `craft-app` to `flow-app`.
   - Set executable permissions `chmod 755 /opt/floworkos/bin/flow-app`.
   - Symlink `/usr/local/bin/flow-app` to `/opt/floworkos/bin/flow-app`.
   - Symlink `/opt/floworkos/bin/craft-app` to `/opt/floworkos/bin/flow-app`.
2. **Update Templates & Visual Identity:**
   - Ensure Quantum Glass template contains Flowork branding header and `FLOW APP` badges.
3. **Update Sovereign System Prompts & Passive Triggers:**
   - Modify `/opt/floworkos/system/system_promp/promps/triggers/app_on_demand_synthesis.md` to instruct Mr. Flow to invoke `/opt/floworkos/bin/flow-app` and follow the `*flow` convention.
   - Update `promps/triggers.json` to trigger on `flow-app`, `buat aplikasi`, `synthesize app`, etc.
4. **Validation:**
   - Run end-to-end synthesis test with `flow-app create demotool --name "Demo Tool Flow"`.
   - Run headless health check with `flow-app test demotoolflow`.
   - Verify registry and launcher generation.
   - Clean up demo app with `flow-app delete demotoolflow`.
   - Verify zero errors, Exit Code 0 throughout.
