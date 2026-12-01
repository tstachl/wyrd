#!/usr/bin/env bash
# tests/shell/test-build-dmg.sh — pin the rehearsal image builder: a
# free-team Apple Development identity, one .app in a UDZO image, an
# image signature, and a record that says plainly what was not tested.
# Static assertions plus a portable --help leg; the build itself is
# macOS-only manual evidence, like the other packaging scripts.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

PASS=0
pass() { PASS=$((PASS + 1)); echo "  PASS: $1"; }
die() { echo "  FAIL: $1" >&2; exit 1; }

DMG="$ROOT/packaging/macos/build-dmg.sh"
README="$ROOT/packaging/macos/README.md"
WORKFLOW="$ROOT/.ngit/nix/workflows/default.nix"
RELEASE="$ROOT/.ngit/release.yaml"

match() { grep -F >/dev/null -- "$1" <<<"$2"; }
nomatch() { ! grep -F >/dev/null -- "$1" <<<"$2"; }
code() { grep -v '^[[:space:]]*#' "$1"; }

[[ -x "$DMG" ]] || die "build-dmg.sh missing or not executable"
bash -n "$DMG" || die "build-dmg.sh has a syntax error"
pass "script exists and parses"

DMG_CODE="$(code "$DMG")"
README_TEXT="$(cat "$README")"
RELEASE_TEXT="$(cat "$RELEASE")"

match 'macOS only' "$DMG_CODE" \
  || die "the builder needs a macOS-only gate"
match '--out is required' "$DMG_CODE" \
  || die "an output path must be required"
match 'must not sit inside the repository' "$DMG_CODE" \
  || die "the output must not dirty the checkout"
match 'absolute path ending in .dmg' "$DMG_CODE" \
  || die "the output shape is not pinned"
pass "platform and output gates are present"

match 'IDENTITY="${APPLE_IDENTITY:-}"' "$DMG_CODE" \
  || die "the identity must come from the SecretSpec keyring by default"
match 'wyrd_is_real_identity "$IDENTITY"' "$DMG_CODE" \
  || die "the shared real-identity guard is missing"
match 'a real Apple Development identity is required' "$DMG_CODE" \
  || die "an ad-hoc identity is not refused clearly"
match 'SIGN_IDENTITY=$IDENTITY' "$DMG_CODE" \
  || die "the app identity is not set"
match 'APPLE_SIGNING_IDENTITY=$IDENTITY' "$DMG_CODE" \
  || die "the bundler identity is not set"
match 'APPEX_SIGN_IDENTITY=$IDENTITY' "$DMG_CODE" \
  || die "the appex identity is not set"
match 'WYRD_FINDER_CAPABILITY=identity' "$DMG_CODE" \
  || die "the Finder capability fact does not match the signature"
match 'unset PROVISIONING_PROFILE APP_PROVISIONING_PROFILE' "$DMG_CODE" \
  || die "the profile-free posture is not forced"
match '"$HERE/build-bundle.sh" --bundles app' "$DMG_CODE" \
  || die "the build must go through the link-order wrapper"
pass "build posture uses one free-team identity with no profile"

for MARKER in \
    'codesign --verify --deep --strict "$APP"' \
    'Authority=$IDENTITY' \
    'Signature=adhoc' \
    'TeamIdentifier=not\ set' \
    '"bundled CLI"' '"domain registrar"' '"appex"' \
    'a rehearsal image must use the profile-free free-team posture'
do
    match "$MARKER" "$DMG_CODE" \
      || die "signature posture marker missing: $MARKER"
done
pass "nested signatures fail closed on identity and team"

match 'ditto "$APP" "$STAGE/Wyrd.app"' "$DMG_CODE" \
  || die "the image must stage one Wyrd.app"
match '/bin/ln -s /Applications "$STAGE/Applications"' "$DMG_CODE" \
  || die "the image needs an Applications drop target"
match 'hdiutil create -volname Wyrd -srcfolder "$STAGE"' "$DMG_CODE" \
  || die "hdiutil must create the image from the staged folder only"
match 'IMAGE_DIR=$(/usr/bin/mktemp -d "${TMPDIR:-/tmp}/wyrd-dmg-image.XXXXXX")' "$DMG_CODE" \
  || die "the image needs a directory outside -srcfolder"
match 'IMAGE="$IMAGE_DIR/Wyrd.dmg"' "$DMG_CODE" \
  || die "the image path is not outside the source folder"
match '-format UDZO -ov "$IMAGE"' "$DMG_CODE" \
  || die "the image format is not pinned to the sibling path"
nomatch '-ov "$STAGE/Wyrd.dmg"' "$DMG_CODE" \
  || die "an output inside -srcfolder fails with a misleading ENOSPC"
match 'trap '\''rm -rf "$STAGE" "$IMAGE_DIR"'\''' "$DMG_CODE" \
  || die "both temporary directories must be cleaned up"
