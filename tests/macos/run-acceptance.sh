#!/usr/bin/env bash
# Host half of the macOS File Provider acceptance scenario on Tart.
#
# The golden image (WYRD_TART_GOLDEN, default wyrd-macos-golden) owns the
# account, Aqua login, SSH, the TCC grants and the test prerequisites. Each
# run clones it, boots the clone, deploys the exact build artifact, runs the
# guest driver and destroys the clone. See README.md for golden preparation.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SCENARIO="$ROOT/tests/macos"
# Verdict helper only: the lib's ssh/tart helpers stay unused here
# (this runner keeps its own copies), but the exit verdict must come
# from the same function the shell gate exercises.
source "$SCENARIO/lib/common.sh"
APP=""
GOLDEN="${WYRD_TART_GOLDEN:-wyrd-macos-golden}"
REVISION="unknown"
GROUP="${WYRD_APP_GROUP:-}"
USER_NAME="${WYRD_TART_USER:-admin}"
PASSWORD="${WYRD_TART_PASSWORD:-admin}"
CREATE_MODE="${WYRD_CREATE_MODE:-app}"
SHOW_GUI=0
KEEP=0
VM="wyrd-accept-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"
DRIVE="accept-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --app) APP="$2"; shift 2 ;;
    --golden) GOLDEN="$2"; shift 2 ;;
    --revision) REVISION="$2"; shift 2 ;;
    --group) GROUP="$2"; shift 2 ;;
    --drive) DRIVE="$2"; shift 2 ;;
    --create-mode) CREATE_MODE="$2"; shift 2 ;;
    --show-gui) SHOW_GUI=1; shift ;;
    --keep) KEEP=1; shift ;;
    -h|--help)
      sed -n '2,9p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done
[[ -d "$APP" ]] || { echo "--app must name a built Wyrd.app" >&2; exit 2; }
[[ -n "$GROUP" ]] || { echo "--group or WYRD_APP_GROUP is required" >&2; exit 2; }
[[ "$CREATE_MODE" == "app" || "$CREATE_MODE" == "cli" ]] \
  || { echo "--create-mode must be app or cli" >&2; exit 2; }
command -v tart >/dev/null || { echo "tart not found; enter the devshell" >&2; exit 2; }
tart list | grep -qE "[[:space:]]${GOLDEN}[[:space:]]" \
  || { echo "golden VM not found: $GOLDEN" >&2; exit 2; }

codesign --verify --deep --strict "$APP"

ASKPASS_DIR="$(mktemp -d "${TMPDIR:-/tmp}wyrd-tart-askpass.XXXXXX")"
export WYRD_TART_PASSWORD="$PASSWORD"
cat > "$ASKPASS_DIR/askpass.sh" <<'EOF'
#!/bin/sh
printf '%s\n' "${WYRD_TART_PASSWORD:?}"
EOF
chmod 700 "$ASKPASS_DIR/askpass.sh"

IP=""
ssh_common=( -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null
             -o LogLevel=ERROR -o ConnectTimeout=15 )
ssh_vm() {
  SSH_ASKPASS="$ASKPASS_DIR/askpass.sh" SSH_ASKPASS_REQUIRE=force DISPLAY=:0 \
    ssh "${ssh_common[@]}" "$USER_NAME@$IP" "$@"
}
scp_to() {
  SSH_ASKPASS="$ASKPASS_DIR/askpass.sh" SSH_ASKPASS_REQUIRE=force DISPLAY=:0 \
    scp "${ssh_common[@]}" -r "$1" "$USER_NAME@$IP:$2"
}
scp_from() {
  SSH_ASKPASS="$ASKPASS_DIR/askpass.sh" SSH_ASKPASS_REQUIRE=force DISPLAY=:0 \
    scp "${ssh_common[@]}" -r "$USER_NAME@$IP:$1" "$2"
}

cleanup() {
  if [[ "$KEEP" -eq 0 ]]; then
    tart stop "$VM" >/dev/null 2>&1 || true
    tart delete "$VM" >/dev/null 2>&1 || true
  fi
  rm -rf "$ASKPASS_DIR"
}
trap cleanup EXIT

echo "clone: $GOLDEN -> $VM"
tart clone "$GOLDEN" "$VM" >/dev/null
if [[ "$SHOW_GUI" -eq 1 ]]; then
  tart run "$VM" &
else
  tart run --no-graphics "$VM" &
fi
IP="$(tart ip "$VM" --wait 240 | tail -1)"
[[ -n "$IP" ]] || { echo "clone did not acquire an IP" >&2; exit 2; }

