# PASSIVE TRIGGER: POST-TROUBLESHOOTING KNOWLEDGE CRYSTALLIZATION & TRIGGER EVOLUTION

## 1. Context & Activation Scope
Triggered after resolving non-trivial bugs, troubleshooting loops, or whenever passive or active triggers require lifecycle maintenance (`crystallize`, `passive_trigger`, `active_trigger`, `abadikan`, `ingatan`, `usang`, `stale`, `auto_jit`).

## 2. Mandatory Behavioral Invariants
- **Memory Immortalization (Abadikan Ingatan):** When a bug, pipeline error, or non-obvious architecture pattern is empirically resolved (Exit Code 0), verify whether an existing trigger covers this domain. If missing, author a new Passive Trigger under `/opt/floworkos/system/system_promp/promps/triggers/<snake_case_name>.md` (<=250 words, 3-tier structure).
- **Stale Trigger Lifecycle Evolution (Anti-Kadaluarsa):** If an existing passive or active trigger (`/opt/floworkos/system/triger/`) contains obsolete paths, superseded doctrine, or conflicting logic, immediately update it in-place with refreshed ground truth. Never leave outdated directives to mislead subsequent turns.
- **Active Trigger Watchdog Maintenance:** For recurring runtime daemon or kernel failures requiring persistent asynchronous monitoring, author or update watchdog scripts in `/opt/floworkos/system/triger/`.
- **Precision Registry Routing:** Register new or updated triggers in `promps/triggers.json` using precise `hasKeywords([...])` and `promptContains([...])` rules covering both technical English terms and conversational phrasing.
- **Registry Parity & Verification:** Always validate syntax with `jq empty /opt/floworkos/system/system_promp/promps/triggers.json`, ensure 1:1 disk-to-registry parity, and sync changes via `flowork-upload`.

## 3. Strict Prohibitions
- NEVER bloat base system prompts (`00_preamble.md`, `01_core_mandates.md`, `02_operational_guidelines.md`) with ad-hoc runtime troubleshooting rules.
- NEVER leave obsolete or conflicting triggers unpruned or unrevised after learning updated architecture.
- NEVER declare a troubleshooting task complete without crystallizing the solution into the JIT trigger ecosystem.
