#!/bin/sh
# Build an identity-signed, un-notarized .dmg for the human-path rehearsal.
#
# This is a developer image, not a release asset. The release cut keeps
# Developer ID signing, notarization and stapling in .ngit/release.yaml.
# A free Personal Team issues an Apple Development certificate at no
# cost; it signs the app, the bundled CLI, the registrar, the appex and
# the image itself. Without notarization a quarantined copy is still
# blocked on a clean Mac, so the rehearsal stays on the build machine.
# The .info.txt sidecar records that deviation with the tested revision.
#
# Usage:
#   packaging/macos/build-dmg.sh --out PATH [--identity ID] [--app PATH]
#
# APPLE_IDENTITY (SecretSpec keyring) supplies ID when --identity is
# absent. The appex is always signed with that same identity: the
# rehearsal needs its unprovisioned App Group container.
set -eu
set -o pipefail 2>/dev/null || true

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
. "$HERE/app-group.sh"
. "$HERE/sign-identity.sh"

die() { echo "error: $*" >&2; exit 1; }

usage() {
    cat <<'EOF'
Usage: build-dmg.sh --out PATH [--identity ID] [--app PATH] [--help]

  --out PATH      destination .dmg outside the repository (required)
  --identity ID   Apple Development identity (default: APPLE_IDENTITY)
  --app PATH      an already-built Wyrd.app; omit to build it here
  --help          show this help

No notarization: this image is for the build-machine rehearsal, not
for distribution.
EOF
}

OUT=""
IDENTITY="${APPLE_IDENTITY:-}"
APP=""
APP_SUPPLIED=0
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
        --identity)
            [ -n "${2:-}" ] || die "--identity needs a value."
            IDENTITY=$2
            shift 2
            ;;
        --identity=*)
            IDENTITY=${1#--identity=}
            [ -n "$IDENTITY" ] || die "--identity needs a value."
            shift
            ;;
        --app)
            [ -n "${2:-}" ] || die "--app needs a path."
            APP=$2
            APP_SUPPLIED=1
            shift 2
            ;;
        --app=*)
            APP=${1#--app=}
            [ -n "$APP" ] || die "--app needs a path."
            APP_SUPPLIED=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        -*)
            die "unknown flag: $1 (try --help)."
            ;;
        *)
            die "unexpected argument: $1 (try --help)."
            ;;
    esac
done

[ -n "$OUT" ] || die "--out is required."
if ! wyrd_is_real_identity "$IDENTITY"; then
    die "a real Apple Development identity is required; set APPLE_IDENTITY or pass --identity. An ad-hoc image proves nothing about the signing posture."
