#!/usr/bin/env bash
# Regenerates the raster icons from assets/logo.svg. macOS only: it relies on
# Quick Look to rasterise the SVG and on iconutil to assemble the .icns, and
# needs Python with Pillow (`pip install pillow`).
#
# The outputs are committed, so this only needs running when the logo changes.
set -euo pipefail

cd "$(dirname "$0")/.."

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

qlmanage -t -s 1024 -o "$work" assets/logo.svg >/dev/null
master="$work/logo.svg.png"

# Quick Look draws onto opaque white. Cut the icon's rounded square back out,
# and undo the blend with white along its antialiased edge so no pale fringe
# is left behind. The geometry matches the <rect> in assets/logo.svg.
python3 - "$master" <<'PY'
import sys
from PIL import Image, ImageDraw

path = sys.argv[1]
flat = Image.open(path).convert("RGB")
size, scale = flat.width, 4

mask = Image.new("L", (size * scale, size * scale), 0)
ImageDraw.Draw(mask).rounded_rectangle(
    [100 * scale, 100 * scale, 924 * scale - 1, 924 * scale - 1], radius=186 * scale, fill=255
)
mask = mask.resize((size, size), Image.LANCZOS)

out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
source, alpha, target = flat.load(), mask.load(), out.load()
for y in range(size):
    for x in range(size):
        a = alpha[x, y] / 255
        if a > 0:
            # flat = colour * a + white * (1 - a), solved for colour.
            colour = (max(0, min(255, round((v - 255 * (1 - a)) / a))) for v in source[x, y])
            target[x, y] = (*colour, alpha[x, y])
out.save(path)
PY

iconset="$work/AppIcon.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "$master" --out "$iconset/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" "$master" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o packaging/macos/AppIcon.icns

sips -z 256 256 "$master" --out assets/logo.png >/dev/null

echo "Wrote packaging/macos/AppIcon.icns and assets/logo.png"
