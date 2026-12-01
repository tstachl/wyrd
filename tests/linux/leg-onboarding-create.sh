#!/usr/bin/env bash
# App-UI leg: first-run onboarding on a fresh Linux golden clone.
# The golden has no credentials or Wyrd drives, so the app must show the
# welcome gate. Mirrors tests/macos/leg-onboarding-create.sh: same checks,
# AT-SPI over the session bus instead of AppleScript.
set -euo pipefail
source "$(dirname "$0")/lib/common.sh"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --appimage) WYRD_APPIMAGE="$2"; APPIMAGE="$2"; shift 2 ;;
        --revision) REVISION="$2"; shift 2 ;;
        --keep) KEEP=1; shift ;;
        -h|--help) sed -n '2,5p' "$0"; exit 0 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
done
[[ -n "${WYRD_APPIMAGE:-}" ]] || { echo "--appimage is required" >&2; exit 2; }
APPIMAGE="$WYRD_APPIMAGE"

linux_preflight
linux_start "wyrd-onboarding-create-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"
linux_baseline
EVID="${TMPDIR:-/tmp}/wyrd-leg-onboarding-create-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$EVID"

FAILURES=0
check() { local name="$1"; shift; if "$@"; then echo "PASS $name"; else echo "FAIL $name"; FAILURES=$((FAILURES+1)); return 1; fi; }

set +e
{
    linux_deploy
    linux_launch

    AX="$(ax_dump)"
    printf '%s\n' "$AX" > "$EVID/ax-01-welcome.txt"
    check "welcome_continue_present" ax_has "Continue"

    check "click_continue" ax_click "Continue" "button"
    sleep 5
    linux_screenshot "wyrd-leg-step2.png"

    AX="$(ax_dump)"
    printf '%s\n' "$AX" > "$EVID/ax-02-passphrase.txt"
    check "passphrase_generated" ax_has "Generate another"

    echo "TOTAL_FAILURES=$FAILURES"
    exit "$FAILURES"
} 2>&1 | tee "$EVID/leg.log"
STATUS=${PIPESTATUS[0]}
set -e

linux_evidence "onboarding-create" "$STATUS" "$EVID" \
    ",\"failures\":$STATUS"
exit "$STATUS"
