#!/usr/bin/env bash
# scp to/from a Tart Linux guest over SSH (password auth via expect).
# Usage: scp.sh <up|down> <vm> <src> <dst>
set -eu
set -o pipefail 2>/dev/null || true

DIR="${1:?usage: scp.sh <up|down> <vm> <src> <dst>}"
VM="${2:?usage: scp.sh <up|down> <vm> <src> <dst>}"
SRC="${3:?usage: scp.sh <up|down> <vm> <src> <dst>}"
DST="${4:?usage: scp.sh <up|down> <vm> <src> <dst>}"
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
command -v expect >/dev/null 2>&1 || { echo "error: expect not found." >&2; exit 2; }

IP="$(tart ip "$VM" 2>/dev/null | tail -1)"
[ -n "$IP" ] || { echo "error: no IP for VM: $VM" >&2; exit 2; }

case "$DIR" in
  up) SRC_ARG="$SRC"; DST_ARG="admin@$IP:$DST" ;;
  down) SRC_ARG="admin@$IP:$SRC"; DST_ARG="$DST" ;;
  *) echo "error: direction must be up or down." >&2; exit 2 ;;
esac

export WYRD_SSH_PASSWORD="${WYRD_TART_PASSWORD:-admin}"
expect "$HERE/scp.exp" "$SRC_ARG" "$DST_ARG"
