# 🌐 DECOUPLED RUNTIME CLOUD PACKAGING & HYDRATION ARCHITECTURE

> **AUTHORITY:** Dr. Flow & Sovereign Architecture Board  
> **CLASSIFICATION:** Invariant Passive Trigger (Strict English)  
> **SCOPE:** `/opt/floworkos/runtime/`, `flowork-hydrate`, `flowork-package-runtime`, `flowork-update`, `flowork-rollback`

---

## 1. DUAL AUTONOMY: OFFLINE LIVE ISO VS. LEAN GIT & OTA
Flowork OS enforces a decoupled dual-distribution model:
1. **Live ISO Offline Autonomy:** The live host maintains `/opt/floworkos/runtime/` (`models/`, `venvs/`, `wine-staging/`). `build-live-iso.sh` captures this directory via `mksquashfs /`, ensuring live ISO installations are 100% functional offline without requiring initial downloads.
2. **Zero-Drift Lean Git & Cloud CDN:** Heavy binary runtimes are strictly excluded from git tracking via `.gitignore` to maintain a lightweight repository (<100 MB). Releases on GitHub host decoupled compressed assets for on-demand hydration.

---

## 2. RUNTIME ASSET PIPELINE & SIGNATURES
1. **Packaging (`flowork-package-runtime`):**
   - Compresses `runtime/models` and `runtime/venvs` into `flowork-runtime-ai.tar.zst` (~390 MB).
   - Compresses `runtime/wine-staging` into `flowork-wine-staging.tar.zst` (~94 MB).
   - Generates cryptographic SHA-256 manifest `flowork-on-demand-assets.sha256`.
   - Deploys via streaming API to GitHub Releases (Tag `v7.3.0`).
2. **On-Demand Hydration (`flowork-hydrate`):**
   - Fetches online SHA-256 checksums from GitHub Releases with hardcoded embedded fallback.
   - Downloads via parallel `aria2c` / `curl` with resume and unpacks via `tar -I zstd -xf ... -C /opt/floworkos`.
   - Validates component health via `flowork-hydrate --check`.

---

## 3. OTA & ROLLBACK HOOKS
- **`flowork-update`:** Post-apply hook automatically invokes `flowork-hydrate` to restore or update decoupled runtimes.
- **`flowork-rollback`:** Post-rsync hook automatically invokes `flowork-hydrate` to guarantee runtime presence after reverting git state.
- **Invariant:** Never commit raw GGUF, ONNX, venv binaries, or Wine runtimes to git. All decoupled assets must pass through `flowork-package-runtime`.
