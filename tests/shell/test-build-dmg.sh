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
match 'BACKGROUND="$HERE/dmg-background.png"' "$DMG_CODE" \
  || die "the styled backdrop is not pinned beside the builder"
match 'mkdir -p "$STAGE/.background"' "$DMG_CODE" \
  || die "the backdrop is not staged outside the icon view"
match 'cp "$BACKGROUND" "$STAGE/.background/background.png"' "$DMG_CODE" \
  || die "the backdrop is not copied into the image"
match 'DMG background missing' "$DMG_CODE" \
  || die "a missing backdrop is not refused clearly"
match '/Volumes/Wyrd already exists' "$DMG_CODE" \
  || die "a stale Wyrd mount is not refused before styling"
match '-size "${RW_MB}m" -volname Wyrd' "$DMG_CODE" \
  || die "styling does not size a blank read-write image"
match 'hdiutil attach -nobrowse -readwrite "$RW"' "$DMG_CODE" \
  || die "the read-write image is not mounted"
match 'hdiutil detach /Volumes/Wyrd' "$DMG_CODE" \
  || die "the styled image is never detached"
match 'hdiutil convert "$RW" -format UDZO' "$DMG_CODE" \
  || die "the styled image is not compressed to UDZO"
match 'background picture of viewOptions' "$DMG_CODE" \
  || die "the Finder background picture is not set"
match 'position of item "Wyrd.app"' "$DMG_CODE" \
  || die "the Wyrd.app icon position is not pinned"
match 'position of item "Applications"' "$DMG_CODE" \
  || die "the Applications icon position is not pinned"
match 'set icon size of viewOptions to 128' "$DMG_CODE" \
  || die "the Finder icon size is not pinned"
match 'IMAGE_DIR=""' "$DMG_CODE" \
  || die "the image directory is not predeclared for the trap"
match 'trap '"'"'rm -rf "$STAGE" "$IMAGE_DIR"'"'"'' "$DMG_CODE" \
  || die "the refusal path must clean only the temporary directories"
match 'hdiutil detach /Volumes/Wyrd >/dev/null 2>&1 || true; rm -rf "$STAGE" "$IMAGE_DIR"' "$DMG_CODE" \
  || die "the styling trap must detach the mount and remove both temporary directories"
match '/Volumes/Wyrd/.DS_Store' "$DMG_CODE" \
  || die "the styled view is not asserted before compression"
match '/Volumes/Wyrd/.background/background.png' "$DMG_CODE" \
  || die "the staged backdrop is not asserted before compression"
nomatch 'hdiutil create -volname Wyrd -srcfolder "$STAGE"' "$DMG_CODE" \
  || die "a direct -srcfolder UDZO records no icon positions or backdrop"
match 'RW="$IMAGE_DIR/Wyrd-rw.dmg"' "$DMG_CODE" \
  || die "the read-write image is not beside the final image"
match 'hdiutil convert "$RW" -format UDZO' "$DMG_CODE" \
  || die "the styled image is not compressed to UDZO"
match '-o "$IMAGE"' "$DMG_CODE" \
  || die "the compressed image is not written to the sibling path"
nomatch '-ov "$STAGE/Wyrd.dmg"' "$DMG_CODE" \
  || die "an output inside -srcfolder fails with a misleading ENOSPC"