fi
case "$OUT" in
    /*.dmg) ;;
    *) die "--out must be an absolute path ending in .dmg: $OUT" ;;
esac
case "$OUT" in
    "$ROOT"/*) die "--out must not sit inside the repository: $OUT" ;;
esac
[ "$(uname -s)" = "Darwin" ] || die "macOS only: hdiutil and codesign are Apple tools."
GROUP=$(wyrd_app_group) || die "cannot resolve the App Group."
for TOOL in /usr/bin/hdiutil /usr/bin/codesign /usr/bin/ditto /usr/bin/mktemp /usr/bin/sw_vers /usr/libexec/PlistBuddy; do
    [ -x "$TOOL" ] || die "missing Apple tool: $TOOL"
done
command -v git >/dev/null 2>&1 || die "git is needed to record the tested revision."

if [ -n "$APP" ]; then
    [ -d "$APP/Contents" ] || die "--app is not an app bundle: $APP"
else
    # Mirror install-dev.sh's release-dir rule. No --target is forwarded,
    # so the unqualified release tree is the only possible location.
    RELEASE_BASE="${CARGO_TARGET_DIR:-$ROOT/target}"
    APP="$RELEASE_BASE/release/bundle/macos/Wyrd.app"

    # The Tauri beforeBuildCommand runs `bun run build` without
    # installing; a fresh checkout fails with a cryptic vite error.
    if [ ! -d "$ROOT/apps/desktop/node_modules" ] \
        || [ "$ROOT/apps/desktop/bun.lock" -nt "$ROOT/apps/desktop/node_modules" ] \
        || [ "$ROOT/apps/desktop/package.json" -nt "$ROOT/apps/desktop/node_modules" ]; then
        (cd "$ROOT/apps/desktop" && bun install --frozen-lockfile)
    fi

    # The same profile-free posture install-dev.sh uses for
    # --stable-identity --sign-appex, all four artifacts under one
    # free-team identity and no provisioning profile. The shared
    # helper resolves the appex identity from APPEX_SIGN_IDENTITY.
    SIGN_IDENTITY=$IDENTITY
    APPLE_SIGNING_IDENTITY=$IDENTITY
    APPEX_SIGN_IDENTITY=$IDENTITY
    WYRD_ALLOW_ADHOC_APPEX=0
    WYRD_FINDER_CAPABILITY=identity
    WYRD_NO_MOUNT=1
    unset PROVISIONING_PROFILE APP_PROVISIONING_PROFILE
    export SIGN_IDENTITY APPLE_SIGNING_IDENTITY APPEX_SIGN_IDENTITY
    export WYRD_ALLOW_ADHOC_APPEX WYRD_FINDER_CAPABILITY WYRD_NO_MOUNT
    # The record names a commit; refuse to claim one when this build
    # mixes in uncommitted work.
    if [ -n "$(git -C "$ROOT" status --porcelain 2>/dev/null)" ]; then
        die "the worktree is dirty; the image record could not name the built revision. Commit or stash first."
    fi
    "$HERE/build-bundle.sh" --bundles app
    [ -d "$APP/Contents" ] || die "built bundle not found at $APP."
fi

APPEX="$APP/Contents/PlugIns/WyrdFileProvider.appex"
REGISTRAR="$APP/Contents/MacOS/WyrdDomainRegistrar"
CLI="$APP/Contents/Resources/wyrd"
for TARGET in "$APPEX/Contents/Info.plist" "$APPEX/Contents/MacOS/WyrdFileProvider" "$REGISTRAR" "$CLI"; do
    [ -f "$TARGET" ] || die "built bundle is missing $TARGET."
done
/usr/bin/codesign --verify --deep --strict "$APP" \
    || die "built bundle fails codesign verification."

# Fail closed on the posture, not just on signature validity: an ad-hoc
# nested artifact, a different team or a different authority would make
# the rehearsal evidence misleading. Mirrors install-dev.sh's
# assert_stable_signed check without changing the install path.
assert_identity_signed() {
    LABEL=$1
    TARGET=$2
    INFO=$(/usr/bin/codesign -dvv "$TARGET" 2>&1) \
        || die "cannot read $LABEL signature: $TARGET"
    case "$INFO" in
        *Signature=adhoc*|*TeamIdentifier=not\ set*)
            die "$LABEL is ad-hoc; the rehearsal identity did not apply: $TARGET"
            ;;
    esac
    TEAM_PREFIX=${GROUP%%.*}
    SIGNING_TEAM=$(printf '%s\n' "$INFO" | sed -n 's/^TeamIdentifier=//p' | head -1)
    [ "$SIGNING_TEAM" = "$TEAM_PREFIX" ] \
        || die "$LABEL signs as team ${SIGNING_TEAM:-<none>}, but $GROUP is prefixed with $TEAM_PREFIX. Set APPLE_TEAM_ID (or WYRD_APP_GROUP) for your team."
    case "$INFO" in
        *"Authority=$IDENTITY"*) ;;
        *) die "$LABEL is signed as a different identity than $IDENTITY. Pass the certificate name, as 'Apple Development: …', not a hash." ;;
    esac
}
assert_identity_signed "app" "$APP"
assert_identity_signed "bundled CLI" "$CLI"
assert_identity_signed "domain registrar" "$REGISTRAR"
assert_identity_signed "appex" "$APPEX"
if [ -f "$APPEX/Contents/embedded.provisionprofile" ] \
    || [ -f "$APP/Contents/embedded.provisionprofile" ]; then
    die "a rehearsal image must use the profile-free free-team posture."
fi

# The decided layout is one .app in the image, one drag to /Applications.
# The record goes beside the image, never inside it. The image itself is
# written to a sibling directory: putting the output inside -srcfolder
# makes hdiutil include the growing file in its own source and fail with
# a misleading "No space left on device" on a large bundle.
STAGE=$(/usr/bin/mktemp -d "${TMPDIR:-/tmp}/wyrd-dmg.XXXXXX") \
    || die "cannot create a staging directory."
IMAGE_DIR=""
trap 'rm -rf "$STAGE" "$IMAGE_DIR"' EXIT HUP INT TERM
IMAGE_DIR=$(/usr/bin/mktemp -d "${TMPDIR:-/tmp}/wyrd-dmg-image.XXXXXX") \
    || die "cannot create an image directory."
IMAGE="$IMAGE_DIR/Wyrd.dmg"
/usr/bin/ditto "$APP" "$STAGE/Wyrd.app"
# The drag target, so the install needs no second Finder window. The
# decided bundle layout stays one app; this symlink is just the drop
# point beside it.
/bin/ln -s /Applications "$STAGE/Applications"
/usr/bin/hdiutil create -volname Wyrd -srcfolder "$STAGE" \
    -format UDZO -ov "$IMAGE" \
    || die "hdiutil could not create the image."
# Signing the image gives a verifiable signature on the artifact. It is
# not a notarization ticket and does not change Gatekeeper's verdict.
wyrd_require_unambiguous_identity "$IDENTITY" || die "ambiguous signing identity $IDENTITY."
/usr/bin/codesign --force --sign "$IDENTITY" "$IMAGE" \
    || die "could not sign the image with $IDENTITY."
/usr/bin/codesign --verify --strict "$IMAGE" \
    || die "image signature fails verification."
/usr/bin/hdiutil verify "$IMAGE" \
    || die "disk image fails verification."

OUT_PARENT=$(dirname -- "$OUT")
mkdir -p -- "$OUT_PARENT"
mv -f -- "$IMAGE" "$OUT"
/usr/bin/codesign --verify --strict "$OUT" \
    || die "image signature fails verification at $OUT."
/usr/bin/hdiutil verify "$OUT" \
    || die "disk image fails verification at $OUT."

VERSION=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP/Contents/Info.plist") \
    || die "cannot read the bundle version."
if [ "$APP_SUPPLIED" -eq 1 ]; then
    ARTIFACT_SOURCE="supplied --app"
    REVISION="not proven; the bundle was supplied prebuilt"
else
    ARTIFACT_SOURCE="built here"
    REVISION=$(git -C "$ROOT" rev-parse HEAD 2>/dev/null || printf 'unknown')
fi
MACOS_VERSION=$(/usr/bin/sw_vers -productVersion)
MACOS_BUILD=$(/usr/bin/sw_vers -buildVersion)
RECORD="$OUT.info.txt"
cat > "$RECORD.tmp.$$" <<EOF
Wyrd human-path rehearsal image
artifact-source: $ARTIFACT_SOURCE
revision: $REVISION
bundle-version: $VERSION
macos: $MACOS_VERSION ($MACOS_BUILD)
identity: $IDENTITY
app-group: $GROUP
notarized: no
notarization-ticket: none; the image signature is an Apple Development signature
cli: vault-only (WYRD_NO_MOUNT=1); no macFUSE dependency
gatekeeper: quarantined copies on a fresh Mac are blocked; rehearse on the build machine
finder: best-effort under the free-team identity
owner: a terminal start may be needed until the startup story lands
EOF
mv -f -- "$RECORD.tmp.$$" "$RECORD"

echo "wrote $OUT"
echo "record $RECORD"
