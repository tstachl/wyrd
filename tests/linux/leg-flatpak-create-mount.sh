#!/usr/bin/env bash
# Flatpak create+mount leg: drive lifecycle through the installed
# Flatpak on a fresh golden clone, file-manager visibility for the
# live projection. Mirrors leg-install-flatpak.sh (clone/baseline/
# evidence shape) but starts from a prebuilt bundle, so no SDK and no
# builder: the install leg owns build/bundle, this leg owns what the
# audit bar needs after install (create, mount, file manager).
#
# Shape (all device-one, one clone, offline — no relay):
# identity generate (in-sandbox CLI, --filesystem grant for durable
# state: the sandbox home is an empty per-run view, so credential and
# drive paths live in an explicitly granted dir), drive bootstrap
# --no-service (no OS supervision in the sandbox), member list,
# out-of-sandbox mount with the same-build staging CLI (in-sandbox
# FUSE has no helper: --device=fuse is not a flatpak device class and
# --device=all still fails ENOENT), file write + readback, folio
# screenshot. AT-SPI driving is out of scope (web content does not
# publish inside the sandbox; step-1 verdict on the proof issue):
# process-alive plus screenshot plus CLI output is the bar.
set -euo pipefail
source "$(dirname "$0")/lib/common.sh"

BUNDLE=""
STAGING=""
EXPECTED=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --bundle) BUNDLE="$2"; shift 2 ;;
        --staging) STAGING="$2"; shift 2 ;;
        --expect-version) EXPECTED="$2"; shift 2 ;;
        --revision) REVISION="$2"; shift 2 ;;
        --keep) KEEP=1; shift ;;
        -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
done
[[ -n "$BUNDLE" ]] || { echo "--bundle is required" >&2; exit 2; }
[[ -f "$BUNDLE" ]] || { echo "bundle not found: $BUNDLE" >&2; exit 2; }
[[ -n "$STAGING" ]] || { echo "--staging is required" >&2; exit 2; }
[[ -f "$STAGING/wyrd" ]] || { echo "staging misses wyrd CLI: $STAGING" >&2; exit 2; }
if [[ -z "$EXPECTED" ]]; then
    EXPECTED="$(grep -m1 '^version' "$LINUX_LIB/../../Cargo.toml" | sed -E 's/.*"(.*)".*/\1/')"
    [[ -n "$EXPECTED" ]] || { echo "cannot read workspace version" >&2; exit 2; }
fi

command -v tart >/dev/null || { echo "tart not found" >&2; exit 2; }
command -v expect >/dev/null || { echo "expect not found" >&2; exit 2; }
tart list | grep -qE "[[:space:]]${GOLDEN}[[:space:]]" \
    || { echo "golden VM not found: ${GOLDEN}" >&2; exit 2; }
trap linux_cleanup EXIT

linux_start "wyrd-flatpak-create-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"
linux_baseline
EVID="${TMPDIR:-/tmp}/wyrd-leg-flatpak-create-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$EVID"

FAILURES=0
check() { local name="$1"; shift; if "$@"; then echo "PASS $name"; else echo "FAIL $name"; FAILURES=$((FAILURES+1)); return 1; fi; }

PHASE_ROUNDS="${WYRD_LINUX_PHASE_ROUNDS:-60}"
run_phase() {
    local name="$1" log="$2"; shift 2
    ssh_vm "$GUEST_ENV
/bin/mkdir -p ~/wyrd-proof/logs
nohup bash -c '$* ; echo DONE rc=\$?' > ~/wyrd-proof/logs/$log 2>&1 &
echo \$! > ~/wyrd-proof/logs/$name.pid" || return 1
}
wait_phase() {
    local name="$1" i
    for i in $(seq 1 "$PHASE_ROUNDS"); do
        if ssh_vm "grep -q '^DONE rc=' ~/wyrd-proof/logs/$name.log 2>/dev/null"; then
            ssh_vm "tail -3 ~/wyrd-proof/logs/$name.log"
            ssh_vm "grep -q '^DONE rc=0\$' ~/wyrd-proof/logs/$name.log"
            return $?
        fi
        sleep 30
    done
    echo "phase $name: no DONE marker after $PHASE_ROUNDS rounds" >&2
    return 1
}

