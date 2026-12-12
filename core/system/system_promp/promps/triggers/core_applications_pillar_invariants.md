# CORE APPLICATIONS PILLAR INVARIANTS

## 1. Context & Activation Scope
Applies whenever developing, refactoring, deploying, or auditing internal Flowork applications, services, tools, or runtimes.

## 2. Mandatory Behavioral Invariants
- **Core System Placement:** All native Flowork applications and daemons MUST reside in canonical system pillars outside the `/opt/floworkos/apps/` folder:
  - Interactive engines, user hubs, and DSP processors $\rightarrow$ `/opt/floworkos/engine/`
  - System CLI tools, evaluators, and actuators $\rightarrow$ `/opt/floworkos/tools/`
  - Heavy ML models, virtualenvs, and compatibility layers $\rightarrow$ `/opt/floworkos/runtime/`
  - Browser extensions and shared static assets $\rightarrow$ `/opt/floworkos/share/extensions/`
- **Application Directory Role:** The `/opt/floworkos/apps/` directory is strictly reserved for backward-compatible symlinks and valid `.desktop` launchers to ensure zero ISO build breakage.
- **Runtime Offloading:** Heavy weights, VST/Demucs neural checkpoints, and Wine environments MUST live under `/opt/floworkos/runtime/` to guarantee exclusion filters and offline pre-flight passes.

## 3. Strict Prohibitions
- **NEVER** dump monolithic native runtimes, orphan Node.js projects, or dead venvs directly into `/opt/floworkos/apps/`.
- **NEVER** register ghost or dead application paths inside `/opt/floworkos/apps/apps.json`.
- **NEVER** introduce duplicate `.desktop` entries with identical Exec commands.
