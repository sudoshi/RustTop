#!/usr/bin/env bash
# Check the signed disk image and the app that a user will copy from it.
set -euo pipefail
DMG="${1:?Usage: verify-macos-release.sh path/to/RustTop.dmg version}"
VERSION="${2:?Expected version, e.g. 0.4.0}"

codesign --verify --strict "$DMG"
xcrun stapler validate "$DMG"
spctl --assess --type open --context context:primary-signature --verbose=2 "$DMG"

MOUNT="$(mktemp -d)"
cleanup() {
    if [[ "$mounted" == 1 ]]; then
        hdiutil detach "$MOUNT" >/dev/null
    fi
    if [[ -d "$MOUNT" ]]; then rmdir "$MOUNT"; fi
}
mounted=0
trap cleanup EXIT
hdiutil attach -readonly -nobrowse -mountpoint "$MOUNT" "$DMG" >/dev/null
mounted=1
APP="$MOUNT/RustTop.app"
PLIST="$APP/Contents/Info.plist"
if [[ "$(plutil -extract CFBundleIdentifier raw -o - "$PLIST")" != io.github.sudoshi.RustTop ||
      "$(plutil -extract CFBundleShortVersionString raw -o - "$PLIST")" != "$VERSION" ]]; then
    echo "error: expected RustTop $VERSION in the DMG" >&2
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