# Deterministic readiness: SSH, an Aqua session, and Finder + System Events
# AppleScript (the latter proves the golden TCC grants survived the clone).
# A logged-in session need not have an open Finder window, so ask Finder for
# its process list rather than a window.
READY=0
for _ in $(seq 1 60); do
  if ssh_vm '/bin/sh -c '"'"'pgrep -f Finder.app >/dev/null 2>&1 && \
     /usr/bin/osascript -e "tell application \"System Events\" to get name of first process" >/dev/null 2>&1 && \
     /usr/bin/osascript -e "tell application \"Finder\" to get name of startup disk" >/dev/null 2>&1'"'"'' 2>/dev/null; then
    READY=1
    break
  fi
  sleep 5
done
if [[ "$READY" -ne 1 ]]; then
  echo "baseline failure: no Aqua session or TCC grants in the clone" >&2
  exit 2
fi
echo "baseline: Aqua session and TCC grants OK"
GUEST_HOME="$(ssh_vm 'printf "%s" "$HOME"')"

# The guest driver escalates for its log scan; the golden password is the one
# Tart/Cirrus uses. Keep it outside the golden image so clones start clean.
ssh_vm "printf '%s\n' '$PASSWORD' > ~/password; chmod 600 ~/password"

# Stage the RC bundle. Removing the old bundle first avoids a mixed-version
# plugin. The golden image has no Wyrd domains to preserve.
ssh_vm '/bin/rm -rf /Applications/Wyrd.app'
scp_to "$APP" /Applications/

# The guest's plugin daemon sees a fresh bundle asynchronously. Registering
# before that returns silently and the registrar never gets a domain, so wait
# for the binary to be complete and retry until pluginkit accepts the appex.
for _ in $(seq 1 30); do
  ssh_vm '/usr/bin/codesign --verify --strict /Applications/Wyrd.app >/dev/null 2>&1' && break
  sleep 1
done
for _ in $(seq 1 30); do
  ssh_vm '/usr/bin/pluginkit -a /Applications/Wyrd.app/Contents/PlugIns/WyrdFileProvider.appex' >/dev/null 2>&1 || true
  ssh_vm '/usr/bin/pluginkit -m 2>/dev/null | /usr/bin/grep -q md.enesis.wyrd.fileprovider' && break
  sleep 1
done
sed -e 's|@WYRD_REGISTRAR_PATH@|/Applications/Wyrd.app/Contents/MacOS/WyrdDomainRegistrar|g' \
    -e "s|@WYRD_APP_GROUP@|$GROUP|g" \
    "$ROOT/packaging/macos/launchd/md.enesis.wyrd.domain-registrar.plist" \
  | ssh_vm '/bin/sh -c '"'"'mkdir -p "$HOME/Library/LaunchAgents"; cat > "$HOME/Library/LaunchAgents/md.enesis.wyrd.domain-registrar.plist"'"'"''
# Load the registrar only after a drive exists: it reconciles from the
# registry, so loading it on an empty registry leaves no domain to enable.

# Fresh drive and identity. `app` runs the adapter path the desktop views
# use; `cli` keeps the original generate/init leg.
if [[ "$CREATE_MODE" == "app" ]]; then
  ssh_vm '/bin/sh -s' <<EOF
set -e
D="\$HOME/wyrd-accept-$DRIVE"
W=/Applications/Wyrd.app/Contents/Resources/wyrd
KEYS="\$HOME/Library/Application Support/Wyrd/keys"
mkdir -p "\$D/$DRIVE" "\$KEYS"
cd "\$D"
printf '%s\n' 'wyrd-acceptance-passphrase' | "\$W" identity commit --identity-file "\$D/identity.bin" --passphrase-file "\$D/passphrase.txt"
cp "\$D/identity.bin" "\$KEYS/identity"
cp "\$D/passphrase.txt" "\$KEYS/passphrase"
chmod 700 "\$KEYS"
chmod 600 "\$KEYS/identity" "\$KEYS/passphrase"
cat > "\$HOME/Library/Application Support/Wyrd/credentials.json" <<JSON
{"version":1,"identity_file":"\$KEYS/identity","passphrase_file":"\$KEYS/passphrase"}
JSON
chmod 600 "\$HOME/Library/Application Support/Wyrd/credentials.json"
set +e
"\$W" drive "\$D/$DRIVE" \
    --identity-file "\$D/identity.bin" --passphrase-file "\$D/passphrase.txt" \
    bootstrap --name "$DRIVE" --mode vault --relay wss://relay.primal.net \
    --no-service > "\$D/bootstrap.log" 2>&1
