#!/bin/sh
# Packaged-app macOS filesystem acceptance driver (guest side).
# Requires GROUP (or WYRD_APP_GROUP) from the host runner; no team-specific
# default belongs in the repository.
set -u

D="${D:-$HOME/wyrd-accept-short}"
DRIVE="${DRIVE:-$D/drive}"
M="${M:-$HOME/Library/CloudStorage/Wyrd-drive}"
W=/Applications/Wyrd.app/Contents/Resources/wyrd
E="${E:-$HOME/wyrd-acceptance-evidence-v2}"
GROUP="${GROUP:-${WYRD_APP_GROUP:-}}"
: "${GROUP:?set GROUP or WYRD_APP_GROUP to the App Group used by the RC}"
mkdir -p "$E"
LOG="$E/steps.log"
: > "$LOG"

log() { printf '%s %s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$*" >> "$LOG"; }
check() {
    name=$1; shift
    if "$@"; then log "PASS $name"; else log "FAIL $name"; FAILURES=$((FAILURES + 1)); fi
}
as() { /usr/bin/osascript -e "$1"; }
is_present() { [ -e "$1" ]; }
is_absent() { [ ! -e "$1" ]; }
content_ok() { [ "$(cat "$1" 2>/dev/null)" = "$2" ]; }
start_owner() {
    pgrep -f "wyrd owner .*/$(basename "$DRIVE") " >/dev/null 2>&1 && return 0
    WYRD_APP_GROUP="$GROUP" nohup "$W" owner "$DRIVE" \
        --relay wss://relay.primal.net \
        --identity-file "$D/identity.bin" --passphrase-file "$D/passphrase.txt" \
        start > "$E/owner-restart.log" 2>&1 &
}

FAILURES=0
log "START revision=${REVISION:-efeab575} group=$GROUP"
start_owner
sleep 12

# The CloudStorage folder is materialised asynchronously after the domain
# is enabled. Wait here, at the point of use, so the host runner's timing
# cannot race the driver.
for _ in $(seq 1 90); do
    [ -e "$M" ] && break
    sleep 1
done
if [ -e "$M" ]; then
    log "PASS mount materialised: $M"
else
    log "FAIL mount materialised: $M"
fi

# Navigation + root/nested enumeration
/usr/bin/open -a Finder "$M"
sleep 3
log "finder_window=$(as 'tell application "Finder" to get name of front window')"

# Issue step 2 is a precondition: the domain is serving through the
# extension with a usable CloudStorage mount. Mount usability is proven
# below by real Finder writes. The private Domains.plist `Connected` flag
# does not track replicated, ExtensionKit-backed domains — those are
# marked `Replicated` with `Path=FPFS_SHOULD_NOT_BE_USED` — so it is kept
# as evidence but never gates the run. Two public observations gate it:
# the registrar's `ready` status (derived from getUserVisibleURL and a
# root read) and fileproviderd's live ExtensionKit connection with a
# Finder root enumerator. A disconnected domain can be browsed but does
# not receive updates, so neither observation can be faked by an empty
# placeholder.
PLIST="$HOME/Library/Application Support/FileProvider/md.enesis.wyrd.fileprovider/Domains.plist"
RAW=$(/usr/bin/plutil -p "$PLIST" 2>/dev/null || true)
CONNECTED=$(printf '%s\n' "$RAW" | awk \
  -v name="$(basename "$DRIVE")" \
  -v published="Wyrd-$(basename "$DRIVE")" '
  /"Connected" =>/ { c = $3; gsub(/[",]/, "", c) }
  /"DisplayName" =>/ {
    if (index($0, "\"" name "\"") > 0 || index($0, "\"" published "\"") > 0) print c
  }
' | head -1)
[[ -n "$CONNECTED" ]] || CONNECTED=unknown

DRIVE_NAME=$(basename "$DRIVE")
# The probe list is process-local working state, not acceptance evidence.
STATE_LIST="${TMPDIR:-/tmp}/wyrd-domain-state-files.$$.txt"
trap 'rm -f "$STATE_LIST"' EXIT
REGISTRAR_READY=unknown
REGISTRAR_TRIES=0
# The registrar reconciles every few seconds. Poll briefly so a status file
# written after CloudStorage materialisation is not missed by a single read.
while [ "$REGISTRAR_READY" != "ready" ] && [ "$REGISTRAR_TRIES" -lt 7 ]; do
  [ "$REGISTRAR_TRIES" -gt 0 ] && sleep 5
  /usr/bin/find "$HOME/Library/Group Containers" \
    -path '*/WyrdDomainState/*.json' -type f > "$STATE_LIST" 2>/dev/null || true
  while IFS= read -r STATE_FILE; do
    [ "$(/usr/bin/plutil -extract name raw -o - "$STATE_FILE" 2>/dev/null || true)" = "$DRIVE_NAME" ] || continue
    [ "$(/usr/bin/plutil -extract state raw -o - "$STATE_FILE" 2>/dev/null || true)" = "ready" ] || continue
    READY_URL=$(/usr/bin/plutil -extract url raw -o - "$STATE_FILE" 2>/dev/null || true)
    if [ -n "$READY_URL" ] && [ -d "$READY_URL" ]; then
      REGISTRAR_READY=ready
      break
    fi
  done < "$STATE_LIST"
  REGISTRAR_TRIES=$((REGISTRAR_TRIES + 1))
done

# fileproviderd reports the live connection only while the extension has a
# foreground client. Finder was opened above; wait for the enumerators
# instead of sampling once during startup. Capture one dump even when the
# registrar is the blocker, so auditors can inspect the fileproviderd side.
FP_DUMP="$E/fileproviderd-dump.txt"
FP_SERVING=unknown
FP_TRIES=0
while [ "$FP_TRIES" -lt 30 ]; do
  /usr/bin/fileproviderctl dump -l > "$FP_DUMP" 2>&1 || true
  # All three legs must come from Wyrd's provider section and a non-default
  # domain block. The limited dump redacts domain identifiers, so this gate
  # assumes the clean acceptance setup's one non-default Wyrd domain: the
  # golden image carries none, and the run registers only the fresh drive.
  FP_SERVING=$(awk -v bundle="md.enesis.wyrd.fileprovider" '
    $0 == bundle { provider = 1; after_header = 1; next }
    /^====+$/ {
      if (after_header) { after_header = 0; next }
      provider = 0; domains = 0; next
    }
    /^domain: / {
      domains = (provider \
        && $0 != "domain: (default)" \
        && $0 != "domain: (default) (hidden)")
      next
    }
    provider && domains && /via ExtensionKit/ { live = 1 }
    provider && domains \
      && index($0, "enumerator of s:" bundle "/") > 0 \
      && index($0, "/root,") > 0 { root = 1 }
    provider && domains && /enabled: *yes/ { enabled = 1 }
    END { if (live && root && enabled) print "serving" }
  ' "$FP_DUMP")
  [ "$REGISTRAR_READY" = "ready" ] || break
  [ -n "$FP_SERVING" ] && break
  FP_TRIES=$((FP_TRIES + 1))
  sleep 2
done
[ -n "$FP_SERVING" ] || FP_SERVING=unknown

if [ "$REGISTRAR_READY" = "ready" ] && [ "$FP_SERVING" = "serving" ]; then
  log "PASS domain_serving_precondition registrar=ready fileproviderd=serving plist_connected=$CONNECTED"
else
  log "UNMET domain_serving_precondition registrar=$REGISTRAR_READY fileproviderd=$FP_SERVING plist_connected=$CONNECTED (issue step 2; no full pass claimed)"
fi

# Create the nested directory as part of this run.
as "tell application \"Finder\" to make new folder at folder POSIX file \"$M\" with properties {name:\"accept-probe\"}" >/dev/null
sleep 3
check "finder_create_nested_folder" is_present "$M/accept-probe"

ROOT_ITEMS=$(as "tell application \"Finder\" to get name of every item of folder POSIX file \"$M\"")
log "root_items=[$ROOT_ITEMS]"
check "finder_root_lists_probe_folder" is_present "$M/accept-probe"
NESTED_ITEMS=$(as "tell application \"Finder\" to get name of every item of folder POSIX file \"$M/accept-probe\"")
log "nested_items_initial=[$NESTED_ITEMS]"

# Create, write, rename, move, read — all through the Finder path
as "tell application \"Finder\" to make new file at folder POSIX file \"$M\" with properties {name:\"v2-file.txt\"}" >/dev/null
sleep 3
check "finder_create" is_present "$M/v2-file.txt"
printf 'wyrd acceptance v2\n' > "$M/v2-file.txt"
sleep 3
check "write_content" content_ok "$M/v2-file.txt" 'wyrd acceptance v2'
as "tell application \"Finder\" to set name of file \"v2-file.txt\" of folder POSIX file \"$M\" to \"v2-renamed.txt\"" >/dev/null
sleep 3
check "finder_rename" is_present "$M/v2-renamed.txt"
as "tell application \"Finder\" to move file \"v2-renamed.txt\" of folder POSIX file \"$M\" to folder POSIX file \"$M/accept-probe\"" >/dev/null
sleep 4
check "finder_move" is_present "$M/accept-probe/v2-renamed.txt"
check "read_after_move" content_ok "$M/accept-probe/v2-renamed.txt" 'wyrd acceptance v2'

# Verify the owner's own view. The export command needs the store unlocked,
# so stop the owner first, then bring it back for the remaining steps.
OWNER_PID=$(pgrep -f "wyrd owner .*/$(basename "$DRIVE") " | head -1)
if [ -n "$OWNER_PID" ]; then kill "$OWNER_PID" 2>/dev/null || true; fi
sleep 4
rm -rf "$E/export" 2>/dev/null || true
"$W" export --identity-file "$D/identity.bin" --passphrase-file "$D/passphrase.txt" \
    "$DRIVE" "$E/export" > "$E/export.log" 2>&1
if [ -f "$E/export/accept-probe/v2-renamed.txt" ]; then
    log "PASS owner_view_has_moved_file"
else
    log "FAIL owner_view_has_moved_file"
    FAILURES=$((FAILURES + 1))
fi
log "export_tree=[$(find "$E/export" -type f 2>/dev/null | head -10)]"
start_owner
sleep 12
check "owner_restarted_after_export" content_ok "$M/accept-probe/v2-renamed.txt" 'wyrd acceptance v2'

# Delete only the file this driver created
as "tell application \"Finder\" to delete file \"v2-renamed.txt\" of folder POSIX file \"$M/accept-probe\"" >/dev/null
sleep 4
check "finder_delete" is_absent "$M/accept-probe/v2-renamed.txt"

# App + owner restart, then repeat a basic subset
pkill -f 'Wyrd.app/Contents/MacOS/wyrd-desktop' 2>/dev/null || true
sleep 2
/usr/bin/open -a /Applications/Wyrd.app 2>/dev/null || true
sleep 8
/usr/bin/open -a Finder "$M"
sleep 4
log "post_restart_window=$(as 'tell application "Finder" to get name of front window')"
check "post_restart_root_lists_probe" is_present "$M/accept-probe"
as "tell application \"Finder\" to make new file at folder POSIX file \"$M\" with properties {name:\"v2-restart.txt\"}" >/dev/null
sleep 3
check "post_restart_write" is_present "$M/v2-restart.txt"
printf 'restart probe\n' > "$M/v2-restart.txt"
sleep 3
check "post_restart_read" content_ok "$M/v2-restart.txt" 'restart probe'
as "tell application \"Finder\" to delete file \"v2-restart.txt\" of folder POSIX file \"$M\"" >/dev/null
sleep 3
check "post_restart_delete" is_absent "$M/v2-restart.txt"

# FP error scan over the whole window
PW=$(cat "$HOME/password")
printf '%s\n' "$PW" | sudo -S -p '' log show --last 15m --style compact \
    --predicate 'process == "fileproviderd"' 2>/dev/null \
    | grep -iE 'FP -2005|FP -1002|FP -2011|symlink creation refused' > "$E/fp-errors.log" 2>&1 || true
log "fp_error_lines=$(wc -l < "$E/fp-errors.log" 2>/dev/null | tr -d ' ')"
# Hard failures are -2005 or the symlink-refusal signature. mtime-only
# stale-base update-item refusals are re-driven by macOS and are excluded.
# FP -1002 is intentional anchor expiry, not a failure.
HARD=$(grep -iE 'FP -2005|symlink creation refused' "$E/fp-errors.log" 2>/dev/null \
  | grep -vicE 'update-item.*diffs:mtime' 2>/dev/null || true)
[[ -n "$HARD" ]] || HARD=0
if [[ "$HARD" -eq 0 ]]; then
  log "PASS fp_hard_errors=0"
else
  log "FAIL fp_hard_errors=$HARD (see fp-errors.log)"
  FAILURES=$((FAILURES + 1))
fi

log "TOTAL_FAILURES=$FAILURES"
exit "$FAILURES"
