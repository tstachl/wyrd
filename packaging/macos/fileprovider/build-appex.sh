#!/bin/sh
# Build the Wyrd File Provider appex without Xcode: swiftc against
# the macOS SDK, manual bundle assembly, codesign. No .xcodeproj,
# no Xcode IDE, no XcodeGen. macOS only; CI (Linux) does not run
# this — the contract test is the automated leg.
#
# Usage: packaging/macos/fileprovider/build-appex.sh [out-dir]
# Environment: ARCH (default: host arch), SIGN_IDENTITY (default:
# ad-hoc `-`), APPEX_SIGN_IDENTITY (default: SIGN_IDENTITY, then ad-hoc —
# the stable-identity dev mode pins it to ad-hoc), MIN_MACOS (default:
# 13.0), TOOLCHAIN (default: the active developer directory), SWIFTC
# (default: resolved from the developer directory), SDK (default: the
# resolved macOS SDK),
# PROVISIONING_PROFILE (default: unset — no profile embedded; when
# set to a .provisionprofile path, it is copied to
# Contents/embedded.provisionprofile before signing),
# APPEX_BUNDLE_VERSION (default: unset — the checked-in Info.plist
# stands; when set, it rewrites CFBundleVersion and
# CFBundleShortVersionString before signing so the staged appex
# reports the app version in both keys),
# WYRD_APP_GROUP (default: the team-prefixed default in
# packaging/macos/app-group.sh — rendered into the Info.plist and
# entitlements copies before signing; the sandboxed appex cannot
# read a runtime env var).
# Works in the default devenv shell and under
# `devenv --profile native-apple shell` alike.
set -eu
set -o pipefail 2>/dev/null || true

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
OUT=${1:-"$HERE/build"}
ARCH=${ARCH:-$(uname -m)}

# Identity resolution lives in the shared helper: the appex may be kept
# ad-hoc while the rest of the bundle uses a stable identity. Everything
# below (including the final codesign) uses this script's effective
# SIGN_IDENTITY, so no other line needs to know about the split.
. "$HERE/../sign-identity.sh"
SIGN_IDENTITY=$(wyrd_appex_identity)

# Render the App Group before the minutes-long swiftc: a bad override
# must fail here, not in a signed bundle that silently cannot reach
# its container. The checked-in templates stay untouched.
. "$HERE/../app-group.sh"
APP_GROUP=$(wyrd_app_group)

# Fail fast on a misconfigured profile: the embed below runs after a
# minutes-long swiftc, so a missing path must refuse here, not there.
if [ -n "${PROVISIONING_PROFILE:-}" ] && [ ! -f "$PROVISIONING_PROFILE" ]; then
    echo "error: PROVISIONING_PROFILE names no file: $PROVISIONING_PROFILE" >&2
    exit 1
fi
MIN_MACOS=${MIN_MACOS:-13.0}

# Toolchain discovery is conventional and script-local: the system
# tools are addressed by absolute path, because under the default
# devenv shell Nix shadows them (a Nix DEVELOPER_DIR hijacks the
# /usr/bin shims; a Nix xcbuild xcrun knows no macOS SDK). No
# shell-wide exports, no hardcoded CLT path.
XCODE_SELECT=/usr/bin/xcode-select
XCRUN=/usr/bin/xcrun

# The Nix-injected values must not leak into discovery. Record the
# incoming state first (a leaking outer shell is worth knowing
# about), then unset in this process (script-local; the calling
# shell is untouched) and assert the clean state exactly —
# genuinely unset, not merely empty. A deliberate Xcode selection
# is expressed through TOOLCHAIN, never by exporting DEVELOPER_DIR
# here.
if [ -n "${DEVELOPER_DIR+x}" ] || [ -n "${SDKROOT+x}" ]; then
    echo "note: removing inherited DEVELOPER_DIR/SDKROOT for this build." >&2
fi
unset DEVELOPER_DIR SDKROOT || {
    echo "error: cannot unset DEVELOPER_DIR/SDKROOT (readonly?);" >&2
    echo "cannot establish a clean Apple toolchain environment." >&2
    echo "Enter the Apple-native shell instead:" >&2
    echo "devenv --profile native-apple shell" >&2
    exit 1
}

# Developer directory from the system selector; aborts with usage
# guidance when neither the CLT nor Xcode is installed.
if [ -n "${TOOLCHAIN:-}" ]; then
    DEVDIR=$TOOLCHAIN
else
    DEVDIR=$($XCODE_SELECT -p 2>/dev/null) || {
        echo "error: no Apple developer tools found." >&2
        echo "Install the macOS Command Line Tools (xcode-select" >&2
        echo "--install) or point TOOLCHAIN at a developer directory." >&2
        exit 1
    }
