#!/bin/sh
# Render the styled DMG background from its SVG source.
#
# The source (dmg-background.svg) is the artifact: readable geometry,
# brand hex literals and brand type. The PNG is derived and checked
# in so the image builder needs no renderer. Regenerate with:
#
#   packaging/macos/render-dmg-background.sh
#
# Inputs: the SVG plus the shared brand fonts
# (apps/shared/brand/fonts/*.woff2, the one font source — staged
# beside the SVG at render time, never copied into packaging/).
# The renderer is WebKit through the Swift snapshot helper: it
# honors the SVG viewport and relative @font-face URLs, so the
# output is exactly 1360x960 with no thumbnail padding to crop
# (qlmanage pads square and cannot be used here). macOS with an
# Aqua session only: the snapshot needs a composited window, which
# flashes once while it runs.
set -eu
set -o pipefail 2>/dev/null || true

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)

die() { echo "error: $*" >&2; exit 1; }

OUT=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --out)
            [ -n "${2:-}" ] || die "--out needs a path."
            OUT=$2
            shift 2
            ;;
        --out=*)
            OUT=${1#--out=}
            [ -n "$OUT" ] || die "--out needs a path."
            shift
            ;;
        -h|--help)
            sed -n '2,17p' "$0"
            exit 0
            ;;
        *)
            die "unknown flag: $1 (try --help)."
            ;;
    esac
done
[ -n "$OUT" ] || OUT="$HERE/dmg-background.png"

[ "$(uname -s)" = "Darwin" ] || die "macOS only: WebKit renders the background."
for TOOL in /usr/bin/mktemp /usr/bin/sips /usr/bin/swift; do
    [ -x "$TOOL" ] || die "missing Apple tool: $TOOL"
done
SVG="$HERE/dmg-background.svg"
[ -f "$SVG" ] || die "background source missing: $SVG"
for FONT in space-grotesk.woff2 ibm-plex-mono-400.woff2 ibm-plex-mono-500.woff2; do
    [ -f "$ROOT/apps/shared/brand/fonts/$FONT" ] \
        || die "brand font missing: apps/shared/brand/fonts/$FONT"
done

# The Nix SDK shadows the Apple toolchain under the default devenv
# shell (same posture as fileprovider/build-appex.sh): unset its
# process-local injection so /usr/bin/swift resolves the system SDK.
if [ -n "${DEVELOPER_DIR+x}" ] || [ -n "${SDKROOT+x}" ]; then
    echo "note: removing inherited DEVELOPER_DIR/SDKROOT for the renderer." >&2
fi
unset DEVELOPER_DIR SDKROOT || {
    echo "error: cannot unset DEVELOPER_DIR/SDKROOT (readonly?)." >&2
    exit 1
}

STAGE=$(/usr/bin/mktemp -d "${TMPDIR:-/tmp}/wyrd-dmg-bg.XXXXXX") \
    || die "cannot create a staging directory."
trap 'rm -rf "$STAGE"' EXIT HUP INT TERM
mkdir -p "$STAGE/fonts"
cp "$SVG" "$STAGE/dmg-background.svg"
cp "$ROOT/apps/shared/brand/fonts/space-grotesk.woff2" \
    "$ROOT/apps/shared/brand/fonts/ibm-plex-mono-400.woff2" \
    "$ROOT/apps/shared/brand/fonts/ibm-plex-mono-500.woff2" \
    "$STAGE/fonts/"

env -u DEVELOPER_DIR -u SDKROOT /usr/bin/swift \
    "$HERE/snapshot-webview.swift" \
    "$STAGE/dmg-background.svg" "$STAGE/dmg-background-72dpi.png" 1360 960 \
    || die "the WebKit snapshot failed."
WIDTH=$(/usr/bin/sips -g pixelWidth "$STAGE/dmg-background-72dpi.png" | sed -n 's/.*pixelWidth: //p')
HEIGHT=$(/usr/bin/sips -g pixelHeight "$STAGE/dmg-background-72dpi.png" | sed -n 's/.*pixelHeight: //p')
[ "$WIDTH" = "1360" ] && [ "$HEIGHT" = "960" ] \
    || die "renderer produced ${WIDTH}x${HEIGHT}, not 1360x960."

# Finder maps background-picture pixels to points, so the 1360x960
# file would fill a 1360x960pt window. Marking it 144dpi tells Finder
# the pixels are Retina density: it draws them into exactly 680x480pt,
# sharp on Retina and correct on 1x. Without this the layout draws
# double size with the arrow and footer out of frame (observed in the
# Tart screenshot before this landed). stdlib python3 only, so the
# step runs on any macOS and in Linux CI alike.
/usr/bin/python3 - "$STAGE/dmg-background-72dpi.png" "$OUT.tmp" <<'EOF' \
    || die "could not mark the backdrop 144dpi."
import struct
import sys
import zlib
src, dst = sys.argv[1], sys.argv[2]
d = open(src, 'rb').read()
assert d[:8] == b'\x89PNG\r\n\x1a\n', 'not a PNG'
(length,) = struct.unpack('>I', d[8:12])
assert d[12:16] == b'IHDR', 'first chunk is not IHDR'
assert b'pHYs' not in d, 'snapshot already carries density'
end = 8 + 12 + length
ppm = struct.pack('>IIB', 5669, 5669, 1)  # 144dpi in pixels per metre
head = b'pHYs' + ppm
chunk = struct.pack('>I', 9) + head + struct.pack(
    '>I', zlib.crc32(head) & 0xffffffff)
open(dst, 'wb').write(d[:end] + chunk + d[end:])
EOF
/usr/bin/sips -g dpiWidth "$OUT.tmp" | grep -F '144' >/dev/null \
    || die "rendered backdrop is not 144dpi wide."
/usr/bin/sips -g dpiHeight "$OUT.tmp" | grep -F '144' >/dev/null \
    || die "rendered backdrop is not 144dpi high."
mv -f -- "$OUT.tmp" "$OUT"
echo "wrote $OUT"
