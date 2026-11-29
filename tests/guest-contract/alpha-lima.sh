#!/usr/bin/env bash
# tests/guest-contract/alpha-lima.sh — the single-guest end-to-end contract. Runs INSIDE the NixOS guest
# (via tests/guest-contract/guest-contract-entry.sh); every assertion here is the suite. Steps mirror
# the guest-contract issue's steps 1-7; each step function locks its invariants.
#
# Shared helpers live in tests/guest-contract/alpha-common.sh (also sourced by the
# microVM legs); this file holds the steps and main.
set -euo pipefail

# Logs are collected into the guest state root; the entry pulls them out.
# and the checkout rides the 9p share.
HOST_LOGS="/tmp/guest-contract/logs/$(date +%Y%m%d-%H%M%S)"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# Wrapper-only entry, before alpha-common.sh sources the env file
# (sourcing first would install the published token into this shell
# and make the comparison vacuous). tests/guest-contract/guest-contract-entry.sh passes the run
# token on invocation (microVM phases 1-5 arrive via the host
# orchestrator the same way); anything else dies here.
# shellcheck source=/dev/null
if [[ -f "$SCRIPT_DIR/../harness/e2e-guard.sh" ]]; then
  source "$SCRIPT_DIR/../harness/e2e-guard.sh"
elif [[ -f "$SCRIPT_DIR/e2e-guard.sh" ]]; then
  source "$SCRIPT_DIR/e2e-guard.sh"
else
  echo "  FAIL: e2e-guard.sh in neither checkout nor baked layout" >&2; exit 2
fi
e2e_require_wrapped "${E2E_ENV_FILE:-/tmp/guest-contract/e2e-env.sh}" "./tests/guest-contract/guest-contract-entry.sh" \
  || { echo "  FAIL: unwrapped suite invocation refused" >&2; exit 2; }
# shellcheck source=/dev/null
source "$SCRIPT_DIR/alpha-common.sh"
# shellcheck source=/dev/null
if [[ -f "$SCRIPT_DIR/../harness/step-grammar.sh" ]]; then
  source "$SCRIPT_DIR/../harness/step-grammar.sh"
elif [[ -f "$SCRIPT_DIR/step-grammar.sh" ]]; then
  source "$SCRIPT_DIR/step-grammar.sh"
else
  echo "  FAIL: step-grammar.sh in neither checkout nor baked layout" >&2; exit 2
fi

# --- step 1: init lifecycle --------------------------------------------
step1_init() {
  step 1 "init lifecycle"
  local d="$DRIVES/owner" c="$CREDS/owner"
  mkdir -p "$c"
  gen_identity "$c/identity"; gen_passphrase "$c/passphrase"
  local identity passphrase
  identity="$(cat "$c/identity")"; passphrase="$(cat "$c/passphrase")"

  wyrd --version >/dev/null
  wyrd --help >/dev/null
  pass "version/help exit 0"

  expect_exit 0 step1-init with_creds "$c" drive "$d" init >/dev/null
  pass "init creates a drive"
  [[ -f "$d/mount.log" ]] && die "init wrote a mount log"
  pass "init logs nothing to disk"

  # The cheapest reopen probe doubles as the credential-hardening probe:
  # `device id` opens the keystore, which exercises credential hardening.
  expect_fail2 step1-reinit with_creds "$c" drive "$d" init

  local bad="$c/case"; mkdir -p "$bad"
  cp "$c/identity" "$bad/identity"; cp "$c/passphrase" "$bad/passphrase"

  mv "$bad/identity" "$bad/identity-real"
  ln -s "$bad/identity-real" "$bad/identity"
  expect_fail2 step1-identity-symlink \
    with_creds "$bad" device "$d" id
  rm "$bad/identity"; mv "$bad/identity-real" "$bad/identity"

  chmod 640 "$bad/identity"
  expect_fail2 step1-identity-group-readable \
    with_creds "$bad" device "$d" id
  chmod 600 "$bad/identity"

  sudo chown root "$bad/identity"
  expect_fail2 step1-identity-wrong-owner \
    with_creds "$bad" device "$d" id
  sudo chown "$(id -un)" "$bad/identity"

  printf 'not-hex-at-all!!' > "$bad/identity-junk"
  chmod 600 "$bad/identity-junk"
  cp "$bad/identity-junk" "$bad/identity"
  expect_fail2 step1-identity-bad-content \
    with_creds "$bad" device "$d" id
  cp "$c/identity" "$bad/identity"

  python3 -c 'import sys; sys.stdout.write("x" * 5000)' > "$bad/passphrase-big"
  chmod 600 "$bad/passphrase-big"
  cp "$bad/passphrase-big" "$bad/passphrase"
  expect_fail2 step1-passphrase-too-big \
    with_creds "$bad" device "$d" id
  cp "$c/passphrase" "$bad/passphrase"

  mv "$bad/passphrase" "$bad/passphrase-real"
  ln -s "$bad/passphrase-real" "$bad/passphrase"
  expect_fail2 step1-passphrase-symlink \
    with_creds "$bad" device "$d" id
  rm "$bad/passphrase"; mv "$bad/passphrase-real" "$bad/passphrase"

  # init itself rejects bad credentials too (fresh dir, junk identity).
  cp "$bad/identity-junk" "$bad/identity"
  expect_fail2 step1-init-bad-identity \
    with_creds "$bad" drive "$DRIVES/owner-bad" init
  cp "$c/identity" "$bad/identity"
  [[ -e "$DRIVES/owner-bad" ]] && die "failed init left a drive dir behind"

  # Good credentials still open after all the negative cases.
  expect_exit 0 step1-reopen with_creds "$c" device "$d" id >/dev/null
  pass "good credentials still open"

  local f
  for f in "$LOGDIR"/step1-*.stderr; do
    check_no_leaks "$f" "$identity" "$passphrase"
  done
}

