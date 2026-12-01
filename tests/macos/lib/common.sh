#!/usr/bin/env bash
# Shared host half for the Tart acceptance legs. Source this from a leg; it
# provides clone lifecycle, SSH/SCP, evidence and a cleanup trap.
set -euo pipefail

GOLDEN="${WYRD_TART_GOLDEN:-wyrd-macos-golden}"
VM=""
USER_NAME="${WYRD_TART_USER:-admin}"
PASSWORD="${WYRD_TART_PASSWORD:-admin}"
IP=""
ASKPASS_DIR=""
KEEP=0
SHOW_GUI=0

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
# AppleScript in the guest's Aqua session, targeting the Wyrd WebView.
# Pass the script on stdin so no AppleScript syntax lives inside bash quotes.
wyrd_script() {
  ssh_vm '/usr/bin/osascript -'
}
wyrd_ax() {
  local out=""
  for _ in $(seq 1 30); do
    out="$(wyrd_script <<'APPLESCRIPT' 2>/dev/null
tell application "System Events"
  tell process "Wyrd"
    set p to window 1
    repeat 4 times
      set p to first UI element of p
    end repeat
    set out to ""
    repeat with g in (UI elements of p)
      repeat with c in (UI elements of g)
        set out to out & (role of c as text) & "|" & (name of c as text) & linefeed
        try
          repeat with d in (UI elements of c)
            set out to out & "  " & (role of d as text) & "|" & (name of d as text) & linefeed
            try
              repeat with e in (UI elements of d)
                set out to out & "    " & (role of e as text) & "|" & (name of e as text) & linefeed
              end repeat
            end try
          end repeat
        end try
      end repeat
    end repeat
    return out
  end tell
end tell
APPLESCRIPT
)"
    [[ -n "$out" ]] && { printf '%s\n' "$out"; return 0; }
    sleep 1
  done
  return 1
}
wyrd_click() {
  local label="$1" role="${2:-AXButton}"
  # Pass label/role through env vars read inside the guest. Avoids shell
  # quoting problems for labels containing apostrophes (e.g. "I've stored...").
  local encoded
  encoded="$(printf '%s' "$label" | base64 | tr -d '\n')"
  local result
  result="$(ssh_vm "WYRD_LABEL_B64='$encoded' WYRD_ROLE='$role' /usr/bin/osascript -" <<'APPLESCRIPT'
on run argv
  set target to do shell script "printf '%s' \"$WYRD_LABEL_B64\" | /usr/bin/base64 -D"
  set wanted to do shell script "printf '%s' \"$WYRD_ROLE\""
  tell application "System Events"
    tell process "Wyrd"
      set p to window 1
      repeat 4 times
        set p to first UI element of p
      end repeat
      repeat with g in (UI elements of p)
        repeat with c in (UI elements of g)
          if (role of c as text) is wanted and (name of c as text) contains target then
            click c
            return true
          end if
          try
            repeat with d in (UI elements of c)
              if (role of d as text) is wanted and (name of d as text) contains target then
                click d
                return true
              end if
              try
                repeat with e in (UI elements of d)
                  if (role of e as text) is wanted and (name of e as text) contains target then
                    click e
                    return true
                  end if
                end repeat
              end try
            end repeat
          end try
        end repeat
      end repeat
      return false
    end tell
  end tell
end run
APPLESCRIPT
)"
  printf '%s\n' "$result"
  [[ "$result" == "true" ]]
}

# Read a text field's value by its AX label/identifier.
wyrd_value() {
  local label="$1"
  local encoded
  encoded="$(printf '%s' "$label" | base64 | tr -d '\n')"
  ssh_vm "WYRD_LABEL_B64='$encoded' /usr/bin/osascript -" <<'APPLESCRIPT'
on run argv
  set target to do shell script "printf '%s' \"$WYRD_LABEL_B64\" | /usr/bin/base64 -D"
  tell application "System Events"
    tell process "Wyrd"
      set p to window 1
      repeat 4 times
        set p to first UI element of p
      end repeat
      repeat with g in (UI elements of p)
        repeat with c in (UI elements of g)
          if (name of c as text) contains target then
            try
              return value of c as text
            end try
          end if
          try
            repeat with d in (UI elements of c)
              if (name of d as text) contains target then
                try
                  return value of d as text
                end try
              end if
              try
                repeat with e in (UI elements of d)
                  if (name of e as text) contains target then
                    try
                      return value of e as text
                    end try
                  end if
                end repeat
              end try
            end repeat
          end try
        end repeat
      end repeat
      return ""
    end tell
  end tell
end run
APPLESCRIPT
}

