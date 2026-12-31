#!/usr/bin/env bash
# Build a macOS .app bundle for RustTop.
# Usage: ./scripts/build-macos-app.sh [--install]
#   --install  Also copy the .app to /Applications
#
# Release options (all opt-in, via environment):
#   RUSTTOP_APP_DIR=...        Output directory (defaults to the repository root)
#   RUSTTOP_DIST_DIR=...       Disk image output directory (defaults to dist)
#   RUSTTOP_UNIVERSAL=1        Build x86_64 + arm64 (needs both Rust targets)
#   RUSTTOP_SIGN_IDENTITY=...  Developer ID Application fingerprint (overrides local .cer)
#                              Use - for a test app in target/adhoc and an -adhoc.dmg
#   RUSTTOP_PACKAGE_DMG=1      Create a DMG in dist. Only a notarized image
#                              uses the distribution filename without a suffix.
#   RUSTTOP_NOTARIZE=1         Notarize and staple the app and any requested DMG
#   RUSTTOP_NOTARY_PROFILE=... notarytool keychain profile; when unset, the asc
#                              CLI and its stored API key are used
#   RUSTTOP_LOCKED=1           Pass --locked to cargo

set -euo pipefail

APP_NAME="RustTop"
BINARY="rust_top"
BUNDLE_ID="io.github.sudoshi.RustTop"
MIN_MACOS="12.0"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$SCRIPT_DIR/.." && pwd)"
VERSION="$(grep '^version' "$REPO/Cargo.toml" | head -1 | sed 's/.*"\(.*\)"/\1/')"

UNIVERSAL="${RUSTTOP_UNIVERSAL:-0}"
SIGN_IDENTITY="${RUSTTOP_SIGN_IDENTITY:-}"
PACKAGE_DMG="${RUSTTOP_PACKAGE_DMG:-0}"
DIST_DIR="${RUSTTOP_DIST_DIR:-$REPO/dist}"
NOTARIZE="${RUSTTOP_NOTARIZE:-0}"
NOTARY_PROFILE="${RUSTTOP_NOTARY_PROFILE:-}"

# Use an ad hoc signature only for local and CI installation checks.
TIMESTAMP=--timestamp
APP_DIR="${RUSTTOP_APP_DIR:-$REPO}"
DMG_NAME="$APP_NAME-$VERSION-macos.dmg"
if [[ "$SIGN_IDENTITY" == "-" ]]; then
    if [[ "$NOTARIZE" == 1 ]]; then
        echo "error: notarization requires a Developer ID identity" >&2
        exit 1
    fi
    TIMESTAMP=--timestamp=none
    APP_DIR="${RUSTTOP_APP_DIR:-$REPO/target/adhoc}"
fi
if [[ "$PACKAGE_DMG" == 1 && "$NOTARIZE" != 1 ]]; then
    case "$SIGN_IDENTITY" in
        -) suffix=adhoc ;;
        "") suffix=unsigned ;;
        *) suffix=unnotarized ;;
    esac
    APP_DIR="${RUSTTOP_APP_DIR:-$REPO/target/$suffix}"
    DMG_NAME="$APP_NAME-$VERSION-macos-$suffix.dmg"
    for output in "$DIST_DIR/$DMG_NAME" "$DIST_DIR/$DMG_NAME.sha256"; do
        if [[ -e "$output" || -L "$output" ]]; then
            echo "error: refusing to replace $output" >&2
            exit 1
        fi
    done
fi
APP="$APP_DIR/$APP_NAME.app"
CONTENTS="$APP/Contents"
MACOS_DIR="$CONTENTS/MacOS"
RESOURCES="$CONTENTS/Resources"

if [[ "$NOTARIZE" == "1" && "$PACKAGE_DMG" == "1" && "$UNIVERSAL" != "1" ]]; then
    echo "error: release DMGs require RUSTTOP_UNIVERSAL=1" >&2
    exit 1
fi

