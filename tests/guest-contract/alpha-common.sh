#!/usr/bin/env bash
# tests/guest-contract/alpha-common.sh — shared e2e contract helpers, sourced (never
# executed) by tests/guest-contract/contract.sh (single Incus guest) and the
# microVM legs (tests/convergence/alpha-microvm-legs.sh). Every assertion
# helper here is the suite in both harnesses; steps live in the
# harness scripts.
#
# Layout (all guest-local disk; the suite owns its own state tree):
#   $E2E_ROOT/drives/<name>   drive directories under test
#   $E2E_ROOT/creds/<name>    identity/passphrase files (0600)
#   $E2E_ROOT/mnt/<name>      FUSE mountpoints
#   $E2E_ROOT/logs/           per-step stderr captures
#   $PIDDIR/                  mount pid files (default $E2E_ROOT)
#
# Knobs (all optional, with single-guest defaults):
#   E2E_ENV_FILE   env file to source (default /tmp/guest-contract/e2e-env.sh)
#   E2E_ROOT       state root (default /tmp/wyrd-e2e)
#   PIDDIR         mount pid files; microVM legs point this at a
#                  per-guest directory so concurrent guests sharing
#                  one E2E_ROOT can never SIGKILL each other's mounts
#   CHECKOUT       repo checkout carrying tests/ (default /mnt/wyrd)
#   RELAY_HOST     relay address peers dial (default 127.0.0.1)
#   RELAY_BIND     address the managed relay binds (default 127.0.0.1)
#   RELAY_MANAGED  1: the suite starts/stops a local relay (single-guest path);
#                  0: an external relay is used, start/stop are no-ops
#   HOST_LOGS      when set, collect_logs copies LOGDIR there on exit;
#                  when empty, logs stay in LOGDIR for the host to pull
#   WYRD_PEER_O_IP/WYRD_PEER_N_IP
#                  peer addresses on the test bridge (gate path only;
#                  empty on the single-guest path, where every leg shares one guest)
#   RENDEZVOUS_PORT
#                  loopback+bridge port serving the rendezvous dir
#                  (default 18770; gate path only)
set -euo pipefail

# shellcheck source=/dev/null
source "${E2E_ENV_FILE:-/tmp/guest-contract/e2e-env.sh}"

E2E_ROOT="${E2E_ROOT:-/tmp/wyrd-e2e}"
PIDDIR="${PIDDIR:-$E2E_ROOT}"
DRIVES="$E2E_ROOT/drives"
CREDS="$E2E_ROOT/creds"
MNTS="$E2E_ROOT/mnt"
LOGDIR="$E2E_ROOT/logs"
CHECKOUT="${CHECKOUT:-/mnt/wyrd}"
RELAY_HOST="${RELAY_HOST:-127.0.0.1}"
RELAY_BIND="${RELAY_BIND:-127.0.0.1}"
RELAY_MANAGED="${RELAY_MANAGED:-1}"
HOST_LOGS="${HOST_LOGS:-}"
RENDEZVOUS_PORT="${RENDEZVOUS_PORT:-18770}"
# The other peer's bridge address, derived from this guest's
# hostname: owner waits on the member, member on the owner. Empty
# everywhere but the two gate peers (the single guest runs every leg in one
# guest; the relay never runs legs), where peer_wait degrades to a
# local poll.
PEER_IP=""
case "$(hostname -s 2>/dev/null || echo unknown)" in
  wyrd-peer-o) PEER_IP="${WYRD_PEER_N_IP:-}" ;;
  wyrd-peer-n) PEER_IP="${WYRD_PEER_O_IP:-}" ;;
esac

