#!/usr/bin/env bash
# tests/harness/test-guest-contract-entry.sh — the single-guest gate entry
# assembles the run environment from host-published inputs and refuses bad
# ones. Pure bash + stubbed host commands (sudo, flock, timeout, sleep,
# tar) and a stub agent: no root, no nix, no guest. jq is real (the entry
# parses the image manifest with it). The stubs record argv and the env
# file, so every assertion pins the driver's contract without a VM.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
ENTRY="$ROOT/tests/guest-contract/guest-contract-entry.sh"

PASS=0
pass() { PASS=$((PASS + 1)); echo "  PASS: $1"; }
die() { echo "  FAIL: $1" >&2; exit 1; }

FIXTURE="$(mktemp -d)"
trap 'rm -rf "$FIXTURE"' EXIT
PROVISION_DIR="$FIXTURE/provision"
STATE_DIR="$FIXTURE/state"
RUN_DIR="$STATE_DIR/run"
STUBBIN="$FIXTURE/stubbin"
TOOLBIN="$FIXTURE/toolbin"
CALLS="$FIXTURE/calls"
mkdir -p "$PROVISION_DIR/manifests" "$RUN_DIR" "$STUBBIN" "$TOOLBIN"

BASH_BIN="$(command -v bash)"
SH_BIN="$(command -v sh)"

for tool in jq seq head dirname cat tr od chmod env grep sort cut mktemp rm mkdir tee; do
  bin="$(command -v "$tool")" || die "incidental tool missing from the test environment: $tool"
  ln -sf "$bin" "$TOOLBIN/$tool"
done

printf '%s' "$STATE_DIR" >"$PROVISION_DIR/state-dir"
printf '%s' "$STATE_DIR/lock" >"$PROVISION_DIR/lock-file"
printf '{"kind":"gate.image/v1","role":"peer-o","vcpu":4,"memMb":4096,"mac":"02:00:00:00:07:11","ip":"10.0.7.11/24","shares":[]}' \
  >"$PROVISION_DIR/manifests/img-peer-o.json"

# Stub agent: records argv, consumes pushed bytes, emits a marker on pull.
cat >"$FIXTURE/guest-bin" <<EOF
#!$SH_BIN
echo "guest \$*" >>"$CALLS"
case "\$1" in
  push) cat >/dev/null ;;
  pull) printf 'stub-logs' ;;
esac
exit 0
EOF
chmod +x "$FIXTURE/guest-bin"

# Stub host commands. timeout strips its bound and execs the wrapped
# command, so the agent and its argv are really exercised.
cat >"$STUBBIN/timeout" <<EOF
#!$SH_BIN
echo "timeout \$*" >>"$CALLS"
case "\$1" in -k) shift 2 ;; esac
shift
exec "\$@"
EOF
cat >"$STUBBIN/sudo" <<EOF
#!$SH_BIN
echo "sudo \$*" >>"$CALLS"
shift
exec "\$@"
EOF
for tool in flock sleep tar; do
  cat >"$STUBBIN/$tool" <<EOF
