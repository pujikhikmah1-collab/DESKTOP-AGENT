# Flowork Compositor

This crate starts the first migration milestone: a Smithay compositor running
inside a normal Winit window under the current desktop session. It exposes a
separate Wayland socket, supports `wl_shm`, EGL/dmabuf client buffers, and
basic `xdg-shell` toplevel surfaces. Keyboard, pointer, and scroll input from
the Winit window is forwarded to the focused Wayland client, and frame
callbacks are sent after rendering.

Validated `xdg_toplevel.move` requests move a window while the initiating
pointer button is held. Initial `xdg_popup` support tracks nested popups,
constrains their placement to the output, handles reposition requests, and
uses Smithay's popup grabs. Popup behavior still needs manual validation.
This is still a nested prototype: it does not take over DRM/TTY or change Niri,
the active session, or the installed Slint desktop.

## Run

From the repository root:

```sh
cargo run --manifest-path core/engine/flowork-compositor/Cargo.toml
```

The compositor logs its private socket name, for example `wayland-2`. In a
second terminal, launch a Wayland client with that socket. For example:

```sh
WAYLAND_DISPLAY=wayland-2 alacritty -e sh -lc 'printf "Smithay render test\n"; sleep 10'
```

Replace the example socket with the name printed at startup. Alacritty and the
Flowork Slint preview have both rendered successfully as nested clients.
Validate popup placement, repositioning, outside-click dismissal, keyboard
focus, and window movement manually before moving on to a separate DRM/TTY
experiment.

To validate window movement, use a client with a titlebar or header that
requests `xdg_toplevel.move`. Drag that header, confirm the window follows the
pointer, and release the initiating button. A normal click inside the client
should still work; clients without a move control will not initiate a move.

## Native popup demo

The Slint preview's context menu is drawn inside its main surface, so it does
not exercise the compositor's `xdg_popup` support. This small client requests
real nested `xdg_popup` surfaces and grabs when its button is clicked.

Build it from the repository root (requires Wayland and Cairo development
packages plus `wayland-scanner`):

```sh
demo_dir=core/engine/flowork-compositor/target/popup-demo
mkdir -p "$demo_dir"
wayland-scanner client-header /usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml "$demo_dir/xdg-shell-client-protocol.h"
wayland-scanner private-code /usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml "$demo_dir/xdg-shell-protocol.c"
cc -std=c11 -Wall -Wextra -I"$demo_dir" core/engine/flowork-compositor/examples/xdg-popup-demo.c "$demo_dir/xdg-shell-protocol.c" $(pkg-config --cflags --libs wayland-client cairo) -o "$demo_dir/xdg-popup-demo"
WAYLAND_DISPLAY=wayland-2 "$demo_dir/xdg-popup-demo"
```

Replace `wayland-2` with the socket printed by the compositor. Click the
cyan button to open the popup, click its first row to open a nested popup, and
click outside the popup tree to test dismissal.