step2_mount() {
  step 2 "local-only mount"
  local d="$DRIVES/owner" c="$CREDS/owner"

  start_mount local "$c" "$d" "$MNTS/local"
  grep -q "warning: no --relay given; control-plane intake stays idle" \
    "$LOGDIR/mount-local.err" || die "local: no idle-intake warning on stderr"
  pass "local: idle-intake warning on stderr"
  grep -q "control-plane intake stays idle: no --relay given" "$d/mount.log" \
    || die "local: idle-intake line missing from mount.log"
  pass "local: idle-intake line in mount.log"

  echo "local-write" > "$MNTS/local/note.txt"
  [[ "$(cat "$MNTS/local/note.txt")" == "local-write" ]] || die "local: read-your-write failed"
  pass "local: reads/writes serve without a relay"

  local first_id
  first_id="$(grep -o "serving over iroh: [0-9a-f]*" "$LOGDIR/mount-local.err" | head -n 1)"
  stop_mount local INT

  # mount.log is truncated per mount: the second mount's log must not
  # contain the first mount's endpoint id.
  start_mount local2 "$c" "$d" "$MNTS/local"
  grep -qF "$first_id" "$d/mount.log" && die "local: mount.log accumulated across mounts"
  pass "local: mount.log truncated per mount"
  [[ "$(cat "$MNTS/local/note.txt")" == "local-write" ]] || die "local: write lost across remount"
  pass "local: writes persist across remount"
  stop_mount local2 TERM

  check_no_leaks "$LOGDIR/mount-local.err" "$(cat "$c/identity")" "$(cat "$c/passphrase")"
  check_no_leaks "$LOGDIR/mount-local2.err" "$(cat "$c/identity")" "$(cat "$c/passphrase")"
  check_no_leaks "$d/mount.log" "$(cat "$c/identity")" "$(cat "$c/passphrase")"
}
# --- step 3: write matrix -----------------------------------------------
step3_matrix() {
  step 3 "write matrix"
  local d="$DRIVES/owner" c="$CREDS/owner"

  start_mount matrix "$c" "$d" "$MNTS/matrix"
  set +e
  python3 "$SCRIPT_DIR/alpha-lima-matrix.py" "$MNTS/matrix" >"$LOGDIR/matrix.out" 2>&1
  local status=$?
  set -e
  cat "$LOGDIR/matrix.out"
  [[ $status -eq 0 ]] || die "write matrix failed"
  pass "write matrix: all python cases passed"
  stop_mount matrix INT

  check_no_leaks "$LOGDIR/mount-matrix.err" "$(cat "$c/identity")" "$(cat "$c/passphrase")"
  check_no_leaks "$LOGDIR/matrix.out" "$(cat "$c/identity")" "$(cat "$c/passphrase")"
}

# --- step 4: offline member/device ---------------------------------------