INIT_LINE=$(grep -n -F -- 'IMAGE_DIR=""' <<<"$DMG_CODE" | cut -d: -f1)
TRAP1_LINE=$(grep -n -F -- "trap 'rm -rf \"\$STAGE\" \"\$IMAGE_DIR\"'" <<<"$DMG_CODE" | cut -d: -f1)
IMAGE_MKDIR_LINE=$(grep -n -F -- 'wyrd-dmg-image.XXXXXX' <<<"$DMG_CODE" | cut -d: -f1)
STALE_LINE=$(grep -n -F -- '/Volumes/Wyrd already exists' <<<"$DMG_CODE" | cut -d: -f1)
TRAP2_LINE=$(grep -n -F -- 'hdiutil detach /Volumes/Wyrd >/dev/null 2>&1 || true; rm -rf' <<<"$DMG_CODE" | cut -d: -f1)
[ -n "$INIT_LINE" ] && [ -n "$TRAP1_LINE" ] && [ -n "$IMAGE_MKDIR_LINE" ] \
    && [ -n "$STALE_LINE" ] && [ -n "$TRAP2_LINE" ] \
  || die "cannot locate the trap, stale-check or mktemp lines"
[ "$INIT_LINE" -lt "$TRAP1_LINE" ] && [ "$TRAP1_LINE" -lt "$IMAGE_MKDIR_LINE" ] \
  || die "the plain trap must be installed before the second mktemp"
[ "$IMAGE_MKDIR_LINE" -lt "$STALE_LINE" ] && [ "$STALE_LINE" -lt "$TRAP2_LINE" ] \
  || die "the detach trap must arm only after the stale-mount refusal"
pass "the refusal path never detaches; styling arms the detach after"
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
match 'dmg-background' "$README_TEXT" \
  || die "the README must document the styled backdrop"
match '144dpi' "$README_TEXT" \
  || die "the README must name the load-bearing density mark"
match 'render-dmg-background.sh' "$README_TEXT" \
  || die "the README must name the backdrop renderer"
match 'tests/shell/test-build-dmg.sh' "$(cat "$WORKFLOW")" \
  || die "this test must be wired into CI"
pass "documentation and CI wiring are present"

BG_SVG="$ROOT/packaging/macos/dmg-background.svg"
BG_PNG="$ROOT/packaging/macos/dmg-background.png"
RENDER="$ROOT/packaging/macos/render-dmg-background.sh"
SNAPSHOT="$ROOT/packaging/macos/snapshot-webview.swift"
[[ -f "$BG_SVG" ]] || die "the backdrop source is missing"
[[ -f "$BG_PNG" ]] || die "the rendered backdrop is missing"
[[ -f "$RENDER" && -x "$RENDER" ]] || die "the backdrop renderer is missing or not executable"
bash -n "$RENDER" || die "the backdrop renderer has a syntax error"
[[ -f "$SNAPSHOT" ]] || die "the WebKit snapshot helper is missing"
match 'pHYs' "$(cat "$RENDER")" || die "the renderer does not mark Retina density"
match '5669' "$(cat "$RENDER")" || die "the renderer misses the 144dpi density"
nomatch 'ibm-plex-mono-400' "$(cat "$RENDER")" \
  || die "the renderer stages a font the source never references"
match 'ECE7DA' "$(cat "$BG_SVG")" || die "the backdrop source misses the Bone token"
match 'E3A13B' "$(cat "$BG_SVG")" || die "the backdrop source misses the Amber token"
match 'space-grotesk.woff2' "$(cat "$BG_SVG")" || die "the backdrop source does not use the brand font"
if command -v file >/dev/null 2>&1; then
    match '1360 x 960' "$(file --brief "$BG_PNG")" \
        || die "the rendered backdrop is not 1360x960"
    pass "the backdrop source, renderer and 1360x960 PNG are present"
else
    pass "the backdrop source and renderer are present (no file(1) for dimensions)"
fi

HELP="$(bash "$DMG" --help)"
match 'Usage: build-dmg.sh' "$HELP" \
  || die "--help does not print usage before any build"
pass "--help is portable and precedes the macOS gate"

if [ "$(uname -s)" = "Darwin" ]; then
    sips -g dpiWidth "$BG_PNG" | grep -F '144' >/dev/null \
        || die "the rendered backdrop is not marked 144dpi"
    sips -g dpiHeight "$BG_PNG" | grep -F '144' >/dev/null \
        || die "the rendered backdrop is not marked 144dpi"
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
