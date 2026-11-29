#!/usr/bin/env bash
# tests/harness/test-diagnostics-wording.sh — pin the one process-wide
# filter semantics across the contracts, design note, Rust comments,
# desktop copy and its test pins. Pure bash: no host, no nix, no
# node_modules, so a clean checkout can verify the wording that
# `bun test` checks when frontend dependencies are installed.
#
# Run anywhere: `bash tests/harness/test-diagnostics-wording.sh`.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

PASS=0
pass() { PASS=$((PASS + 1)); echo "  PASS: $1"; }
die() { echo "  FAIL: $1" >&2; exit 1; }
need() { grep -F >/dev/null "$1" "$2" || die "$3"; }
nomatch() { ! grep -F >/dev/null "$1" "$2" || die "$3"; }

OWNER="$ROOT/docs/contracts/owner-interface.md"
TRUST="$ROOT/docs/contracts/trust.md"
SETTINGS="$ROOT/docs/design/settings-ownership.md"
DAEMON="$ROOT/crates/wyrd-daemon/src/diagnostics.rs"
BACKEND="$ROOT/crates/wyrd-desktop/src/backend.rs"
CLI="$ROOT/crates/wyrd-cli/src/logging.rs"
CARD="$ROOT/apps/desktop/src/lib/views/DiagnosticsCard.svelte"
COPY_TEST="$ROOT/apps/desktop/src/lib/views/diagnostics-copy.test.ts"

# 1. The normative contract names the real process-wide semantics.
need 'much the owner records locally from the moment its log filter reloads' "$OWNER" \
    "owner-interface: activation timing missing"
need 'A Rust worker uses one process-wide filter, so a live change reaches' "$OWNER" \
    "owner-interface: process-wide scope missing"
need 'including events from work that' "$OWNER" \
    "owner-interface: in-flight consequence missing"
need 'Disabling takes effect for events emitted' "$OWNER" \
    "owner-interface: disabling timing missing"
need 'reloads its process-wide' "$OWNER" \
    "owner-interface: set path does not reload the process-wide filter"
need 'worker uses one process-wide log filter' "$TRUST" \
    "T20: process-wide scope missing"
need 'governs every event emitted after the reload' "$TRUST" \
    "T20: in-flight consequence missing"
need 'keeps the level it started under' "$TRUST" \
    "T20: extension callback snapshot missing"
need 'effect for events emitted after the change' "$TRUST" \
    "T20: disabling timing missing"
pass "the contracts state one process-wide filter and the extension snapshot"

# 2. Design note and code comments carry the same wording.
need 'process-wide: the live change governs events emitted after the reload' "$SETTINGS" \
    "settings-ownership: section 5 still has the retired rule"
need 'The Rust log filter is process-wide' "$SETTINGS" \
    "settings-ownership: section 9 activation row missing"
need 'The filter it notifies is process-wide' "$DAEMON" \
    "daemon: module comment drifted"
need 'when a sink is installed, an' "$DAEMON" \
    "daemon: level() precondition overstates the sink requirement"
need 'process-wide log filter' "$BACKEND" \
    "desktop backend: process-wide filter not named"
pass "design note and code comments match the contract"

# 3. The deterministic concurrency test and desktop copy pin the same
#    semantics; the static copy pins are readable without node_modules.
need 'fn a_live_change_reaches_work_that_started_earlier' "$CLI" \
    "cli: concurrency test missing"
need 'std::sync::mpsc::channel' "$CLI" \
    "cli: concurrency test is not channel-ordered"
need 'in-flight tail marker' "$CLI" \
    "cli: concurrency test does not emit after the reload"
need 'events emitted from now on' "$CARD" \
    "card: saved message still says subsequent operations"
need 'emitted from the moment the level is applied' "$CARD" \
    "card: description still pins work already in flight"
need 'they apply to events' "$COPY_TEST" \
    "copy test: old scope pin not replaced"
need 'emitted from the moment the level is applied, including work that started earlier' "$COPY_TEST" \
    "copy test: description pin does not match the card"
need 'for events emitted from now on' "$COPY_TEST" \
    "copy test: saved-message pin does not match the card"
pass "concurrency test and desktop copy agree with the contract"

# 4. No retired claim survives anywhere in the changed surface.
for file in "$OWNER" "$TRUST" "$SETTINGS" "$DAEMON" "$BACKEND" "$CARD" "$COPY_TEST"; do
    nomatch 'work already in flight' "$file" "retired in-flight claim in $file"
    nomatch 'in-flight work keeping the level it started under' "$file" \
        "retired in-flight claim in $file"
done
pass "no retired in-flight promise remains"

echo "diagnostics-wording: $PASS checks passed"
