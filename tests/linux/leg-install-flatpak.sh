#!/usr/bin/env bash
# Flatpak leg: build, bundle, install, and launch the desktop Flatpak on
# a fresh Linux golden clone. Mirrors leg-onboarding-create.sh: same
# clone/baseline/evidence shape, but the artifact is the Flatpak built
# from packaging/linux/md.enesis.wyrd.yaml against a staging dir, not a
# prebuilt AppImage. AT-SPI driving inside the sandbox is out of scope:
# the v1 bar is bundle-installs, the in-sandbox CLI reports the exact
# expected version, the desktop process stays alive, and a screenshot
# renders. Each guest call caps at 300 s (ssh.exp), so the long phases
# (pacman, SDK fetch, builder) run as background jobs with host polling.
set -euo pipefail
source "$(dirname "$0")/lib/common.sh"

STAGING=""
EXPECTED=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --staging) STAGING="$2"; shift 2 ;;
        --expect-version) EXPECTED="$2"; shift 2 ;;
        --revision) REVISION="$2"; shift 2 ;;
        --keep) KEEP=1; shift ;;
        -h|--help) sed -n '2,9p' "$0"; exit 0 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
done
[[ -n "$STAGING" ]] || { echo "--staging is required" >&2; exit 2; }
[[ -d "$STAGING" ]] || { echo "staging dir not found: $STAGING" >&2; exit 2; }
for f in wyrd-desktop wyrd md.enesis.wyrd.desktop md.enesis.wyrd.metainfo.xml md.enesis.wyrd.png; do
    [[ -f "$STAGING/$f" ]] || { echo "staging misses $f" >&2; exit 2; }
done
if [[ -z "$EXPECTED" ]]; then
    EXPECTED="$(grep -m1 '^version' "$LINUX_LIB/../../Cargo.toml" | sed -E 's/.*"(.*)".*/\1/')"
    [[ -n "$EXPECTED" ]] || { echo "cannot read workspace version" >&2; exit 2; }
fi

# Preflight mirrors linux_preflight, minus the AppImage this leg never
# deploys: tart, expect, and the golden must be present.
command -v tart >/dev/null || { echo "tart not found" >&2; exit 2; }
command -v expect >/dev/null || { echo "expect not found" >&2; exit 2; }
tart list | grep -qE "[[:space:]]${GOLDEN}[[:space:]]" \
    || { echo "golden VM not found: $GOLDEN" >&2; exit 2; }
trap linux_cleanup EXIT

linux_start "wyrd-flatpak-install-$(date -u +%Y%m%dT%H%M%SZ | tr A-Z a-z)"
linux_baseline
EVID="${TMPDIR:-/tmp}/wyrd-leg-install-flatpak-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$EVID"

FAILURES=0
check() { local name="$1"; shift; if "$@"; then echo "PASS $name"; else echo "FAIL $name"; FAILURES=$((FAILURES+1)); return 1; fi; }

# Launch a guest phase in the background (300 s cap per ssh call) and
# poll for its done-marker. The marker appends unconditionally, so a
# nonzero rc fails the phase instead of hanging the poll.
PHASE_ROUNDS="${WYRD_LINUX_PHASE_ROUNDS:-60}"
run_phase() {
    local name="$1" log="$2"; shift 2
    ssh_vm "$GUEST_ENV
/bin/mkdir -p ~/wyrd-flatpak/logs
nohup bash -c '$* ; echo DONE rc=\$?' > ~/wyrd-flatpak/logs/$log 2>&1 &
echo \$! > ~/wyrd-flatpak/logs/$name.pid" || return 1
}
wait_phase() {
    local name="$1" i
    for i in $(seq 1 "$PHASE_ROUNDS"); do
        if ssh_vm "grep -q '^DONE rc=' ~/wyrd-flatpak/logs/$name.log 2>/dev/null"; then
            ssh_vm "tail -3 ~/wyrd-flatpak/logs/$name.log"
            ssh_vm "grep -q '^DONE rc=0\$' ~/wyrd-flatpak/logs/$name.log"
            return $?
        fi
        sleep 30
    done
    echo "phase $name: no DONE marker after $PHASE_ROUNDS rounds" >&2
    return 1
}

