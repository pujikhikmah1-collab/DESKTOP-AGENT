# Flowork Network

Flowork Network is a glass-style interface for saved NetworkManager
connections. It lists Wi-Fi, Ethernet, and other profiles, shows which ones
are active, and supports connecting, disconnecting, and forgetting saved
profiles. Adding or editing profiles is not available in this app; it does not
open the legacy NetworkManager editor.

The in-app cards, buttons, badges, and menus use translucent cool-neutral
surfaces with fine highlights. New in-app forms should follow the same palette:
cool blue/slate glass surfaces, fine soft-white borders, readable dark text,
muted blue primary actions, and restrained teal status tints. Keep hover and
pressed states subtle; avoid opaque saturated blocks and gold focus outlines.
The main panel is centered within the artwork frame.

## Background artwork

On startup, the UI loads
`/opt/floworkos/assets/flowork-glass-background.png` and scales it to the
**1066×662 px** app window. The artwork is shared with Flowork Files and is
separate from the desktop wallpaper.

The red control in the artwork closes the window; the app maps a transparent
click target over it instead of drawing a second close button. Escape also
closes the window.

## Focus outline

The focus outline is drawn by the active compositor, not by the app background.
If it appears unexpectedly, adjust the compositor's window decoration policy.
Active connections use a subtle cool-teal glass tint inside the app; that
status styling is separate from the focus outline.

Flowork Network does not read or store Wi-Fi passwords. Connection changes are
made through `nmcli` and may request authorization through the system's normal
policy agent.

Run the focused tests with:

```bash
PYTHONPATH=bin python3 -m unittest discover -s tests
```

Check the UI without opening a desktop window with:

```bash
QT_QPA_PLATFORM=offscreen bin/flowork-network --check-health
```
