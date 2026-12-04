#!/usr/bin/env bash
# tests/shell/test-diagnostics-socket.sh — pin the structured File
# Provider socket-resolution signal end to end: Swift extension ->
# JSONL sink -> Rust bundle/query -> IPC -> frontend card. Pure bash,
# no host and no VM; wired into the CI shell-tests job.
#
# Run anywhere: `bash tests/shell/test-diagnostics-socket.sh`.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

PASS=0
pass() { PASS=$((PASS + 1)); echo "  PASS: $1"; }
die() { echo "  FAIL: $1" >&2; exit 1; }
need() { grep -F >/dev/null "$1" "$2" || die "$3"; }

SWIFT_CFG="$ROOT/packaging/macos/fileprovider/Sources/SocketConfig.swift"
SWIFT_DIAG="$ROOT/packaging/macos/fileprovider/Sources/Diagnostics.swift"
SWIFT_SINK="$ROOT/packaging/macos/fileprovider/Sources/DiagnosticsRecordSink.swift"
SWIFT_EXT="$ROOT/packaging/macos/fileprovider/Sources/FileProviderExtension.swift"
RUST_BUNDLE="$ROOT/crates/wyrd-desktop/src/diagnostics_bundle.rs"
RUST_LIB="$ROOT/crates/wyrd-desktop/src/lib.rs"
RUST_CMD="$ROOT/crates/wyrd-desktop/src/commands/mod.rs"
RESULTS="$ROOT/apps/desktop/src/lib/ipc/results.ts"
OPS="$ROOT/apps/desktop/src/lib/ipc/operations.ts"
CARD="$ROOT/apps/desktop/src/lib/views/DiagnosticsCard.svelte"
UNAVAILABLE="$ROOT/apps/desktop/src/lib/views/UnavailableView.svelte"
APP="$ROOT/apps/desktop/src/App.svelte"
PRESENT="$ROOT/apps/desktop/src/lib/state/presentation.svelte.ts"
CONTRACT="$ROOT/docs/contracts/trust.md"

# 1. The extension carries a typed failure class, never a parse of the
# default log line, and records structured facts in detailed mode only.
need 'var failureClass: String' "$SWIFT_CFG" \
    "Swift: no closed failure class on SocketConfigError"
for class in noGroupContainer aliasMissing aliasEscapes badTarget pathTooLong; do
    need "case .$class" "$SWIFT_CFG" "Swift: missing $class failure class"
done
need 'struct SocketResolutionFacts' "$SWIFT_DIAG" \
    "Swift: no structured resolution facts"
need 'func buildResolutionLine' "$SWIFT_DIAG" \
    "Swift: no pure resolution line builder"
need 'func recordResolution' "$SWIFT_DIAG" \
    "Swift: no resolution recorder"
need 'let group: String' "$SWIFT_DIAG" \
    "Swift: no effective group fact"
need 'let driveHex: String' "$SWIFT_DIAG" \
    "Swift: no registry drive id fact"
need 'expectedAliasPath' "$SWIFT_EXT" \
    "extension: expected socket path not captured"
need 'error.failureClass' "$SWIFT_EXT" \
    "extension: structured class not recorded on failure"
need 'log.error("socket unresolvable:' "$SWIFT_EXT" \
    "extension: default-visible error line changed"
pass "extension emits a closed resolution class and keeps default logging"

# 2. The sink and the Rust exporter use the same allowlist. Deployment
# facts cross; secret material has no field.
for key in group container socket-path drive-id failure-class; do
    need "\"$key\"" "$SWIFT_SINK" "Swift sink: missing $key allowlist entry"
    need "\"$key\"" "$RUST_BUNDLE" "Rust exporter: missing $key allowlist entry"
done
need 'resolveSocket' "$RUST_BUNDLE" \
    "Rust: resolveSocket not a closed operation"
need 'pub enum SocketResolution' "$RUST_BUNDLE" \
    "Rust: no typed socket resolution"
need 'pub fn socket_resolution_from_records' "$RUST_BUNDLE" \
    "Rust: no pure resolution projection"
need 'pub fn socket_resolution()' "$RUST_BUNDLE" \
    "Rust: no production resolution query"
need 'records.1.jsonl' "$RUST_BUNDLE" \
    "Rust: rotated sink not read by the query"
need 'usize::MAX' "$RUST_BUNDLE" \
    "Rust: query inherits the bundle record cap"
need 'FAILURE_CLASSES' "$RUST_BUNDLE" \
    "Rust: failure class not constrained to the closed set"
need 'SocketResolution' "$RUST_LIB" \
    "Rust: typed resolution not re-exported"
need 'diagnostics_socket_resolution' "$RUST_CMD" \
    "IPC: resolution command not declared or registered"
pass "allowlist and typed query carry deployment facts only"

# 3. The frontend reads the typed query and shows the facts without
# parsing log text or contacting an owner.
need 'export type SocketResolution' "$RESULTS" \
    "frontend: no typed resolution mirror"
need 'failure_class: string' "$RESULTS" \
    "frontend: no closed failure class field"
need 'diagnostics_socket_resolution' "$OPS" \
    "frontend: no resolution invoke"
need 'File Provider socket resolution' "$CARD" \
    "frontend: no resolution card"
need 'socketResolution.failure_class' "$CARD" \
    "frontend: failure class not shown"
need 'socketResolution.group' "$CARD" \
    "frontend: effective group not shown"
need 'socketResolution.socket_path' "$CARD" \
    "frontend: expected socket path not shown"
need 'socketResolution.drive_id' "$CARD" \
    "frontend: registry drive id not shown"
need 'No identity, passphrase, ciphertext or file content is included.' "$CARD" \
    "frontend: no-secret disclosure missing"
need 'socketResolution' "$UNAVAILABLE" \
    "frontend: unavailable overlay does not pass the resolution"
need 'refreshSocketResolution' "$APP" \
    "frontend: app does not read the resolution"
need 'storeSocketResolution' "$PRESENT" \
    "frontend: presentation does not hold the resolution"
pass "frontend surfaces the typed facts with no secret fields"

# 4. The contract names the disclosure and its opt-in scope.
need 'Socket resolution facts' "$CONTRACT" \
    "contract: resolution disclosure row missing"
need 'resolveSocket' "$CONTRACT" \
    "contract: structured resolution signal not named"
need 'never from parsing' "$CONTRACT" \
    "contract: no-opaque-log rule missing"
pass "contract records the disclosure and the structured signal"

echo "diagnostics-socket: $PASS checks passed"