#!$SH_BIN
echo "$tool \$*" >>"$CALLS"
exit 0
EOF
done
chmod +x "$STUBBIN"/*

run_entry() {
  local args=() envs=() seen_dash=0 a
  for a in "$@"; do
    if [ "$seen_dash" = 0 ] && [ "$a" = "--" ]; then seen_dash=1; continue; fi
    if [ "$seen_dash" = 0 ]; then envs+=("$a"); else args+=("$a"); fi
  done
  env -i PATH="$STUBBIN:$TOOLBIN:/usr/bin:/bin" CALLS="$CALLS" \
    GATE_TASK_PROVISION_DIR="$PROVISION_DIR" \
    GATE_GUEST_BIN="$FIXTURE/guest-bin" \
    "${envs[@]}" \
    "$BASH_BIN" "$ENTRY" "${args[@]}" 2>"$FIXTURE/stderr"
  echo "status=$?"
}

: >"$CALLS"
out="$(run_entry -- --fresh)"
[[ "$out" == *"status=0" ]] || die "happy path exits 0, got: $out ($(cat "$FIXTURE/stderr"))"
pass "happy path exits 0"

grep >/dev/null '^flock -n 9$' "$CALLS" || die "driver holds fd 9 non-blocking"
pass "provision lock held"

ENVFILE="$RUN_DIR/e2e-env.sh"
for key in WYRD_BIN NAK_BIN RELAY_HOST RELAY_PORT RELAY_MANAGED E2E_ROOT E2E_ENV_FILE CHECKOUT RENDEZVOUS_PORT WYRD_E2E_TOKEN WYRD_E2E_PID; do
  grep >/dev/null "^$key=" "$ENVFILE" || die "env file omits $key"
done
grep >/dev/null '^WYRD_BIN=/run/current-system/sw/bin/wyrd$' "$ENVFILE" || die "wyrd resolves to the in-image path"
grep >/dev/null '^RELAY_MANAGED=1$' "$ENVFILE" || die "the suite must manage its own relay"
grep >/dev/null '^E2E_ENV_FILE=/var/lib/wyrd-e2e/e2e-env.sh$' "$ENVFILE" || die "guest env path published"
! grep >/dev/null '^WYRD_HOST_BIN=' "$ENVFILE" || die "host binary published without --host-leg"
pass "run env published with an in-guest relay and no host binary"

grep >/dev/null 'guest exec peer-o -- runuser -u e2e -g users -G wheel -- /usr/bin/env' "$CALLS" \
  || die "suite runs as the unprivileged e2e user"
grep >/dev/null 'bash /etc/wyrd-tests/alpha-lima.sh$' "$CALLS" \
  || die "guest contract script is executed from the baked path"
pass "guest runs the contract as e2e from the baked layout"

token_file="$(grep '^WYRD_E2E_TOKEN=' "$ENVFILE" | cut -d= -f2-)"
token_call="$(grep 'WYRD_E2E_TOKEN=' "$CALLS" | sed -E 's/.*WYRD_E2E_TOKEN=([0-9a-f]+).*/\1/' | tail -1)"
[[ -n "$token_file" && "$token_file" == "$token_call" ]] || die "caller token matches the published token"
pass "per-run token guard satisfied"

grep >/dev/null '^guest pull peer-o /var/lib/wyrd-e2e/logs.tar$' "$CALLS" || die "logs are pulled with the two-argument transport form"
[[ -d "$RUN_DIR/logs" ]] || die "host log directory is created for the pull"
pass "guest logs pulled to the run tree"

: >"$CALLS"
out="$(run_entry -- --fresh --host-leg)"
[[ "$out" == *"status=0" ]] || die "--host-leg exits 0, got: $out"
grep >/dev/null '^WYRD_HOST_BIN=/run/current-system/sw/bin/wyrd-host$' "$ENVFILE" || die "host binary published on --host-leg"
grep >/dev/null 'bash /etc/wyrd-tests/host-lima-leg.sh$' "$CALLS" || die "host leg executed on --host-leg"
pass "--host-leg selects the host leg and publishes its binary"

: >"$CALLS"
out="$(run_entry -- --fresh --step 2,4)"
[[ "$out" == *"status=0" ]] || die "valid --step exits 0, got: $out"
grep >/dev/null '^E2E_ONLY_STEP=2,4$' "$ENVFILE" || die "step prefix published to the guest"
pass "--step prefix closure published"

: >"$CALLS"
out="$(run_entry -- --fresh --step 9)"
[[ "$out" == *"status=1" ]] || die "out-of-range --step refuses, got: $out"
! grep >/dev/null '^guest ' "$CALLS" || die "invalid selection touched the guest before refusing"
pass "invalid --step refuses before touching the guest"

: >"$CALLS"
mv "$PROVISION_DIR/state-dir" "$PROVISION_DIR/state-dir.hidden"
out="$(run_entry -- --fresh)"
[[ "$out" == *"status=1" ]] || die "missing provision datum refuses, got: $out"
mv "$PROVISION_DIR/state-dir.hidden" "$PROVISION_DIR/state-dir"
pass "missing provision datum refuses"

out="$(env -i PATH="$TOOLBIN:/usr/bin:/bin" GATE_TASK_PROVISION_DIR="$PROVISION_DIR" \
  "$BASH_BIN" "$ENTRY" --fresh 2>"$FIXTURE/stderr"; echo "status=$?")"
[[ "$out" == *"status=1" ]] || die "missing guest transport refuses, got: $out"
pass "missing guest transport refuses"

echo "guest-contract-entry: $PASS checks passed"