echo "bootstrap_rc=\$? (socket verification precedes the manual owner start)"
set -e
grep -q '"$DRIVE"' "\$HOME/Library/Application Support/Wyrd/drives.json"
WYRD_APP_GROUP="$GROUP" nohup "\$W" owner "\$D/$DRIVE" \
    --relay wss://relay.primal.net \
    --identity-file "\$D/identity.bin" --passphrase-file "\$D/passphrase.txt" \
    start > "\$D/owner.log" 2>&1 &
sleep 12
EOF
else
  ssh_vm '/bin/sh -s' <<EOF
set -e
D="\$HOME/wyrd-accept-$DRIVE"
W=/Applications/Wyrd.app/Contents/Resources/wyrd
mkdir -p "\$D/$DRIVE"
cd "\$D"
"\$W" identity generate --identity-file "\$D/identity.bin" --passphrase-file "\$D/passphrase.txt"
"\$W" drive "\$D/$DRIVE" --identity-file "\$D/identity.bin" --passphrase-file "\$D/passphrase.txt" init
EOF
fi

# Launch Wyrd before loading the registrar: until the app has run, the File
# Provider extension is "not usable" (NSFileProviderError -2001/-2014) and
# NSFileProviderManager.add refuses to register a domain.
ssh_vm '/usr/bin/open -a /Applications/Wyrd.app'
sleep 8

# Now that the app and registry are ready, start the domain registrar.
ssh_vm '/bin/sh -c '"'"'launchctl unload -w "$HOME/Library/LaunchAgents/md.enesis.wyrd.domain-registrar.plist" 2>/dev/null || true; launchctl load -w "$HOME/Library/LaunchAgents/md.enesis.wyrd.domain-registrar.plist"'"'"''

# NSFileProviderManager.add creates a disabled domain. The placeholder path
# does not exist yet, so open the CloudStorage parent and press Enable in the
# Finder window for this drive before the guest driver runs.
DOMAIN_DIR="$GUEST_HOME/Library/CloudStorage/Wyrd-$DRIVE"
for _ in $(seq 1 60); do
  ssh_vm "/usr/bin/plutil -p '$GUEST_HOME/Library/Application Support/FileProvider/md.enesis.wyrd.fileprovider/Domains.plist' 2>/dev/null | /usr/bin/grep -q '$DRIVE'" 2>/dev/null && break
  sleep 1
done
ssh_vm "/bin/mkdir -p '$GUEST_HOME/Library/CloudStorage'"
# Opening the domain placeholder makes Finder show the Enable button.
for _ in $(seq 1 60); do
  ssh_vm "/bin/test -e '$DOMAIN_DIR'" 2>/dev/null && break
  sleep 1
done
DOMAIN_PLIST="$GUEST_HOME/Library/Application Support/FileProvider/md.enesis.wyrd.fileprovider/Domains.plist"
ENABLED=0
for _ in $(seq 1 12); do
  ssh_vm "/usr/bin/open '$DOMAIN_DIR'" || true
  sleep 4
  ssh_vm '/usr/bin/osascript -e '"'"'
tell application "System Events"
  tell process "Finder"
    repeat with w in windows
      try
        click button "Enable" of splitter group 1 of splitter group 1 of w
      end try
    end repeat
  end tell
end tell
'"'"'' >/dev/null 2>&1 || true
  for _ in $(seq 1 10); do
    ENABLED=$(ssh_vm "/usr/bin/plutil -p '$DOMAIN_PLIST' 2>/dev/null | /usr/bin/grep -A1 '\"Enabled\"' | /usr/bin/grep -m1 -o 'true'" 2>/dev/null || true)
    [[ "$ENABLED" == "true" ]] && break
    sleep 1
  done
  [[ "$ENABLED" == "true" ]] && break
done
if [[ "$ENABLED" != "true" ]]; then
  echo "baseline failure: File Provider domain did not enable; refusing to run the driver against a disabled domain" >&2
  exit 2
fi
echo "domain: enabled"

# Launch after creation so the first-run gate reads the drive the scenario
# just set up. The driver restarts the app later for the restart subset.
ssh_vm '/usr/bin/open -a /Applications/Wyrd.app'
sleep 8
if [[ "$CREATE_MODE" == "app" ]]; then
  ssh_vm '/bin/sh -c '"'"'/usr/sbin/screencapture -x "$HOME/wyrd-accept-'"$DRIVE"'-evidence/desktop-after-launch.png" >/dev/null 2>&1 || true'"'"'' || true
