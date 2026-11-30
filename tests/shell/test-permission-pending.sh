#!/usr/bin/env bash
# tests/shell/test-permission-pending.sh — pin the cross-crate
# signal for a bootstrap whose owner socket was never observed. The
# daemon classifies socket absence apart from a definite socket
# refusal; the CLI gives that class a dedicated exit code; the
# desktop maps the code to a named result without parsing CLI text;
# the frontend renders an actionable pending state. Pure bash, so a
# clean checkout can verify the contract without node_modules.
#
# Run anywhere: `bash tests/shell/test-permission-pending.sh`.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

PASS=0
pass() { PASS=$((PASS + 1)); echo "  PASS: $1"; }
die() { echo "  FAIL: $1" >&2; exit 1; }
need() { grep -F >/dev/null "$1" "$2" || die "$3"; }

CLI_LIB="$ROOT/crates/wyrd-cli/src/lib.rs"
CLI_BOOTSTRAP="$ROOT/crates/wyrd-cli/src/commands/bootstrap.rs"
DAEMON="$ROOT/crates/wyrd-daemon/src/bootstrap/provision.rs"
DESKTOP_MOD="$ROOT/crates/wyrd-desktop/src/provision/mod.rs"
DESKTOP_PROCESS="$ROOT/crates/wyrd-desktop/src/provision/process.rs"
DESKTOP_REOBSERVE="$ROOT/crates/wyrd-desktop/src/provision/reobserve.rs"
DESKTOP_COMMANDS="$ROOT/crates/wyrd-desktop/src/commands/provision.rs"
RESULTS="$ROOT/apps/desktop/src/lib/ipc/results.ts"
FORMAT="$ROOT/apps/desktop/src/lib/views/format.ts"
APP="$ROOT/apps/desktop/src/App.svelte"
CLI_DOC="$ROOT/docs/design/cli.md"
SHELL_DOC="$ROOT/docs/design/desktop-shell.md"

# 1. The daemon distinguishes an unobserved socket from a definite
#    socket answer. Only the former can be a pending consent wait.
need 'VerifySocketAbsent,' "$DAEMON" "daemon: socket-absence kind missing"
need 'ProvisionFailureKind::VerifySocketAbsent,' "$DAEMON" \
    "daemon: socket wait does not emit the absence kind"
pass "the daemon separates socket absence from a definite socket answer"

# 2. The CLI owns the dedicated exit code and maps it only where a
#    consent prompt can hold the owner back. The platform is an
#    explicit input so the mapping is testable on every host.
need 'pub const EXIT_PROVISION_PERMISSION_PENDING: i32 = 79;' "$CLI_LIB" \
    "cli: permission-pending exit code missing"
need 'CliError::ProvisionPermissionPending { .. } => EXIT_PROVISION_PERMISSION_PENDING,' "$CLI_LIB" \
    "cli: error vocabulary does not map to the exit code"
need 'provision_permission_pending(kind, cfg!(target_os = "macos"), manage_service)' "$CLI_BOOTSTRAP" \
    "cli: bootstrap does not use the platform-gated managed-owner mapping"
need 'manage_service && is_macos && matches!(kind, ProvisionFailureKind::VerifySocketAbsent)' "$CLI_BOOTSTRAP" \
    "cli: mapping is not restricted to a managed macOS socket absence"
need 'report_bootstrap(report, manage_service)' "$CLI_BOOTSTRAP" \
    "cli: report path does not know whether an owner was launched"
pass "the CLI emits exit 79 only for a managed-owner macOS consent wait"

# 3. The desktop reads the code alone. No CLI text is parsed into a
#    lifecycle fact; the result stays an operation outcome.
need 'pub const EXIT_PERMISSION_PENDING: i32 = 79;' "$DESKTOP_MOD" \
    "desktop: exit 79 constant missing"
need 'PermissionPending {' "$DESKTOP_MOD" "desktop: result variant missing"
need 'code == EXIT_PERMISSION_PENDING' "$DESKTOP_PROCESS" \
    "desktop: exit code is not mapped to the result"
need 'ProvisionResult::PermissionPending { detail }' "$DESKTOP_PROCESS" \
    "desktop: pending result is not produced"
pass "the desktop maps exit 79 to a named result without parsing text"

# 4. The frontend mirrors the variant and names the actionable step.
need 'result: "permissionpending"' "$RESULTS" "frontend: IPC mirror missing"
need 'Waiting on the owner socket (exit 79)' "$FORMAT" \
    "frontend: no actionable pending copy"
need 'if macOS is asking for permission, accept the request' "$FORMAT" \
    "frontend: copy does not name the consent step"
need 'case "permissionpending":' "$APP" \
    "frontend: the pending outcome never reaches the refused banner"
pass "the frontend renders an actionable pending state"

# 5. Both design docs record the code; the docs must not describe a
#    two-code adapter whose CLI emits a third.
need 'exits 79' "$CLI_DOC" "cli.md: exit 79 not documented"
need '79 bootstrap owner-socket absent' "$SHELL_DOC" \
    "desktop-shell.md: exit 79 not documented"
pass "the design docs record the dedicated exit code"

# 6. After the pending outcome the adapter keeps observing for one
#    bounded window through the membership path — reads only, never
#    a CLI re-run — and only the pending outcome earns the wait.
need 'pub const PENDING_REOBSERVE_WINDOW: Duration = Duration::from_secs(30);' "$DESKTOP_REOBSERVE" \
    "desktop: re-observe window missing or unbounded"
need 'pub const PENDING_REOBSERVE_INTERVAL: Duration = Duration::from_millis(200);' "$DESKTOP_REOBSERVE" \
    "desktop: re-observe interval missing"
need 'pub fn await_pending_owner(' "$DESKTOP_REOBSERVE" \
    "desktop: injectable re-observe loop missing"
need 'pub fn should_reobserve(' "$DESKTOP_REOBSERVE" \
    "desktop: pending-only re-observe gate missing"
need 'should_reobserve(&outcome.result)' "$DESKTOP_COMMANDS" \
    "desktop: run_provision does not gate the wait on the pending outcome"
need 'await_pending_owner(' "$DESKTOP_COMMANDS" \
    "desktop: run_provision does not wait on a pending outcome"
need 'observe_membership(&pending_dir).is_some()' "$DESKTOP_COMMANDS" \
    "desktop: the wait does not probe through the membership path"
pass "the adapter re-observes a pending bootstrap for one bounded window"

echo "permission-pending: $PASS checks passed"
