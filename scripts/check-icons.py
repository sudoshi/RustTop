"""Verify the icons actually shipped by each RustTop package."""

from pathlib import Path
import plistlib
import struct
import subprocess
import sys
import tempfile

ICONS = Path(__file__).resolve().parents[1] / "assets/icons"
SIZES = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def check_png(path, size):
    data = path.read_bytes()
    require(data[:8] == b"\x89PNG\r\n\x1a\n", f"Invalid PNG {path}")
    require(struct.unpack_from(">II", data, 16) == (size, size), f"Wrong size {path}")


def windows(exe):
    # The Windows resource compiler stores each ICO image separately in the PE.
    ico = (ICONS / "rust_top.ico").read_bytes()
    binary = exe.read_bytes()
    require(struct.unpack_from("<HHH", ico) == (0, 1, len(SIZES)), "Invalid ICO directory")
    for i, size in enumerate(SIZES):
        w, h, _, _, _, depth, length, start = struct.unpack_from("<4B2H2I", ico, 6 + i * 16)
        require((w or 256, h or 256, depth) == (size, size, 32), f"Wrong ICO entry {i}")
        frame = ico[start:start + length]
        require(length > 0 and len(frame) == length and frame in binary, f"Missing {size}px resource")


def linux(root):
    share = root / "usr/share"
    desktop = (share / "applications/rust_top.desktop").read_text().splitlines()
    require("Icon=rust_top" in desktop, "Launcher icon name mismatch")
    theme = share / "icons/hicolor"
    for size in (*SIZES, 512):
        installed = theme / f"{size}x{size}/apps/rust_top.png"
        check_png(installed, size)
        source = ICONS / ("rust_top.png" if size == 256 else f"rust_top_{size}.png")
        require(installed.read_bytes() == source.read_bytes(), f"Wrong icon {installed}")
    svg = theme / "scalable/apps/rust_top.svg"
    require(svg.read_bytes() == (ICONS / "rust_top.svg").read_bytes(), "Wrong scalable icon")


def macos(app):
    contents = app / "Contents"
    icon = plistlib.loads((contents / "Info.plist").read_bytes())["CFBundleIconFile"]
    with tempfile.TemporaryDirectory() as temp:
        path = Path(temp) / "RustTop.iconset"
        subprocess.run(["iconutil", "-c", "iconset", "-o", path, (contents / "Resources" / icon).with_suffix(".icns")], check=True)
        for size in (16, 32, 128, 256, 512):
            for scale, suffix in ((1, ""), (2, "@2x")):
                check_png(path / f"icon_{size}x{size}{suffix}.png", size * scale)
        require((path / "icon_512x512@2x.png").read_bytes() == (ICONS / "rt-icon-tahoe.png").read_bytes(),
                "The bundled art differs from the approved master")


if __name__ == "__main__":
    platform, artifact = sys.argv[1:]
    {"windows": windows, "linux": linux, "macos": macos}[platform](Path(artifact))
    print(f"Verified {platform} icon resources in {artifact}")