step4_member() {
  step 4 "offline member/device"
  local od="$DRIVES/owner" oc="$CREDS/owner"
  local ndr="$DRIVES/newcomer" nc="$CREDS/newcomer"
  mkdir -p "$nc" "$ndr"
  gen_identity "$nc/identity"; gen_passphrase "$nc/passphrase"
  local n_identity n_passphrase
  n_identity="$(cat "$nc/identity")"; n_passphrase="$(cat "$nc/passphrase")"

  # The newcomer dir starts empty (no init): pairing stages member
  # state, and join fills it. Joining an init'd owner home refuses.
  expect_exit 0 step4-pairing \
    with_creds "$nc" device "$ndr" pairing-request "$E2E_ROOT/pairing.txt" >/dev/null
  pass "pairing-request stages material in an empty dir"
  expect_exit 0 step4-pairing-stable \
    with_creds "$nc" device "$ndr" pairing-request "$E2E_ROOT/pairing2.txt" >/dev/null
  cmp -s "$E2E_ROOT/pairing.txt" "$E2E_ROOT/pairing2.txt" \
    || die "pairing re-run changed the key"
  pass "pairing re-run returns the same key"
  local dev key
  dev="$(awk '/^device /{print $2}' "$E2E_ROOT/pairing.txt")"
  key="$(awk '/^encryption-key /{print $2}' "$E2E_ROOT/pairing.txt")"
  [[ "${#dev}" == 64 && "${#key}" == 64 ]] || die "pairing material malformed"

  expect_exit 0 step4-invite \
    with_creds "$oc" member "$od" invite "$dev" "$key" "$E2E_ROOT/invitation" >/dev/null
  [[ -f "$E2E_ROOT/invitation" ]] || die "invite wrote no invitation file"
  pass "invite admits the device and seals an invitation"

  # The destination is claimed before the commit: inviting a second
  # device onto an existing file refuses with no transition authored.
  local nc2="$CREDS/newcomer-b" ndr2="$DRIVES/newcomer-b"
  mkdir -p "$nc2" "$ndr2"
  gen_identity "$nc2/identity"; gen_passphrase "$nc2/passphrase"
  expect_exit 0 step4-pairing-b \
    with_creds "$nc2" device "$ndr2" pairing-request "$E2E_ROOT/pairing-b.txt" >/dev/null
  local dev_b key_b
  dev_b="$(awk '/^device /{print $2}' "$E2E_ROOT/pairing-b.txt")"
  key_b="$(awk '/^encryption-key /{print $2}' "$E2E_ROOT/pairing-b.txt")"
  touch "$E2E_ROOT/taken"
  expect_fail2 step4-invite-taken \
    with_creds "$oc" member "$od" invite "$dev_b" "$key_b" "$E2E_ROOT/taken"
  with_creds "$oc" member "$od" list | grep -q "$dev_b" \
    && die "refused invite still authored a transition"
  pass "invite onto an existing file refuses before the commit"

  # Lose the sealed invitation, recover with a reseal, join from it:
  # the reseal opens identically, with fresh randomness.
  rm "$E2E_ROOT/invitation"
  expect_exit 0 step4-reissue \
    with_creds "$oc" member "$od" reissue "$dev" "$E2E_ROOT/invitation2" >/dev/null
  [[ -f "$E2E_ROOT/invitation2" ]] || die "reissue wrote no file"
  pass "reissue reseals the admission from durable state"

  local join_out
  join_out="$(expect_exit 0 step4-join \
    with_creds "$nc" device "$ndr" join "$E2E_ROOT/invitation2")"
  echo "$join_out" | grep -q "may not be reachable" \
    || die "join confirmation states no history boundary"
  echo "$join_out" | grep -q "next mounted sync" \
    || die "join confirmation names no catch-up cadence"
  echo "$join_out" | grep -q "recovers with reissue" \
    || die "join confirmation points recovery nowhere"
  pass "join accepts the reissued invitation and states the boundary"
  local id_out
  id_out="$(expect_exit 0 step4-id with_creds "$nc" device "$ndr" id)"
  [[ "$id_out" == "device $dev"* ]] || die "joined id mismatch: $id_out"
  pass "joined device reopens with member custody"

  local owner_id
  owner_id="$(with_creds "$oc" device "$od" id | awk '/^device /{print $2}')"
  local list_out
  list_out="$(expect_exit 0 step4-list with_creds "$oc" member "$od" list)"
  echo "$list_out" | grep -q "^owner $owner_id$" || die "list misses the owner"
  echo "$list_out" | grep -q "^member $dev$" || die "list misses the newcomer"
  pass "list shows owner and newcomer at the tip"
  local log_out
  log_out="$(expect_exit 0 step4-log with_creds "$oc" member "$od" log)"
  [[ "$(echo "$log_out" | wc -l)" == 2 ]] || die "log is not genesis+invite: $log_out"
  echo "$log_out" | grep -q "canonical" || die "log misses canonical status"
  pass "log shows genesis and invite, both canonical"
  local held_before
  held_before="$(expect_exit 0 step4-status with_creds "$oc" member "$od" status \
    | sed -n 's/^held secrets: //p')"
  [[ "$held_before" == "1 2" ]] || die "held secrets before rotate: $held_before"
  pass "status shows held secrets 1 2"

  expect_exit 0 step4-rotate with_creds "$oc" member "$od" rotate >/dev/null
  pass "rotate forces a fresh epoch"
  local held_after
  held_after="$(with_creds "$oc" member "$od" status \
    | sed -n 's/^held secrets: //p')"
  [[ "$held_after" == "$held_before 3" ]] || die "held secrets did not grow: $held_after"
  pass "held secrets grow across rotate ($held_after)"

  # Deliberate replacement (bound-admission-closure child 2):
  # re-inviting an admitted device resumes its catch-up instead of
  # refusing. Assert the resume output, the reissued file, and no
  # duplicate admission below.
  local reinvite_out
  reinvite_out="$(expect_exit 0 step4-reinvite-ok \
    with_creds "$oc" member "$od" invite "$dev" "$key" "$E2E_ROOT/invitation-dup")"
  [[ -f "$E2E_ROOT/invitation-dup" ]] || die "re-invite wrote no file"
  echo "$reinvite_out" | grep -qi "catch-up already complete" \
    || die "re-invite did not report the zero resume: $reinvite_out"
  local log_after
  log_after="$(with_creds "$oc" member "$od" log)"
  [[ "$(echo "$log_after" | wc -l)" == 3 ]] || die "re-invite authored a duplicate admission: $log_after"
  pass "re-invite resumes instead of refusing"

  expect_fail2 step4-remove-sole-owner \
    with_creds "$oc" member "$od" remove "$owner_id"
  grep -q "sole owner" "$LOGDIR/step4-remove-sole-owner.stderr" \
    || die "sole-owner remove refusal unexplained"
  pass "unconfirmed sole-owner removal refused with the terminal consequence"

  # The confirmed `--yes` path, on a throwaway drive so the harness
  # owner keeps its authority for the later steps: the removal
  # states the terminal consequence, the drive is terminal
  # afterwards (empty owner set — the sole owner leaves members
  # and owners alike), and a subsequent `rotate` fails
  # closed. The engine-level terminality is pinned at
  # `tests_removal.rs:92-120`; the missing evidence was end to end.
  local td="$DRIVES/terminal" tc="$CREDS/terminal"
  mkdir -p "$tc" "$td"
  gen_identity "$tc/identity"; gen_passphrase "$tc/passphrase"
  expect_exit 0 step4-terminal-init with_creds "$tc" drive "$td" init >/dev/null
  local terminal_id
  terminal_id="$(with_creds "$tc" device "$td" id | awk '/^device /{print $2}')"
  local removed_out
  removed_out="$(expect_exit 0 step4-remove-sole-owner-confirmed \
    with_creds "$tc" member "$td" remove "$terminal_id" --yes)"
  echo "$removed_out" | grep -q "freezes permanently" \
    || die "confirmed removal states no terminal consequence: $removed_out"
  pass "confirmed sole-owner removal states the terminal consequence"
  local terminal_owners
  terminal_owners="$(with_creds "$tc" member "$td" status \
    | sed -n 's/^members \([0-9]*\) owners \([0-9]*\)$/\1 \2/p')"
  [[ "$terminal_owners" == "0 0" ]] \
    || die "terminal drive keeps no owner: $terminal_owners"
  pass "terminal drive empties members and owners"
  expect_fail2 step4-rotate-after-terminal \
    with_creds "$tc" member "$td" rotate
  pass "rotate on a terminal drive fails closed"

  local f
  for f in "$LOGDIR"/step4-*.stderr; do
    check_no_leaks "$f" "$(cat "$oc/identity")" "$(cat "$oc/passphrase")" \
      "$n_identity" "$n_passphrase" \
      "$(cat "$nc2/identity")" "$(cat "$nc2/passphrase")"
  done
}
# --- step 5: offline export ----------------------------------------------

