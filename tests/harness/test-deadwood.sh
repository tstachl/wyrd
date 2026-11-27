#!/usr/bin/env bash
# tests/harness/test-deadwood.sh — pin the Deadwood dev-cycle wiring:
# a pinned binary derivation, an advisory config, a committed baseline,
# a dev shell package/hook/script, and a CI gate. Static assertions only.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

PASS=0
pass() { PASS=$((PASS + 1)); echo "  PASS: $1"; }
die() { echo "  FAIL: $1" >&2; exit 1; }
match() { grep -F >/dev/null -- "$1" <<<"$2"; }
nomatch() { ! grep -F >/dev/null -- "$1" <<<"$2"; }
code() { grep -v -e '^[[:space:]]*#' -e '^[[:space:]]*//' "$1"; }

NIX="$ROOT/nix/deadwood.nix"
CONFIG="$ROOT/deadwood.toml"
BASELINE="$ROOT/deadwood-baseline.json"
DEVENV="$ROOT/devenv.nix"
WORKFLOWS="$ROOT/.ngit/nix/workflows/default.nix"
RUST_YAML="$ROOT/.ngit/nix/workflows/rust.yaml"
SUITE="$ROOT/.ngit/nix/workflows/default.nix"

for file in "$NIX" "$CONFIG" "$BASELINE"; do
    [[ -f "$file" ]] || die "missing file: $file"
done
pass "tool pin, config and baseline exist"

NIX_CODE="$(code "$NIX")"
match 'version = "1.0.1"' "$NIX_CODE" \
  || die "the Deadwood version must be pinned"
for system in aarch64-darwin x86_64-darwin x86_64-linux aarch64-linux; do
    match "\"$system\"" "$NIX_CODE" || die "missing release pin for $system"
done
for hash in \
    b28a326685ecd38746fbbdf7a6a21fe603a7b6cc72003bc672227ec340899058 \
    66debc166d6aeb3486668f82baa037d8530858c1520bd8a6541bd0193bdbedf1 \
    d7a7244bff23c0d0834fdacf9ebaa146523e4799a0ca951afd0377083cd05bab \
    3d7f887a2484d7c6b32d16f94914d1125f133103245550b9459d0587af33d838; do
    match "$hash" "$NIX_CODE" || die "missing release checksum $hash"
done
match 'releases/download/v${version}' "$NIX_CODE" \
  || die "the derivation must fetch a release tarball"
match 'autoPatchelfHook' "$NIX_CODE" \
  || die "the Linux binary needs a Nix interpreter patch"
match 'pkgs.lib.optionals pkgs.stdenv.isLinux' "$NIX_CODE" \
  || die "the patch must apply only on Linux"
match 'stdenv.cc.cc.lib' "$NIX_CODE" \
  || die "the patch needs the C runtime in buildInputs"
nomatch 'cargo install' "$NIX_CODE" \
  || die "the shell must not float on a cargo install"
pass "release binaries are pinned with checksums"

CONFIG_CODE="$(code "$CONFIG")"
match 'unused_pub_item = "warn"' "$CONFIG_CODE" \
  || die "unused pub items must be advisory"
match 'unused_reexport = "warn"' "$CONFIG_CODE" \
  || die "unused re-exports must be advisory"
match 'test_only_item = "warn"' "$CONFIG_CODE" \
  || die "test-only items must be advisory"
pass "noisy finding kinds are advisory"

for ref in \
    nevent1qqspff9fsfgkfct37t6ka7suu3evy4mrfzyyuv58q73eu95kxuv3f5cpz9mhxue69uhkwunpwdczuap49eehg4ws7eh \
    nevent1qqs8rcdw5djh7gkqpwd398ch30cepnk4mang0hft8t3ul2ltx9vdlugpz9mhxue69uhkwunpwdczuap49eehg2r8fg6 \
    nevent1qqs9afm85jal8t0uu5y5uj4p247d4t2y9t8lvrgkg28uzpt5024wytgpz9mhxue69uhkwunpwdczuap49eehgd65n7h \
    nevent1qqsf2etfj7htscfkpl07s00ypyfugtq5jk8rtm3gpwq4n709try67tspz9mhxue69uhkwunpwdczuap49eehgezumz9; do
    match "$ref" "$(cat "$CONFIG")" || die "missing issue reference $ref"
done
pass "each baseline group has a tracked issue"

count=$(python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print(len(d["findings"]))' "$BASELINE") \
  || die "the baseline is not valid JSON"
[ "$count" -gt 0 ] || die "the baseline records no findings"
match 'crates/wyrd-view/Cargo.toml' "$(cat "$BASELINE")" \
  || die "the Linux-only baseline entry must stay"
python3 - "$BASELINE" <<'PY'
import json, sys
entries = [f for f in json.load(open(sys.argv[1]))["findings"]
           if f["file"] == "crates/wyrd-view/Cargo.toml"]
assert len(entries) == 1, entries
assert entries[0]["name"] == "thiserror", entries
assert entries[0]["severity"] == "deny", entries
PY
pass "baseline parses and records $count findings"

DEVENV_CODE="$(code "$DEVENV")"
match 'pkgs.callPackage ./nix/deadwood.nix' "$DEVENV_CODE" \
  || die "Deadwood must be a dev shell package"
match 'deadwood = {' "$DEVENV_CODE" \
  || die "the git hook must be defined"
match 'entry = "deadwood check ."' "$DEVENV_CODE" \
  || die "the hook must run the workspace check"
match 'crates/.*' "$DEVENV_CODE" \
  || die "the hook must match files inside crates"
match 'scripts.deadwood-check.exec' "$DEVENV_CODE" \
  || die "the developer command must be defined"
nomatch 'scripts.deadwood.exec' "$DEVENV_CODE" \
  || die "the command must not shadow the deadwood binary"
pass "dev shell package, hook and script are wired"

WORKFLOW_CODE="$(code "$WORKFLOWS")"
match 'rust.deadwood = pkgs.writeShellApplication' "$WORKFLOW_CODE" \
  || die "the CI run command must be defined"
match 'runtimeInputs = [ toolchain deadwood ]' "$WORKFLOW_CODE" \
  || die "the CI command must carry both tools"
match 'deadwood check .' "$WORKFLOW_CODE" \
  || die "the CI command must run the workspace check"
match 'bash tests/harness/test-deadwood.sh' "$WORKFLOW_CODE" \
  || die "this test must be in the shell suite"
pass "CI run command and shell suite entry are wired"

YAML_CODE="$(code "$RUST_YAML")"
match 'gates-deadwood' "$YAML_CODE" \
  || die "the CI job must be declared"
match 'run: rust.deadwood' "$YAML_CODE" \
  || die "the job must call the run command"
match '"deadwood.toml"' "$YAML_CODE" \
  || die "config changes must trigger the gate"
match '"deadwood-baseline.json"' "$YAML_CODE" \
  || die "baseline changes must trigger the gate"
pass "CI job and path filters are wired"

[[ ! -d "$ROOT/.github" ]] \
  || die "Wyrd uses Gate/ngit CI, not GitHub Actions"
pass "no GitHub Actions workflow was added"

echo "test-deadwood: $PASS checks passed"
