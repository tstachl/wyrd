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
    "$STAGE/dmg-background.svg" "$OUT.tmp" 1360 960 \
    || die "the WebKit snapshot failed."
WIDTH=$(/usr/bin/sips -g pixelWidth "$OUT.tmp" | sed -n 's/.*pixelWidth: //p')
HEIGHT=$(/usr/bin/sips -g pixelHeight "$OUT.tmp" | sed -n 's/.*pixelHeight: //p')
[ "$WIDTH" = "1360" ] && [ "$HEIGHT" = "960" ] \
    || die "renderer produced ${WIDTH}x${HEIGHT}, not 1360x960."
mv -f -- "$OUT.tmp" "$OUT"
echo "wrote $OUT"
