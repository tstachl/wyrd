#!/usr/bin/env bats
# shellcheck disable=SC2034
# (GATE_GUEST_BIN and friends are read indirectly by on_o/on_n from
# tests/shell/e2e-helpers.bash through `run`, which shellcheck cannot see
# through; every assignment below is consumed at call time.)
# tests/convergence/gate-phase-02.bats — gate-path phase 2: member-n invite/join split.
#
# Ports the legacy member-n invite/join split: mint member-n
# credential material in-guest, verify both peers carry the baked
# suite and execute the in-image binaries, then pairing-request /
# invite / join / re-invite with the public material ferried
# host-side. Runs as the build user under tests/convergence/gate-entry.sh,
# after phase 1 in the same bats invocation: the owner creds and
# drives this phase consumes live in the owner peer from phase 1's
# shared-core run. Later phases follow this file's shape.

bats_require_minimum_version 1.5.0

load "$BATS_TEST_DIRNAME/../shell/e2e-guard.sh"

setup() {
  for v in STATE_DIR WYRD_BIN WYRD_E2E_TOKEN WYRD_E2E_LOCK GATE_BATS_LIB GATE_GUEST_BIN GATE_PARTITION_BIN CORE_ONLY GUEST_ENV RELAY_URL; do
    [ -n "${!v+x}" ] || { echo "gate-phase-02: $v is not set (run through tests/convergence/gate-entry.sh)" >&2; return 1; }
  done
  RUN="$STATE_DIR/run"
  [ "$GUEST_ENV" = "/var/lib/wyrd-e2e/e2e-env.sh" ] || { echo "gate-phase-02: GUEST_ENV=$GUEST_ENV is not the guest env file" >&2; return 1; }
  load "$GATE_BATS_LIB/guest"
  load "$GATE_BATS_LIB/partition"
  source "$BATS_TEST_DIRNAME/../shell/e2e-helpers.bash"
  e2e_require_wrapped "$RUN/e2e-env.sh" "./tests/convergence/gate-entry.sh (gate task)" --check-owner-pid
}

@test "member-n invite/join split completes" {
  # Created here, not at the top: phase 1's guest pre-clean empties
  # the state roots, so anything made earlier would be wiped before
  # the first redirect that needs it.
  mkdir -p "$RUN/logs"
  # Guest paths (the creds and drives live in the guests; the hosts
  # only ferries the public pairing/invitation material between them).
  GMC="$GUEST_RUN/creds/member-n"
  GMD="$GUEST_RUN/drives/member-n"
  GOC="$GUEST_RUN/creds/owner"
  GOD="$GUEST_RUN/drives/owner"
  mint_guest_creds peer-n "$GMC" "$GMD"
  # Guests must carry the baked suite, the pushed env, and working
  # in-image binaries before anything else.
  run on_n "test -f $GUEST_TESTS/alpha-common.sh && test -f $GUEST_ENV"
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  run on_n "source $GUEST_ENV; test -x \"\$WYRD_BIN\""
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  run on_o "source $GUEST_ENV; test -x \"\$WYRD_BIN\""
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  # Post-mortem parity with the legacy phase: persist each wyrd
  # invocation's captured output to $RUN/logs before asserting, so a
  # failure leaves the same log files behind (bats merges stderr into
  # $output, so there is one .out per step, no .stderr split).
  run guest_wyrd peer-n device --identity-file "$GMC/identity" --passphrase-file "$GMC/passphrase" \
    "$GMD" pairing-request "$GUEST_RUN/pairing-n.txt"
  printf '%s\n' "$output" >"$RUN/logs/pairing-n.out"
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  guest_pull peer-n "$GUEST_RUN/pairing-n.txt" "$RUN/pairing-n.txt" \
    || { echo "pairing pull failed"; false; }
  DEV="$(grep '^device ' "$RUN/pairing-n.txt" | cut -d' ' -f2)"
  KEY="$(grep '^encryption-key ' "$RUN/pairing-n.txt" | cut -d' ' -f2)"
  [[ "${#DEV}" == 64 && "${#KEY}" == 64 ]] || { echo "member-n pairing material malformed"; false; }
  run guest_wyrd peer-o member --identity-file "$GOC/identity" \
    --passphrase-file "$GOC/passphrase" "$GOD" \
    invite "$DEV" "$KEY" "$GUEST_RUN/invitation-n"
  printf '%s\n' "$output" >"$RUN/logs/invite-n.out"
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  guest_pull peer-o "$GUEST_RUN/invitation-n" "$RUN/invitation-n" \
    || { echo "invitation pull failed"; false; }
  guest_push_e2e peer-n "$RUN/invitation-n" "$GUEST_RUN/invitation-n" \
    || { echo "invitation push failed"; false; }
  run guest_wyrd peer-n device --identity-file "$GMC/identity" --passphrase-file "$GMC/passphrase" \
    "$GMD" join "$GUEST_RUN/invitation-n"
  printf '%s\n' "$output" >"$RUN/logs/join-n.out"
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  # Guided-flow surface: the join confirmation states the history
  # boundary on the real two-device flow — pre-admission content
  # may not be reachable, and catch-up arrives on sync, not here.
  grep -q "may not be reachable" "$RUN/logs/join-n.out" \
    || { echo "join confirmation states no history boundary"; false; }
  grep -q "next mounted sync" "$RUN/logs/join-n.out" \
    || { echo "join confirmation names no catch-up cadence"; false; }
  grep -q "recovers with reissue" "$RUN/logs/join-n.out" \
    || { echo "join confirmation points recovery nowhere"; false; }
  # Rerun-resume cover (bound-admission-closure child 2): re-inviting
  # an admitted device resumes its catch-up instead of failing — same
  # device and key, fresh destination (the destination policy refuses
  # existing files, so reusing invitation-n would fail at the claim,
  # before the resume logic under test).
  run guest_wyrd peer-o member --identity-file "$GOC/identity" \
    --passphrase-file "$GOC/passphrase" "$GOD" \
    invite "$DEV" "$KEY" "$GUEST_RUN/invitation-n-rerun"
  printf '%s\n' "$output" >"$RUN/logs/invite-n-rerun.out"
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  guest_pull peer-o "$GUEST_RUN/invitation-n-rerun" "$RUN/invitation-n-rerun" \
    || { echo "re-invitation pull failed"; false; }
  [ -s "$RUN/invitation-n-rerun" ] || { echo "re-invitation file missing after rerun"; false; }
}