set +e
{
    # Deploy: manifest plus desktop files from the repo, binaries from
    # the staging dir, into src/ with staging/ beside the manifest —
    # the exact layout the manifest's `type: dir` source expects.
    ssh_vm '/bin/rm -rf ~/wyrd-flatpak ~/wyrd-evidence; /bin/mkdir -p ~/wyrd-flatpak/src ~/wyrd-evidence'
    scp_to "$LINUX_LIB/../../packaging/linux/md.enesis.wyrd.yaml" "wyrd-flatpak/src/md.enesis.wyrd.yaml"
    scp_to "$STAGING" "wyrd-flatpak/src/staging"
    check "staging_deployed" ssh_vm "for f in wyrd-desktop wyrd md.enesis.wyrd.desktop md.enesis.wyrd.metainfo.xml md.enesis.wyrd.png; do test -f ~/wyrd-flatpak/src/staging/\$f || exit 1; done"

    # Toolchain on the clone (the golden stays flatpak-free).
    # A dead launch fails the phase here instead of burning the
    # full poll budget waiting for a DONE marker that never comes.
    if run_phase tools tools.log \
        "sudo -n pacman -S --needed --noconfirm flatpak flatpak-builder && flatpak --version && flatpak-builder --version"; then
        check "flatpak_toolchain" wait_phase tools
    else
        echo "FAIL phase_launch_tools"
        FAILURES=$((FAILURES+1))
    fi

    # Flathub plus the runtime/SDK the manifest names (GNOME carries
    # the WebKitGTK the link needs): the GB-scale fetch, hence the
    # background phase. `--user` keeps the golden home clean.
    if run_phase sdk sdk.log \
        "MANIFEST=~/wyrd-flatpak/src/md.enesis.wyrd.yaml && RUNTIME=\$(grep -m1 '^runtime:' \$MANIFEST | cut -d\" \" -f2) && SDK=\$(grep -m1 '^sdk:' \$MANIFEST | cut -d\" \" -f2) && VER=\$(grep -m1 '^runtime-version:' \$MANIFEST | sed -e \"s/[^0-9.]//g\") && flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo && flatpak install --user --assumeyes flathub \$RUNTIME//\$VER \$SDK//\$VER && flatpak list --user --runtime"; then
        check "flathub_sdk" wait_phase sdk
    else
        echo "FAIL phase_launch_sdk"
        FAILURES=$((FAILURES+1))
    fi

    # Build and bundle from the deployed manifest.
    if run_phase build build.log \
        "cd ~/wyrd-flatpak/src && flatpak-builder --force-clean --repo=../repo ../build md.enesis.wyrd.yaml && flatpak build-bundle ../repo ~/wyrd-flatpak/Wyrd.flatpak md.enesis.wyrd && ls -la ~/wyrd-flatpak/Wyrd.flatpak"; then
        check "bundle_built" wait_phase build
    else
        echo "FAIL phase_launch_build"
        FAILURES=$((FAILURES+1))
    fi

    # Install and prove the app id resolves. `flatpak info` exits
    # nonzero for a missing app, and the list grep names the id.
    check "bundle_installed" ssh_vm "$GUEST_ENV
flatpak install --user --assumeyes --reinstall ~/wyrd-flatpak/Wyrd.flatpak && flatpak info md.enesis.wyrd >/dev/null && flatpak list --user --app | grep -q 'md.enesis.wyrd'"

    # The CLI sibling inside the sandbox reports the exact expected
    # version: the version-matched pair the shell enforces.
    CLI_BUILD="$(ssh_vm "$GUEST_ENV flatpak run --command=wyrd md.enesis.wyrd __build_info" | grep -a 'update build:' | head -1 || true)"
    printf '%s\n' "$CLI_BUILD" > "$EVID/cli-build-info.txt"
    check "cli_version_matched" grep -qF "update build: $EXPECTED" "$EVID/cli-build-info.txt"

    # Launch the desktop, assert it stays alive, screenshot it.
    check "desktop_launched" ssh_vm "$GUEST_ENV
nohup flatpak run md.enesis.wyrd > ~/wyrd-evidence/app.log 2>&1 </dev/null &
echo \$! > ~/wyrd-evidence/app.pid
sleep 15
/bin/kill -0 \"\$(cat ~/wyrd-evidence/app.pid)\""
    linux_screenshot "wyrd-flatpak-desktop.png"
    check "screenshot_rendered" ssh_vm "test -s ~/wyrd-evidence/wyrd-flatpak-desktop.png"

    echo "TOTAL_FAILURES=$FAILURES"
    exit "$FAILURES"
} 2>&1 | tee "$EVID/leg.log"
STATUS=${PIPESTATUS[0]}
set -e

# Build logs live outside ~/wyrd-evidence, so pull them explicitly.
scp_from "wyrd-flatpak/logs" "$EVID/guest-logs" \
    || echo "warning: could not pull guest build logs" >&2
linux_evidence "install-flatpak" "$STATUS" "$EVID" \
    ",\"failures\":$STATUS"
exit "$STATUS"
