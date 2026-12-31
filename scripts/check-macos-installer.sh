#!/usr/bin/env bash
# Verify a non-distribution CI image. Only a clean hosted runner may open a GUI.
# On a development Mac the copy and CLI checks run in a temporary directory.
set -euo pipefail
if [[ "$#" -ne 1 || ! -f "$1" || "$1" != *.dmg ]]; then
    echo "Usage: check-macos-installer.sh path/to/RustTop.dmg" >&2
    exit 2
fi
script_dir="$(cd "$(dirname "$0")" && pwd)"
version="$(awk -F'"' '/^version = /{print $2;exit}' "$script_dir/../Cargo.toml")"
work="$(mktemp -d)"
mount="$work/mounted"
dest="$work/Applications"
hosted=0
if [[ "${USE_HOSTED_INSTALL:-}" == github-hosted && "${GITHUB_ACTIONS:-}" == true ]]; then
    dest="$HOME/Applications"
    hosted=1
fi
installed="$dest/RustTop.app"
mounted=0
copied=0
cleanup() {
    if [[ "$mounted" = 1 ]]; then hdiutil detach "$mount" -quiet; fi
    if [[ "$copied" = 1 ]]; then rm -rf "$installed"; fi
    rm -rf "$work"
}
trap cleanup EXIT
mkdir -p "$mount" "$dest"
if [[ -e "$installed" || -L "$installed" ]]; then
    echo 'Refusing to replace an existing app' >&2
    exit 1
fi
hdiutil verify -quiet "$1"
codesign --verify --strict "$1"
hdiutil attach -readonly -nobrowse -noautoopen -mountpoint "$mount" "$1"
mounted=1
test "$(readlink "$mount/Applications")" = /Applications
codesign --verify --deep --strict "$mount/RustTop.app"
ditto "$mount/RustTop.app" "$installed"
copied=1
cmp "$installed/Contents/MacOS/rust_top" "$mount/RustTop.app/Contents/MacOS/rust_top"
hdiutil detach "$mount" -quiet
mounted=0
codesign --verify --deep --strict "$installed"
python3 "$script_dir/check-icons.py" macos "$installed"
plist="$installed/Contents/Info.plist"
plutil -lint "$plist"
test "$(/usr/libexec/PlistBuddy -c 'Print CFBundleIdentifier' "$plist")" = io.github.sudoshi.RustTop
test "$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$plist")" = "$version"
test -n "$(/usr/libexec/PlistBuddy -c 'Print NSLocalNetworkUsageDescription' "$plist")"
test "$(/usr/libexec/PlistBuddy -c 'Print NSBonjourServices:0' "$plist")" = _rusttop._tcp
executable="$installed/Contents/MacOS/rust_top"
if [[ "$hosted" = 1 ]]; then lipo "$executable" -verify_arch arm64 x86_64; fi
test "$("$executable" --version)" = "rust_top $version"
"$executable" --summary --no-gpu > "$work/summary"
grep -q '^Memory:' "$work/summary"
python3 "$script_dir/check-lan.py" "$executable"
echo "DMG_INSTALLED version=$version architectures=$(lipo -archs "$executable")"
if [[ "$hosted" = 1 ]]; then
    cat > "$work/check.swift" <<'SWIFT'
import AppKit
import CoreGraphics

let bundleURL = URL(fileURLWithPath: CommandLine.arguments[1])
let config = NSWorkspace.OpenConfiguration()
config.arguments = ["--config", CommandLine.arguments[2], "--no-gpu"]
config.createsNewApplicationInstance = true
var started: NSRunningApplication?
func observe(_ seconds: Double, until condition: () -> Bool) -> Bool {
    let end = Date().addingTimeInterval(seconds)
    while !condition() && Date() < end {
        RunLoop.current.run(until: Date().addingTimeInterval(0.2))
    }
    return condition()
}
NSWorkspace.shared.openApplication(at: bundleURL, configuration: config) { app, error in
    if let error { print(error.localizedDescription); exit(1) }
    started = app
}
guard observe(30, until: { started != nil }), let app = started,
    app.bundleIdentifier == "io.github.sudoshi.RustTop" else { exit(1) }
func hasWindow() -> Bool {
    guard app.isFinishedLaunching && !app.isTerminated,
        let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                                  kCGNullWindowID) as? [[String:Any]] else { return false }
    return windows.contains {
        ($0[kCGWindowOwnerPID as String] as? Int32) == app.processIdentifier &&
        ($0[kCGWindowLayer as String] as? Int) == 0
    }
}
guard observe(35, until: hasWindow) else { _ = app.terminate(); exit(1) }
RunLoop.current.run(until: Date().addingTimeInterval(4))
guard hasWindow(), app.terminate(), observe(15, until: { app.isTerminated }) else { exit(1) }
print("DMG_WINDOW opened the installed app, observed its window and quit")
SWIFT
    xcrun swift "$work/check.swift" "$installed" "$work/gui.toml"
fi
rm -rf "$installed"
copied=0
test ! -e "$installed"
echo "DMG_REMOVED verified copy removed"
