#!/usr/bin/env bash
# tests/guest-contract/guest-contract-entry.sh — gate-task entry for the guest-contract leg.
#
# The host built the peer-o image from this revision, provisioned one Incus
# guest, booted it and waited. This entry reads the provision data (never
# derives), holds the provision lock, mints the run token, publishes the run
# env, prepares the guest, runs the full guest contract through the agent and
# pulls the logs back. Same datum discipline as tests/gate/gate-entry.sh;
# a different topology owns a different entry, not a flag.
#
# The guest contract is unchanged: alpha-lima.sh (or host-lima-leg.sh with
# --host-leg), alpha-common.sh, alpha-lima-matrix.py, step-grammar.sh and
# e2e-guard.sh all ride the image at /etc/wyrd-tests. RELAY_MANAGED stays 1:
# the suite starts and stops its own relay in this guest, so the contract
# stays the mirror of the microVM path's external relay.
#
# The gate task runs the exact revision shipped with the request, so the
# The old checkout-path guard has no counterpart here: there is no 9p share to
# go stale. Gate's exact-source rule and approval binding refuse a run from
# a different worktree or an unapproved revision before any guest is touched.
#
# There is no ssh and no shared filesystem; the Incus agent carries control
# and files. Usage: run by the gate task unit (always --fresh), never by hand.
set -euo pipefail

ONLY_STEP=""
HOST_LEG=0
if [[ "${1:-}" == "--fresh" ]]; then
  shift
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --step)
        ONLY_STEP="${2:-}"
        [[ -n "$ONLY_STEP" ]] || { echo "usage: guest-contract-entry.sh --fresh [--step N[,N...]] [--host-leg]" >&2; exit 2; }
        shift 2
        ;;
      --host-leg) HOST_LEG=1; shift ;;
      *) echo "usage: guest-contract-entry.sh --fresh [--step N[,N...]] [--host-leg]" >&2; exit 2 ;;
    esac
  done
else
  echo "usage: guest-contract-entry.sh --fresh [--step N[,N...]] [--host-leg]" >&2
  exit 2
fi
command -v flock >/dev/null || { echo "guest-contract-entry.sh: flock is not on PATH" >&2; exit 1; }
command -v jq >/dev/null || { echo "guest-contract-entry.sh: jq is not on PATH" >&2; exit 1; }
command -v timeout >/dev/null || { echo "guest-contract-entry.sh: timeout is not on PATH" >&2; exit 1; }

PROVISION_DIR="${GATE_TASK_PROVISION_DIR:?guest-contract-entry.sh: GATE_TASK_PROVISION_DIR is not set}"
[ -d "$PROVISION_DIR" ] || { echo "guest-contract-entry.sh: provision dir is missing" >&2; exit 1; }
GUEST_BIN="${GATE_GUEST_BIN:?guest-contract-entry.sh: GATE_GUEST_BIN is not set (host must publish the guest transport)}"
[ -x "$GUEST_BIN" ] || { echo "guest-contract-entry.sh: guest transport is not executable: $GUEST_BIN" >&2; exit 1; }
# Elevation for the host-owned transport: the unit runs as the build user
# while the daemon socket is root-only, so the caller elevates with -n.
entry_sudo_bin() {
  if [ -x /run/wrappers/bin/sudo ]; then printf '%s' /run/wrappers/bin/sudo; else printf '%s' sudo; fi
}
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
REV="$(git -C "$ROOT" rev-parse HEAD 2>/dev/null || echo "staged-tree (rev in task run record)")"
echo "guest-contract-entry.sh: revision under test: $REV"

policy() { # <name>
  local file="$PROVISION_DIR/$1" value=""
  [ -f "$file" ] || { echo "guest-contract-entry.sh: provision datum is missing: $1" >&2; return 1; }
  value="$(cat "$file")"
  [ -n "$value" ] || { echo "guest-contract-entry.sh: provision datum is empty: $1" >&2; return 1; }
  printf '%s' "$value"
}

STATE_DIR="$(policy state-dir)" || exit 1
LOCK_FILE="$(policy lock-file)" || exit 1
RUN="$STATE_DIR/run"
[ -d "$RUN" ] || { echo "guest-contract-entry.sh: run tree is missing at $RUN (host provisions it)" >&2; exit 1; }

