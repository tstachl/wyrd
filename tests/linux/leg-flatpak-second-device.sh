#!/usr/bin/env bash
# Flatpak second-device leg: paired golden clones prove admission end
# to end. Device one (owner) acts through the installed Flatpak;
# device two (newcomer) acts through the same-build staging CLI.
# Offline ceremony, no relay (guest-contract step 4 shape): newcomer
# pairing-request, owner member invite sealing the invitation file,
# newcomer join, then both sides agree (owner list shows both, genesis
# hashes match). Live sync convergence stays with the convergence
# suite; the join message itself states catch-up arrives on the next
# mounted sync.
#
# Takes a prebuilt bundle plus the staging dir (the wyrd CLI): the
# install leg owns build/bundle, the create leg owns drive+mount,
# this leg owns the membership transition between two machines.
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
        -h|--help) sed -n '2,14p' "$0"; exit 0 ;;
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

# Two clones under one trap: the shared single-VM cleanup cannot
# cover the pair, so this leg owns both lifecycles.
VM1=""; VM2=""
pair_cleanup() {
    if [[ "$KEEP" -eq 0 ]]; then
        for v in "$VM1" "$VM2"; do
            [[ -n "$v" ]] || continue
            tart stop "$v" >/dev/null 2>&1 || true
            tart delete "$v" >/dev/null 2>&1 || true
        done
    fi
    return 0
}
trap pair_cleanup EXIT

ssh_vm1() {
    local tmp
    tmp="$(mktemp "${TMPDIR:-/tmp}/wyrd-leg-ssh.XXXXXX")"
    printf '%s\n' "$@" > "$tmp"
    "$LINUX_LIB/ssh.sh" "$VM1" "$tmp"
    local rc=$?
    rm -f "$tmp"
    return "$rc"
}
ssh_vm2() {
    local tmp
    tmp="$(mktemp "${TMPDIR:-/tmp}/wyrd-leg-ssh.XXXXXX")"
    printf '%s\n' "$@" > "$tmp"
    "$LINUX_LIB/ssh.sh" "$VM2" "$tmp"
    local rc=$?
    rm -f "$tmp"
    return "$rc"
}
start_clone() {
    local name="$1"
    echo "clone: $GOLDEN -> $name"
    tart clone "$GOLDEN" "$name" >/dev/null
    tart run --no-graphics "$name" >/dev/null 2>&1 &
    local ip=""
    ip="$(tart ip "$name" --wait 240 | tail -1)"
    [[ -n "$ip" ]] || { echo "clone did not acquire an IP: $name" >&2; exit 2; }
}
baseline_vm() {
    local vm="$1" ready=0 rc=0
    VM="$vm"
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
    [[ "$ready" -eq 1 ]] || { echo "baseline failed for $vm (rc=$rc)" >&2; exit 2; }
    echo "baseline OK: $vm"
}

STAMP="$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"
VM1="wyrd-flatpak-owner-${STAMP}"
VM2="wyrd-flatpak-newcomer-${STAMP}"
FAILURES=0
check() { local name="$1"; shift; if "$@"; then echo "PASS $name"; else echo "FAIL $name"; FAILURES=$((FAILURES+1)); return 1; fi; }
start_clone "$VM1"
start_clone "$VM2"
baseline_vm "$VM1"
check "owner_baseline" true
baseline_vm "$VM2"
check "newcomer_baseline" true

EVID="${TMPDIR:-/tmp}/wyrd-leg-flatpak-second-device-${STAMP}"
mkdir -p "$EVID"

PHASE_ROUNDS="${WYRD_LINUX_PHASE_ROUNDS:-60}"
run_phase1() {
    local name="$1" log="$2"; shift 2
    ssh_vm1 "$GUEST_ENV
/bin/mkdir -p ~/wyrd-proof/logs
nohup bash -c '$* ; echo DONE rc=\$?' > ~/wyrd-proof/logs/$log 2>&1 &
echo \$! > ~/wyrd-proof/logs/$name.pid" || return 1
}
wait_phase1() {
    local name="$1" i
    for i in $(seq 1 "$PHASE_ROUNDS"); do
        if ssh_vm1 "grep -q '^DONE rc=' ~/wyrd-proof/logs/$name.log 2>/dev/null"; then
            ssh_vm1 "tail -3 ~/wyrd-proof/logs/$name.log"
            ssh_vm1 "grep -q '^DONE rc=0\$' ~/wyrd-proof/logs/$name.log"
            return $?
        fi
        sleep 30
    done
    echo "phase $name: no DONE marker after $PHASE_ROUNDS rounds" >&2
    return 1
}

