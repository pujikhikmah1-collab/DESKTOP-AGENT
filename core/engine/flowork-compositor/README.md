# Flowork Compositor

This crate starts the first migration milestone: a Smithay compositor running
inside a normal Winit window under the current desktop session. It exposes a
separate Wayland socket, supports `wl_shm`, EGL/dmabuf client buffers, and
basic `xdg-shell` toplevel surfaces. Keyboard, pointer, and scroll input from
the Winit window is forwarded to the focused Wayland client, and frame
callbacks are sent after rendering.

Popup surfaces are dismissed. This is still a nested prototype: it does not
take over DRM/TTY or change Niri, the active session, or the installed Slint
desktop.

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
Flowork Slint preview have both rendered successfully as nested clients. Next,
validate keyboard/pointer/scroll interaction manually and add popup support
before moving on to a separate DRM/TTY experiment.
