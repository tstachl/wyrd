#!/usr/bin/env bash
# App-UI leg: first-run onboarding, create a brand-new identity and drive.
# The golden image has no credentials or Wyrd domains, so the app must show
# the welcome gate and drive the full human path.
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
tart_start "wyrd-onboarding-create-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"
tart_baseline
EVID="${TMPDIR:-/private/var/folders/lw/hzz10xqd7wn18gzsnh4yp5pm0000gn/T/opencode/}wyrd-tart-onboarding-create-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$EVID"

FAILURES=0
check() { local name="$1"; shift; if "$@"; then echo "PASS $name"; else echo "FAIL $name"; FAILURES=$((FAILURES+1)); return 1; fi; }
ax_has() { local needle="$1"; printf '%s\n' "$AX" | grep -qF "$needle"; }
click_wait() {
  local label="$1" before="$2" after="$3"
  wyrd_click "$label" >/dev/null || { echo "  click $label not found"; return 1; }
  for _ in $(seq 1 20); do
    AX="$(wyrd_ax)"
    printf '%s\n' "$AX" | grep -qF "$after" && return 0
    printf '%s\n' "$AX" | grep -qF "$before" || return 0
    sleep 1
  done
  return 1
}

set +e
{
  # Deploy + launch the exact artifact. The golden has no Wyrd state.
  ssh_vm '/bin/rm -rf "$HOME/Library/Application Support/Wyrd"'
  scp_to "$WYRD_APP" /Applications/
  ssh_vm '/usr/bin/open -a /Applications/Wyrd.app'
  sleep 10

  AX="$(wyrd_ax)"
  printf '%s\n' "$AX" > "$EVID/ax-01-welcome.txt"
  check "welcome_gate_continue" ax_has "Continue"

  # Stage 1 -> 2: create identity, generated passphrase.
  check "continue_to_passphrase" click_wait "Continue" "Discard" "Copy — for pasting into your password manager"
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-02-passphrase.txt"
  check "passphrase_generated" ax_has "Generate another"
  # The generated passphrase is not exposed as an AX value. Use the app's
  # own Copy button, which puts it on the clipboard, then read pbpaste.
  check "copy_passphrase" wyrd_click "Copy — for pasting into your password manager"
  PASSPHRASE="$(wyrd_pbpaste | tr -d '\r\n')"
  [[ -n "$PASSPHRASE" ]] && echo "captured generated passphrase" || echo "WARN could not read generated passphrase"

  # Stage 2 -> 3: recovery acknowledgement.
  check "continue_to_recovery" click_wait "Continue" "Generate another" "Finish"
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-03-recovery.txt"
  check "recovery_finish_available" ax_has "Finish"

  # There is a checkbox acknowledgement before Finish becomes active. Click
  # the checkbox by its visible label, then Finish.
  # The acknowledgement checkbox sits one level deep with a long label.
  check "acknowledge_passphrase" wyrd_click "I've stored my passphrase somewhere safe" "AXCheckBox"
  # Finish also requires re-typing the generated passphrase into the field.
  if [[ -n "$PASSPHRASE" ]]; then
    check "confirm_passphrase" wyrd_type_into "Confirm your passphrase" "$PASSPHRASE"
  else
    echo "FAIL confirm_passphrase: no passphrase captured"
    FAILURES=$((FAILURES+1))
  fi
  sleep 2
  check "finish_onboarding" click_wait "Finish" "Finish" "Create a drive"
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-04-ready.txt"
  check "ready_create_drive" ax_has "Create a drive"

  echo "TOTAL_FAILURES=$FAILURES"
  exit "$FAILURES"
} 2>&1 | tee "$EVID/leg.log"
STATUS=${PIPESTATUS[0]}
set -e

tart_evidence "onboarding-create" "$STATUS" "$EVID" \
  ",\"failures\":$STATUS"
exit "$STATUS"