set +e
{
    # Owner (device one): bundle plus manifest, toolchain, runtime,
    # install, identity, no-service bootstrap. Same proven shape as
    # the create leg, ending where the invite needs it.
    ssh_vm1 '/bin/rm -rf ~/wyrd-proof ~/wyrd-evidence; /bin/mkdir -p ~/wyrd-proof ~/wyrd-evidence'
    "$LINUX_LIB/scp.sh" up "$VM1" "$BUNDLE" "wyrd-proof/Wyrd.flatpak"
    "$LINUX_LIB/scp.sh" up "$VM1" "$LINUX_LIB/../../packaging/linux/md.enesis.wyrd.yaml" "wyrd-proof/md.enesis.wyrd.yaml"
    check "owner_deployed" ssh_vm1 "test -f ~/wyrd-proof/Wyrd.flatpak && test -f ~/wyrd-proof/md.enesis.wyrd.yaml"
    if run_phase1 tools tools.log \
        "sudo -n pacman -S --needed --noconfirm flatpak && flatpak --version"; then
        check "owner_toolchain" wait_phase1 tools
    else
        echo "FAIL phase_launch_tools"
        FAILURES=$((FAILURES+1))
    fi
    if run_phase1 runtime runtime.log \
        "MANIFEST=~/wyrd-proof/md.enesis.wyrd.yaml && RUNTIME=\$(grep -m1 '^runtime:' \$MANIFEST | cut -d\" \" -f2) && VER=\$(grep -m1 '^runtime-version:' \$MANIFEST | sed -e \"s/[^0-9.]//g\") && flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo && flatpak install --user --assumeyes flathub \$RUNTIME//\$VER && flatpak list --user --runtime"; then
        check "owner_runtime" wait_phase1 runtime
    else
        echo "FAIL phase_launch_runtime"
        FAILURES=$((FAILURES+1))
    fi
    check "owner_installed" ssh_vm1 "$GUEST_ENV
flatpak install --user --assumeyes --reinstall ~/wyrd-proof/Wyrd.flatpak && flatpak info md.enesis.wyrd >/dev/null"
    check "owner_identity" ssh_vm1 "$GUEST_ENV
P=/home/admin/wyrd-proof
flatpak run --filesystem=\$P --command=wyrd md.enesis.wyrd identity generate --identity-file \$P/id.sec --passphrase-file \$P/pass.txt >/dev/null && test -f ~/wyrd-proof/id.sec && test \"\$(stat -c %a ~/wyrd-proof/id.sec)\" = 600 && test \"\$(stat -c %a ~/wyrd-proof/pass.txt)\" = 600"
    check "owner_drive" ssh_vm1 "$GUEST_ENV
P=/home/admin/wyrd-proof
flatpak run --filesystem=\$P --command=wyrd md.enesis.wyrd drive --identity-file \$P/id.sec --passphrase-file \$P/pass.txt \$P/drive bootstrap --name proof --no-service > ~/wyrd-proof/logs/bootstrap.log 2>&1; rc=\$?
test -f ~/wyrd-proof/drive/keystore && { test \$rc -eq 0 || grep -q 'owner.sock never appeared' ~/wyrd-proof/logs/bootstrap.log; }"

    # Newcomer (device two): staging CLI only, identity, pairing.
    ssh_vm2 '/bin/rm -rf ~/wyrd-second ~/wyrd-evidence; /bin/mkdir -p ~/wyrd-second ~/wyrd-evidence'
    "$LINUX_LIB/scp.sh" up "$VM2" "$STAGING/wyrd" "wyrd-second/wyrd-cli"
    check "newcomer_deployed" ssh_vm2 "test -f ~/wyrd-second/wyrd-cli"
    ssh_vm2 'chmod +x ~/wyrd-second/wyrd-cli'
    check "newcomer_identity" ssh_vm2 "~/wyrd-second/wyrd-cli identity generate --identity-file ~/wyrd-second/id.sec --passphrase-file ~/wyrd-second/pass.txt >/dev/null && test -f ~/wyrd-second/id.sec && test \"\$(stat -c %a ~/wyrd-second/id.sec)\" = 600 && test \"\$(stat -c %a ~/wyrd-second/pass.txt)\" = 600"
    check "pairing_staged" ssh_vm2 "~/wyrd-second/wyrd-cli device --identity-file ~/wyrd-second/id.sec --passphrase-file ~/wyrd-second/pass.txt ~/wyrd-second/newcomer pairing-request ~/wyrd-second/pairing.txt && test -f ~/wyrd-second/pairing.txt"
    "$LINUX_LIB/scp.sh" down "$VM2" "wyrd-second/pairing.txt" "$EVID/pairing.txt"
    DEV="$(awk '/^device /{print $2}' "$EVID/pairing.txt" | head -1)"
    KEY="$(awk '/^encryption-key /{print $2}' "$EVID/pairing.txt" | head -1)"
    check "pairing_parsed" test "${#DEV}" -eq 64 && test "${#KEY}" -eq 64

    # Owner admits: invite seals the file, ferried host-side.
    check "invitation_sealed" ssh_vm1 "$GUEST_ENV
P=/home/admin/wyrd-proof
flatpak run --filesystem=\$P --command=wyrd md.enesis.wyrd member --identity-file \$P/id.sec --passphrase-file \$P/pass.txt \$P/drive invite $DEV $KEY \$P/invitation && test -f ~/wyrd-proof/invitation"
    "$LINUX_LIB/scp.sh" down "$VM1" "wyrd-proof/invitation" "$EVID/invitation"
    "$LINUX_LIB/scp.sh" up "$VM2" "$EVID/invitation" "wyrd-second/invitation"

    # Newcomer joins from the sealed file and reopens with custody.
    check "join_accepted" ssh_vm2 "~/wyrd-second/wyrd-cli device --identity-file ~/wyrd-second/id.sec --passphrase-file ~/wyrd-second/pass.txt ~/wyrd-second/newcomer join ~/wyrd-second/invitation"
    NEWCOMER_ID="$(ssh_vm2 "~/wyrd-second/wyrd-cli device --identity-file ~/wyrd-second/id.sec --passphrase-file ~/wyrd-second/pass.txt ~/wyrd-second/newcomer id" | tr -d '\000' | grep -a -o -E 'device [0-9a-f]{64}' | head -1 || true)"
    printf '%s\n' "$NEWCOMER_ID" > "$EVID/newcomer-id.txt"
    check "newcomer_custody" grep -q "^device $DEV" "$EVID/newcomer-id.txt"

    # Both sides agree: the owner lists both members, and the genesis
    # hashes match across the two keystores.
    OWNER_LIST="$(ssh_vm1 "$GUEST_ENV flatpak run --filesystem=/home/admin/wyrd-proof --command=wyrd md.enesis.wyrd member --identity-file /home/admin/wyrd-proof/id.sec --passphrase-file /home/admin/wyrd-proof/pass.txt /home/admin/wyrd-proof/drive list" | tr -d '\000' | grep -a -o -E '^(owner|member) [0-9a-f]{64}' || true)"
    printf '%s\n' "$OWNER_LIST" > "$EVID/owner-member-list.txt"
    check "owner_lists_both" grep -q "^member $DEV" "$EVID/owner-member-list.txt"
    OWNER_GENESIS="$(ssh_vm1 "$GUEST_ENV flatpak run --filesystem=/home/admin/wyrd-proof --command=wyrd md.enesis.wyrd member --identity-file /home/admin/wyrd-proof/id.sec --passphrase-file /home/admin/wyrd-proof/pass.txt /home/admin/wyrd-proof/drive log" | tr -d '\000' | grep -a -o -E 'epoch 1 [0-9a-f]{64}' | awk '{print $3}' | head -1 || true)"
    NEWCOMER_GENESIS="$(ssh_vm2 "~/wyrd-second/wyrd-cli member --identity-file ~/wyrd-second/id.sec --passphrase-file ~/wyrd-second/pass.txt ~/wyrd-second/newcomer log" | tr -d '\000' | grep -a -o -E 'epoch 1 [0-9a-f]{64}' | awk '{print $3}' | head -1 || true)"
    printf 'owner=%s newcomer=%s\n' "$OWNER_GENESIS" "$NEWCOMER_GENESIS" > "$EVID/genesis-match.txt"
    check "genesis_matches" test -n "$OWNER_GENESIS" && test "$OWNER_GENESIS" = "$NEWCOMER_GENESIS"

    echo "TOTAL_FAILURES=$FAILURES"
    exit "$FAILURES"
} 2>&1 | tee "$EVID/leg.log"
STATUS=${PIPESTATUS[0]}
set -e

"$LINUX_LIB/scp.sh" down "$VM1" "wyrd-proof/logs" "$EVID/owner-guest-logs" \
    || echo "warning: could not pull owner guest logs" >&2
# Evidence intent: pairing/invitation/ids/genesis are pulled
# explicitly above; this leg takes no screenshots, so the guest dir
# pull below is a formality. It follows $VM, which baseline_vm leaves
# pointing at the newcomer (baselined last); pin the owner for a
# deterministic (empty-but-stable) pull.
VM="$VM1"
linux_evidence "flatpak-second-device" "$STATUS" "$EVID" \
    ",\"failures\":$STATUS"
exit "$STATUS"
