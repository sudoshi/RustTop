#!/usr/bin/env bash
# Verify the exact ZIP intended for GitHub, without modifying the signed app.
set -euo pipefail
ZIP="${1:?Usage: verify-macos-release.sh path/to/RustTop.zip version}"
VERSION="${2:?Expected version, e.g. 0.4.0}"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT
APP="$TMP_DIR/RustTop.app"
PLIST="$APP/Contents/Info.plist"

ditto -x -k "$ZIP" "$TMP_DIR"
if [[ "$(plutil -extract CFBundleIdentifier raw -o - "$PLIST")" != io.github.sudoshi.RustTop ||
      "$(plutil -extract CFBundleShortVersionString raw -o - "$PLIST")" != "$VERSION" ]]; then
    echo "error: expected RustTop $VERSION in the ZIP" >&2
    exit 1
fi

lipo "$APP/Contents/MacOS/rust_top" -verify_arch x86_64 arm64
codesign --verify --deep --strict --all-architectures "$APP"
for arch in x86_64 arm64; do
    info="$(codesign -dv --arch "$arch" --verbose=4 "$APP" 2>&1)"
    if ! grep -q '^Authority=Developer ID Application:' <<<"$info" ||
       ! grep -q '^CodeDirectory.*runtime' <<<"$info" ||
       ! grep -q '^Timestamp=' <<<"$info"; then
        echo "error: missing Developer ID signature, hardened runtime or timestamp for $arch" >&2
        exit 1
    fi
done
xcrun stapler validate "$APP"
spctl --assess --type execute --verbose=2 "$APP"
