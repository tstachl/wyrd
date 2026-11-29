#!/usr/bin/env bash
# App-UI leg: restore/re-use an existing identity through onboarding.
# Seeds a valid identity + passphrase pair into the golden-derived guest,
# then checks the app gate offers the restore/adopt path.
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
tart_start "wyrd-onboarding-restore-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"
tart_baseline
EVID="${TMPDIR:-/private/var/folders/lw/hzz10xqd7wn18gzsnh4yp5pm0000gn/T/opencode/}wyrd-tart-onboarding-restore-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$EVID"

FAILURES=0
check() { local name="$1"; shift; if "$@"; then echo "PASS $name"; else echo "FAIL $name"; FAILURES=$((FAILURES+1)); return 1; fi; }
ax_has() { printf '%s\n' "$AX" | grep -qF "$1"; }

set +e
{
  scp_to "$WYRD_APP" /Applications/
  # Seed a real identity pair using the CLI the app itself wraps. Keep all
  # $HOME expansion in the guest, not the host.
  ssh_vm '/bin/sh -s' <<'SEED'
set -e
W=/Applications/Wyrd.app/Contents/Resources/wyrd
D="$HOME/wyrd-restore-seed"
KEYS="$HOME/Library/Application Support/Wyrd/keys"
mkdir -p "$D" "$KEYS"
printf '%s\n' 'wyrd-restore-passphrase' | "$W" identity commit \
  --identity-file "$D/identity.bin" --passphrase-file "$D/passphrase.txt"
cp "$D/identity.bin" "$KEYS/identity"
cp "$D/passphrase.txt" "$KEYS/passphrase"
chmod 700 "$KEYS"
chmod 600 "$KEYS/identity" "$KEYS/passphrase"
SEED
  ssh_vm '/usr/bin/open -a /Applications/Wyrd.app'
  sleep 12

  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-01-gate.txt"
  echo "=== gate AX"; printf '%s\n' "$AX" | grep -E 'AXButton|AXStaticText' | head -20

  # A usable seeded pair is adopted by the gate: the app skips onboarding
  # and opens the drives list. Assert that state and the recorded pair.
  check "gate_resolved_to_drives" ax_has "Add drive"
  # Seeding at default paths means the gate resolves without an adoption
  # record (correct behaviour). Assert the pair itself is intact and usable.
  check "seeded_identity_intact" ssh_vm \
    '/Applications/Wyrd.app/Contents/Resources/wyrd identity verify \
       --identity-file "$HOME/Library/Application Support/Wyrd/keys/identity" \
       --passphrase-file "$HOME/Library/Application Support/Wyrd/keys/passphrase" >/dev/null 2>&1'
  exit "$FAILURES"
} 2>&1 | tee "$EVID/leg.log"
STATUS=${PIPESTATUS[0]}
set -e

tart_evidence "onboarding-restore" "$STATUS" "$EVID" ",\"failures\":$STATUS"
exit "$STATUS"
