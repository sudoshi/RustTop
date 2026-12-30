#!/usr/bin/env bash
# Run the installed launcher command without extra flags and check that the
# dashboard opens and can end a process. Requires an X display and xdotool.
# Writes a screenshot to $1 and another beside it with the prefix "end-".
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

# End a throwaway process through the window: filter, select, request, confirm.
victim="$XDG_CONFIG_HOME/rtvictim"
cp "$(command -v sleep)" "$victim"
"$victim" 300 &
victim_pid=$!
trap 'kill "$pid" "$victim_pid" 2>/dev/null || true' EXIT
window="$(xdotool search --name '^RustTop$' | tail -1)"
xdotool windowfocus "$window"
sleep 2
xdotool type --delay 100 '/rtvictim'
sleep 1
xdotool mousemove 900 175 click 1
sleep 1
xdotool key Delete
sleep 1
import -window root "$(dirname "$shot")/end-$(basename "$shot")"
kill -0 "$victim_pid"
xdotool key Return
for _ in $(seq 20); do
    if ! kill -0 "$victim_pid" 2>/dev/null; then
        echo "process ended after confirmation"
        kill -0 "$pid"
        exit 0
    fi
    sleep 0.25
done
echo "error: the confirmed process is still running" >&2
exit 1
