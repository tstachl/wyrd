#!/usr/bin/env bash
# tests/harness/test-supervise.sh — the supervisor wait-status mapping
# moved from the Python wrapper into `wyrd supervise`. Static pins hold
# on every runner (the shell suites have no compiler); a behavioral leg
# runs when WYRD_BIN names a built CLI. The leg uses stub children, a
# real wait, no supervisor and no drive.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
IMPL="$ROOT/crates/wyrd-cli/src/commands/supervise.rs"
ARGS="$ROOT/crates/wyrd-cli/src/args.rs"

PASS=0
pass() { PASS=$((PASS + 1)); echo "  PASS: $1"; }
die() { echo "  FAIL: $1" >&2; exit 1; }
match() { grep -F >/dev/null -- "$1" <<<"$2"; }

IMPL_CODE="$(cat "$IMPL")"
ARGS_CODE="$(cat "$ARGS")"

# The command shape is pinned in clap: both flag spellings, the
# trailing `-- COMMAND`, and the bounded restart selector.
for marker in 'Supervise {' 'restart_status' 'posture_path' 'readiness_timeout' 'command: Vec<String>' 'last = true'; do
    match "$marker" "$ARGS_CODE" \
        || die "args: supervise shape marker '$marker' missing"
done
# The wait-status mapping is the load-bearing clause: the terminal
# lock code stays, signals and every other exit map to the supplied
# restart status, and readiness uses the daemon's freshness bound.
for marker in 'mapped_status' 'EXIT_DRIVE_LOCKED' 'status.code()' 'Some(_) | None' 'POSTURE_FRESHNESS' 'try_wait'; do
    match "$marker" "$IMPL_CODE" \
        || die "supervise: mapping marker '$marker' missing"
done
# Notice wording stays byte-identical to the retired wrapper.
for marker in 'wyrd-supervise: ready (posture fresh at' 'supervising without a readiness line'; do
    match "$marker" "$IMPL_CODE" \
        || die "supervise: readiness notice '$marker' missing"
done
[[ ! -e "$ROOT/nix/drive/supervise.py" ]] \
    || die "the superseded Python wrapper is still in the repo"
pass "the CLI owns the wait-status mapping and no Python wrapper ships"

if [ -z "${WYRD_BIN:-}" ]; then
    echo "SKIP: set WYRD_BIN to a built wyrd for the process-level leg"
    echo "supervise: $PASS checks passed"
    exit 0
fi
[ -x "$WYRD_BIN" ] || die "WYRD_BIN is not executable: $WYRD_BIN"

run_sup() {
    # code=$1; run_sup <restart-status> <readiness-timeout> -- <cmd...>
    local status="$1" timeout="$2"
    shift 2
    "$WYRD_BIN" supervise --restart-status "$status" \
        --posture-path "$ROOT/no-such-posture" \
        --readiness-timeout "$timeout" -- "$@"
}

# Both flag spellings map identically: the Nix modules emit
# `--flag=value`, the shell form is `--flag value`.
code=0; run_sup 1 0 sh -c 'exit 78' || code=$?
[ "$code" = "78" ] || die "exit 78 maps to 78 under systemd, got $code"
"$WYRD_BIN" supervise --restart-status=1 --posture-path="$ROOT/no-such-posture" \
    --readiness-timeout=0 -- sh -c 'exit 78' >/dev/null 2>&1 || code=$?
[ "$code" = "78" ] || die "equals-form flags map identically, got $code"
code=0; run_sup 0 0 sh -c 'exit 78' || code=$?
[ "$code" = "78" ] || die "exit 78 maps to 78 under launchd, got $code"
pass "the lock code is terminal under both supervisors"

# Clean and runtime exits map to the restart-worthy status verbatim.
code=0; run_sup 1 0 sh -c 'exit 0' || code=$?
[ "$code" = "1" ] || die "exit 0 maps to 1 for systemd"
code=0; run_sup 0 0 sh -c 'exit 0' || code=$?
[ "$code" = "0" ] || die "exit 0 maps to 0 for launchd"
code=0; run_sup 1 0 sh -c 'exit 3' || code=$?
[ "$code" = "1" ] || die "exit 3 maps to 1 for systemd"
code=0; run_sup 0 0 sh -c 'exit 3' || code=$?
[ "$code" = "0" ] || die "exit 3 maps to 0 for launchd"
pass "clean and runtime exits map to the restart-worthy status"

# A signal death is not an exit: the verb reports it restart-worthy
# instead of letting 128+N masquerade as a code.
code=0; run_sup 1 0 sh -c 'kill -KILL $$' || code=$?
[ "$code" = "1" ] || die "SIGKILL maps to 1 for systemd"
code=0; run_sup 0 0 sh -c 'kill -KILL $$' || code=$?
[ "$code" = "0" ] || die "SIGKILL maps to 0 for launchd"
pass "a signal death maps to the restart-worthy status"

# Readiness is a log line: a fresh sidecar logs ready, a missing one
# warns after the bound, and neither changes the mapped exit.
fresh="$ROOT/.supervise-test-fresh"
touch "$fresh"
out=$(code=0; "$WYRD_BIN" supervise --restart-status 1 --posture-path "$fresh" \
    --readiness-timeout 30 -- sh -c 'exit 0' 2>&1) || code=$?
[ "$code" = "1" ] || die "readiness must not change the mapped exit"
echo "$out" | grep >/dev/null "ready (posture fresh" \
    || die "a fresh sidecar logs ready, got: $out"
rm -f "$fresh"
out=$(code=0; "$WYRD_BIN" supervise --restart-status 1 \
    --posture-path "$ROOT/no-such-posture" --readiness-timeout 1 \
    -- sh -c 'sleep 3' 2>&1) || code=$?
[ "$code" = "1" ] || die "a missing sidecar must not change the mapped exit"
echo "$out" | grep >/dev/null "supervising without a readiness line" \
    || die "a missing sidecar warns after the bound, got: $out"
pass "readiness logs without touching the exit contract"

# A broken invocation fails fast instead of supervising nothing.
"$WYRD_BIN" supervise --restart-status 1 >/dev/null 2>&1 || code=$?
[ "$code" = "2" ] || die "a missing command exits 2"
pass "usage errors exit 2"

echo "supervise: $PASS checks passed"