# Read the guest clipboard (the app's Copy button puts the passphrase here).
wyrd_pbpaste() {
  ssh_vm '/usr/bin/pbpaste'
}

# Set a text field's value by its AX label/identifier.
wyrd_set_value() {
  local label="$1" value="$2"
  local le ve
  le="$(printf '%s' "$label" | base64 | tr -d '\n')"
  ve="$(printf '%s' "$value" | base64 | tr -d '\n')"
  local result
  result="$(ssh_vm "WYRD_LABEL_B64='$le' WYRD_VALUE_B64='$ve' /usr/bin/osascript -" <<'APPLESCRIPT'
on run argv
  set target to do shell script "printf '%s' \"$WYRD_LABEL_B64\" | /usr/bin/base64 -D"
  set val to do shell script "printf '%s' \"$WYRD_VALUE_B64\" | /usr/bin/base64 -D"
  tell application "System Events"
    tell process "Wyrd"
      set p to window 1
      repeat 4 times
        set p to first UI element of p
      end repeat
      repeat with g in (UI elements of p)
        repeat with c in (UI elements of g)
          if (name of c as text) contains target then
            try
              set value of c to val
              return true
            end try
          end if
          try
            repeat with d in (UI elements of c)
              if (name of d as text) contains target then
                try
                  set value of d to val
                  return true
                end try
              end if
              try
                repeat with e in (UI elements of d)
                  if (name of e as text) contains target then
                    try
                      set value of e to val
                      return true
                    end try
                  end if
                end repeat
              end try
            end repeat
          end try
        end repeat
      end repeat
      return false
    end tell
  end tell
end run
APPLESCRIPT
)"
  printf '%s\n' "$result"
  [[ "$result" == "true" ]]
}

# Type text into a named text field using real keystrokes. AX "set value"
# does not fire Svelte's bind:value, so the browser state stays unchanged;
# keystrokes go through the real input path.
wyrd_type_into() {
  local label="$1" value="$2"
  local le ve
  le="$(printf '%s' "$label" | base64 | tr -d '\n')"
  ve="$(printf '%s' "$value" | base64 | tr -d '\n')"
  local result
  result="$(ssh_vm "WYRD_LABEL_B64='$le' WYRD_VALUE_B64='$ve' /usr/bin/osascript -" <<'APPLESCRIPT'
on run argv
  set target to do shell script "printf '%s' \"$WYRD_LABEL_B64\" | /usr/bin/base64 -D"
  set val to do shell script "printf '%s' \"$WYRD_VALUE_B64\" | /usr/bin/base64 -D"
  tell application "System Events"
    tell process "Wyrd"
      set p to window 1
      repeat 4 times
        set p to first UI element of p
      end repeat
      repeat with g in (UI elements of p)
        repeat with c in (UI elements of g)
          if (name of c as text) contains target then
            try
              click c
              keystroke val
              return true
            end try
          end if
          try
            repeat with d in (UI elements of c)
              if (name of d as text) contains target then
                try
                  click d
                  keystroke val
                  return true
                end try
              end if
              try
                repeat with e in (UI elements of d)
                  if (name of e as text) contains target then
                    try
                      click e
                      keystroke val
                      return true
                    end try
                  end if
                end repeat
              end try
            end repeat
          end try
        end repeat
      end repeat
      return false
    end tell
  end tell
end run
APPLESCRIPT
)"
  printf '%s\n' "$result"
  [[ "$result" == "true" ]]
}

# Exit status for an acceptance run: a green driver without the
# domain-serving precondition is not acceptance. The driver's own
# failure status passes through when the precondition holds;
# otherwise the run fails with 1 so automation cannot record a pass
# while metadata.json says acceptance_pass:false.
acceptance_exit_status() {
  local driver_status="${1:-0}" serving="${2:-}"
  if [[ "$serving" == "true" ]]; then
    printf '%s\n' "$driver_status"
  else
    printf '1\n'
  fi
}

