#!/usr/bin/env bash
# App-UI leg: a registered drive whose owner is stopped shows the
# Unavailable overlay with Retry / Reinstall recovery actions.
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
tart_start "wyrd-drive-unavailable-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"
tart_baseline
EVID="${TMPDIR:-/private/var/folders/lw/hzz10xqd7wn18gzsnh4yp5pm0000gn/T/opencode/}wyrd-tart-drive-unavailable-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$EVID"

FAILURES=0
check() { local name="$1"; shift; if "$@"; then echo "PASS $name"; else echo "FAIL $name"; FAILURES=$((FAILURES+1)); return 1; fi; }
ax_has() { printf '%s\n' "$AX" | grep -qF "$1"; }

set +e
{
  scp_to "$WYRD_APP" /Applications/
  DRIVE="unavail-$(date -u +%H%M%S)"
  # Seed a registered drive with no owner (same as the unlock leg).
  ssh_vm '/bin/sh -s' <<SEED
set -e
W=/Applications/Wyrd.app/Contents/Resources/wyrd
D="\$HOME/wyrd-unavail-$DRIVE"; KEYS="\$HOME/Library/Application Support/Wyrd/keys"
mkdir -p "\$D/$DRIVE" "\$KEYS"
printf '%s\n' 'wyrd-unavail-passphrase' | "\$W" identity commit \\
  --identity-file "\$D/identity.bin" --passphrase-file "\$D/passphrase.txt"
cp "\$D/identity.bin" "\$KEYS/identity"; cp "\$D/passphrase.txt" "\$KEYS/passphrase"
chmod 700 "\$KEYS"; chmod 600 "\$KEYS/identity" "\$KEYS/passphrase"
cat > "\$HOME/Library/Application Support/Wyrd/credentials.json" <<JSON
{"version":1,"identity_file":"\$KEYS/identity","passphrase_file":"\$KEYS/passphrase"}
JSON
set +e
"\$W" drive "\$D/$DRIVE" --identity-file "\$D/identity.bin" \\
  --passphrase-file "\$D/passphrase.txt" bootstrap --name "$DRIVE" \\
  --mode vault --relay wss://relay.primal.net --no-service >/dev/null 2>&1
set -e
SEED
  ssh_vm '/usr/bin/open -a /Applications/Wyrd.app'
  sleep 12
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-01-unavailable.txt"
  echo "=== unavailable AX"; printf '%s\n' "$AX" | grep -E 'AXButton|AXStaticText' | head -30

  check "unavailable_overlay" ax_has "Unavailable"
  check "retry_action" ax_has "Retry connection"
  check "reinstall_action" ax_has "Reinstall service"
  exit "$FAILURES"
} 2>&1 | tee "$EVID/leg.log"
STATUS=${PIPESTATUS[0]}
set -e

tart_evidence "drive-unavailable" "$STATUS" "$EVID" ",\"failures\":$STATUS"
exit "$STATUS"
