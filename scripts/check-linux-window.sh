#!/usr/bin/env bash
# Run the installed launcher command without extra flags and check that the
# dashboard opens. Requires an X display; writes a screenshot to $1.
set -euo pipefail
shot="${1:?Usage: check-linux-window.sh screenshot.png}"
command="$(sed -n 's/^Exec=//p' /usr/share/applications/rust_top.desktop)"
export XDG_CONFIG_HOME="$(mktemp -d)"
unset WAYLAND_DISPLAY
$command &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
sleep 12
kill -0 "$pid"
import -window root "$shot"
# The dashboard's default content size differs from every earlier interface.
xwininfo -root -tree | tee /dev/stderr | grep -q '"RustTop".* 1623x860'
# A blank window has only a handful of colors.
colors="$(identify -format %k "$shot")"
echo "screenshot colors: $colors"
test "$colors" -gt 200