INIT_LINE=$(grep -n -F -- 'IMAGE_DIR=""' <<<"$DMG_CODE" | cut -d: -f1)
TRAP_LINE=$(grep -n -F -- "trap 'rm -rf \"\$STAGE\" \"\$IMAGE_DIR\"'" <<<"$DMG_CODE" | cut -d: -f1)
IMAGE_MKDIR_LINE=$(grep -n -F -- 'wyrd-dmg-image.XXXXXX' <<<"$DMG_CODE" | cut -d: -f1)
[ -n "$INIT_LINE" ] && [ -n "$TRAP_LINE" ] && [ -n "$IMAGE_MKDIR_LINE" ] \
  || die "cannot locate the image-dir init, trap or mktemp lines"
[ "$INIT_LINE" -lt "$TRAP_LINE" ] && [ "$TRAP_LINE" -lt "$IMAGE_MKDIR_LINE" ] \
  || die "the trap must be installed before the second mktemp"
pass "cleanup trap precedes the second allocation"
match 'mv -f -- "$IMAGE" "$OUT"' "$DMG_CODE" \
  || die "the verified image must be moved to the output"
match 'codesign --force --sign "$IDENTITY" "$IMAGE"' "$DMG_CODE" \
  || die "the image is not signed with the rehearsal identity"
match 'wyrd_require_unambiguous_identity "$IDENTITY"' "$DMG_CODE" \
  || die "the image must not be signed under an ambiguous identity"
match 'codesign --verify --strict "$IMAGE"' "$DMG_CODE" \
  || die "the staged image signature is not verified"
match 'hdiutil verify "$IMAGE"' "$DMG_CODE" \
  || die "the staged image is not verified by hdiutil"
match 'codesign --verify --strict "$OUT"' "$DMG_CODE" \
  || die "the written image is not verified"
match 'hdiutil verify "$OUT"' "$DMG_CODE" \
  || die "the written image is not verified by hdiutil"
pass "one drag-installable app in a signed, verified UDZO image"

for MARKER in \
    'revision: $REVISION' \
    'bundle-version: $VERSION' \
    'macos: $MACOS_VERSION ($MACOS_BUILD)' \
    'notarized: no' \
    'cli: vault-only (WYRD_NO_MOUNT=1)' \
    'quarantined copies on a fresh Mac are blocked' \
    'finder: best-effort under the free-team identity'
do
    match "$MARKER" "$DMG_CODE" \
      || die "rehearsal record field missing: $MARKER"
done
match 'RECORD="$OUT.info.txt"' "$DMG_CODE" \
  || die "the record must sit beside the image, not inside it"
pass "the record names the revision and the untested paths"

match 'APP_SUPPLIED=0' "$DMG_CODE" \
  || die "the supplied-bundle flag must start false"
match 'APP_SUPPLIED=1' "$DMG_CODE" \
  || die "a supplied bundle must be marked as such"
match 'artifact-source: $ARTIFACT_SOURCE' "$DMG_CODE" \
  || die "the record must name where the artifact came from"
match 'not proven; the bundle was supplied prebuilt' "$DMG_CODE" \
  || die "a prebuilt bundle must not claim the worktree revision"
match 'the worktree is dirty' "$DMG_CODE" \
  || die "a built image must not claim a revision with uncommitted work"
match 'Set APPLE_TEAM_ID (or WYRD_APP_GROUP)' "$DMG_CODE" \
  || die "the team mismatch must name the knob that fixes it"
match 'when your free team is not the' "$README_TEXT" \
  || die "the README must tell a non-default team what to set"
pass "the record never names a revision it did not build"

nomatch 'notarytool' "$DMG_CODE" \
  || die "the builder must not notarize"
nomatch 'xcrun altool' "$DMG_CODE" \
  || die "the builder must not submit for notarization"
match 'notarytool submit' "$RELEASE_TEXT" \
  || die "release.yaml must still own the notarized distribution path"
pass "notarization stays with the release owner"

match 'build-dmg.sh' "$README_TEXT" \
  || die "the README must document the rehearsal image"
match 'quarantined' "$README_TEXT" \
  || die "the README must record the Gatekeeper deviation"
match 'tests/shell/test-build-dmg.sh' "$(cat "$WORKFLOW")" \
  || die "this test must be wired into CI"
pass "documentation and CI wiring are present"

HELP="$(bash "$DMG" --help)"
match 'Usage: build-dmg.sh' "$HELP" \
  || die "--help does not print usage before any build"
pass "--help is portable and precedes the macOS gate"

if [ "$(uname -s)" = "Darwin" ]; then
    TMP="$(mktemp -d)"
    trap 'rm -rf "$TMP"' EXIT
    RC=0
    env -u APPLE_IDENTITY -u IDENTITY bash "$DMG" \
        --out "$TMP/Wyrd.dmg" >/dev/null 2>&1 || RC=$?
    [ "$RC" -ne 0 ] || die "a missing identity must refuse before any build"
    [ ! -e "$TMP/Wyrd.dmg" ] || die "a refused invocation produced an image"
    pass "missing identity refuses before a build (macOS only)"
fi

echo "test-build-dmg: $PASS checks passed"