fi

EVID="${TMPDIR:-/private/var/folders/lw/hzz10xqd7wn18gzsnh4yp5pm0000gn/T/opencode/}wyrd-macos-acceptance-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$EVID"
APPEX="$APP/Contents/PlugIns/WyrdFileProvider.appex/Contents/MacOS/WyrdFileProvider"
APPEX_HASH="$(shasum -a 256 "$APPEX" | awk '{print $1}')"

# A failing driver exit must not discard the evidence collected so far.
set +e
{
  echo "export D=\"\$HOME/wyrd-accept-$DRIVE\""
  echo "export DRIVE=\"\$D/$DRIVE\""
  echo "export M=\"\$HOME/Library/CloudStorage/Wyrd-$DRIVE\""
  echo "export E=\"\$HOME/wyrd-accept-$DRIVE-evidence\""
  echo "export GROUP=\"$GROUP\""
  echo "export REVISION=\"$REVISION\""
  cat "$SCENARIO/filesystem-acceptance.sh"
} | ssh_vm '/bin/sh -s' | tee "$EVID/driver.log"
STATUS=${PIPESTATUS[1]}
set -e

scp_from "$GUEST_HOME/wyrd-accept-$DRIVE-evidence" "$EVID/" || true
scp_from "$GUEST_HOME/wyrd-accept-$DRIVE/owner.log" "$EVID/owner-setup.log" || true
ssh_vm '/bin/cat "$HOME/Library/Application Support/FileProvider/md.enesis.wyrd.fileprovider/Domains.plist"' \
  > "$EVID/Domains.plist" || true
ssh_vm '/usr/bin/fileproviderctl dump -l' > "$EVID/fileproviderd-dump.txt" || true
ssh_vm '/bin/cat "$HOME/Library/Application Support/Wyrd/drives.json"' \
  > "$EVID/drives.json" || true
STEPS_LOG=$(find "$EVID" -name steps.log -type f 2>/dev/null | head -1)
SERVING=$(grep -m1 'PASS domain_serving_precondition' "$STEPS_LOG" 2>/dev/null || true)
PLIST_CONNECTED=$(grep -m1 'plist_connected=' "$STEPS_LOG" 2>/dev/null \
  | sed -E 's/.*plist_connected=([^ ]+).*/\1/' || true)
[[ -n "$PLIST_CONNECTED" ]] || PLIST_CONNECTED=unknown
if [[ "$STATUS" -eq 0 && -n "$SERVING" ]]; then
  ACCEPTANCE_PASS=true
  SERVING_VERDICT=pass
else
  ACCEPTANCE_PASS=false
  SERVING_VERDICT=unmet
fi
printf '{"revision":"%s","appex_sha256":"%s","app":"%s","golden":"%s","create_mode":"%s","domain_serving_precondition":"%s","plist_connected":"%s","acceptance_pass":"%s","status":%s}\n' \
  "$REVISION" "$APPEX_HASH" "$APP" "$GOLDEN" "$CREATE_MODE" "$SERVING_VERDICT" "$PLIST_CONNECTED" "$ACCEPTANCE_PASS" "$STATUS" > "$EVID/metadata.json"
if [[ "$ACCEPTANCE_PASS" == "true" ]]; then
  echo "acceptance claim: all encoded checks passed"
else
  echo "acceptance claim: NOT MET (status=$STATUS, domain_serving=$SERVING_VERDICT; see issue definition of done)"
fi
# Final screenshot before teardown. On failure this is the only record of
# on-screen state (notifications, consent prompts, Finder windows) that the
# text logs cannot capture. screencapture runs in the guest's Aqua session.
ssh_vm '/bin/sh -c '"'"'/usr/sbin/screencapture -x "$HOME/wyrd-accept-'"$DRIVE"'-evidence/final-desktop.png" >/dev/null 2>&1 || true'"'"'' || true
scp_from "$GUEST_HOME/wyrd-accept-$DRIVE-evidence/final-desktop.png" "$EVID/" || true

echo "evidence: $EVID"
# A green driver without the serving precondition is not acceptance:
# exit nonzero so a passing code can never accompany an
# acceptance_pass:false metadata record.
EXIT_STATUS="$(acceptance_exit_status "$STATUS" "$ACCEPTANCE_PASS")"
exit "$EXIT_STATUS"
