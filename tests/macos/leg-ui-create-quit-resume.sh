#!/usr/bin/env bash
# App-UI leg: full human path through the real UI with no terminal —
# onboard (create identity), create a drive in the Add-drive form,
# see it in the drives list, quit the app cleanly, relaunch and see
# the drive again without re-onboarding. The owner keeps running
# across the UI quit: quitting the shell must never take the drive
# down with it.
#
# Identity seeding goes through the UI too (welcome -> generated
# passphrase -> recovery ack -> retype -> Finish -> Ready), reusing
# the clipboard-capture pattern from leg-onboarding-create.sh. The
# drive form keeps its defaults (suggested relays, store-backed
# credential from the onboarded identity); only the drive name is
# typed. No File Provider domain is enabled here — the registrar is
# never loaded — so this leg proves the app lifecycle, not the
# extension.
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
# Vault-only bundle prerequisite: the default mount-enabled CLI
# hard-links macFUSE, which a clean guest lacks — the app then gates
# onboarding on the CLI version check with a confusing dyld error.
# Fail fast here with the rebuild named. WYRD_APP_CLI overrides the
# staged binary path for testing the refusal branch.
STAGED_CLI="${WYRD_APP_CLI:-$WYRD_APP/Contents/Resources/wyrd}"
if command -v otool >/dev/null 2>&1 && [ -f "$STAGED_CLI" ]; then
  if otool -L "$STAGED_CLI" 2>/dev/null | grep -qi fuse; then
    echo "refusing: $STAGED_CLI links FUSE (macFUSE is absent on a clean guest); rebuild the bundle with WYRD_NO_MOUNT=1" >&2
    exit 2
  fi
fi

tart_preflight
tart_start "wyrd-ui-create-quit-resume-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"
tart_baseline
EVID="${TMPDIR:-/private/var/folders/lw/hzz10xqd7wn18gzsnh4yp5pm0000gn/T/opencode/}wyrd-tart-ui-create-quit-resume-$(date -u +%Y%m%dT%H%M%SZ)"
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
DRIVE="uiquit-$(date -u +%y%m%d-%H%M%S)-$RANDOM"

set +e
{
  # Deploy + launch the exact artifact. The golden has no Wyrd state.
  ssh_vm '/bin/rm -rf "$HOME/Library/Application Support/Wyrd"'
  tart_deploy_app "$WYRD_APP"
  ssh_vm '/usr/bin/open -a /Applications/Wyrd.app'
  sleep 10

  AX="$(wyrd_ax)"
  printf '%s\n' "$AX" > "$EVID/ax-01-welcome.txt"
  check "welcome_gate_continue" ax_has "Continue"

  # Identity create through the UI: generate, copy the passphrase
  # off the clipboard, acknowledge, re-type, finish.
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

  # Drive create through the UI: name it, keep every default, submit.
  check "open_add_drive" click_wait "Create a drive" "Create a drive" "Drive name"
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-03-add-drive.txt"
  check "add_drive_form" ax_has "Create drive"
  check "name_drive" wyrd_type_into "Drive name" "$DRIVE"
  sleep 1
  check "submit_create" click_wait "Create drive" "Create drive" "$DRIVE"
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-04-drives.txt"
  check "drive_visible_after_create" ax_has "$DRIVE"
  ssh_vm '/bin/cat "$HOME/Library/Application Support/Wyrd/drives.json"' > "$EVID/drives-after-create.json" 2>/dev/null || true
  grep -qF "$DRIVE" "$EVID/drives-after-create.json" \
    && echo "PASS drive_registered" \
    || { echo "FAIL drive_registered"; FAILURES=$((FAILURES+1)); }

  # Bracket-trick the patterns: plain `pgrep -f` would match its own
  # guest shell wrapper and report the app present forever. Anchor to
  # the exact app binary: the domain registrar shares the
  # `MacOS/Wyrd` prefix and must survive independently.
  ssh_vm '/usr/bin/osascript -e '"'"'tell application "Wyrd" to quit'"'"'' >/dev/null 2>&1 || true
  QUIT=0
  for _ in $(seq 1 60); do
    ssh_vm '/usr/bin/pgrep -f "[W]yrd\.app/Contents/MacOS/Wyrd$" >/dev/null 2>&1' || { QUIT=1; break; }
    sleep 1
  done
  if [[ "$QUIT" -eq 1 ]]; then
    echo "PASS app_quit_clean"
  else
    echo "FAIL app_quit_clean"
    ssh_vm '/bin/ps aux | /usr/bin/grep -i "[W]yrd" | /usr/bin/grep -v grep' > "$EVID/ps-after-quit.txt" 2>&1 || true
    FAILURES=$((FAILURES+1))
  fi
  ssh_vm '/usr/bin/pgrep -af "[R]esources/wyrd owner" >/dev/null 2>&1' \
    && echo "PASS owner_survives_quit" \
    || { echo "FAIL owner_survives_quit"; FAILURES=$((FAILURES+1)); }
  # No window may remain: the shell is gone, not hidden.
  if AX="$(wyrd_ax 2>/dev/null)"; then
    echo "FAIL quit_closes_window"
    printf '%s\n' "$AX" > "$EVID/ax-05-still-open.txt"
    FAILURES=$((FAILURES+1))
  else
    echo "PASS quit_closes_window"
  fi

  # Relaunch: the drive is there with no re-onboarding.
  ssh_vm '/usr/bin/open -a /Applications/Wyrd.app'
  sleep 12
  AX="$(wyrd_ax)"; printf '%s\n' "$AX" > "$EVID/ax-05-resumed.txt"
  check "resume_without_reonboarding" ax_has "$DRIVE"
  if printf '%s\n' "$AX" | grep -qF "Welcome to Wyrd"; then
    echo "FAIL resume_no_welcome: re-onboarded after relaunch"
    FAILURES=$((FAILURES+1))
  else
    echo "PASS resume_no_welcome"
  fi

  echo "TOTAL_FAILURES=$FAILURES"
  exit "$FAILURES"
} 2>&1 | tee "$EVID/leg.log"
STATUS=${PIPESTATUS[0]}
set -e

tart_evidence "ui-create-quit-resume" "$STATUS" "$EVID" ",\"failures\":$STATUS"
exit "$STATUS"
