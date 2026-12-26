#!/bin/bash
# Renders assets/icons/source/icon.svg into the PNG sizes, a macOS .icns and a Windows .ico.
# Needs rsvg-convert (brew install librsvg), iconutil (macOS) and python3.
set -euo pipefail
cd "$(dirname "$0")/.."
SRC=assets/icons/source/icon.svg
OUT=assets/icons
TMP=$(mktemp -d)
SET="$TMP/icon.iconset"
mkdir -p "$SET"

render() { rsvg-convert -w "$1" -h "$1" "$SRC" -o "$2"; }

render 1024 "$OUT/icon-1024.png"
render 256 "$OUT/icon.png"

for s in 16 32 128 256 512; do
  render "$s" "$SET/icon_${s}x${s}.png"
  render "$((s * 2))" "$SET/icon_${s}x${s}@2x.png"
done
iconutil -c icns "$SET" -o "$OUT/icon.icns"

# .ico: PNG-compressed images of 16, 32, 48, 64, 128 and 256 px.
for s in 16 32 48 64 128 256; do render "$s" "$TMP/ico_$s.png"; done
python3 - "$TMP" "$OUT/icon.ico" <<'PY'
import struct, sys
tmp, out = sys.argv[1], sys.argv[2]
sizes = [16, 32, 48, 64, 128, 256]
images = [open(f"{tmp}/ico_{s}.png", "rb").read() for s in sizes]
header = struct.pack("<HHH", 0, 1, len(sizes))
offset = 6 + 16 * len(sizes)
entries = b""
for s, data in zip(sizes, images):
    entries += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(data), offset)
    offset += len(data)
open(out, "wb").write(header + entries + b"".join(images))
PY
rm -rf "$TMP"
echo "icons written to $OUT"
