#!/usr/bin/env bash
# tests/harness/test-shape-manifest.sh — the shape manifest handoff stays
# complete and deterministic: every file the consistency checks know
# about appears in nix/microvm/shape-manifest.sh output, every listed
# path exists, and two runs are byte-identical (the approval hashes
# these bytes). Pure bash + grep, no guest, no nix.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

PASS=0
pass() { PASS=$((PASS + 1)); echo "  PASS: $1"; }
die() { echo "  FAIL: $1" >&2; exit 1; }

# The Cargo listing comes from the committed tree via `git ls-tree`,
# whose objects are immutable — unlike the index, which the provider
# rewrites while materializing the checkout. A live cross-read
# comparison flaked repeatedly in CI (identical commands disagreeing
# across runs with zero true positives), so there is deliberately no
# expected-vs-actual listing comparison here: the textual pin below
# guards the sourcing command, and the hermetic pipeline test guards
# the emitter pipeline.
# The emitter's default sourcing must stay the committed tree: this
# textual pin fails the suite if anyone narrows or reverts it to a
# live-index read, which would reopen the flake without any test
# noticing (no live read remains to catch it).
# shellcheck disable=SC2016
# (pattern is intentionally literal)
grep -xF >/dev/null '  CARGO="$(git -C "$ROOT" ls-tree -r HEAD --name-only -- Cargo.toml Cargo.lock rust-toolchain.toml crates)"' "$ROOT/nix/microvm/shape-manifest.sh" || die "emitter sourcing is not the committed tree"
MANIFEST="$(bash "$ROOT/nix/microvm/shape-manifest.sh")"
[[ -n "$MANIFEST" ]] || die "manifest emitter produced no output"

# Determinism: run twice, byte-identical.
MANIFEST2="$(bash "$ROOT/nix/microvm/shape-manifest.sh")"
[[ "$MANIFEST" == "$MANIFEST2" ]] || die "manifest output is not deterministic"
pass "manifest output is deterministic"

# Every listed shape file exists.
MISSING=""
while IFS= read -r line; do
  [[ "$line" == shape-files:* || "$line" == "["* || "$line" == \#* || -z "$line" ]] && continue
  # shellcheck disable=SC2076
  [[ "$line" =~ ^[A-Za-z0-9_./-]+\.(nix|nix\.lock|sh|bash|bats|py|lock|toml)$ ]] || continue
  [[ -f "$ROOT/$line" ]] || MISSING="$MISSING $line"
done <<< "$(printf '%s\n' "$MANIFEST" | sed -n '/^\[shape-files\]/,/^\[subject-slots\]/p')"
[[ -z "$MISSING" ]] || die "manifest lists missing files:$MISSING"
pass "every listed shape file exists"

# Coverage: every guest-required and baked basename (the sets
# tests/harness/test-baked-set.sh enforces) appears in the manifest.
required_from() {
  {
    grep -hoE 'source[[:space:]]+[^[:space:];]+' "$1" 2>/dev/null || true
    grep -hoE 'python3[[:space:]]+[^[:space:];]+\.py' "$1" 2>/dev/null || true
  } | sed -E 's#["'"'"']$##; s#^.*[/"'"'"']##' | grep -E '^[A-Za-z0-9_.-]+\.(sh|py)$' || true
}
REQUIRED=""
for _s in ../guest-contract/alpha-lima.sh ../microvm/alpha-microvm-legs.sh ../guest-contract/alpha-common.sh; do
  REQUIRED="$REQUIRED
$(required_from "$SCRIPT_DIR/$_s")"
done
unset _s
BAKED="$(grep -hoE '"wyrd-tests/[^"]+"' "$ROOT/nix/microvm/common.nix" \
  | sed -E 's#"wyrd-tests/##; s#"$##' | sort -u)"
UNCOVERED=""
for _f in $(printf '%s\n%s\n' "$REQUIRED" "$BAKED" | grep -E '.' | sort -u); do
  printf '%s\n' "$MANIFEST" | grep -E >/dev/null "(^|/)${_f}\$" || UNCOVERED="$UNCOVERED $_f"
done
[[ -z "$UNCOVERED" ]] || die "manifest omits required files:$UNCOVERED"
pass "manifest covers every required and baked file"

# Cargo input completeness is covered without a live cross-read
# (see header): the textual pin above guards the sourcing command,
# and test-shape-manifest-pipeline.sh proves the emitter pipeline
# preserves every entry verbatim, including glob-hostile names.

# Subject slot declared.
printf '%s\n' "$MANIFEST" | grep >/dev/null '^\[subject-slots\]$' || die "manifest lacks a [subject-slots] section"
printf '%s\n' "$MANIFEST" | grep >/dev/null '^wyrdSrc:' || die "manifest lacks the wyrdSrc slot declaration"
pass "subject slot declared"

# Strict mode, pinned literally and live: a nixpkgs-fmt-style
# reformat once rewrote `set -euo pipefail` into `set - euo pipefail`
# (positional parameters, strict mode silently off). The literal pin
# catches the rewrite; the live probe proves an unguarded input
# failure (here: git) fails the emitter instead of emitting a
# manifest with silently empty inputs.
grep >/dev/null '^set -euo pipefail$' "$ROOT/nix/microvm/shape-manifest.sh" \
  || die "emitter does not run under strict mode (set -euo pipefail)"
pass "emitter runs under strict mode"
FAILBIN="$(mktemp -d)"
trap 'rm -rf "$FAILBIN"' EXIT
printf '#!%s\nexit 1\n' "$(command -v sh)" >"$FAILBIN/git"
chmod +x "$FAILBIN/git"
if PATH="$FAILBIN:$PATH" bash "$ROOT/nix/microvm/shape-manifest.sh" >/dev/null 2>&1; then
  die "emitter succeeded with a failing git (strict mode is off)"
fi
rm -rf "$FAILBIN"
trap - EXIT
pass "emitter fails when an input command fails"

echo "shape-manifest: $PASS checks passed"
