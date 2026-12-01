#!/usr/bin/env bash
# Screenshots of the DoD-closure UI (C1 divergence + storage card,
# A share card) through the real app in a Tart guest. Read-only
# except onboarding and one drive create: no pin/unpin/evict, no
# invite — the workflow rehearsal stays a separate human-path gate.
#
# Follows leg-ui-create-quit-resume.sh for onboarding and drive
# create, then opens the drive's Status view (Divergence card, Kept
# on this device card with a root status check) and the Settings
# view (Share this drive card), paging down between screenshots.
set -euo pipefail
source "$(dirname "$0")/lib/common.sh"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --revision) REVISION="$2"; shift 2 ;;
    --show-gui) SHOW_GUI=1; shift ;;
    --keep) KEEP=1; shift ;;
    -h|--help) sed -n '2,7p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done
: "${WYRD_APP:?set WYRD_APP to a built Wyrd.app}"
STAGED_CLI="${WYRD_APP_CLI:-$WYRD_APP/Contents/Resources/wyrd}"
if command -v otool >/dev/null 2>&1 && [ -f "$STAGED_CLI" ]; then
  if otool -L "$STAGED_CLI" 2>/dev/null | grep -qi fuse; then
    echo "refusing: $STAGED_CLI links FUSE (macFUSE is absent on a clean guest); rebuild the bundle with WYRD_NO_MOUNT=1" >&2
    exit 2
  fi
fi

tart_preflight
tart_start "wyrd-ui-dod-shots-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"
tart_baseline
EVID="${TMPDIR:-/private/var/folders/lw/hzz10xqd7wn18gzsnh4yp5pm0000gn/T/opencode/}wyrd-tart-ui-dod-shots-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$EVID"

FAILURES=0
check() { local name="$1"; shift; if "$@"; then echo "PASS $name"; else echo "FAIL $name"; FAILURES=$((FAILURES+1)); return 1; fi; }
ax_has() { local needle="$1"; printf '%s\n' "$AX" | grep -qF "$needle"; }
click_wait() {
  local label="$1" before="$2" after="$3"
  wyrd_click "$label" >/dev/null || { echo "  click $label not found"; return 1; }
  for _ in $(seq 1 30); do
    AX="$(wyrd_ax)"
    printf '%s\n' "$AX" | grep -qF "$after" && return 0
    printf '%s\n' "$AX" | grep -qF "$before" || return 0
    sleep 1
  done
  return 1
}
click_tab() {
  local label="$1"
  wyrd_click "$label" >/dev/null && return 0
  wyrd_click "$label" "AXRadioButton" >/dev/null && return 0
  echo "  tab $label not found"
  return 1
}
page_down() {
  ssh_vm '/usr/bin/osascript -e '"'"'tell application "System Events" to tell process "Wyrd" to set frontmost to true'"'"'' >/dev/null 2>&1 || true
  sleep 1
  ssh_vm '/usr/bin/osascript -e '"'"'tell application "System Events" to key code 121'"'"'' >/dev/null 2>&1 || true
  sleep 1
}
shot() {
  local name="$1"
  tart_screenshot "$name" "$EVID" || true
  echo "shot $name"
}
DRIVE="uishots-$(date -u +%y%m%d-%H%M%S)-$RANDOM"

set +e
{
  ssh_vm '/bin/rm -rf "$HOME/Library/Application Support/Wyrd"'
  tart_deploy_app "$WYRD_APP"
  ssh_vm '/usr/bin/open -a /Applications/Wyrd.app'
  sleep 10

  AX="$(wyrd_ax)"
  printf '%s\n' "$AX" > "$EVID/ax-01-welcome.txt"
  check "welcome_gate_continue" ax_has "Continue"

  check "continue_to_passphrase" click_wait "Continue" "Discard" "Copy — for pasting into your password manager"
  check "copy_passphrase" wyrd_click "Copy — for pasting into your password manager"
  PASSPHRASE="$(wyrd_pbpaste | tr -d '\r\n')"
  if [[ -z "$PASSPHRASE" ]]; then
    echo "FAIL capture_passphrase: clipboard empty"
    FAILURES=$((FAILURES+1))
  else
    echo "captured generated passphrase"
  fi
  check "continue_to_recovery" click_wait "Continue" "Generate another" "Finish"
  check "acknowledge_passphrase" wyrd_click "I've stored my passphrase somewhere safe" "AXCheckBox"
  if [[ -n "${PASSPHRASE:-}" ]]; then
    check "confirm_passphrase" wyrd_type_into "Confirm your passphrase" "$PASSPHRASE"
  else
    echo "FAIL confirm_passphrase: no passphrase captured"
    FAILURES=$((FAILURES+1))
  fi
  sleep 2
  check "finish_onboarding" click_wait "Finish" "Finish" "Create a drive"
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-02-ready.txt"
  check "ready_create_drive" ax_has "Create a drive"

  check "open_add_drive" click_wait "Create a drive" "Create a drive" "Drive name"
  check "name_drive" wyrd_type_into "Drive name" "$DRIVE"
  sleep 1
  check "submit_create" click_wait "Create drive" "Create drive" "$DRIVE"
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-03-drives.txt"
  check "drive_visible_after_create" ax_has "$DRIVE"

  # Open the drive's Status view.
  wyrd_click "$DRIVE" >/dev/null || true
  sleep 5
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-04-status.txt"
  shot "01-status-top.png"
  page_down
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-05-status-mid.txt"
  shot "02-status-divergence.png"
  page_down
  shot "03-status-storage.png"
  # Root storage check (read-only): empty path is the drive root.
  wyrd_click "Check" >/dev/null || echo "  Check button not found (still screenshotting)"
  sleep 4
  shot "04-status-storage-checked.png"
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-06-status-checked.txt"

  # Settings view: the Share card lives below the fold.
  click_tab "Settings" || true
  sleep 4
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-07-settings.txt"
  shot "05-settings-top.png"
  page_down
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-08-settings-mid.txt"
  shot "06-settings-share.png"
  page_down
  shot "07-settings-share-bottom.png"

  echo "TOTAL_FAILURES=$FAILURES"
  exit "$FAILURES"
} 2>&1 | tee "$EVID/leg.log"
STATUS=${PIPESTATUS[0]}
set -e

tart_evidence "ui-dod-screenshots" "$STATUS" "$EVID" ",\"failures\":$STATUS"
exit "$STATUS"