set +e
{
    # Deploy: bundle plus staging CLI (the out-of-sandbox mounter),
    # guest helpers, and the granted proof dir. The grant dir is the
    # only durable state the sandbox sees: --filesystem exposes the
    # host dir at the same path inside.
    ssh_vm '/bin/rm -rf ~/wyrd-proof ~/wyrd-evidence ~/wyrd-leg; /bin/mkdir -p ~/wyrd-proof ~/wyrd-evidence'
    scp_to "$BUNDLE" "wyrd-proof/Wyrd.flatpak"
    scp_to "$STAGING/wyrd" "wyrd-proof/wyrd-cli"
    scp_to "$LINUX_LIB/guest" "wyrd-leg"
    scp_to "$LINUX_LIB/../../packaging/linux/md.enesis.wyrd.yaml" "wyrd-proof/md.enesis.wyrd.yaml"
    check "staging_deployed" ssh_vm "test -f ~/wyrd-proof/Wyrd.flatpak && test -f ~/wyrd-proof/wyrd-cli && test -f ~/wyrd-proof/md.enesis.wyrd.yaml"
    ssh_vm 'chmod +x ~/wyrd-proof/wyrd-cli'

    # Toolchain plus the Platform runtime the manifest names. No SDK,
    # no builder: the install leg proves build/bundle, this leg
    # consumes the artifact.
    if run_phase tools tools.log \
        "sudo -n pacman -S --needed --noconfirm flatpak && flatpak --version"; then
        check "flatpak_toolchain" wait_phase tools
    else
        echo "FAIL phase_launch_tools"
        FAILURES=$((FAILURES+1))
    fi
    if run_phase runtime runtime.log \
        "MANIFEST=~/wyrd-proof/md.enesis.wyrd.yaml && RUNTIME=\$(grep -m1 '^runtime:' \$MANIFEST | cut -d\" \" -f2) && VER=\$(grep -m1 '^runtime-version:' \$MANIFEST | sed -e \"s/[^0-9.]//g\") && flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo && flatpak install --user --assumeyes flathub \$RUNTIME//\$VER && flatpak list --user --runtime"; then
        check "flathub_runtime" wait_phase runtime
    else
        echo "FAIL phase_launch_runtime"
        FAILURES=$((FAILURES+1))
    fi

    # Install and prove the app id plus the in-sandbox CLI version.
    check "bundle_installed" ssh_vm "$GUEST_ENV
flatpak install --user --assumeyes --reinstall ~/wyrd-proof/Wyrd.flatpak && flatpak info md.enesis.wyrd >/dev/null && flatpak list --user --app | grep -q 'md.enesis.wyrd'"
    CLI_BUILD="$(ssh_vm "$GUEST_ENV flatpak run --command=wyrd md.enesis.wyrd __build_info" | grep -a 'update build:' | head -1 || true)"
    printf '%s\n' "$CLI_BUILD" > "$EVID/cli-build-info.txt"
    check "cli_version_matched" grep -qF "update build: $EXPECTED" "$EVID/cli-build-info.txt"

    # Identity plus drive, all in-sandbox CLI against the granted dir.
    # The drive registers --no-service: no OS supervision in a sandbox.
    # Bootstrap's trailing owner-socket verification belongs to the
    # supervised path and fails here by design (nothing serves the
    # socket); the artifacts below are the creation bar.
    check "identity_created" ssh_vm "$GUEST_ENV
P=/home/admin/wyrd-proof
flatpak run --filesystem=\$P --command=wyrd md.enesis.wyrd identity generate --identity-file \$P/id.sec --passphrase-file \$P/pass.txt >/dev/null && test -f ~/wyrd-proof/id.sec && test \"\$(stat -c %a ~/wyrd-proof/id.sec)\" = 600 && test \"\$(stat -c %a ~/wyrd-proof/pass.txt)\" = 600"
    check "drive_bootstrapped" ssh_vm "$GUEST_ENV
P=/home/admin/wyrd-proof
flatpak run --filesystem=\$P --command=wyrd md.enesis.wyrd drive --identity-file \$P/id.sec --passphrase-file \$P/pass.txt \$P/drive bootstrap --name proof --no-service > ~/wyrd-proof/logs/bootstrap.log 2>&1; rc=\$?
test -f ~/wyrd-proof/drive/keystore && { test \$rc -eq 0 || grep -q 'owner.sock never appeared' ~/wyrd-proof/logs/bootstrap.log; }"
    MEMBER_LIST="$(ssh_vm "$GUEST_ENV flatpak run --filesystem=/home/admin/wyrd-proof --command=wyrd md.enesis.wyrd member --identity-file /home/admin/wyrd-proof/id.sec --passphrase-file /home/admin/wyrd-proof/pass.txt /home/admin/wyrd-proof/drive list" | grep -a '^owner ' | head -2 || true)"
    printf '%s\n' "$MEMBER_LIST" > "$EVID/member-list.txt"
    check "owner_listed" grep -q '^owner ' "$EVID/member-list.txt"

    # Out-of-sandbox mount with the deployed staging CLI (same build
    # as the bundle): in-sandbox FUSE has no helper. Then a file
    # round-trips through the projection and folio shows it.
    check "mount_live" ssh_vm "$GUEST_ENV
P=/home/admin/wyrd-proof
/bin/mkdir -p \$P/mnt
nohup ~/wyrd-proof/wyrd-cli mount --identity-file \$P/id.sec --passphrase-file \$P/pass.txt \$P/drive \$P/mnt >> ~/wyrd-proof/logs/mount-fuse.log 2>&1 </dev/null &
for i in \$(seq 1 12); do mountpoint -q \$P/mnt && break; sleep 5; done
mountpoint -q \$P/mnt"
    check "file_roundtrip" ssh_vm "$GUEST_ENV
P=/home/admin/wyrd-proof
echo 'proof file from the flatpak-created drive' > \$P/mnt/proof-note.txt
grep -q 'proof file from the flatpak-created drive' \$P/mnt/proof-note.txt"
    check "filemanager_shown" ssh_vm "$GUEST_ENV
P=/home/admin/wyrd-proof
pkill -x folio 2>/dev/null; sleep 1
nohup folio \$P/mnt > ~/wyrd-proof/logs/folio.log 2>&1 </dev/null &
for i in \$(seq 1 6); do pgrep -x folio >/dev/null && break; sleep 5; done
pgrep -x folio >/dev/null"
    linux_screenshot "wyrd-flatpak-filemanager.png"
    check "screenshot_rendered" ssh_vm "test -s ~/wyrd-evidence/wyrd-flatpak-filemanager.png"

    echo "TOTAL_FAILURES=$FAILURES"
    exit "$FAILURES"
} 2>&1 | tee "$EVID/leg.log"
STATUS=${PIPESTATUS[0]}
set -e

scp_from "wyrd-proof/logs" "$EVID/guest-logs" \
    || echo "warning: could not pull guest build logs" >&2
linux_evidence "flatpak-create-mount" "$STATUS" "$EVID" \
    ",\"failures\":$STATUS"
exit "$STATUS"
