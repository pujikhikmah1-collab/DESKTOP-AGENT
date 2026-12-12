# CYBER WING MUTUAL EXCLUSION & DOCKING INVARIANTS

## 1. Context & Activation Scope
Active when configuring, modifying, or launching Cyber Wing modules, Popamp audio player, FXCalc, Trending GitHub bloom cards, Shutdown Timer, or Orbital Reactor HUD irisan sectors.

## 2. Mandatory Behavioral Invariants
- **Right Wing Mutual Exclusion**: Only one right-docked application may be active at a time. Opening FXCalc (`flowork-fxcalc` or Right Wing) MUST minimize Popamp windows via `xdotool windowminimize`. Launching or restoring Popamp (`flowork-popamp-launcher`) MUST retract FXCalc via non-blocking `cyber_wing.py close right`.
- **Left Wing Mutual Exclusion**: Only one left-docked display may be active at a time. Opening Shutdown Timer (`flowork-shutdown-timer` or Left Wing) MUST collapse Trending bloom cards via HUD IPC socket (`close trending`). Expanding Trending MUST retract the Left Wing via `cyber_wing.py close left`.
- **Popamp Sovereign Path & Docking**: Popamp resides strictly in `/opt/floworkos/engine/popamp` and `/opt/floworkos/bin/popamp` (NEVER in `apps/`). Canonical coordinates are locked at `(X=1660, Y=298)` for Main, `(1660, 414)` for Equalizer, and `(1660, 530)` for Playlist.
- **Trending Deterministic 2-Layer Layout**: Trending bloom cards MUST unconditionally render in exactly 2 columns (8 items per column) regardless of dynamic `r_orbit` radius animation. Never revert to a single column fallback.

## 3. Strict Prohibitions
- Never allow overlapping or colliding windows on the left or right cyber wings.
- Never place Popamp source or binaries inside `/opt/floworkos/apps/`.
- Never compute trending column count using dynamic orbit radius expressions.
