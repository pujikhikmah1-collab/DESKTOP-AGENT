#!/bin/sh
set -eu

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
exec "$compositor" --backend drm --session
