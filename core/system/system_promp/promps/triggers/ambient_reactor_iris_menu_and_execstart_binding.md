# Ambient Reactor Iris Menu & Systemd ExecStart Binding

### Context & Activation Scope
Applies when the central orbital reactor HUD, radial iris sectors (`menu irisan`), orbital node menu (`menu node`), or the ambient desktop unit (`flowork-motion-ambient.service`) appear degraded, missing elements, or produce stray long horizontal line artifacts.

### Mandatory Behavioral Invariants
1. **Correct ExecStart Binding:** `~/.config/systemd/user/flowork-motion-ambient.service` MUST have `ExecStart=/opt/floworkos/bin/flowork-desktop-hub`. Never bind the active service to a Python/Cython renderer. After editing the unit, always run `systemctl --user daemon-reload` before `start`/`restart`.
2. **Protected Legacy Reference:** `/opt/floworkos/theme/flowork-motion-ambient.cython.bak` is a rollback artifact only. Do not use it as the active service or restore it unless the user explicitly requests rollback. Never modify or delete the `.bak`.
3. **HUD Coexistence:** `flowork-center-reactor-hud` (separate ELF at `/opt/floworkos/bin/`) owns the radial iris sectors, the 8 orbital tool nodes, `F-CLEANER` / `PURGE NOW` core, and pointer-hover logic (`prev_hover_sec`, `hovered_cleaner`, `_draw_inner_irisan_and_cleaner`). It must keep running alongside the ambient wallpaper process; restarting ambient must never kill it.
4. **Hover Verification Protocol:** Sectors are hover-gated. To prove they render: `xdotool windowraise <hud_xid>` (HUD geometry is `X=260 Y=132 W=2040 H=816`, so the core sits at screen `1238,517`), then `xdotool mousemove 1238 517`, sleep `>=1.2s`, then `import -window root`. Never hover `1280 540` — that is the geometric screen center, not the reactor core.
5. **Occlusion-Aware Capture:** Chrome or any full-screen app at `0x3000016`/`0x3000022` sits above the HUD in `_NET_CLIENT_LIST_STACKING`. Minimize such windows before capturing, otherwise the proof screenshot shows the browser instead of the reactor.
6. **Numeric Proof:** Confirm sector rendering by diffing idle vs hover frames per annulus. A healthy open menu changes `60-80%` of pixels inside radius `0-120px`, `~43%` at `120-180px`, and `~0%` beyond `300px`.

### Strict Prohibitions
- NEVER claim the iris/node menu is restored without an empirical screenshot taken while the pointer rests on `1238,517`.
- NEVER use `pkill -f ...; cp ...` compound one-liners — they return silent `exit_code -1`. Enumerate with `pgrep -fa`, then `kill -9 <pids>`.
- NEVER switch the ambient unit back to a Python/Cython renderer without an explicit user rollback request.
- NEVER treat the long horizontal line artifact as a wallpaper defect before verifying it is not a minimized-window/compositor edge at `y≈5-10` or `y≈1020`.
