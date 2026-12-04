#!/usr/bin/env bash
# tests/shell/test-release-runbook.sh — pin the reconciled signing
# record in the release runbook: macOS ships Developer ID signed,
# notarized and stapled or it does not ship; the Linux packaging key
# has a named holder; the cut record names scope, keyid and owner.
# Static assertions only; the cut itself is human-run release evidence.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

PASS=0
pass() { PASS=$((PASS + 1)); echo "  PASS: $1"; }
die() { echo "  FAIL: $1" >&2; exit 1; }

match() { grep -F >/dev/null -- "$1" <<<"$2"; }
nomatch() { ! grep -F >/dev/null -- "$1" <<<"$2"; }

RUNBOOK="$ROOT/.ngit/release.yaml"
[[ -f "$RUNBOOK" ]] || die "release runbook missing"

RUNBOOK_TEXT="$(cat "$RUNBOOK")"

match 'The 2026-11-03 allowance for self-signed v0.4' "$RUNBOOK_TEXT" \
  || die "the retired self-signed allowance is not named"
match 'cut is Linux-only' "$RUNBOOK_TEXT" \
  || die "the Linux-only fallback is not stated"
match 'with the macOS halves deferred' "$RUNBOOK_TEXT" \
  || die "deferred macOS halves are not part of the fallback"
pass "a waived DoD clause can never produce a macOS cut"

match '<packaging-key-id>' "$RUNBOOK_TEXT" \
  || die "the Flatpak signing keyid slot is missing"
match 'held by the release owner' "$RUNBOOK_TEXT" \
  || die "the Linux packaging-key holder is not designated"
nomatch '<packaging key>' "$RUNBOOK_TEXT" \
  || die "the unnamed packaging-key placeholder is still in the runbook"
pass "the Linux packaging key has a named holder"

match 'names the deferred macOS halves' "$RUNBOOK_TEXT" \
  || die "the cut record does not name deferred scope"
match 'Developer and early-adopter builds stay outside' "$RUNBOOK_TEXT" \
  || die "dev builds are not fenced out of the release record"
pass "the cut record names scope, keyid and owner"

match 'notarytool submit' "$RUNBOOK_TEXT" \
  || die "the notarized distribution path moved out of the runbook"
pass "notarization stays with the release owner"

match 'tests/shell/test-release-runbook.sh' "$(cat "$ROOT/.ngit/nix/workflows/default.nix")" \
  || die "this test is not wired into CI"
pass "CI wiring is present"

echo "test-release-runbook: $PASS checks passed"