# One guest. Its address comes from the validated image manifest the host
# published, never from a derived subnet or a hardcoded role table. The
# agent addresses the guest by the same role; the IP is the run-record proof
# that the peer-o image was provisioned.
MANIFESTS_DIR="$PROVISION_DIR/manifests"
[ -d "$MANIFESTS_DIR" ] || { echo "guest-contract-entry.sh: provision manifests are missing at $MANIFESTS_DIR" >&2; exit 1; }
GUEST_ROLE="peer-o"
GUEST_IP=""
for m in "$MANIFESTS_DIR"/*.json; do
  [ -f "$m" ] || { echo "guest-contract-entry.sh: no image manifests in $MANIFESTS_DIR" >&2; exit 1; }
  role="$(jq -r '.role // empty' "$m" 2>/dev/null || true)"
  ip="$(jq -r '.ip // empty' "$m" 2>/dev/null || true)"
  [[ "$role" =~ ^[a-z0-9][a-z0-9-]{0,31}$ ]] || { echo "guest-contract-entry.sh: manifest role out of bounds in $m" >&2; exit 1; }
  [[ "$ip" =~ ^([0-9]{1,3}\.){3}[0-9]{1,3}/24$ ]] || { echo "guest-contract-entry.sh: manifest ip out of bounds in $m: $ip" >&2; exit 1; }
  ip="${ip%/*}"
  _o1="${ip%%.*}"; _rest="${ip#*.}"; _o2="${_rest%%.*}"; _rest="${_rest#*.}"; _o3="${_rest%%.*}"; _o4="${ip##*.}"
  for _o in "$_o1" "$_o2" "$_o3" "$_o4"; do
    [ "$_o" -le 255 ] || { echo "guest-contract-entry.sh: manifest ip octet out of bounds in $m: $ip" >&2; exit 1; }
  done
  unset _o1 _o2 _o3 _o4 _o _rest
  if [ "$role" = "$GUEST_ROLE" ]; then GUEST_IP="$ip"; fi
done
[ -n "$GUEST_IP" ] || { echo "guest-contract-entry.sh: manifests name no $GUEST_ROLE role" >&2; exit 1; }

# In-image binaries: the peer-o image carries wyrd, nak and the developer
# host (plus nostr-rs-relay for the in-guest relay). Stable NixOS paths, same
# both sides, no handoff resolution.
WYRD_BIN="/run/current-system/sw/bin/wyrd"
NAK_BIN="/run/current-system/sw/bin/nak"
WYRD_HOST_BIN="/run/current-system/sw/bin/wyrd-host"
E2E_ROOT="/var/lib/wyrd-e2e"
GUEST_ENV="$E2E_ROOT/e2e-env.sh"
GUEST_TESTS="/etc/wyrd-tests"

# Hold the provision lock before writing run-scoped state, like the other
# entries. The acquire retries: the launcher holds this same lock until the
# unit starts.
exec 9>"$LOCK_FILE"
acquired=""
for _ in $(seq 1 60); do
  if flock -n 9 2>/dev/null; then acquired=1; break; fi
  sleep 1
done
[[ -n "$acquired" ]] || { echo "guest-contract-entry.sh: another run holds $LOCK_FILE" >&2; exit 2; }
unset _

# Step grammar: alpha steps are 1-7. Reject a bad selection here (before
# touching the guest); the guest reads the same prefix closure from the env
# file and re-validates it.
# shellcheck source=tests/harness/step-grammar.sh
source "$ROOT/tests/harness/step-grammar.sh"
if [[ -n "$ONLY_STEP" ]]; then
  step_max 1 7 "$ONLY_STEP" >/dev/null \
    || { echo "guest-contract-entry.sh: --step: '$ONLY_STEP' is not a step (expected a comma list of 1-7)" >&2; exit 1; }
fi

# Minted after the lock: the token belongs to the run that holds it. The
# guard parses this file; it is never sourced in-guest before the check.
TOKEN="$(head -c16 /dev/urandom | od -An -tx1 | tr -d ' \n')"
{
  echo "# Generated by tests/guest-contract/guest-contract-entry.sh; parsed by the wrapper guard."
  printf 'WYRD_BIN=%q\n' "$WYRD_BIN"
  printf 'NAK_BIN=%q\n' "$NAK_BIN"
  if [[ $HOST_LEG -eq 1 ]]; then printf 'WYRD_HOST_BIN=%q\n' "$WYRD_HOST_BIN"; fi
  printf 'RELAY_HOST=%q\n' "127.0.0.1"
  printf 'RELAY_PORT=%q\n' "18761"
  printf 'RELAY_MANAGED=%q\n' "1"
  printf 'E2E_ROOT=%q\n' "$E2E_ROOT"
  printf 'E2E_ENV_FILE=%q\n' "$GUEST_ENV"
  printf 'CHECKOUT=%q\n' "$GUEST_TESTS"
  printf 'RENDEZVOUS_PORT=%q\n' "18770"
  printf 'WYRD_E2E_TOKEN=%s\n' "$TOKEN"
  printf 'WYRD_E2E_PID=%s\n' "$$"
  # Validated by step_max above: digits and commas only, so no shell
  # quoting is needed (and %q would escape the commas).
  [[ -z "$ONLY_STEP" ]] || printf 'E2E_ONLY_STEP=%s\n' "$ONLY_STEP"
  printf 'E2E_RUST_LOG=%q\n' "${E2E_RUST_LOG:-}"
  printf 'E2E_INTERVAL=%q\n' "${E2E_INTERVAL:-}"
} > "$RUN/e2e-env.sh"
chmod 0644 "$RUN/e2e-env.sh"

# Guest preparation, as root over the agent: fresh state tree, handed to
# the e2e user (the credential-hardening negatives only mean anything as
# non-root), then the env file where the suite reads it. A guest that never
# answers fails here, before the contract runs.
timeout 120 "$(entry_sudo_bin)" -n "$GUEST_BIN" exec "$GUEST_ROLE" -- rm -rf "$E2E_ROOT" \
  || { echo "guest-contract-entry.sh: guest $GUEST_ROLE is unreachable (agent exec failed)" >&2; exit 1; }
timeout 120 "$(entry_sudo_bin)" -n "$GUEST_BIN" exec "$GUEST_ROLE" -- mkdir -p \
  "$E2E_ROOT/drives" "$E2E_ROOT/creds" "$E2E_ROOT/mnt" "$E2E_ROOT/logs" "$E2E_ROOT/signals" \
  || { echo "guest-contract-entry.sh: guest state reset failed" >&2; exit 1; }
timeout 120 "$(entry_sudo_bin)" -n "$GUEST_BIN" exec "$GUEST_ROLE" -- chown -R e2e:users "$E2E_ROOT" \
  || { echo "guest-contract-entry.sh: guest state handover failed" >&2; exit 1; }
timeout 120 "$(entry_sudo_bin)" -n "$GUEST_BIN" push "$GUEST_ROLE" "$GUEST_ENV" <"$RUN/e2e-env.sh" \
  || { echo "guest-contract-entry.sh: env push to $GUEST_ROLE failed" >&2; exit 1; }
timeout 120 "$(entry_sudo_bin)" -n "$GUEST_BIN" exec "$GUEST_ROLE" -- chown e2e:users "$GUEST_ENV" \
  || { echo "guest-contract-entry.sh: env handover to $GUEST_ROLE failed" >&2; exit 1; }

# Run the unchanged guest contract. Token and env path are supplied in the
# caller environment for the wrapper guard; everything else comes from the
# published env file. The suite owns cleanup order (relay, mounts, reap) via
# its own EXIT trap. Timeout bounds a wedged transport, not a passed check.
SUITE="$GUEST_TESTS/alpha-lima.sh"
if [[ $HOST_LEG -eq 1 ]]; then SUITE="$GUEST_TESTS/host-lima-leg.sh"; fi
DURATION="${WYRD_ALPHA_TIMEOUT:-3600}"
echo "guest-contract-entry.sh: running $SUITE on $GUEST_ROLE ($GUEST_IP)"
set +e
# The agent lands as root, but the suite must run as the unprivileged e2e
# user: the credential-hardening negatives (wrong owner, group-readable)
# only mean anything there. Same routing as the gate phases' `as_e2e`.
timeout -k 10 "$DURATION" "$(entry_sudo_bin)" -n "$GUEST_BIN" exec "$GUEST_ROLE" -- \
  runuser -u e2e -g users -G wheel -- /usr/bin/env \
  "PATH=/run/wrappers/bin:/run/current-system/sw/bin:/usr/bin:/bin" \
  E2E_ENV_FILE="$GUEST_ENV" WYRD_E2E_TOKEN="$TOKEN" bash "$SUITE" 2>&1 \
  | tee "$RUN/alpha-suite.log"
STATUS=${PIPESTATUS[0]}
set -e

# Log pull is best effort: a forensic failure never flips the suite verdict.
# The transport moves files only, so the tree rides a plain tar.
LOG_PULL=0
timeout 120 "$(entry_sudo_bin)" -n "$GUEST_BIN" exec "$GUEST_ROLE" -- \
  tar -cf "$E2E_ROOT/logs.tar" -C "$E2E_ROOT" logs || LOG_PULL=1
if [[ $LOG_PULL -eq 0 ]]; then
  mkdir -p "$RUN/logs"
  timeout 120 "$(entry_sudo_bin)" -n "$GUEST_BIN" pull "$GUEST_ROLE" "$E2E_ROOT/logs.tar" >"$RUN/logs.tar" || LOG_PULL=1
fi
if [[ $LOG_PULL -eq 0 ]]; then
  tar -xf "$RUN/logs.tar" -C "$RUN" || LOG_PULL=1
  rm -f "$RUN/logs.tar"
fi
timeout 60 "$(entry_sudo_bin)" -n "$GUEST_BIN" exec "$GUEST_ROLE" -- rm -f "$E2E_ROOT/logs.tar" 2>/dev/null || true
if [[ $LOG_PULL -ne 0 ]]; then
  echo "guest-contract-entry.sh: warning: guest log pull failed (suite status unchanged)" >&2
else
  echo "guest-contract-entry.sh: logs collected under $RUN/logs"
fi

echo "guest-contract-entry.sh: suite status $STATUS"
exit "$STATUS"