fi
# The compiler and the SDK resolve through xcrun against that
# directory, so both the CLT layout ($DEVDIR/usr/bin) and the
# Xcode layout ($DEVDIR/Toolchains/...) work unchanged. DEVDIR is
# passed as DEVELOPER_DIR to the lookup only (never exported), so
# a TOOLCHAIN override actually selects the toolchain instead of
# silently resolving the active developer directory.
SWIFTC=${SWIFTC:-$(DEVELOPER_DIR=$DEVDIR $XCRUN --sdk macosx --find swiftc 2>/dev/null)} || {
    echo "error: no swiftc for the macOS SDK under $DEVDIR." >&2
    exit 1
}
SDK=${SDK:-$(DEVELOPER_DIR=$DEVDIR $XCRUN --sdk macosx --show-sdk-path 2>/dev/null)} || {
    echo "error: no macOS SDK under $DEVDIR." >&2
    exit 1
}
# Sanity, per the profile contract: the selected compiler runs,
# and the PATH swift is reported so a shadow is visible.
echo "swiftc: $SWIFTC" >&2
echo "swift on PATH: $(command -v swift)" >&2
if [ ! -x "$SWIFTC" ]; then
    echo "error: no Swift toolchain at $SWIFTC." >&2
    echo "Install the macOS Command Line Tools (xcode-select --install)" >&2
    echo "or point TOOLCHAIN at a full Xcode installation." >&2
    exit 1
fi
"$SWIFTC" --version >/dev/null 2>&1 || {
    echo "error: the selected Swift toolchain does not run." >&2
    exit 1
}

APPEX=$OUT/WyrdFileProvider.appex
CONTENTS=$APPEX/Contents
MACOS=$CONTENTS/MacOS

rm -rf "$APPEX"
mkdir -p "$MACOS"

# The contract test walks Sources recursively; the build compiles
# the same set, so a nested file is never checked-but-omitted.
# Capture first: an unquoted $(find …) would split on whitespace
# and discard find's status, silently compiling a partial list.
# Sources are declaration-only: ExtensionKit enters the appex through
# Foundation's NSExtensionMain, which instantiates the Info.plist
# principal class. A Swift main.swift entry would run top-level code
# instead and never start the extension lifecycle. An MH_EXECUTE appex
# is still required: a Mach-O bundle silently drops the App Group
# entitlement at sign time and the extension cannot resolve its
# container.
sources=$(find "$HERE/Sources" -name '*.swift' -print) || {
    echo "error: cannot enumerate $HERE/Sources" >&2
    exit 1
}
IFS='
'
set -f
set -- $sources
unset IFS
set +f
if [ "$#" -eq 0 ]; then
    echo "error: no Swift sources under $HERE/Sources" >&2
    exit 1
fi

"$SWIFTC" \
    -target "$ARCH-apple-macos$MIN_MACOS" \
    -sdk "$SDK" \
    -O \
    -emit-executable \
    -parse-as-library \
    -module-name WyrdFileProvider \
    -Xlinker -e -Xlinker _NSExtensionMain \
    -o "$MACOS/WyrdFileProvider" \
    "$@"

# NSExtensionFileProviderDocumentGroup is both the Apple-facing group
# grant and the value the Swift helper reads at runtime. Render the
# same WYRD_APP_GROUP into this copy; never edit the checked-in plist.
wyrd_render_app_group "$HERE/Info.plist" '@WYRD_APP_GROUP@' "$CONTENTS/Info.plist"

# Version lockstep (bundler hook): the checked-in plist pins
# placeholders; the hook passes the app version through
# APPEX_BUNDLE_VERSION and both keys land before signing, so the
# signature covers the shipped versions. Unset keeps the checked-in
# values — manual builds are unaffected.
if [ -n "${APPEX_BUNDLE_VERSION:-}" ]; then
    /usr/libexec/PlistBuddy -c "Set :CFBundleVersion $APPEX_BUNDLE_VERSION" \
        -c "Set :CFBundleShortVersionString $APPEX_BUNDLE_VERSION" \
        "$CONTENTS/Info.plist"
fi

# The development entitlements travel with every build, including
# ad-hoc ones: embedding is harmless, but the App Group container
# only materializes under a team-signed build with provisioning.
# WYRD_APP_GROUP is rendered into a build-local copy (below), so the
# signed group id and the Info.plist value cannot drift apart.
# TEAM_ID is ignored: warn rather than let an old caller believe it
# rewrote the group id.
if [ -n "${TEAM_ID:-}" ]; then
    echo "warning: TEAM_ID is ignored; set WYRD_APP_GROUP to change the group id." >&2
fi
ENTITLEMENTS="$OUT/WyrdFileProvider.entitlements"
wyrd_render_app_group "$HERE/WyrdFileProvider.entitlements" '@WYRD_APP_GROUP@' "$ENTITLEMENTS"
echo "app group: $APP_GROUP" >&2

# Provisioning wiring (appex target): profiles live outside the
# repository with the release owner. When PROVISIONING_PROFILE names
# one (existence checked up front), embed it before signing.
if [ -n "${PROVISIONING_PROFILE:-}" ]; then
    cp "$PROVISIONING_PROFILE" "$CONTENTS/embedded.provisionprofile"
fi

# Hardened runtime is always on, including ad-hoc builds: the staged
# appex is the production signer output, and a Developer ID build
# without it is not notarizable. Tauri's shallow outer-app signature
# cannot repair a nested signature that lacks it.
wyrd_require_unambiguous_identity "$SIGN_IDENTITY" || exit 1
codesign --force --sign "$SIGN_IDENTITY" \
    --identifier md.enesis.wyrd.fileprovider \
    --entitlements "$ENTITLEMENTS" \
    --options runtime \
    "$APPEX"

echo "built $APPEX"
codesign -dv "$APPEX" 2>&1 | sed -n '1,4p'