# Guest-to-guest rendezvous over the test bridge. With no shared
# filesystem, concurrent legs on different guests cannot poll each
# other's files — instead every guest serves its signals dir over
# HTTP from boot (the wyrd-rendezvous system service, stdlib only),
# signals publish a file there, and waits fetch the peer's copy and
# materialize it locally. Run-scoped by construction: a signal a leg
# writes stays fetchable after that leg exits, because no leg starts
# or stops the server. Only cross-guest signals use this: same-guest
# coordination keeps plain local files, host-observed signals are
# polled by the host via wait_guest_file in e2e-helpers.bash, and
# host-to-guest signals are plain touches through the agent.
# Independent of the relay under test by design: rendezvous must not
# depend on the system under test. Serves signals only, never the
# state root (creds and drives stay off the bridge).
RENDEZVOUS_DIR="${RENDEZVOUS_DIR:-$E2E_ROOT/signals}"

# peer_signal <name>: publish a cross-guest signal.
peer_signal() { # <name>
  mkdir -p "$RENDEZVOUS_DIR"
  touch "$RENDEZVOUS_DIR/$1"
}

# peer_wait <seconds> <name>: wait for a cross-guest signal — a
# local file (already signalled, or signalled by a same-guest writer
# as on the single guest) or the peer's copy fetched over HTTP and materialized
# at the same path. Polls at 1 Hz: the budgets are minutes, and each
# attempt spawns an interpreter.
peer_wait() { # <seconds> <name>
  local n="$1" name="$2" i
  mkdir -p "$RENDEZVOUS_DIR"
  for ((i = 0; i < n; i++)); do
    [[ -f "$RENDEZVOUS_DIR/$name" ]] && return 0
    if [[ -n "$PEER_IP" ]]; then
      if timeout 10 python3 -c 'import sys,urllib.request; sys.stdout.buffer.write(urllib.request.urlopen(sys.argv[1], timeout=5).read())' \
        "http://$PEER_IP:$RENDEZVOUS_PORT/$name" > "$RENDEZVOUS_DIR/.$name.tmp" 2>/dev/null; then
        mv "$RENDEZVOUS_DIR/.$name.tmp" "$RENDEZVOUS_DIR/$name"
        return 0
      fi
      rm -f "$RENDEZVOUS_DIR/.$name.tmp"
    fi
    sleep 1
  done
  return 1
}

collect_logs() {
  [[ -n "$HOST_LOGS" ]] || return 0
  # Every step here is masked: this runs in EXIT traps under `set
  # -e`, on shares the guest may not be able to write, and a
  # teardown failure must never flip the run's verdict. The copy
  # itself is time-boxed — an unwritable guest filesystem must not turn the
  # bounded exit this trap exists for into a new hang. Report the
  # real outcome: a timeout (124) means slow, any other status
  # means failed, and the copy's own stderr carries the reason.
  mkdir -p "$HOST_LOGS" 2>/dev/null || true
  if timeout 60 cp -r "$LOGDIR/." "$HOST_LOGS/"; then
    echo "logs collected under $HOST_LOGS"
  else
    local rc=$?
    if [[ $rc -eq 124 ]]; then
      echo "log copy exceeded 60s, logs stay in $LOGDIR" >&2
    else
      echo "log copy failed (exit $rc), logs stay in $LOGDIR" >&2
    fi
  fi
}

