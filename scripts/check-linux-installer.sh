#!/usr/bin/env bash
# Exercise the package on a fresh hosted runner with Xvfb and xdotool.
set -euo pipefail
if [[ "$#" -ne 1 || ! -f "$1" || "$1" != *.deb ]]; then
    echo "Usage: check-linux-installer.sh path/to/rust-top.deb" >&2
    exit 2
fi
if [[ "${USE_HOSTED_INSTALL:-}" != "github-hosted" || "${GITHUB_ACTIONS:-}" != "true" ]] ||
    [[ -e /usr/bin/rust_top || -e /usr/share/applications/rust_top.desktop ]]; then
    echo "Installation checks require a clean GitHub-hosted machine" >&2
    exit 1
fi
pkg="$(realpath "$1")"
base="$(cd "$(dirname "$0")" && pwd)"
name="$(dpkg-deb -f "$pkg" Package)"
version="$(awk -F'"' '/^version = /{print $2;exit}' "$base/../Cargo.toml")"
test "$name" = rust-top
test "$(dpkg-deb -f "$pkg" Architecture)" = amd64
package_version="$(dpkg-deb -f "$pkg" Version)"
test "${package_version%%-*}" = "$version"
work="$(mktemp -d)"
installed=0
cleanup() {
    if [[ "$installed" = 1 ]]; then sudo dpkg --purge "$name"; fi
    rm -rf "$work"
}
trap cleanup EXIT
dpkg-deb -x "$pkg" "$work/payload"
binary="$work/payload/usr/bin/rust_top"
required="$(objdump -T "$binary" | grep -oE 'GLIBC_2\.[0-9]+' | sort -Vu | tail -1 | sed 's/GLIBC_//')"
declared="$(dpkg-deb -f "$pkg" Depends | sed -nE 's/.*libc6 \(>= ([0-9.]+)\).*/\1/p')"
echo "glibc required: $required, declared: $declared"
test -n "$required" && test -n "$declared"
dpkg --compare-versions "$required" le "$declared"
python3 "$base/check-icons.py" linux "$work/payload"
sudo apt-get install -y "$pkg"
installed=1
cmp "$binary" /usr/bin/rust_top
cmp "$work/payload/usr/share/applications/rust_top.desktop" /usr/share/applications/rust_top.desktop
python3 "$base/check-icons.py" linux /
test "$(/usr/bin/rust_top --version)" = "rust_top $version"
/usr/bin/rust_top --summary --no-gpu > "$work/summary"
grep -q '^Memory:' "$work/summary"
python3 "$base/check-lan.py" /usr/bin/rust_top
xvfb-run -a -s "-screen 0 1700x960x24" python3 "$base/check-lan-window.py" /usr/bin/rust_top
xvfb-run -a -s "-screen 0 1700x960x24" python3 "$base/check-lan-fleet.py" /usr/bin/rust_top --window
echo "DEB_INSTALLED rust_top $version, payload, icons, desktop entry and summary verified"
xvfb-run -a -s '-screen 0 1700x960x24' bash "$base/check-linux-window.sh" dashboard.png
sudo dpkg --purge "$name"
installed=0
test ! -e /usr/bin/rust_top
test ! -e /usr/share/applications/rust_top.desktop
test ! -e /usr/share/icons/hicolor/scalable/apps/rust_top.svg
test ! -e /usr/share/icons/hicolor/256x256/apps/rust_top.png
echo 'DEB_REMOVED executable, icons and launcher'
