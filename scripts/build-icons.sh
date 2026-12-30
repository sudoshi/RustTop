#!/usr/bin/env bash
# Regenerate the packaged raster sizes and Windows resource from the approved art.
set -euo pipefail
cd "$(dirname "$0")/../assets/icons"
src=rt-icon-tahoe.png
for size in 16 20 24 32 40 48 64 96 128 256 512; do
    out="rust_top_${size}.png"
    if [[ "$size" == 256 ]]; then out=rust_top.png; fi
    magick "$src" -filter Lanczos -resize "${size}x${size}" -strip -depth 8 "PNG32:$out"
done
magick rust_top_{16,20,24,32,40,48,64,96,128}.png rust_top.png -depth 8 rust_top.ico