step5_export() {
  step 5 "offline export"
  local od="$DRIVES/owner" oc="$CREDS/owner"

  # Export while mounted: the offline egress path reads the drive
  # directly, and the tree must match the live mount exactly. (No
  # divergent heads exist single-device, so no `name@N` siblings.)
  start_mount export "$oc" "$od" "$MNTS/export"

  # Offline commands take the store lock: exporting under a live
  # mount refuses with the OD-34-C locked code (78), not the generic
  # exit 2.
  expect_fail_locked step5-locked \
    with_creds "$oc" export "$od" "$E2E_ROOT/export-locked"
  grep -q "another process holds" "$LOGDIR/step5-locked.stderr" \
    || die "locked-store refusal unexplained"
  [[ -e "$E2E_ROOT/export-locked" ]] && die "refused export wrote output"

  # Snapshot the live tree (listing, checksums, modes), then export
  # offline after unmount and compare exactly.
  (cd "$MNTS/export" && find . | sort > "$LOGDIR/tree.list")
  (cd "$MNTS/export" && find . -type f -exec md5sum {} + | sort -k2 > "$LOGDIR/tree.md5")
  (cd "$MNTS/export" && find . -type f -perm -111 | sort > "$LOGDIR/tree.exec")
  stop_mount export INT

  expect_exit 0 step5-export \
    with_creds "$oc" export "$od" "$E2E_ROOT/export1" >/dev/null
  pass "export materializes a plain tree"
  (cd "$E2E_ROOT/export1" && find . | sort) | diff "$LOGDIR/tree.list" - \
    || die "export listing differs from the live mount"
  (cd "$E2E_ROOT/export1" && find . -type f -exec md5sum {} + | sort -k2) \
    | diff "$LOGDIR/tree.md5" - || die "export content differs from the live mount"
  (cd "$E2E_ROOT/export1" && find . -type f -perm -111 | sort) \
    | diff "$LOGDIR/tree.exec" - || die "export modes differ from the live mount"
  pass "export matches the live mount (listing, content, exec bits)"

  # A refused export modifies nothing: snapshot the tree, refuse,
  # compare.
  cp -r "$E2E_ROOT/export1" "$E2E_ROOT/export1-copy"
  expect_fail2 step5-populated \
    with_creds "$oc" export "$od" "$E2E_ROOT/export1"
  diff -r "$E2E_ROOT/export1" "$E2E_ROOT/export1-copy" \
    || die "refused export modified the destination"
  pass "populated destination refused, tree untouched"

  expect_usage2 step5-no-relay \
    with_creds "$oc" export --relay ws://127.0.0.1:1 "$od" "$E2E_ROOT/export2"

  # A failed run leaves no partial tree behind.
  mkdir -p "$E2E_ROOT/ro" && chmod 555 "$E2E_ROOT/ro"
  expect_fail2 step5-unwritable \
    with_creds "$oc" export "$od" "$E2E_ROOT/ro/out"
  [[ -e "$E2E_ROOT/ro/out" ]] && die "failed export left a partial tree"
  pass "failed export leaves no partial tree"
  chmod 755 "$E2E_ROOT/ro"

  local f
  for f in "$LOGDIR"/step5-*.stderr "$LOGDIR"/mount-export.err; do
    check_no_leaks "$f" "$(cat "$oc/identity")" "$(cat "$oc/passphrase")"
  done
}
# --- step 6: live relay convergence -------------------------------------
# Two mounts, one relay, both directions: the owner's writes appear on
# the member's mount and back. This is the publish path's e2e proof —
# intake, outbox, announcement, fetch — over a real relay process.
step6_relay() {
  step 6 "live relay convergence"
  local od="$DRIVES/owner" oc="$CREDS/owner"
  local ndr="$DRIVES/newcomer" nc="$CREDS/newcomer"
  local relay="ws://${RELAY_HOST}:$RELAY_PORT"

  command -v nostr-rs-relay >/dev/null \
    || die "nostr-rs-relay missing in the guest (the image carries it)"

  # The demand assertions below read the loop's defer/timeout lines, so
  # the mounts run with the core trace on regardless of the outer
  # default (the CLI's own lines are plain stderr, unaffected).
  export E2E_RUST_LOG="${E2E_RUST_LOG:-wyrd_core=debug}"

  # The suite owns the port when it manages the relay (single-guest path): a
  # previous --keep run may have stranded a relay, and two relays
  # cannot share the port. With RELAY_MANAGED=0 (microVM) the relay
  # is an external service and is left alone. Exact-name match only.
  if [[ "$RELAY_MANAGED" == 1 ]]; then
    pkill -x nostr-rs-relay 2>/dev/null || true
    sleep 1
  fi

  cat > "$E2E_ROOT/relay.toml" <<EOF
[info]
relay_url = "$relay/"
name = "wyrd-e2e"
description = "guest-contract e2e relay; guest-local, one run."

[network]
address = "$RELAY_BIND"
port = $RELAY_PORT
EOF
  mkdir -p "$E2E_ROOT/relay-db"

  # start_relay [log-suffix]: the mounts' control plane needs it up;
  # a mid-step restart (the conflict fixture) reuses the same config
  # and database under a suffixed log.
  start_relay() {
    [[ "$RELAY_MANAGED" == 1 ]] || return 0
    nostr-rs-relay -c "$E2E_ROOT/relay.toml" -d "$E2E_ROOT/relay-db" \
      >"$LOGDIR/relay${1:-}.out" 2>"$LOGDIR/relay${1:-}.err" &
    echo $! > "$E2E_ROOT/relay.pid"
    poll_until 20 bash -c "exec 3<>/dev/tcp/$RELAY_HOST/$RELAY_PORT" \
      || die "relay never listened on $RELAY_PORT (see relay${1:-}.err)"
  }

  start_relay
  pass "relay listening on $RELAY_PORT"

  start_mount owner-relay "$oc" "$od" "$MNTS/owner-relay" --relay "$relay"
  start_mount member-relay "$nc" "$ndr" "$MNTS/member-relay" --relay "$relay"

  # With a relay given, intake must stay live: the idle warning from
  # step 2 must be absent, and the serving endpoint (whose address the
  # announcements carry) must be bound on both mounts.
  local m
  for m in owner-relay member-relay; do
    grep -q "control-plane intake stays idle" "$LOGDIR/mount-$m.err" \
      && die "$m: idle intake despite --relay"
    grep -q "serving over iroh" "$LOGDIR/mount-$m.err" \
      || die "$m: serving endpoint never bound"
  done
  pass "both relay mounts keep intake live and serve"

  # Owner to member, then member to owner, then owner again: the last
  # leg proves convergence holds across successive writes, not just
  # the first catch-up.
  echo "owner-write-1" > "$MNTS/owner-relay/shared.txt"
  poll_until 90 converged "$MNTS/member-relay/shared.txt" "owner-write-1" \
    || die "member never converged on the owner's write"
  pass "member converges on owner writes via the relay"

  echo "member-write-1" > "$MNTS/member-relay/from-member.txt"
  poll_until 90 converged "$MNTS/owner-relay/from-member.txt" "member-write-1" \
    || die "owner never converged on the member's write"
  pass "owner converges on member writes via the relay"

  echo "owner-write-2" > "$MNTS/owner-relay/shared.txt"
  poll_until 90 converged "$MNTS/member-relay/shared.txt" "owner-write-2" \
    || die "member missed the owner's second write"
  pass "convergence holds across successive writes"

  # --- peer-down demand, bounded failure, re-announcement recovery ---
  # The owner commits a large file; its head (trees and manifests) reaches
  # the member, the bulk content streams after. On loopback the object
  # phase finishes in milliseconds, so throttle loopback IP traffic
  # (the bulk fetch travels over it; FUSE writes are unix sockets and
  # stay instant) until the head is installed, then stop the owner
  # mid-transfer: the member keeps an installed head whose file chunks
  # are remote-only — the exact state a mounted write must demand
  # through. The member appends: the demand cannot be served, so the
  # commit must fail bounded (ETIMEDOUT at the prerequisite deadline),
  # never hang.
  command -v tc >/dev/null || die "tc missing (the image carries iproute2)"
  # Clear a qdisc stranded by a killed run before throttling.
  sudo tc qdisc del dev lo root 2>/dev/null || true
  sudo tc qdisc add dev lo root netem rate 4mbit delay 10ms
  # An idle line before the write anchors the quiesce check below: a
  # pass only reports idle when it short-circuits before publication,
  # so one seen after the write means the owner's publish pass — and
  # with it the serving-mirror flush of the whole closure — finished.
  local idle_before
  idle_before=$(grep -c "sync pass idle" "$LOGDIR/mount-owner-relay.err" || true)
  dd if=/dev/zero of="$MNTS/owner-relay/peer-down.bin" bs=1M count=56 \
    status=none
  poll_until 120 test -e "$MNTS/member-relay/peer-down.bin" \
    || die "member never saw the owner's file (head did not install)"
  # Let the owner quiesce first: its graceful shutdown drains the
  # serving mirror, and stopping it mid-import of a 56MiB closure
  # would measure the mirror, not the shutdown.
  poll_until 120 bash -c "[[ \$(grep -c 'sync pass idle' '$LOGDIR/mount-owner-relay.err') -gt $idle_before ]]" \
    || die "the owner never quiesced (serving-mirror drain stuck?)"
  # Stop the owner with the throttle STILL on, so the member provably
  # cannot pull the rest of the file during the stop window: the
  # owner dies with its serving socket while loopback stays at
  # 4mbit, so the member's remaining chunks stay undelivered. The
  # shutdown's control plane rides the same loopback, but only small
  # messages; the drain that needs the larger budget is the
  # serving-store persist, which is disk, not network.
  # 90s: the owner holds a 56MiB closure, and its exit persists the
  # serving store — bounded, but far past the 15s small-vault budget.
  stop_mount owner-relay INT 90
  sudo tc qdisc del dev lo root 2>/dev/null || true
  pass "owner stopped mid-transfer (member head installed, chunks remote)"

  local started elapsed rc
  started=$(date +%s)
  set +e
  # notrunc is load-bearing: dd truncates by default, the kernel splits
  # the truncate out of the open, and the append-handle guard then
  # refuses the whole open (EOPNOTSUPP) before any byte is written.
  timeout 45 dd if=/dev/zero bs=1 count=1 of="$MNTS/member-relay/peer-down.bin" \
    oflag=append conv=notrunc,fsync status=none 2>"$LOGDIR/step6-peer-down.stderr"
  rc=$?
  set -e
  elapsed=$(( $(date +%s) - started ))
  [[ "$rc" -ne 124 ]] || die "peer-down append hung instead of failing bounded"
  (( elapsed >= 20 && elapsed <= 45 )) \
    || die "peer-down append failed after ${elapsed}s, outside the 30s bound"
  grep -qE "Connection timed out|Input/output error" "$LOGDIR/step6-peer-down.stderr" \
    || die "peer-down append failed without a bounded errno (see step6-peer-down.stderr)"
  grep -q "mutation deferred for authoring content" "$LOGDIR/mount-member-relay.err" \
    || die "the append never demanded its remote base (no defer in the log)"
  grep -q "mutation prerequisite wait expired" "$LOGDIR/mount-member-relay.err" \
    || die "the demand never reached its deadline (no timeout in the log)"
  pass "peer-down demand fails bounded (${elapsed}s, prerequisite deadline)"

  # The member now holds a dead route for the owner. Restarting the
  # owner binds a fresh iroh endpoint; the live loop re-announces under
  # the live route (the route-specific reseal), the member accepts the
  # route update, and a new owner write converges with no manual repair.
  start_mount owner-restarted "$oc" "$od" "$MNTS/owner-restarted" --relay "$relay"
  grep -q "serving over iroh" "$LOGDIR/mount-owner-restarted.err" \
    || die "restarted owner: serving endpoint never bound"
  echo "after-restart" > "$MNTS/owner-restarted/after-restart.txt"
  poll_until 90 converged "$MNTS/member-relay/after-restart.txt" "after-restart" \
    || die "member never converged after the owner's re-announcement"
  pass "re-announcement recovers the route after owner restart"

  stop_mount owner-restarted INT
  # 90s, like the owner stop above: the member holds the same 56MiB
  # closure (head installed, chunks partly remote-only) behind a dead
  # route, and its TERM exit persists the serving store then closes
  # serving inside the 60s bound (TRANSPORT_SHUTDOWN_DEADLINE) while
  # bulk closes graceful-or-abort. The stop is bounded, but far past
  # the 15s small-vault budget: the budget binds the clean-but-slow
  # path; a wedged serving close still fails the step via stop_mount's
  # exit verdict.
  stop_mount member-relay TERM 90
  pass "peer-down pair stopped"

  # The conflict-sibling export leg (the issue's `name@N` acceptance
  # item) is not in the guest contract yet, and the export side of it
  # is pinned by unit tests (wyrd-core export: both versions
  # materialized as name@1/name@2, and a stored name meeting a
  # versioned sibling fails closed). The end-to-end leg needs one of
  # two product capabilities this branch does not claim: a mailbox
  # that reconnects when the relay returns (a relay-outage divergence
  # never converges in-process today), or a barrier that lets both
  # sides author before either sees the other's head (back-to-back
  # writes race and the member converges first on loopback). Tracked
  # as the conflict-divergence follow-up; non-blocking for the review.

  stop_relay
  pass "relay stopped"

  local f
  for f in "$LOGDIR"/step6-*.stderr "$LOGDIR"/mount-owner-relay.err \
          "$LOGDIR"/mount-owner-restarted.err \
          "$LOGDIR"/mount-member-relay.err "$LOGDIR"/relay.out "$LOGDIR"/relay.err \
          "$LOGDIR"/relay-conflict.out "$LOGDIR"/relay-conflict.err \
          ; do
    [[ -f "$f" ]] || continue
    check_no_leaks "$f" "$(cat "$oc/identity")" "$(cat "$oc/passphrase")" \
      "$(cat "$nc/identity")" "$(cat "$nc/passphrase")"
  done
}
# --- step 7: honest leave -------------------------------------------------
# A second device joins, then attempts to leave as a non-owner: the
# surface says the owner must remove it (device id in copyable
# form), authors no membership transition, and the owner's member
# list is unchanged. The sole-owner terminal path is covered by
# step 4's throwaway-drive leg; this step pins the non-owner half.
step7_leave() {
  step 7 "honest leave"
  local od="$DRIVES/owner" oc="$CREDS/owner"
  local ndr="$DRIVES/newcomer" nc="$CREDS/newcomer"

  local dev
  dev="$(with_creds "$nc" device "$ndr" id | awk '/^device /{print $2}')"
  [[ "${#dev}" == 64 ]] || die "newcomer id unreadable: $dev"

  # The keys panel over the joined second device: names the device
  # and where its secrets live, states the no-rotation boundary, and
  # shows the unlocking notice on stderr. Authors nothing.
  local keys_out
  keys_out="$(expect_exit 0 step7-keys \
    with_creds "$nc" device "$ndr" keys)"
  echo "$keys_out" | grep -q "$dev" \
    || die "keys panel names no device id: $keys_out"
  echo "$keys_out" | grep -q "passphrase" \
    || die "keys panel names no wrapping: $keys_out"
  echo "$keys_out" | grep -q "cannot be rotated" \
    || die "keys panel states no rotation boundary: $keys_out"
  grep -q "unlocking" "$LOGDIR/step7-keys.stderr" \
    || die "keys run shows no unlocking notice"
  pass "keys panel names device, wrapping, and boundary"

  local log_before list_before
  log_before="$(with_creds "$oc" member "$od" log | grep -c .)"
  list_before="$(with_creds "$oc" member "$od" list)"

  local leave_out
  leave_out="$(expect_exit 0 step7-leave \
    with_creds "$nc" member "$ndr" leave)"
  echo "$leave_out" | grep -q "only an owner can remove" \
    || die "leave refusal names no owner requirement: $leave_out"
  echo "$leave_out" | grep -q "$dev" \
    || die "leave refusal names no copyable device id: $leave_out"
  echo "$leave_out" | grep -q "still in the shared membership" \
    || die "leave refusal claims a departure that never happened: $leave_out"
  pass "non-owner leave is refused with the owner requirement"

  local log_after
  log_after="$(with_creds "$oc" member "$od" log | grep -c .)"
  [[ "$log_after" == "$log_before" ]] \
    || die "a non-owner leave authored a transition: $log_before -> $log_after"
  pass "non-owner leave authors no membership transition"
  local list_after
  list_after="$(with_creds "$oc" member "$od" list)"
  [[ "$list_after" == "$list_before" ]] \
    || die "owner member list changed across a refused leave"
  echo "$list_after" | grep -q "^member $dev$" \
    || die "leaver vanished from the owner list: $list_after"
  pass "owner member list unchanged, leaver still seated"

  local f
  for f in "$LOGDIR"/step7-*.stderr; do
    check_no_leaks "$f" "$(cat "$oc/identity")" "$(cat "$oc/passphrase")" \
      "$(cat "$nc/identity")" "$(cat "$nc/passphrase")"
  done
}
main() {
  # Fresh slate every run: steps build on each other within one run, and a
  # previous partial run must never leak state into the next. Unmount
  # first — rm cannot remove a live mountpoint.
  mkdir -p "$MNTS" "$LOGDIR"
  cleanup_mounts
  # Any exit — a failed check included — stops the relay first,
  # then unmounts, reaps, and collects the logs. Order is the fix:
  # the relay is a background job of this shell, so
  # cleanup_mounts' bare `wait` would block on it forever if it
  # were still alive, and the host's agent exec would wait on
  # a pipe that never closes. Mounts and the relay are the two job
  # classes the suite starts: a new background job must join this
  # reap order, or it re-creates the hang.
  reap_background() {
    e2e_timing_report
    stop_relay
    cleanup_mounts
    collect_logs
  }
  trap reap_background EXIT
  # A run killed while step 6 throttled loopback leaves the qdisc
  # behind; clear it so this run starts unthrottled.
  command -v tc >/dev/null && { sudo tc qdisc del dev lo root 2>/dev/null || true; }
  # A stranded relay outlives `wait` in cleanup (it is a background job
  # of this shell) and blocks the next run's bind: reclaim the port.
  if [[ -f "$E2E_ROOT/relay.pid" ]]; then
    kill -KILL "$(cat "$E2E_ROOT/relay.pid")" 2>/dev/null || true
  fi
  # Reset as root via the guest's passwordless sudo: the tree mixes
  # host-root, host-build, guest-root and guest-user owners across
  # runs (provisioner, relay journal timer, suite legs), and no
  # single unprivileged user can reset it. Recreate world-writable,
  # mirroring the host provisioner, so every party can use the fresh
  # tree. The run env file is spared by name: later phases source it
  # from the wiped tree.
  shopt -s nullglob dotglob
  sudo find "${E2E_ROOT:?}" -mindepth 1 -maxdepth 1 ! -name 'e2e-env.sh' -exec rm -rf {} +
  shopt -u nullglob dotglob
  sudo mkdir -p "$DRIVES" "$CREDS" "$MNTS" "$LOGDIR"
  sudo chmod 0777 "$DRIVES" "$CREDS" "$MNTS" "$LOGDIR"
  local only="${E2E_ONLY_STEP:-}"
  # Comma list (`--step 1,4,6`): steps build on each other, so the run
  # set is the prefix closure of the selection — selecting step N runs
  # 1..N, never a lone dependent step on wiped state. The grammar lives
  # in tests/harness/step-grammar.sh, shared with the microVM harnesses (runner
  # and host orchestrator both call step_max, proven on odin). The
  # highest entry decides
  # the prefix. An absent variable (the wrapper omits it) means all.
  local max_step=0
  if [[ -n "$only" ]]; then
    max_step="$(step_max 1 7 "$only")" \
      || die "--step: '$only' is not a step (expected a comma list of 1-7)"
  fi
  want_step() { [[ -z "$only" ]] || (( $1 <= max_step )); }
  if want_step 1; then step1_init; fi
  if want_step 2; then step2_mount; fi
  if want_step 3; then step3_matrix; fi
  if want_step 4; then step4_member; fi
  if want_step 5; then step5_export; fi
  if want_step 6; then step6_relay; fi
  if want_step 7; then step7_leave; fi
  e2e_timing_report
  echo "e2e: $PASS_COUNT checks passed"
}

main "$@"