if [[ "$NOTARIZE" == "1" && -z "$SIGN_IDENTITY" ]]; then
    # Two certificates can share a display name during rotation. The public
    # certificate selects the exact private key already held by Keychain.
    CERT="$REPO/signing/developer-id-application-current.cer"
    if [[ ! -f "$CERT" ]] || ! openssl x509 -inform DER -in "$CERT" -noout -checkend 0 >/dev/null; then
        echo "error: set RUSTTOP_SIGN_IDENTITY or provide a valid $CERT" >&2
        exit 1
    fi
    SIGN_IDENTITY="$(openssl x509 -inform DER -in "$CERT" -noout -sha1 -fingerprint | cut -d= -f2 | tr -d ':')"
    if ! security find-identity -v -p codesigning |
        awk -v fp="$SIGN_IDENTITY" '$2 == fp && /Developer ID Application:/ {found=1} END {exit !found}'; then
        echo "error: the selected Developer ID Application identity is unavailable in Keychain" >&2
        exit 1
    fi
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

# Submit to Apple, require acceptance, then staple $2 (defaults to $1).
notarize_and_staple() {
    local artifact="$1"
    local staple_target="${2:-$1}"
    local result

    echo "▶ Notarizing $(basename "$artifact")..."
    if [[ -n "$NOTARY_PROFILE" ]]; then
        result="$(xcrun notarytool submit "$artifact" --wait --output-format json \
            --keychain-profile "$NOTARY_PROFILE")"
    else
        result="$(asc notarization submit --file "$artifact" --wait --output json)"
    fi
    echo "$result"
    if ! grep -Eq '"status"[[:space:]]*:[[:space:]]*"Accepted"' <<<"$result"; then
        echo "error: Apple did not accept $artifact" >&2
        exit 1
    fi
    xcrun stapler staple "$staple_target"
}

# ── 1. Build ──────────────────────────────────────────────────────────────────
echo "▶ Building $APP_NAME (release)..."
CARGO_ARGS=(build --release --manifest-path "$REPO/Cargo.toml")
if [[ "${RUSTTOP_LOCKED:-0}" == "1" ]]; then
    CARGO_ARGS+=(--locked)
fi
if [[ "$UNIVERSAL" == "1" ]]; then
    cargo "${CARGO_ARGS[@]}" --target x86_64-apple-darwin --target aarch64-apple-darwin
    BUILT_BINARY="$TMP_DIR/$BINARY"
    lipo -create \
        "$REPO/target/x86_64-apple-darwin/release/$BINARY" \
        "$REPO/target/aarch64-apple-darwin/release/$BINARY" \
        -output "$BUILT_BINARY"
    lipo "$BUILT_BINARY" -verify_arch x86_64 arm64
else
    cargo "${CARGO_ARGS[@]}"
    BUILT_BINARY="$REPO/target/release/$BINARY"
fi

# ── 2. Bundle skeleton ────────────────────────────────────────────────────────
echo "▶ Assembling $APP_NAME.app..."
rm -rf "$APP"
mkdir -p "$MACOS_DIR" "$RESOURCES"

# Copy binary
cp "$BUILT_BINARY" "$MACOS_DIR/$BINARY"

# ── 3. Icon (.icns) ───────────────────────────────────────────────────────────
echo "▶ Building icon..."
ICONSET="$TMP_DIR/$BINARY.iconset"
mkdir -p "$ICONSET"

SRC="$REPO/assets/icons/rt-icon-tahoe.png"  # 1024×1024 master

# macOS iconset requires these exact filenames
sips -z 16   16   "$SRC" --out "$ICONSET/icon_16x16.png"      >/dev/null
sips -z 32   32   "$SRC" --out "$ICONSET/icon_16x16@2x.png"   >/dev/null
sips -z 32   32   "$SRC" --out "$ICONSET/icon_32x32.png"      >/dev/null
sips -z 64   64   "$SRC" --out "$ICONSET/icon_32x32@2x.png"   >/dev/null
sips -z 128  128  "$SRC" --out "$ICONSET/icon_128x128.png"    >/dev/null
sips -z 256  256  "$SRC" --out "$ICONSET/icon_128x128@2x.png" >/dev/null
sips -z 256  256  "$SRC" --out "$ICONSET/icon_256x256.png"    >/dev/null
sips -z 512  512  "$SRC" --out "$ICONSET/icon_256x256@2x.png" >/dev/null
sips -z 512  512  "$SRC" --out "$ICONSET/icon_512x512.png"    >/dev/null
cp            "$SRC"     "$ICONSET/icon_512x512@2x.png"

iconutil -c icns "$ICONSET" --output "$RESOURCES/$BINARY.icns"

