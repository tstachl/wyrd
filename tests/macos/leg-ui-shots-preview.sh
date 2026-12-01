#!/usr/bin/env bash
# Preview-only screenshots: serves the mock-data UI preview in the
# guest's Safari and captures the states a fresh drive cannot show
# (diverged branches, populated storage table, incomplete picture).
# Same Svelte components as the app; hand-written fixture answers,
# labeled as preview in the page. No app install, no onboarding.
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

tart_preflight
tart_start "wyrd-shots-preview-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"
tart_baseline
EVID="${TMPDIR:-/private/var/folders/lw/hzz10xqd7wn18gzsnh4yp5pm0000gn/T/opencode/}wyrd-tart-shots-preview-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$EVID"

FAILURES=0
shot() {
  local name="$1" tmp="/tmp/wyrd-shot.png"
  ssh_vm "/usr/sbin/screencapture -x $tmp" >/dev/null 2>&1 || true
  scp_from "$tmp" "$EVID/$name" >/dev/null 2>&1 || true
  if [[ -s "$EVID/$name" ]]; then
    echo "shot $name ($(wc -c < "$EVID/$name") bytes)"
  else
    echo "shot $name FAILED (empty)"
    FAILURES=$((FAILURES+1))
  fi
}
safari_load() {
  # Fresh load per frame: each load resets the scroll to the top,
  # and the page's own anchor handling positions content — no
  # paging keys needed (the capture dialog eats them).
  ssh_vm "/usr/bin/open -a Safari 'http://localhost:8123/shots.html$1'" >/dev/null 2>&1 || true
  sleep 6
}

set +e
{
  ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
  if [[ ! -d "$ROOT/apps/desktop/dist-shots" ]]; then
    echo "no preview dist at apps/desktop/dist-shots; build it first"
    exit 2
  fi
  scp_to "$ROOT/apps/desktop/dist-shots" "wyrd-shots-preview"
  ssh_vm 'cd "$HOME/wyrd-shots-preview" && (nohup python3 -m http.server 8123 >/tmp/wyrd-shots-server.log 2>&1 &)' >/dev/null 2>&1 || true
  sleep 2
  if ! ssh_vm '/usr/bin/curl -sf http://localhost:8123/shots.html >/dev/null 2>&1'; then
    echo "preview server did not answer"
    exit 2
  fi
  echo "preview server up"
  ssh_vm '/usr/bin/open -a Safari http://localhost:8123/shots.html' >/dev/null 2>&1 || true
  sleep 8
  AX="$(wyrd_ax 2>/dev/null || true)"
  shot "p1-preview-diverged.png"
  safari_load "#storage"
  shot "p2-preview-storage.png"
  safari_load "#incomplete"
  shot "p3-preview-incomplete.png"

  echo "TOTAL_FAILURES=$FAILURES"
  exit "$FAILURES"
} 2>&1 | tee "$EVID/leg.log"
STATUS=${PIPESTATUS[0]}
set -e

tart_evidence "ui-shots-preview" "$STATUS" "$EVID" ",\"failures\":$STATUS"
exit "$STATUS"
