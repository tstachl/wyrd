#!/usr/bin/env bash
# Provision a wyrd-linux-golden Tart VM from the pinned Omarchy base.
#
# Runs inside the guest over SSH (as admin) after first-boot provisioning
# has finished (desktop session up, `admin/admin` over SSH). Idempotent:
# re-running only tops up missing packages. Bakes the UI-leg baseline:
# FUSE runtime (AppImage execution), grim/slurp (screenshots), python-atspi
# (AX tree + actions), webkit2gtk-4.1 (Tauri WebView).
#
# Not a leg: legs assert this baseline and fail loudly when it regresses,
# they never provision. Run once per golden rebuild; the golden itself is
# local-only (`wyrd-linux-golden`), never pushed.
set -eu
set -o pipefail 2>/dev/null || true

echo "provision: package baseline"
sudo -n pacman -S --needed --noconfirm \
    fuse2 grim slurp python-atspi webkit2gtk-4.1 \
    >/tmp/wyrd-provision.log 2>&1 || {
    echo "error: pacman baseline failed (see /tmp/wyrd-provision.log)." >&2
    tail -5 /tmp/wyrd-provision.log >&2 || true
    exit 1
}

# The template rate-limits SSH (ufw `limit 22/tcp`: 6 connects per 30s)
# and REJECTs past it. A leg opens a connection per check and trips that
# mid-run, locking itself out with "Connection refused". The Tart bridge
# is host-isolated, so drop the LIMIT and allow SSH outright; everything
# else in the template firewall stays as shipped.
echo "provision: ssh throttle"
sudo -n ufw status numbered 2>/dev/null \
    | { grep -E '22/tcp.*LIMIT' || true; } | sed -E 's/^[^0-9]*([0-9]+).*/\1/' \
    | sort -rn | while read -r n; do printf 'y\n' | sudo -n ufw delete "$n"; done
sudo -n ufw status 2>/dev/null | grep -q '22/tcp.*LIMIT' && {
    echo "error: ssh LIMIT rule still present." >&2
    exit 1
}
sudo -n ufw allow 22/tcp >/dev/null
echo "provision: ssh allowed without rate limit"

echo "provision: versions"
mkdir -p ~/.wyrd-golden
{
    echo "base: ${WYRD_LINUX_BASE:?base digest required}"
    echo "date: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    for p in fuse2 grim slurp python-atspi webkit2gtk-4.1; do
        printf '%s: %s\n' "$p" "$(pacman -Q "$p" 2>/dev/null || echo MISSING)"
    done
} | tee ~/.wyrd-golden/manifest.txt
grep -q MISSING ~/.wyrd-golden/manifest.txt && {
    echo "error: baseline package missing after install." >&2
    exit 1
}

echo "provision: desktop session baseline"
for _ in $(seq 1 30); do
    [ -S /run/user/1000/wayland-1 ] && break
    sleep 2
done
[ -S /run/user/1000/wayland-1 ] || {
    echo "error: no Wayland session (expected /run/user/1000/wayland-1)." >&2
    exit 1
}
export WAYLAND_DISPLAY=wayland-1 XDG_RUNTIME_DIR=/run/user/1000 \
    DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/1000/bus"
busctl --user list 2>/dev/null | grep -q 'org.a11y.Bus' || {
    echo "error: no org.a11y.Bus on the session bus." >&2
    exit 1
}
grim /tmp/wyrd-provision-shot.png && echo "provision: screenshot OK"

# Tart stop does not cleanly shut the guest down and this image does not
# commit idle btrfs transactions in time, so un-synced home writes vanish
# across a stop/boot cycle (system package installs survive because pacman
# syncs itself). Sync before anything stops this VM.
sync
echo "provision: synced"

echo "provision: complete ($(cat ~/.wyrd-golden/manifest.txt | tr '\n' ' '))"
