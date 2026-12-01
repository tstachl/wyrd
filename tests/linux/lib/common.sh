#!/usr/bin/env bash
# Shared host half for the Linux Tart legs. Source this from a leg; it
# provides clone lifecycle, SSH/SCP, AT-SPI driving, screenshots and an
# evidence trap. Mirrors tests/macos/lib/common.sh: same shape, Linux
# mechanics (expect-SSH, grim, pyatspi guest helpers).
set -euo pipefail

GOLDEN="${WYRD_LINUX_GOLDEN:-wyrd-linux-golden}"
BASE_DIGEST="${WYRD_LINUX_BASE:-ghcr.io/cirruslabs/omarchy@sha256:25ea6edc3b55ffdc01324b30ad94d356709636839fe3a429b99df4a0b65f5293}"
VM=""
IP=""
EVID=""
KEEP=0
REVISION="${REVISION:-unknown}"
APPIMAGE="${WYRD_APPIMAGE:-}"

LINUX_LIB="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# Desktop session env every guest command needs. Asserted by
# linux_baseline; the golden contract keeps these stable.
GUEST_ENV="export WAYLAND_DISPLAY=wayland-1 XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus;"

ssh_vm() {
    local tmp
    tmp="$(mktemp "${TMPDIR:-/tmp}/wyrd-leg-ssh.XXXXXX")"
    printf '%s\n' "$@" > "$tmp"
    "$LINUX_LIB/ssh.sh" "$VM" "$tmp"
    local rc=$?
    rm -f "$tmp"
    return "$rc"
}
scp_to() {
    "$LINUX_LIB/scp.sh" up "$VM" "$1" "$2"
}
scp_from() {
    "$LINUX_LIB/scp.sh" down "$VM" "$1" "$2"
}
ax_dump() {
    ssh_vm "python3 ~/wyrd-leg/ax_dump.py 'wyrd-desktop'"
}
ax_click() {
    ssh_vm "python3 ~/wyrd-leg/ax_click.py 'wyrd-desktop' '$1' '${2:-}'"
}
ax_has() {
    local needle="$1"
    printf '%s\n' "$AX" | grep -qF "$needle"
}

linux_preflight() {
    command -v tart >/dev/null || { echo "tart not found" >&2; exit 2; }
    command -v expect >/dev/null || { echo "expect not found" >&2; exit 2; }
    tart list | grep -qE "[[:space:]]${GOLDEN}[[:space:]]" \
        || { echo "golden VM not found: $GOLDEN" >&2; exit 2; }
    [[ -f "$APPIMAGE" ]] || { echo "AppImage not found: $APPIMAGE" >&2; exit 2; }
    [[ "$APPIMAGE" == *.AppImage ]] || { echo "not an AppImage: $APPIMAGE" >&2; exit 2; }
    trap linux_cleanup EXIT
}

linux_start() {
    VM="${1:-wyrd-leg-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)}"
    echo "clone: $GOLDEN -> $VM"
    tart clone "$GOLDEN" "$VM" >/dev/null
    tart run --no-graphics "$VM" >/dev/null 2>&1 &
    IP="$(tart ip "$VM" --wait 240 | tail -1)"
    [[ -n "$IP" ]] || { echo "clone did not acquire an IP" >&2; exit 2; }
}

linux_baseline() {
    local ready=0 rc=0
    for _ in $(seq 1 40); do
        if ssh_vm "$GUEST_ENV
test -S /run/user/1000/wayland-1 || exit 11
busctl --user list 2>/dev/null | grep -q org.a11y.Bus || exit 12
test -f ~/.wyrd-golden/manifest.txt || exit 13" 2>/dev/null; then
            ready=1; break
        fi
        rc=$?
        sleep 10
    done
    [[ "$ready" -eq 1 ]] || {
        case "$rc" in
            11) echo "baseline failure: no Wayland session in the clone." >&2 ;;
            12) echo "baseline failure: no org.a11y.Bus on the clone session bus." >&2 ;;
            13) echo "baseline failure: no golden manifest in the clone (not a golden child?)." >&2 ;;
            *) echo "baseline failure: clone unreachable over SSH (exit $rc)." >&2 ;;
        esac
        exit 2
    }
    echo "baseline: SSH, Wayland session, a11y bus and golden manifest OK"
}

linux_deploy() {
    ssh_vm '/bin/rm -rf ~/wyrd-app ~/wyrd-leg ~/wyrd-evidence; /bin/mkdir -p ~/wyrd-app ~/wyrd-evidence'
    scp_to "$APPIMAGE" "wyrd-app/Wyrd.AppImage"
    # Destination must not exist: scp -r then creates it as the copy,
    # so the helpers land directly in ~/wyrd-leg/.
    scp_to "$LINUX_LIB/guest" "wyrd-leg"
    ssh_vm '/bin/chmod +x ~/wyrd-app/Wyrd.AppImage'
}

linux_launch() {
    ssh_vm "$GUEST_ENV
nohup ~/wyrd-app/Wyrd.AppImage > ~/wyrd-evidence/app.log 2>&1 </dev/null &
echo \$! > ~/wyrd-evidence/app.pid"
    sleep 12
    ssh_vm '/bin/kill -0 "$(cat ~/wyrd-evidence/app.pid)"'
}

linux_screenshot() {
    local name="$1"
    ssh_vm "$GUEST_ENV grim ~/wyrd-evidence/$name"
}

linux_evidence() {
    local leg="$1" status="$2" evid="$3" extra="${4:-}"
    mkdir -p "$evid"
    scp_from "wyrd-evidence" "$evid/guest" || true
    printf '{"leg":"%s","revision":"%s","golden":"%s","base":"%s","status":%s%s}\n' \
        "$leg" "$REVISION" "$GOLDEN" "$BASE_DIGEST" "$status" "$extra" > "$evid/metadata.json"
    echo "evidence: $evid"
}

linux_cleanup() {
    if [[ -n "$VM" && "$KEEP" -eq 0 ]]; then
        tart stop "$VM" >/dev/null 2>&1 || true
        tart delete "$VM" >/dev/null 2>&1 || true
    fi
    return 0
}
