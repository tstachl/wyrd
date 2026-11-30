#!/usr/bin/env bash
# tests/shell/test-keychain-gate.sh — pin the test-lane boundary for
# OS credential-store tests. The default lane uses an in-process
# stand-in; the real platform store is an explicit opt-in excluded
# from default and local nextest filters. Pure bash, so a clean
# checkout can verify the gate without a keychain or node_modules.
#
# Run anywhere: `bash tests/shell/test-keychain-gate.sh`.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

PASS=0
pass() { PASS=$((PASS + 1)); echo "  PASS: $1"; }
die() { echo "  FAIL: $1" >&2; exit 1; }
need() { grep -F >/dev/null "$1" "$2" || die "$3"; }
count_need() {
  local n; n=$(grep -Fc "$1" "$2" || true)
  [ "$n" -ge "$3" ] || die "$4 (found $n, want >=$3)"
}

STORE_LIB="$ROOT/crates/wyrd-credential-store/src/lib.rs"
STORE_FAKE="$ROOT/crates/wyrd-credential-store/src/fake_store.rs"
STORE_MANIFEST="$ROOT/crates/wyrd-credential-store/Cargo.toml"
CLI_MANIFEST="$ROOT/crates/wyrd-cli/Cargo.toml"
CLI_TESTS="$ROOT/crates/wyrd-cli/src/tests_drive.rs"
NEXTEST="$ROOT/.config/nextest.toml"

# 1. The stand-in exists behind a test-only gate and uses the same
#    commit boundary as the platform backend.
need 'test-store = []' "$STORE_MANIFEST" "store: test-store feature missing"
need '#[cfg(any(test, feature = "test-store"))]' "$STORE_LIB" \
    "store: fake is not gated to test builds"
need 'mod fake_store;' "$STORE_LIB" "store: fake module not declared"
need 'WYRD_TEST_REAL_OS_STORE' "$STORE_LIB" "store: no real-store opt-out"
count_need 'return fake_store::' "$STORE_LIB" 4 \
    "store: not all four loader methods dispatch to the fake"
need 'encode_stored_value' "$STORE_FAKE" "fake: no canonical encoder"
need 'decode_stored_value' "$STORE_FAKE" "fake: no production decoder read-back"
pass "the test-store stand-in is gated and keeps the commit boundary"

# 2. The CLI's default test build enables the feature; the real-store
#    case is named so the lane filters can exclude it.
need 'features = ["test-store"]' "$CLI_MANIFEST" \
    "cli: dev build does not enable the stand-in"
need 'fn real_os_store_round_trip_opt_in()' "$CLI_TESTS" \
    "cli: real-store opt-in case missing"
need 'WYRD_TEST_REAL_OS_STORE' "$CLI_TESTS" \
    "cli: opt-in case does not check authorization"
need 'std::process::id()' "$CLI_TESTS" \
    "cli: opt-in case does not use a per-run account"
pass "the CLI test build uses the stand-in and names the opt-in case"

# 3. Both routine lanes exclude the opt-in case; the exclusion appears
#    in the default and local filters, not just in a comment.
count_need 'test(~real_os_store_)' "$NEXTEST" 2 \
    "nextest: opt-in case not excluded from both lanes"
pass "default and local lanes exclude the real-store case"

# 4. The hand-run service-context probe bypasses the test dispatch
#    entirely, so no process-global opt-in can leak into other tests.
need 'super::store_account(&account, &material)' "$STORE_LIB" \
    "store: probe does not store through the real platform function"
count_need 'super::load_account(&account)' "$STORE_LIB" 4 \
    "store: probe does not read through the real platform function"
count_need 'super::delete_account(&account)' "$STORE_LIB" 2 \
    "store: probe does not delete through the real platform function"
if grep -F 'PROBE_REAL_STORE' "$STORE_LIB" >/dev/null; then
  die "store: probe opted back into a process-global flag"
fi
pass "the service-context probe always reaches the real store"

echo "keychain-gate: $PASS checks passed"