tart_preflight() {
  command -v tart >/dev/null || { echo "tart not found; enter the devshell" >&2; exit 2; }
  tart list | grep -qE "[[:space:]]${GOLDEN}[[:space:]]" \
    || { echo "golden VM not found: $GOLDEN" >&2; exit 2; }
  ASKPASS_DIR="$(mktemp -d "${TMPDIR:-/tmp}wyrd-tart-askpass.XXXXXX")"
  cat > "$ASKPASS_DIR/askpass.sh" <<'EOF'
#!/bin/sh
printf '%s\n' "${WYRD_TART_PASSWORD:?}"
EOF
  chmod 700 "$ASKPASS_DIR/askpass.sh"
  export WYRD_TART_PASSWORD="$PASSWORD"
  trap tart_cleanup EXIT
}

tart_start() {
  VM="${1:-wyrd-leg-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)}"
  echo "clone: $GOLDEN -> $VM"
  tart clone "$GOLDEN" "$VM" >/dev/null
  if [[ "$SHOW_GUI" -eq 1 ]]; then
    tart run "$VM" >/dev/null 2>&1 &
  else
    tart run --no-graphics "$VM" >/dev/null 2>&1 &
  fi
  IP="$(tart ip "$VM" --wait 240 | tail -1)"
  [[ -n "$IP" ]] || { echo "clone did not acquire an IP" >&2; exit 2; }
  ssh_vm "printf '%s\n' '$PASSWORD' > ~/password; chmod 600 ~/password"
}

tart_baseline() {
  local ready=0
  for _ in $(seq 1 60); do
    if ssh_vm '/bin/sh -c '"'"'pgrep -f Finder.app >/dev/null 2>&1 && \
       /usr/bin/osascript -e "tell application \"System Events\" to get name of first process" >/dev/null 2>&1 && \
       /usr/bin/osascript -e "tell application \"Finder\" to get name of startup disk" >/dev/null 2>&1'"'"'' 2>/dev/null; then
      ready=1; break
    fi
    sleep 5
  done
  [[ "$ready" -eq 1 ]] || { echo "baseline failure: no Aqua session or TCC grants in the clone" >&2; exit 2; }
  echo "baseline: Aqua session and TCC grants OK"
}

tart_deploy_app() {
  local app="$1"
  codesign --verify --deep --strict "$app"
  ssh_vm '/bin/rm -rf /Applications/Wyrd.app'
  scp_to "$app" /Applications/
  for _ in $(seq 1 30); do
    ssh_vm '/usr/bin/codesign --verify --strict /Applications/Wyrd.app >/dev/null 2>&1' && break
    sleep 1
  done
  for _ in $(seq 1 30); do
    ssh_vm '/usr/bin/pluginkit -a /Applications/Wyrd.app/Contents/PlugIns/WyrdFileProvider.appex' >/dev/null 2>&1 || true
    ssh_vm '/usr/bin/pluginkit -m 2>/dev/null | /usr/bin/grep -q md.enesis.wyrd.fileprovider' && break
    sleep 1
  done
}

tart_screenshot() {
  local name="$1" dest="$2"
  ssh_vm /usr/sbin/screencapture -x - > "$dest/$name" 2>/dev/null || true
}

tart_evidence() {
  local leg="$1" status="$2" evid="$3" extra="${4:-}"
  mkdir -p "$evid"
  tart_screenshot "wyrd-leg-final.png" "$evid/" || true
  printf '{"leg":"%s","revision":"%s","golden":"%s","status":%s%s}\n' \
    "$leg" "${REVISION:-unknown}" "$GOLDEN" "$status" "$extra" > "$evid/metadata.json"
  echo "evidence: $evid"
}

tart_cleanup() {
  if [[ -n "$VM" && "$KEEP" -eq 0 ]]; then
    tart stop "$VM" >/dev/null 2>&1 || true
    tart delete "$VM" >/dev/null 2>&1 || true
  fi
  [[ -n "$ASKPASS_DIR" ]] && rm -rf "$ASKPASS_DIR"
  return 0
}
