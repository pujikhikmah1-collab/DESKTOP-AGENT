# AMBIENT OPTICAL CRYSTAL DESKTOP HUD DOCTRINE

## 1. Context & Activation Scope
Applies when building, styling, or debugging Flowork desktop HUD widgets, Cairo overlays, or X11 input regions.

## 2. Mandatory Behavioral Invariants
- Keep the wallpaper visible by default; when the user requests an opaque pattern, use an opaque base except for explicitly requested transparent cutouts. HUD windows must remain non-focusable, skip taskbar/pager, and above motion wallpapers.
- Keep the selected wallpaper visible across the full screen beneath translucent HUD shading. When the user removes the top/bottom pattern strokes, do not draw replacement edge lines; preserve the concave feel through mirrored, smooth transparent wing boundaries. Keep the Skills catalog readable on a soft fading scrim and leave clear space between it and the scaled-down reactor. Clip right-dashboard visualizer bars to their card. Place ambient spectrum ribbons along both inner wing curves, direct their bars toward the workspace, and stop them before they overlap it; keep HUD widgets and temporary subtitles within the curved safe area.
- Anchor the left and right HUD wings to their respective viewport edges and center the main workspace and its panels on the viewport's horizontal axis. Keep rendered positions, hit tests, and native input regions synchronized when moving these groups.
- On the right wing, derive the upper contours of Clean and System Monitor directly from the canonical top Bézier, and the lower contours of Calendar and Storage & I/O directly from the canonical bottom Bézier. Place the clock in the System Monitor header and preserve clearance from the folder dock.
- Scale rendered geometry, hit tests, and input regions through the same viewport transform. Verify compact (1366x768), standard (1920x1080), and ultrawide (2560x1080) layouts.
- Keep each control's drawing, hit target, and native input region aligned. Circular controls require radial hit tests; test center, visible edge, and outside points at multiple viewport scales.
- Keep the small Output and Mic mute controls on their respective wings; expose hit regions only for controls that are visibly enabled.
- Abbreviated list labels must reveal their complete value in a bounded hover tooltip without changing compact row geometry.
- Clicking a skill row copies its complete name and shows confirmation.
- Focus Mode must hide secondary panels, System Monitor, music visualizers, and their X11 input targets while preserving the workspace, agent activity, and a visible exit control below Search.
- Run hardware, IPC, and filesystem telemetry asynchronously; never block a draw callback.
- Preserve translucent glass styling and restrained idle contrast, with legible hover feedback.

## 3. Strict Prohibitions
- Never place a HUD below a motion wallpaper or use opaque panels that hide it.
- Never clip labels or let widgets extend beyond the measured screen bounds.
- Never implement a circular visual control with a text-only click target.
