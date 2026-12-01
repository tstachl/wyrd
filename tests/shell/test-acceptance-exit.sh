#!/usr/bin/env bash
# B5 regression: a green filesystem driver without the domain-serving
# precondition must fail the run. Exercises the real verdict helper
# from the Tart lib, plus static pins that run-acceptance.sh exits
# through it instead of the raw driver status.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
source "$ROOT/tests/macos/lib/common.sh"
RUNNER="$ROOT/tests/macos/run-acceptance.sh"

check() {
  [[ "$1" == "$2" ]] || { echo "FAIL: $3: got $1, want $2" >&2; exit 1; }
  echo "PASS: $3"
}
check "$(acceptance_exit_status 0 true)" 0 "green driver, precondition met"
check "$(acceptance_exit_status 0 false)" 1 "green driver, precondition unmet"
check "$(acceptance_exit_status 0 unknown)" 1 "green driver, precondition unknown"
check "$(acceptance_exit_status 3 true)" 3 "red driver keeps its status"
check "$(acceptance_exit_status 3 false)" 1 "red driver without precondition still fails"

code() { grep -v -e '^[[:space:]]*#' "$RUNNER"; }
CONTENT="$(code)"
match() {
  grep -F >/dev/null -- "$1" <<<"$2" || { echo "FAIL: $3" >&2; exit 1; }
  echo "PASS: $3"
}
match 'acceptance_exit_status "$STATUS" "$ACCEPTANCE_PASS"' "$CONTENT" \
  "runner exits through the verdict helper"
match 'exit "$EXIT_STATUS"' "$CONTENT" "runner exits with the computed status"
if grep -F >/dev/null -- 'exit "$STATUS"' <<<"$CONTENT"; then
  echo "FAIL: raw driver status no longer decides the exit" >&2
  exit 1
fi
echo "PASS: raw driver status no longer decides the exit"

echo "test-acceptance-exit: all checks passed"