# ── 4. Info.plist ─────────────────────────────────────────────────────────────
cat > "$CONTENTS/Info.plist" << PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
    "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key>
    <string>${BUNDLE_ID}</string>

    <key>NSLocalNetworkUsageDescription</key>
    <string>Find machines you choose to pair with RustTop and share read-only resource readings on your local network.</string>
    <key>NSBonjourServices</key>
    <array><string>_rusttop._tcp</string></array>

    <key>CFBundleName</key>
    <string>${APP_NAME}</string>

    <key>CFBundleDisplayName</key>
    <string>${APP_NAME}</string>

    <key>CFBundleExecutable</key>
    <string>${BINARY}</string>

    <key>CFBundleIconFile</key>
    <string>${BINARY}</string>

    <key>CFBundleVersion</key>
    <string>${VERSION}</string>

    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>

    <key>CFBundlePackageType</key>
    <string>APPL</string>

    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>

    <key>NSHighResolutionCapable</key>
    <true/>

    <key>LSMinimumSystemVersion</key>
    <string>${MIN_MACOS}</string>

    <key>NSHumanReadableCopyright</key>
    <string>Copyright © 2026 RustTop Contributors. MIT License.</string>

    <key>NSSupportsAutomaticTermination</key>
    <false/>

    <key>NSSupportsSuddenTermination</key>
    <false/>
</dict>
</plist>
PLIST

# ── 5. Optionally sign, notarize and package ──────────────────────────────────
if [[ -n "$SIGN_IDENTITY" ]]; then
    echo "▶ Signing $APP_NAME.app..."
    codesign --force --options runtime "$TIMESTAMP" --sign "$SIGN_IDENTITY" "$APP"
    codesign --verify --deep --strict --verbose=2 "$APP"
fi

if [[ "$NOTARIZE" == "1" ]]; then
    ditto -c -k --keepParent "$APP" "$TMP_DIR/$APP_NAME-$VERSION.zip"
    notarize_and_staple "$TMP_DIR/$APP_NAME-$VERSION.zip" "$APP"
fi

if [[ "$PACKAGE_DMG" == "1" ]]; then
    DMG="$TMP_DIR/$DMG_NAME"
    echo "▶ Creating $DMG..."
    mkdir -p "$DIST_DIR" "$TMP_DIR/dmg"
    ditto "$APP" "$TMP_DIR/dmg/$APP_NAME.app"
    ln -s /Applications "$TMP_DIR/dmg/Applications"
    hdiutil create -volname "$APP_NAME $VERSION" -fs HFS+ \
        -srcfolder "$TMP_DIR/dmg" -format UDZO -ov "$DMG"
    if [[ -n "$SIGN_IDENTITY" ]]; then
        codesign --force "$TIMESTAMP" --sign "$SIGN_IDENTITY" "$DMG"
    fi
    if [[ "$NOTARIZE" == "1" ]]; then
        notarize_and_staple "$DMG"
        "$SCRIPT_DIR/verify-macos-release.sh" "$DMG" "$VERSION"
    fi
    if [[ "$NOTARIZE" != 1 ]]; then
        mv -n "$DMG" "$DIST_DIR/"
        test ! -e "$DMG"
        (set -C; cd "$DIST_DIR" && shasum -a 256 "$DMG_NAME" > "$DMG_NAME.sha256")
    else
        mv "$DMG" "$DIST_DIR/"
        (cd "$DIST_DIR" && shasum -a 256 "$DMG_NAME" > "$DMG_NAME.sha256")
    fi
    DMG="$DIST_DIR/$DMG_NAME"
    echo "✓  Packaged: $DMG"
fi

# ── 6. Optionally install ─────────────────────────────────────────────────────
echo ""
echo "✓  Built: $APP"
echo "   To run: open \"$APP\""
echo ""

if [[ "${1:-}" == "--install" ]]; then
    INSTALL_PATH="/Applications/$APP_NAME.app"
    echo "▶ Installing to $INSTALL_PATH..."
    rm -rf "$INSTALL_PATH"
    cp -R "$APP" "$INSTALL_PATH"
    echo "✓  Installed. Launch from Finder or: open /Applications/$APP_NAME.app"
elif [[ -t 0 && "$PACKAGE_DMG" != "1" ]]; then
    read -rp "Copy to /Applications? [y/N] " choice
    if [[ "$choice" == [yY] ]]; then
        INSTALL_PATH="/Applications/$APP_NAME.app"
        rm -rf "$INSTALL_PATH"
        cp -R "$APP" "$INSTALL_PATH"
        echo "✓  Installed to $INSTALL_PATH"
    fi
fi
