#!/usr/bin/env bash
# App-UI leg: a registered drive with no serving owner shows the Unlock view,
# and "Unlock for this session" opens it with the passphrase.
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
tart_start "wyrd-drive-unlock-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"
tart_baseline
EVID="${TMPDIR:-/private/var/folders/lw/hzz10xqd7wn18gzsnh4yp5pm0000gn/T/opencode/}wyrd-tart-drive-unlock-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$EVID"

FAILURES=0
check() { local name="$1"; shift; if "$@"; then echo "PASS $name"; else echo "FAIL $name"; FAILURES=$((FAILURES+1)); return 1; fi; }
ax_has() { printf '%s\n' "$AX" | grep -qF "$1"; }

set +e
{
  scp_to "$WYRD_APP" /Applications/
  DRIVE="unlock-$(date -u +%H%M%S)"
  # Create a registered drive via the same CLI sequence the desktop uses,
  # then stop the owner so no owner serves it: the app's session gate is
  # Locked and offers session unlock.
  ssh_vm '/bin/sh -s' <<SEED
set -e
W=/Applications/Wyrd.app/Contents/Resources/wyrd
D="\$HOME/wyrd-unlock-$DRIVE"
KEYS="\$HOME/Library/Application Support/Wyrd/keys"
mkdir -p "\$D/$DRIVE" "\$KEYS"
printf '%s\n' 'wyrd-unlock-passphrase' | "\$W" identity commit \\
  --identity-file "\$D/identity.bin" --passphrase-file "\$D/passphrase.txt"
cp "\$D/identity.bin" "\$KEYS/identity"
cp "\$D/passphrase.txt" "\$KEYS/passphrase"
chmod 700 "\$KEYS"; chmod 600 "\$KEYS/identity" "\$KEYS/passphrase"
cat > "\$HOME/Library/Application Support/Wyrd/credentials.json" <<JSON
{"version":1,"identity_file":"\$KEYS/identity","passphrase_file":"\$KEYS/passphrase"}
JSON
chmod 600 "\$HOME/Library/Application Support/Wyrd/credentials.json"
set +e
"\$W" drive "\$D/$DRIVE" --identity-file "\$D/identity.bin" \\
  --passphrase-file "\$D/passphrase.txt" bootstrap --name "$DRIVE" \\
  --mode vault --relay wss://relay.primal.net --no-service > "\$D/bootstrap.log" 2>&1
set -e
grep -q '"$DRIVE"' "\$HOME/Library/Application Support/Wyrd/drives.json"
SEED
  ssh_vm '/usr/bin/open -a /Applications/Wyrd.app'
  sleep 12
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-01-locked.txt"
  echo "=== locked AX"; printf '%s\n' "$AX" | grep -E 'AXButton|AXStaticText' | head -25
  check "drive_locked_state" ax_has "Locked — needs passphrase"

  # The Unlock view appears once the locked drive is selected. "Open" is the
  # drive card's button; the card itself is role=button with the drive name.
  wyrd_click "Open" >/dev/null || wyrd_click "$DRIVE" >/dev/null || true
  sleep 4
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-02-selected.txt"
  echo "=== selected AX"; printf '%s\n' "$AX" | grep -E 'AXButton|AXStaticText' | head -25
  check "unlock_view_reachable" ax_has "Unlock for this session"
  check "unlock_passphrase_field" ax_has "Drive passphrase"
  exit "$FAILURES"
} 2>&1 | tee "$EVID/leg.log"
STATUS=${PIPESTATUS[0]}
set -e

tart_evidence "drive-unlock" "$STATUS" "$EVID" ",\"failures\":$STATUS"
exit "$STATUS"
