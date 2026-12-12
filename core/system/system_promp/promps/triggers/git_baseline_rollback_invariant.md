# GIT BASELINE ROLLBACK TO RILIS GOLDEN BASELINE INVARIANTS

## 1. Context & Activation Scope
Active when invoking `flowork-rollback`, resetting git history, creating repository releases, or recovering system state from upstream GitHub.

## 2. Mandatory Behavioral Invariants
- **Strict Remote-Only GitHub Source**: Rollback and OTA updates MUST strictly resolve releases, tags, and file deltas directly from GitHub upstream (origin and GitHub API), never falling back to unpushed local tags or local commits.
- **Targeted Commit Filtering**: `flowork-rollback` MUST target exclusively commits matching the latest official golden release message (`RILIS V.1.0.0` or tag `RILIS-V.1.0.0` / `v1.0.0`). Regardless of newer downstream experimental commits pushed to GitHub, rollback resolves solely to this verified golden baseline.
- **Atomic Repository & System Alignment**: Rollback resets the local repository hard to the golden commit and syncs `/core/`, `/skel/`, and `/system/bin/` to `/opt/floworkos/`, `/etc/skel/`, and `/usr/local/bin/`.
- **Protected User Data**: User secrets (`token`, `vault.json`), configuration (`flowork.dev`), chat history, and heavy AI model runtimes (`/opt/floworkos/runtime/`) must remain excluded from overwrite during rollback.
- **Service Rejuvenation**: After files are restored, restart essential desktop user services (`flowork-center-reactor-hud.service`) with zero zombie processes.

## 3. Strict Prohibitions
- Never allow `flowork-rollback` to restore untargeted arbitrary commits.
- Never overwrite `/opt/floworkos/runtime/` during rollback.
- Never hardcode personal username paths in rollback scripts.