# A failed step must never strand a mount or a vault: unmount
# everything and kill leftover mount and vault processes, so the
# next run starts clean. The unmount is
# attempted unconditionally — gating on `mountpoint -q` or `-e` can skip a
# live mount whose FUSE fs misbehaves under stat. Caller contract: stop
# the relay BEFORE this runs — the bare `wait` below reaps every
# background job of the shell, and a still-live relay blocks it forever
# (the step-failure hang). Mounts and vaults are SIGKILLed above, so the wait
# itself is bounded.
cleanup_mounts() {
  local m pidf
  for m in "$MNTS"/*; do
    [[ -e "$m" || -L "$m" ]] || continue
    fusermount3 -uz "$m" 2>/dev/null || umount -l "$m" 2>/dev/null || true
  done
  # Mount pidfiles, the headless vault pidfile, and every leg's
  # serve pidfile (pause-serve, retransmit-serve, ...): a leg that
  # dies early with a live `wyrd owner` behind it (any status probe
  # after `vault &` can do it) would otherwise park the bare `wait`
  # below forever — the EXIT trap never finishes, the ssh session
  # never closes, and the host waits on a leg that already reported
  # FAIL. Success paths remove their pidfiles, so this is a no-op
  # there.
  for pidf in "$PIDDIR"/mount-*.pid "$PIDDIR"/headless-serve.pid "$PIDDIR"/*-serve.pid; do
    [[ -f "$pidf" ]] || continue
    kill -KILL "$(cat "$pidf")" 2>/dev/null || true
  done
  # Reap anything we killed so no zombies linger.
  wait 2>/dev/null || true
  # A just-killed mount can need a beat before the kernel releases it.
  sleep 1
  for m in "$MNTS"/*; do
    [[ -e "$m" || -L "$m" ]] || continue
    fusermount3 -uz "$m" 2>/dev/null || true
  done
}
# --- wall-clock accounting ----------------------------------------------
# Elapsed seconds since this helper was sourced, printed on every step
# header, every check, and once more in a closing summary. SECONDS is the bash
# builtin, so none of this forks a `date`; that matters because the numbers
# are meant to land on the PASS lines, which are the run's primary artifact
# and are read one at a time while a run is in flight.
#
# Three deltas, deliberately distinct: +Ns on a step header is the run-relative
# arrival time, +Ns on a PASS is the cost of that one check since the previous
# check, and the step total attributes a slow phase to its own header rather
# than to whatever step happens to follow it.
E2E_T0=$SECONDS
E2E_STEP_T0=$SECONDS
E2E_LAST_PASS=$SECONDS
E2E_STEP_LABEL=""

# Close the open step, if any. Called at the head of step() and once more by
# the summary, so the final step's total is never lost.
step_close() {
  [[ -n "$E2E_STEP_LABEL" ]] || return 0
  printf '  --- step %s total: %ss ---\n' "$E2E_STEP_LABEL" "$(( SECONDS - E2E_STEP_T0 ))"
  E2E_STEP_LABEL=""
}

# e2e_timing_report: close the open step, then print the run total and check
# count. Masked against failure on purpose: it runs from EXIT traps and at the
# tail of main(), and a diagnostic must never flip a run's verdict. Guarded, so
# a harness that calls it from both places reports once and the line stays
# parseable.
E2E_TIMING_REPORTED=""
e2e_timing_report() {
  [[ -z "$E2E_TIMING_REPORTED" ]] || return 0
  E2E_TIMING_REPORTED=1
  step_close || true
  printf 'e2e timing: %ss total, %s checks\n' \
    "$(( SECONDS - E2E_T0 ))" "$PASS_COUNT" || true
}

trap 'e2e_timing_report; cleanup_mounts; collect_logs' EXIT

PASS_COUNT=0
step()  {
  step_close || true
  E2E_STEP_LABEL="$1"; E2E_STEP_T0=$SECONDS
  echo "=== step $1: $2 (+$(( SECONDS - E2E_T0 ))s) ==="
}
pass()  {
  local d=$(( SECONDS - E2E_LAST_PASS ))
  PASS_COUNT=$((PASS_COUNT + 1))
  E2E_LAST_PASS=$SECONDS
  echo "  PASS: $1 (+${d}s)"
}
die()   { echo "  FAIL: $1" >&2; exit 1; }

wyrd() { "$WYRD_BIN" "$@"; }

# with_creds <cred-dir> <subcommand> <args...>: credential flags precede
# positionals on flat subcommands (`wyrd <sub> --identity-file ... <dirs>`).
# `drive` and `owner` nest an action under parent credentials, so their
# flags ride between the drive dir and the action
# (`wyrd drive <dir> --identity-file ... init`).
with_creds() {
  local c="$1" sub="$2"; shift 2
  case "$sub" in
    drive|owner)
      local d="$1"; shift
      "$WYRD_BIN" "$sub" "$d" --identity-file "$c/identity" --passphrase-file "$c/passphrase" "$@"
      ;;
    *)
      "$WYRD_BIN" "$sub" --identity-file "$c/identity" --passphrase-file "$c/passphrase" "$@"
      ;;
  esac
}

# start_bg <out> <err> <pidfile> <cred-dir> <subcommand> <args...>:
# launch a backgrounded wyrd process whose recorded PID is the binary.
# Bash execs a backgrounded simple command, so $! is the process a later
# KILL/TERM reaches. Do not background with_creds: its `case` keeps a
# subshell wrapper that ignores those signals, leaving the real process
# alive (and holding the drive lock) after the test signals the PID.
start_bg() {
  local out="$1" err="$2" pidfile="$3" c="$4" sub="$5"; shift 5
  local -a cmd
  case "$sub" in
    drive|owner)
      local d="$1"; shift
      cmd=("$WYRD_BIN" "$sub" "$d" --identity-file "$c/identity" \
        --passphrase-file "$c/passphrase" "$@")
      ;;
    *)
      cmd=("$WYRD_BIN" "$sub" --identity-file "$c/identity" \
        --passphrase-file "$c/passphrase" "$@")
      ;;
  esac
  mkdir -p "$PIDDIR"
  "${cmd[@]}" >"$out" 2>"$err" &
  local pid=$!
  echo "$pid" > "$pidfile"
  if command -v ps >/dev/null 2>&1; then
    # Poll: exec is not instantaneous, so a single immediate `ps`
    # can still see the forked `bash` on a loaded host.
    local comm="" i
    for ((i = 0; i < 25; i++)); do
      comm="$(ps -o comm= -p "$pid" 2>/dev/null || true)"
      [[ "$comm" == "wyrd" ]] && break
      sleep 0.2
    done
    [[ "$comm" == "wyrd" ]] \
      || die "background $sub pid $pid is '$comm', want wyrd (must exec the binary)"
  fi
}

# expect_exit <code> <log-name> <cmd...>: run, capture stderr to the log,
# assert the exit code. stdout passes through for command substitution.
expect_exit() {
  local want="$1" name="$2"; shift 2
  local err="$LOGDIR/$name.stderr"
  local out
  set +e
  out="$("$@" 2>"$err")"
  local got=$?
  set -e
  [[ $got -eq "$want" ]] || die "$name: exit $got, want $want (stderr: $(cat "$err"))"
  printf '%s' "$out"
}

# expect_fail2 <log-name> <cmd...>: exit 2 with `error: ...` on stderr.
# A usage error is a bug in the suite, not a closed failure: reject it so a
# misspelled invocation can never pass as a negative case.
expect_fail2() {
  local name="$1"; shift
  expect_exit 2 "$name" "$@" >/dev/null
  grep -qE "Usage:|unexpected argument" "$LOGDIR/$name.stderr" \
    && die "$name: usage error, not a closed failure"
  head -c 7 "$LOGDIR/$name.stderr" | grep -q "^error: " \
    || die "$name: stderr does not start with 'error: '"
  pass "$name fails closed (exit 2, error: ...)"
}

# expect_fail_locked <log-name> <cmd...>: exit 78 with `error: ...`
# on stderr. Store-lock contention is OD-34-C (EXIT_DRIVE_LOCKED, see
# docs/design/cli.md): the supervisor treats exactly 78 as terminal,
# so the suite pins that code rather than the generic exit 2.
expect_fail_locked() {
  local name="$1"; shift
  expect_exit 78 "$name" "$@" >/dev/null
  head -c 7 "$LOGDIR/$name.stderr" | grep -q "^error: " \
    || die "$name: stderr does not start with 'error: '"
  pass "$name fails closed (exit 78, error: ...)"
}

# expect_usage2 <log-name> <cmd...>: exit 2 with a usage error
# (the complement of expect_fail2: here a bad invocation IS the case).
expect_usage2() {
  local name="$1"; shift
  expect_exit 2 "$name" "$@" >/dev/null
  grep -qE "Usage:|unexpected argument" "$LOGDIR/$name.stderr" \
    || die "$name: expected a usage error"
  pass "$name refused as a usage error (exit 2)"
}

# Credential factories. Secrets stay in files plus shell vars for the
# leak check; they never reach logs (asserted per step).
gen_identity() { # <out>: 32 random bytes as 64 hex chars, mode 600
  python3 -c 'import secrets; print(secrets.token_hex(32))' > "$1"
  chmod 600 "$1"
}
gen_passphrase() { # <out>: random passphrase with trailing newline, 600
  python3 -c 'import secrets; print("e2e-" + secrets.token_hex(16))' > "$1"
  chmod 600 "$1"
}

# check_no_leaks <log-file> <secret...>: fail if any secret bytes appear.
check_no_leaks() {
  local log="$1"; shift
  # Fail closed on an unreadable log, mirroring check_no_content_ids: a
  # missing file makes grep exit 2, which the && below does not catch, so
  # without this an absent log would report clean.
  [[ -r "$log" ]] || die "check_no_leaks: $log unreadable"
  # Fail closed on an empty secret set: the loop this replaces would have
  # passed vacuously, and a privacy assertion that fails open is the wrong
  # default. Every caller passes at least identity and passphrase today.
  [[ $# -gt 0 ]] || die "check_no_leaks: no secrets given for $log"
  # One pass over the log for all secrets, not one grep per secret: the
  # per-secret read is what made the host-side tail of a run O(files x
  # secrets) full-file scans. Per-file attribution in the die line is
  # unchanged; the message never named which secret matched.
  grep -qF -f <(printf '%s\n' "$@") "$log" \
    && die "secret leaked into $log"
  pass "no secrets in $(basename "$log")"
}

# check_no_content_ids <rendered-file>: fail on any 64-hex run — the
# e2e counterpart of the CLI's hex-run detector, guarding the
# identity boundary on operator surfaces. This is NOT a secrets
# check (see check_no_leaks): 64-hex device ids are not secrets,
# and the senders-observed section deliberately names heard peers,
# so those lines are scrubbed first exactly like the unit test
# scrubs them. Never point this at a whole mount debug log: mount
# logs legitimately carry ContentIds on pre-existing warn lines —
# this helper targets rendered command output only.
check_no_content_ids() {
  local log="$1"
  # Fail closed: an unreadable target must never report clean — a
  # privacy assertion that fails open is the wrong default.
  [[ -r "$log" ]] || die "check_no_content_ids: $log unreadable"
  grep -v "^  sender " "$log" | grep -qE "[0-9a-f]{64}" \
    && die "content-id-shaped token in $log"
  pass "no content-id-shaped tokens in $(basename "$log")"
}

# --- mount helpers -------------------------------------------------------
# Mounts run as background jobs in this shell so `wait` reports their real
# exit status. Readiness is polled via mountpoint(1), not via listing: an
# unmounted empty dir lists fine too.
poll_until() { # <seconds> <cmd...>
  local n="$1"; shift
  local i
  for ((i = 0; i < n * 5; i++)); do
    "$@" >/dev/null 2>&1 && return 0
    sleep 0.2
  done
  return 1
}

start_mount() { # <name> <cred-dir> <drive> <mnt> [mount args...]
  local name="$1" c="$2" d="$3" m="$4"; shift 4
  mkdir -p "$m"
  # Debug passthrough for stuck-peer forensics (E2E_RUST_LOG=wyrd_core=debug):
  # empty means the binary's default info level, never an empty filter.
  # Scoped to the mount process only: offline assertions require stderr
  # to start with `error: `, so the restored shell must not leak it.
  local old_rust_log="${RUST_LOG-__unset}"
  [[ -n "${E2E_RUST_LOG:-}" ]] && export RUST_LOG="$E2E_RUST_LOG"
  if [[ -n "${E2E_RUST_LOG:-}" ]]; then
    echo "start_mount $name: scoped RUST_LOG=$RUST_LOG for the mount process" >&2
  fi
  # Pacing passthrough for the live loop's idle deadline: empty means
  # the binary default (5s). Validated here so a typo fails fast at
  # mount time instead of deep in the legs (the binary refuses 0 too).
  if [[ -n "${E2E_INTERVAL:-}" ]]; then
    [[ "$E2E_INTERVAL" =~ ^[1-9][0-9]*$ ]] \
      || die "E2E_INTERVAL must be a positive integer of seconds, got '$E2E_INTERVAL'"
    echo "start_mount $name: live-interval ${E2E_INTERVAL}s" >&2
    set -- --interval "$E2E_INTERVAL" "$@"
  fi
  start_bg "$LOGDIR/mount-$name.out" "$LOGDIR/mount-$name.err" \
    "$PIDDIR/mount-$name.pid" "$c" mount "$d" "$m" "$@"
  if [[ "$old_rust_log" == "__unset" ]]; then unset RUST_LOG; else export RUST_LOG="$old_rust_log"; fi
  poll_until 20 mountpoint -q "$m" \
    || die "$name: mountpoint never came up (see mount-$name.err)"
  pass "$name: mountpoint up"
}

stop_mount() { # <name> <signal> [budget-s = 15]: signal, wait for exit,
  # assert exit 0 + unmounted. The budget is a bound, not a target: a
  # mount holding a large vault persists its serving store on the way
  # out, so step 6's post-bulk stop gets a larger one.
  local name="$1" sig="$2" budget="${3:-15}"
  local pid started elapsed
  started=$(date +%s)
  pid="$(cat "$PIDDIR/mount-$name.pid")"
  kill "-$sig" "$pid"
  local i status="timeout"
  for ((i = 0; i < budget * 5; i++)); do
    if ! kill -0 "$pid" 2>/dev/null; then
      set +e; wait "$pid"; status=$?; set -e
      break
    fi
    sleep 0.2
  done
  elapsed=$(( $(date +%s) - started ))
  if [[ "$status" != "0" ]]; then
    local child comm children=""
    if command -v ps >/dev/null 2>&1; then
      comm="$(ps -o comm= -p "$pid" 2>/dev/null || echo '?')"
      if command -v pgrep >/dev/null 2>&1; then
        for child in $(pgrep -P "$pid" 2>/dev/null); do
          children+=" $child:$(ps -o comm= -p "$child" 2>/dev/null || echo '?')"
        done
      fi
      echo "  INFO: $name pid=$pid comm=$comm children=${children:-none}" >&2
    fi
    die "$name: shutdown exit $status on $sig after ${elapsed}s, want clean 0"
  fi
  mountpoint -q "$MNTS/$name" && die "$name: still mounted after $sig"
  # Remove the pid file on the clean path: a stale pid plus pid
  # reuse lets a later cleanup_mounts SIGKILL an unrelated process.
  rm -f "$PIDDIR/mount-$name.pid"
  pass "$name: clean shutdown on $sig (exit 0, unmounted, ${elapsed}s)"
}

# stop_relay: TERM, poll briefly, then KILL — never a bare `wait` on a
# process that may ignore or delay SIGTERM. With RELAY_MANAGED=0 the
# relay is an external service (the microVM relay) and this is a no-op.
stop_relay() {
  [[ "${RELAY_MANAGED:-1}" == 1 ]] || return 0
  local pid i
  [[ -f "$E2E_ROOT/relay.pid" ]] || { pkill -x nostr-rs-relay 2>/dev/null || true; return 0; }
  pid="$(cat "$E2E_ROOT/relay.pid")"
  kill -TERM "$pid" 2>/dev/null || true
  for ((i = 0; i < 25; i++)); do
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.2
  done
  kill -KILL "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
}

# converged <file> <want>: file exists with exactly the wanted content.
converged() {
  [[ -f "$1" ]] && [[ "$(cat "$1")" == "$2" ]]
}
