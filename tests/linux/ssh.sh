#!/usr/bin/env bash
# Run a local script inside a Tart Linux guest over SSH.
#
# Usage: ssh.sh <vm> <script>
#
# Golden contract: the guest is a `wyrd-linux-golden` clone, SSH as
# `admin` with password `${WYRD_TART_PASSWORD:-admin}`. Uses the system
# `expect` (macOS ships it) because non-interactive password auth is the
# whole point — the legs drive everything over this channel. Forwards any
# local `WYRD_LINUX_*` env vars into the guest. Exits with the guest
# script's exit status.
set -eu
set -o pipefail 2>/dev/null || true

VM="${1:?usage: ssh.sh <vm> <script>}"
SCRIPT="${2:?usage: ssh.sh <vm> <script>}"
[ -f "$SCRIPT" ] || { echo "error: script not found: $SCRIPT" >&2; exit 2; }
command -v expect >/dev/null 2>&1 || { echo "error: expect not found." >&2; exit 2; }

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
IP="$(tart ip "$VM" 2>/dev/null | tail -1)"
[ -n "$IP" ] || { echo "error: no IP for VM: $VM" >&2; exit 2; }

ENVOY=""
while IFS='=' read -r name value; do
    case "$name" in
        WYRD_LINUX_*) ENVOY="${ENVOY}export ${name}='${value}'; " ;;
    esac
done < <(env)

export WYRD_SSH_PASSWORD="${WYRD_TART_PASSWORD:-admin}"
expect "$HERE/ssh.exp" "$IP" "$SCRIPT" "$ENVOY"
