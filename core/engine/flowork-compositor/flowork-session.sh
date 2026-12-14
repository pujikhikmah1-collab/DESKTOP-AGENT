#!/bin/sh
set -eu

# Flowork OS - Sovereign Desktop Session Supervisor
# https://floworkos.com

compositor=/opt/floworkos/engine/flowork-compositor/flowork-compositor
shell=/opt/floworkos/engine/flowork-slint-preview/flowork-slint-preview

if [ ! -x "$compositor" ]; then
    echo "Flowork Smithay compositor is not installed at $compositor" >&2
    exit 1
fi

if [ ! -x "$shell" ]; then
    echo "Flowork Slint shell is not installed at $shell" >&2
    exit 1
fi

export FLOWORK_SHELL_EXECUTABLE="$shell"
runtime_dir="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
restart_marker="$runtime_dir/flowork-session.restart"
stop_marker="$runtime_dir/flowork-session.stop"

cleanup_stale_sockets() {
    rm -f "$runtime_dir"/wayland-[0-9]* 2>/dev/null || true
    rm -f "$runtime_dir"/wayland-[0-9]*.lock 2>/dev/null || true
    rm -f "$runtime_dir"/flowork-compositor.sock 2>/dev/null || true
}

restore_console() {
    if [ -c /dev/tty1 ]; then
        setterm -blank 0 -powersave off -cursor on < /dev/tty1 2>/dev/null || true
        printf '\033[?25h\033[0m' > /dev/tty1 2>/dev/null || true
    fi
}

trap restore_console EXIT INT TERM

while true; do
    if [ -f "$stop_marker" ]; then
        rm -f "$stop_marker"
        restore_console
        exit 0
    fi

    rm -f "$restart_marker"
    cleanup_stale_sockets

    status=0
    "$compositor" --backend drm --session || status=$?

    if [ -f "$stop_marker" ]; then
        rm -f "$stop_marker"
        restore_console
        exit 0
    fi

    # Relaunch on restart marker OR clean exit (logout status 0)
    if [ -f "$restart_marker" ] || [ "$status" -eq 0 ]; then
        rm -f "$restart_marker"
        sleep 1
        continue
    fi

    # On crash / non-zero error, delay before retry to prevent tight spin
    sleep 2
done