@test "join-then-write under partition diverges on both sides" {
  # The Tart two-device rehearsal proved the join path live but left
  # the divergence half open: after B joined and wrote, A peered (1
  # other device) yet reported a single eligible head. Join commits
  # genesis only (the guided confirmation states the history
  # boundary), so an immediate newcomer write is concurrent with the
  # owner's head by construction — after sync both sides must
  # report two eligible heads. The partition (host-driven, same
  # discipline as phase 6) removes the only race: no pass can
  # interleave a fetch between the join and the newcomer's write.
  # Fresh pair: the member-n pair above converges in phase 3, and a
  # conflicted pair would prove nothing about the commit path.
  mkdir -p "$RUN/logs"
  JOC="$GUEST_RUN/creds/joinwrite-o"
  JOD="$GUEST_RUN/drives/joinwrite-o"
  JNC="$GUEST_RUN/creds/joinwrite-n"
  JND="$GUEST_RUN/drives/joinwrite-n"
  mint_guest_creds peer-o "$JOC" "$JOD"
  mint_guest_creds peer-n "$JNC" "$JND"
  run guest_wyrd peer-o drive "$JOD" --identity-file "$JOC/identity" --passphrase-file "$JOC/passphrase" \
    init
  printf '%s\n' "$output" >"$RUN/logs/init-joinwrite.out"
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  run guest_wyrd peer-n device --identity-file "$JNC/identity" --passphrase-file "$JNC/passphrase" \
    "$JND" pairing-request "$GUEST_RUN/pairing-jw.txt"
  printf '%s\n' "$output" >"$RUN/logs/pairing-jw.out"
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  guest_pull peer-n "$GUEST_RUN/pairing-jw.txt" "$RUN/pairing-jw.txt" \
    || { echo "joinwrite pairing pull failed"; false; }
  JDEV="$(grep '^device ' "$RUN/pairing-jw.txt" | cut -d' ' -f2)"
  JKEY="$(grep '^encryption-key ' "$RUN/pairing-jw.txt" | cut -d' ' -f2)"
  [[ "${#JDEV}" == 64 && "${#JKEY}" == 64 ]] || { echo "joinwrite pairing material malformed"; false; }
  run guest_wyrd peer-o member --identity-file "$JOC/identity" \
    --passphrase-file "$JOC/passphrase" "$JOD" \
    invite "$JDEV" "$JKEY" "$GUEST_RUN/invitation-jw"
  printf '%s\n' "$output" >"$RUN/logs/invite-jw.out"
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  guest_pull peer-o "$GUEST_RUN/invitation-jw" "$RUN/invitation-jw" \
    || { echo "joinwrite invitation pull failed"; false; }
  guest_push_e2e peer-n "$RUN/invitation-jw" "$GUEST_RUN/invitation-jw" \
    || { echo "joinwrite invitation push failed"; false; }
  run guest_wyrd peer-n device --identity-file "$JNC/identity" --passphrase-file "$JNC/passphrase" \
    "$JND" join "$GUEST_RUN/invitation-jw"
  printf '%s\n' "$output" >"$RUN/logs/join-jw.out"
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  # Legs run backgrounded with output to log files (not `run`):
  # their output is voluminous and the failure names the log, as in
  # phase 6.
  on_n "E2E_ENV_FILE=$GUEST_ENV bash $GUEST_TESTS/alpha-microvm-legs.sh joinwrite-member $JND $JNC $RELAY_URL" \
    >"$RUN/logs/leg-joinwrite-member.out" 2>&1 &
  LEG_N=$!
  on_o "E2E_ENV_FILE=$GUEST_ENV bash $GUEST_TESTS/alpha-microvm-legs.sh joinwrite-owner $JOD $JOC $RELAY_URL" \
    >"$RUN/logs/leg-joinwrite-owner.out" 2>&1 &
  LEG_O=$!
  wait_guest_file peer-o 300 "$GUEST_RUN/signals/jw-serve-o-ready" \
    "join-write owner never served (see logs/leg-joinwrite-owner.out)" "$LEG_O" \
    || return 1
  wait_guest_file peer-n 300 "$GUEST_RUN/signals/jw-serve-n-ready" \
    "join-write member never served (see logs/leg-joinwrite-member.out)" "$LEG_N" \
    || return 1
  # Best-effort heal, called explicitly on every failure path below:
  # never an EXIT trap — a test-installed EXIT trap replaces bats'
  # own result reporting and a failure inside the trap window then
  # vanishes with no verdict (the suite keeps going and the plan
  # undercounts). heal_relay itself never fails the test.
  heal_jw() {
    gate_partition relay up 2>/dev/null || true
  }
  host_partition relay down || { heal_jw; echo "  FAIL: host could not partition relay" >&2; return 1; }
  guest_exec peer-o touch "$GUEST_RUN/signals/jw-partitioned"
  guest_exec peer-n touch "$GUEST_RUN/signals/jw-partitioned"
  wait_guest_file peer-o 180 "$GUEST_RUN/signals/jw-o-written" \
    "owner never wrote under partition (see logs/leg-joinwrite-owner.out)" "$LEG_O" \
    || { heal_jw; return 1; }
  wait_guest_file peer-n 180 "$GUEST_RUN/signals/jw-n-written" \
    "member never wrote under partition (see logs/leg-joinwrite-member.out)" "$LEG_N" \
    || { heal_jw; return 1; }
  host_partition relay up || { heal_jw; echo "  FAIL: host could not heal relay" >&2; return 1; }
  guest_exec peer-o touch "$GUEST_RUN/signals/jw-healed"
  guest_exec peer-n touch "$GUEST_RUN/signals/jw-healed"
  wait_guest_file peer-o 300 "$GUEST_RUN/signals/jw-o-done" \
    "owner leg never stopped after heal (see logs/leg-joinwrite-owner.out)" "$LEG_O" \
    || return 1
  wait_guest_file peer-n 300 "$GUEST_RUN/signals/jw-n-done" \
    "member leg never stopped after heal (see logs/leg-joinwrite-member.out)" "$LEG_N" \
    || return 1
  # Forensic reads run before the leg verdicts: done fired only
  # after each serve stopped, so the lock is free and the readers
  # author nothing. A red leg still leaves diverged reports, head
  # counts, and store exports here instead of a bare timeout.
  run guest_wyrd peer-o snapshot --identity-file "$JOC/identity" --passphrase-file "$JOC/passphrase" \
    "$JOD" diverged
  printf '%s\n' "$output" >"$RUN/logs/diverged-jw-o.out"
  run guest_wyrd peer-o snapshot --identity-file "$JOC/identity" --passphrase-file "$JOC/passphrase" \
    "$JOD" heads
  printf '%s\n' "$output" >"$RUN/logs/heads-jw-o.out"
  run guest_wyrd peer-n snapshot --identity-file "$JNC/identity" --passphrase-file "$JNC/passphrase" \
    "$JND" diverged
  printf '%s\n' "$output" >"$RUN/logs/diverged-jw-n.out"
  run guest_wyrd peer-n snapshot --identity-file "$JNC/identity" --passphrase-file "$JNC/passphrase" \
    "$JND" heads
  printf '%s\n' "$output" >"$RUN/logs/heads-jw-n.out"
  # Store truth beside the head truth: `snapshot` reports heads,
  # only the offline export proves the bodies arrived — remote-only
  # content reads healthy everywhere else and fails here. Recorded,
  # not asserted: the export exit is left in its .out file, and
  # promotion to a gate waits for green history on this surface.
  run guest_wyrd peer-o export --identity-file "$JOC/identity" --passphrase-file "$JOC/passphrase" \
    "$JOD" "$GUEST_RUN/export-jw-o"
  printf '%s\n' "$output" >"$RUN/logs/export-jw-o.out"
  run on_o "find $GUEST_RUN/export-jw-o -type f | sort"
  printf '%s\n' "$output" >"$RUN/logs/export-jw-o-files.out"
  run guest_wyrd peer-n export --identity-file "$JNC/identity" --passphrase-file "$JNC/passphrase" \
    "$JND" "$GUEST_RUN/export-jw-n"
  printf '%s\n' "$output" >"$RUN/logs/export-jw-n.out"
  run on_n "find $GUEST_RUN/export-jw-n -type f | sort"
  printf '%s\n' "$output" >"$RUN/logs/export-jw-n-files.out"
  # Remote-only want pin: the gauge must track the export outcome
  # exactly — nonzero where the export fails remote-only, zero
  # where it succeeds. A good run (bodies landed in overlap)
  # exports clean and reads zero; a stranded run exports
  # remote-only and must read loud instead of quiet. Asserting the
  # bare count either way would fail the opposite outcome, so each
  # side's expectation follows its own export. Zero-on-complete is
  # additionally pinned in-unit
  # (`remote_only_heads_quiet_when_bodies_local`); this gate pins
  # the tracking on the real two-host shape.
  run guest_wyrd peer-o sync --identity-file "$JOC/identity" --passphrase-file "$JOC/passphrase" \
    "$JOD" status
  printf '%s\n' "$output" >"$RUN/logs/status-jw-o.out"
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  if grep -q "remote-only" "$RUN/logs/export-jw-o.out"; then
    grep -q "^remote-only heads: [1-9]" "$RUN/logs/status-jw-o.out" \
      || { echo "owner status hides its remote-only head"; false; }
  else
    grep -q "^remote-only heads: 0$" "$RUN/logs/status-jw-o.out" \
      || { echo "owner status invents a remote-only head"; false; }
  fi
  run guest_wyrd peer-n sync --identity-file "$JNC/identity" --passphrase-file "$JNC/passphrase" \
    "$JND" status
  printf '%s\n' "$output" >"$RUN/logs/status-jw-n.out"
  [ "$status" -eq 0 ] || { echo "$output"; false; }
  if grep -q "remote-only" "$RUN/logs/export-jw-n.out"; then
    grep -q "^remote-only heads: [1-9]" "$RUN/logs/status-jw-n.out" \
      || { echo "member status hides its remote-only head"; false; }
  else
    grep -q "^remote-only heads: 0$" "$RUN/logs/status-jw-n.out" \
      || { echo "member status invents a remote-only head"; false; }
  fi
  # Serve-log forensics: the legs' per-pass intake/fetch timing is
  # the only record of when announcements landed versus when
  # fetches ran. Pulled best-effort before the leg verdicts below
  # (a leg that died before serving leaves nothing), so a red leg
  # still leaves timing evidence instead of forcing attribution by
  # elimination. A missing pull warns but never fails: absence is
  # itself a diagnostic, and the verdict lines below own the gate.
  guest_pull peer-o "$GUEST_RUN/logs/joinwrite-serve-o.out" "$RUN/logs/joinwrite-serve-o.out" \
    || echo "WARN: no owner serve log retained (see logs/leg-joinwrite-owner.out)"
  guest_pull peer-o "$GUEST_RUN/logs/joinwrite-serve-o.err" "$RUN/logs/joinwrite-serve-o.err" \
    || echo "WARN: no owner serve diagnostics retained (see logs/leg-joinwrite-owner.out)"
  guest_pull peer-n "$GUEST_RUN/logs/joinwrite-serve-n.out" "$RUN/logs/joinwrite-serve-n.out" \
    || echo "WARN: no member serve log retained (see logs/leg-joinwrite-member.out)"
  guest_pull peer-n "$GUEST_RUN/logs/joinwrite-serve-n.err" "$RUN/logs/joinwrite-serve-n.err" \
    || echo "WARN: no member serve diagnostics retained (see logs/leg-joinwrite-member.out)"
  wait "$LEG_N" || { echo "join-write member leg failed (see logs/leg-joinwrite-member.out)"; return 1; }
  wait "$LEG_O" || { echo "join-write owner leg failed (see logs/leg-joinwrite-owner.out)"; return 1; }
  grep -q "divergence: diverged (2 eligible heads)" "$RUN/logs/diverged-jw-o.out" \
    || { echo "owner shows no two-head divergence after join-write sync"; false; }
  grep -q "divergence: diverged (2 eligible heads)" "$RUN/logs/diverged-jw-n.out" \
    || { echo "member shows no two-head divergence after join-write sync"; false; }
}
