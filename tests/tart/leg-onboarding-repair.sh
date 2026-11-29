#!/usr/bin/env bash
# App-UI leg: half-present credential pair must surface the Repair view.
# Seeding only the identity file forces the gate's "exactly one file" state.
set -euo pipefail
source "$(dirname "$0")/lib/common.sh"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --revision) REVISION="$2"; shift 2 ;;
    --show-gui) SHOW_GUI=1; shift ;;
    --keep) KEEP=1; shift ;;
    -h|--help) sed -n '2,5p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done
: "${WYRD_APP:?set WYRD_APP to a built Wyrd.app}"

tart_preflight
tart_start "wyrd-onboarding-repair-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"
tart_baseline
EVID="${TMPDIR:-/private/var/folders/lw/hzz10xqd7wn18gzsnh4yp5pm0000gn/T/opencode/}wyrd-tart-onboarding-repair-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$EVID"

FAILURES=0
check() { local name="$1"; shift; if "$@"; then echo "PASS $name"; else echo "FAIL $name"; FAILURES=$((FAILURES+1)); return 1; fi; }
ax_has() { printf '%s\n' "$AX" | grep -qF "$1"; }

set +e
{
  scp_to "$WYRD_APP" /Applications/
  # Seed only the identity half, leaving passphrase absent.
  ssh_vm '/bin/sh -s' <<'SEED'
set -e
W=/Applications/Wyrd.app/Contents/Resources/wyrd
D="$HOME/wyrd-repair-seed"
KEYS="$HOME/Library/Application Support/Wyrd/keys"
mkdir -p "$D" "$KEYS"
printf '%s\n' 'wyrd-repair-passphrase' | "$W" identity commit \
  --identity-file "$D/identity.bin" --passphrase-file "$D/passphrase.txt"
cp "$D/identity.bin" "$KEYS/identity"
chmod 700 "$KEYS"
chmod 600 "$KEYS/identity"
# Ensure the passphrase half is absent at the default path.
rm -f "$KEYS/passphrase"
SEED
  ssh_vm '/usr/bin/open -a /Applications/Wyrd.app'
  sleep 12

  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-repair.txt"
  echo "=== repair AX"; printf '%s\n' "$AX" | grep -E 'AXButton|AXStaticText' | head -20

  check "repair_view_reachable" ax_has "Verify again"
  check "repair_view_verify" ax_has "Verify"
  exit "$FAILURES"
} 2>&1 | tee "$EVID/leg.log"
STATUS=${PIPESTATUS[0]}
set -e

tart_evidence "onboarding-repair" "$STATUS" "$EVID" ",\"failures\":$STATUS"
exit "$STATUS"
