# Flowork Files

Flowork Files is a local file browser. Double-click a folder to browse it and
a file to open it with its default application. Select a row and press Enter,
or double-click it. Use the up and home buttons, Alt+Up, or Alt+H for
navigation; Escape closes the window. Local paths and local `file://` URLs are
supported.

## Background artwork

The app loads `/opt/floworkos/assets/flowork-glass-background.png`, scales it
to the **1066×662 px** window, and draws its controls over the artwork. This
PNG is app artwork, not the desktop wallpaper. The red control in the artwork
closes Flowork Files; Escape also closes the window. Do not add a separate
visible close button.

## Form and control styling

For new in-app forms, keep the Flowork glass look: translucent cool blue/slate
surfaces, fine soft-white borders, readable dark text, and subtle hover and
pressed states. Use muted blue for primary actions and restrained teal for
status; avoid opaque saturated blocks or gold focus outlines. Keep fields and
buttons visually consistent within Flowork Files.

The desktop runner requires a Wayland compositor with GTK layer-shell support.
Nemo remains installed as a fallback file manager.

The Wallpaper widget's contrast slider also controls the File Manager glass
opacity live. The window opacity has a 25% minimum so its controls do not
become invisible at the slider's lowest setting.
