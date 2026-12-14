# Flowork Search

Flowork Search is a React launcher packaged as a native Tauri application. Its
Flowork OS interface includes a live clock, calendar, Mr.Flow console, music
player, and CPU/RAM/GPU status widgets. Its Rust backend discovers visible
desktop applications through GIO and launches the selected desktop entry.
Search matches application names, descriptions, desktop IDs, and executable
names.

The interface uses a static silk-wave wallpaper, glass surfaces, and fluid
connectors. The top-bar search uses installed desktop entries rather than a
sample application catalog.

The Theme panel lists images from Flowork's wallpaper folder and `~/Pictures`,
with source filters and horizontal scrolling. Selecting a thumbnail applies
it through Flowork's wallpaper settings helper and updates the desktop
background; the folder button opens the native image picker.

## Build

```bash
deno task build
/opt/floworkos/apps/flowork-search/build.sh
```

For a browser preview backed by the local GIO catalog, build the native binary
first, then run:

```bash
deno task dev
```

The build requires Deno, Rust, GTK 3, and WebKitGTK 4.1. Window placement and
decoration are managed by the active Flowork desktop compositor.
