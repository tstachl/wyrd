#!/bin/sh
# Stage the version-matched `wyrd` CLI as a Tauri sidecar for Linux bundles.
#
# Runs as part of `build.beforeBuildCommand` (Linux only): builds the
# release CLI and leaves `wyrd-<target-triple>` at the fixed staging path
# the bundler resolves from `bundle.externalBin` (`binaries/wyrd`, merged
# in from `tauri.linux.conf.json`): the config names the bare binary, the
# bundler appends the target triple, and `copy_binaries` strips it again
# so the sidecar lands beside the app binary (AppImage: `usr/bin/wyrd`),
# exactly the sibling the desktop's `resolve_cli_bin` falls back to when
# no macOS-style `Contents/Resources` bundle exists. It must run before
# the cargo build, not at bundle time: `tauri-build` resolves the sidecar
# at compile time and fails the build when the file is missing. No Rust
# changes: the existing sibling fallback covers Linux once the sidecar
# ships.
#
# Exits 0 on non-Linux platforms so macOS bundles are unaffected: the
# `externalBin` key lives only in `tauri.linux.conf.json`, which the
# platform merge never reads on other targets.
#
# Native per-arch builds only (same rule as the macOS stage): the triple
# must agree with TAURI_ENV_TARGET_TRIPLE when Tauri exports it and with
# the host arch. Linux bundles always carry the mount stack (default
# features): FUSE is the Linux drive story, and the AppImage runtime
# itself needs host libfuse2 to execute.
set -eu
set -o pipefail 2>/dev/null || true

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)

# Linux only: the sidecar ships in Linux bundles, which never build on
# other targets.
if [ "$(uname -s)" != "Linux" ]; then
    echo "note: stage-cli.sh skips non-Linux platform $(uname -s)." >&2
    exit 0
fi

# Architecture lockstep: a cross-target bundle must not silently embed
# a host-arch CLI. Per-arch bundles build on their host.
HOST_ARCH=$(uname -m)
case "$HOST_ARCH" in
    aarch64) HOST_TRIPLE="aarch64-unknown-linux-gnu" ;;
    x86_64) HOST_TRIPLE="x86_64-unknown-linux-gnu" ;;
    *)
        echo "error: stage-cli.sh cannot satisfy host arch $HOST_ARCH." >&2
        exit 1
        ;;
esac
CLI_TRIPLE="$HOST_TRIPLE"
if [ -n "${TAURI_ENV_TARGET_TRIPLE:-}" ]; then
    case "$TAURI_ENV_TARGET_TRIPLE" in
        aarch64-unknown-linux-gnu|x86_64-unknown-linux-gnu)
            CLI_TRIPLE="$TAURI_ENV_TARGET_TRIPLE"
            ;;
        *)
            echo "error: stage-cli.sh cannot satisfy target $TAURI_ENV_TARGET_TRIPLE (native per-arch builds only)." >&2
            exit 1
            ;;
    esac
fi
if [ "$CLI_TRIPLE" != "$HOST_TRIPLE" ]; then
    echo "error: target $CLI_TRIPLE disagrees with host $HOST_TRIPLE (native per-arch builds only)." >&2
    exit 1
fi

# Build the CLI in release (same profile the bundle ships). Default
# features keep the mount stack: the FUSE backend links system libfuse
# at load, which every Linux bundle host provides.
cd "$ROOT"
if [ -n "${CARGO_BUILD_TARGET:-}" ] && [ "$CLI_TRIPLE" != "$CARGO_BUILD_TARGET" ]; then
    echo "error: TAURI_ENV_TARGET_TRIPLE ($CLI_TRIPLE) disagrees with CARGO_BUILD_TARGET ($CARGO_BUILD_TARGET)." >&2
    exit 1
fi
if [ -n "${CARGO_BUILD_TARGET:-}" ]; then
    cargo build --release -p wyrd-cli --target "$CARGO_BUILD_TARGET"
else
    cargo build --release -p wyrd-cli
fi

RELEASE_BASE="${CARGO_TARGET_DIR:-$ROOT/target}"
if [ -n "${CARGO_BUILD_TARGET:-}" ]; then
    CLI_BIN="$RELEASE_BASE/$CARGO_BUILD_TARGET/release/wyrd"
else
    CLI_BIN="$RELEASE_BASE/release/wyrd"
fi
if [ ! -f "$CLI_BIN" ]; then
    echo "error: built CLI not found at $CLI_BIN." >&2
    exit 1
fi

# Stage under the triple-suffixed name the bundler derives from
# `bundle.externalBin` (`binaries/wyrd` relative to the Tauri config dir
# plus `-<target-triple>`). Exactly one triple-suffixed file may exist:
# a stale other-arch sidecar would otherwise sit beside the bundle
# unreferenced, and the next cross-arch build could mistake it.
STAGE_DIR="$ROOT/crates/wyrd-desktop/binaries"
mkdir -p "$STAGE_DIR"
rm -f "$STAGE_DIR"/wyrd-*
STAGED="$STAGE_DIR/wyrd-$CLI_TRIPLE"
cp "$CLI_BIN" "$STAGED"
chmod +x "$STAGED"

# Fail closed on linkage: the CLI must not drag the desktop GUI stack
# (WebKit/GTK) into the bundle. The desktop package owns the GUI
# closure; the CLI stays headless.
if command -v ldd >/dev/null 2>&1; then
    LINKED=$(ldd "$STAGED")
    case "$LINKED" in
        *[Ww]eb[Kk]it*|*libgtk*)
            echo "error: staged CLI links the GUI stack:" >&2
            printf '%s\n' "$LINKED" | grep -i -E 'webkit|libgtk' >&2 || true
            exit 1
            ;;
    esac
else
    echo "note: ldd absent, skipping staged-CLI linkage check." >&2
fi

echo "staged $STAGED"
