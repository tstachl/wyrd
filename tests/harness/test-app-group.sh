#!/usr/bin/env bash
# tests/harness/test-app-group.sh — pin the one App Group source of
# truth and the two deployment refusals. Pure bash: no host, no nix,
# no macOS VM. Wired into the CI shell-tests job beside the other
# static harness stubs.
#
# Run anywhere: `bash tests/harness/test-app-group.sh`.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

PASS=0
pass() { PASS=$((PASS + 1)); echo "  PASS: $1"; }
die() { echo "  FAIL: $1" >&2; exit 1; }
need() { grep -F >/dev/null "$1" "$2" || die "$3"; }

SETTINGS="$ROOT/crates/wyrd-settings/src/lib.rs"
VALIDATION="$ROOT/crates/wyrd-settings/src/app_group_validation.rs"
BUILD="$ROOT/crates/wyrd-settings/build.rs"
HELPER="$ROOT/packaging/macos/app-group.sh"
SWIFT="$ROOT/packaging/macos/fileprovider/Sources/AppGroup.swift"
PREFLIGHT="$ROOT/crates/wyrd-cli/src/preflight.rs"
DAEMON="$ROOT/crates/wyrd-cli/src/lib.rs"
DAEMON_SETTINGS="$ROOT/crates/wyrd-daemon/src/settings.rs"
BIND="$ROOT/crates/wyrd-daemon/src/owner/server/service.rs"
GROUP='dev.group.md.enesis.wyrd'

# 1. No team-specific id is committed as a default, anywhere. A team
# id is a personal deployment input supplied at build or run time.
# Split the literal so this guard does not match its own source.
TEAM='JU2''RFHWQPH'
if grep -RIn >/dev/null 2>&1 "$TEAM" \
    "$ROOT/crates" "$ROOT/packaging/macos" "$ROOT/tests/harness" \
    "$ROOT/docs/contracts" "$ROOT/docs/design"; then
    die "a team-specific App Group id is still committed"
fi
need "WYRD_APP_GROUP_DEFAULT='$GROUP'" "$HELPER" \
    "app-group.sh: generic default drifted"
need "const DEFAULT_GROUP: &str = \"$GROUP\"" "$BUILD" \
    "build.rs: generic default drifted"
need "static let defaultIdentifier = \"$GROUP\"" "$SWIFT" \
    "AppGroup.swift: generic default drifted"
need "_ => \"$GROUP\"" "$SETTINGS" \
    "wyrd-settings: generic fallback drifted"
pass "no team-specific default is committed in code or pins"

# 2. One Rust accessor remains the effective group for every Rust
# consumer; the Swift helper is the single Apple-facing one.
need 'pub fn app_group_identifier() -> String' "$SETTINGS" \
    "wyrd-settings: effective accessor missing"
need 'groupIdentifier = AppGroup.identifier' \
    "$ROOT/packaging/macos/fileprovider/Sources/SocketConfig.swift" \
    "appex: group identifier does not use the one accessor"
need 'groupIdentifier = AppGroup.identifier' \
    "$ROOT/packaging/macos/fileprovider/Sources/SocketProbe.swift" \
    "appex probe: group identifier does not use the one accessor"
need 'app_group_identifier()' \
    "$ROOT/crates/wyrd-desktop/src/diagnostics_bundle.rs" \
    "diagnostics: export path does not use the accessor"
need 'AppGroup.identifier' \
    "$ROOT/packaging/macos/domain-registrar/main.swift" \
    "registrar: group does not use the one accessor"
pass "CLI, appex, registrar and diagnostics use the one accessor"

# 3. Runtime agreement: the shared daemon helper reads the appex plist
# from the running binary's bundle, and both the CLI preflight and the
# production group bind call it. The bind point is the enforcement:
# unlock, store-backed bootstrap, wyrd-host and direct composition all
# reach it, so no owner path can skip the refusal.
need 'fn appex_info_plist_from_exe' "$DAEMON_SETTINGS" \
    "daemon: no appex plist locator"
need 'fn validate_running_deployment' "$DAEMON_SETTINGS" \
    "daemon: no shared validation helper"
need 'validate_deployment(&group, rendered, home.as_deref(), drive_hex)' "$DAEMON_SETTINGS" \
    "daemon: helper does not delegate to the pure validator"
need 'validate_running_deployment(' "$BIND" \
    "production group bind: validation not called"
need 'fileprovider_socket_fingerprint()' "$BIND" \
    "production group bind: budget does not use the bound path"
need 'fn app_group_preflight' "$PREFLIGHT" \
    "preflight: no early App Group validation hook"
need 'validate_running_deployment(&wyrd_daemon::representative_fingerprint())' "$PREFLIGHT" \
    "preflight: does not call the shared validator"
need 'CliError::AppGroup' "$PREFLIGHT" \
    "preflight: refusal not mapped to a CLI error"
need 'app_group_preflight()?' "$DAEMON" \
    "command dispatch: preflight not run before serving"
need 'pub struct GroupMismatch' "$VALIDATION" \
    "validation: no typed mismatch"
need 'App Group mismatch: this CLI uses' "$VALIDATION" \
    "validation: mismatch error does not name both values"
need 'Rebuild and reinstall both' "$VALIDATION" \
    "validation: mismatch error has no remediation"
pass "a CLI/appex disagreement refuses with both values named"

# 4. Socket budget: the bound fingerprint socket path is measured
# against sun_path and a refusal names the path and its length.
need 'pub const SUN_PATH_LIMIT: usize = 104' "$VALIDATION" \
    "validation: sun_path budget missing"
need 'pub const FINGERPRINT_HEX_LEN: usize = 16' "$VALIDATION" \
    "validation: bound path fingerprint length missing"
need 'pub fn validate_socket_budget' "$VALIDATION" \
    "validation: budget check missing"
need 'Sockets' "$VALIDATION" \
    "validation: bound socket path shape missing"
need 'App Group socket path is {len} bytes (limit {limit}): {path}' "$VALIDATION" \
    "validation: budget error does not name path and length"
need 'Shorten WYRD_APP_GROUP' "$VALIDATION" \
    "validation: budget error has no remediation"
pass "a socket over budget refuses with path and length"

echo "app-group: $PASS checks passed"
