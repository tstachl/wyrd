#!/usr/bin/env bash
# tests/harness/test-registrar.sh — pin the File Provider domain
# registrar's add-only reconciliation and the WyrdDomainState status
# contract. Static assertions on main.swift only: no domains, no
# launchd job, no host state. Pure bash + python3, run it anywhere with
# `bash tests/harness/test-registrar.sh`. CI wiring belongs beside the
# other static harness stubs in .ngit/nix/workflows/default.nix.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
REGISTRAR="$ROOT/packaging/macos/domain-registrar/main.swift"

PASS=0
pass() { PASS=$((PASS + 1)); echo "  PASS: $1"; }
die() { echo "  FAIL: $1" >&2; exit 1; }

command -v python3 >/dev/null || { echo "SKIP: python3 is required"; exit 0; }
[[ -f "$REGISTRAR" ]] || die "registrar source missing at $REGISTRAR"

python3 - "$REGISTRAR" <<'PY'
import re
import sys

src = open(sys.argv[1], encoding="utf-8").read()
# Drop comments first: the add-only prose names the removed API.
code = "\n".join(re.sub(r"//.*$", "", line) for line in src.splitlines())


def need(text, why):
    if text not in code:
        raise AssertionError(why)


# 1. The registry stays add-only: no removal API and no filesystem
#    deletion of an alias or registry file. The add call must survive.
for banned in (
    "NSFileProviderManager.remove",
    "removeDomain",
    "removeAllDomains",
    "removeItem",
):
    if banned in code:
        raise AssertionError(f"registrar code contains a removal call: {banned}")
need("NSFileProviderManager.add(domain)", "registrar lost its add call")
PY
pass "registrar code is add-only (reported by the static checker)"

python3 - "$REGISTRAR" <<'PY'
import re
import sys

src = open(sys.argv[1], encoding="utf-8").read()
code = "\n".join(re.sub(r"//.*$", "", line) for line in src.splitlines())


def need(text, why):
    if text not in code:
        raise AssertionError(why)


# 2. Observation goes through the manager for the domain that was
#    read, with the existing bounded-wait helpers. No new sleep.
need("NSFileProviderManager(for: domain)", "manager for the registered domain is not resolved")
need("getUserVisibleURL(for: .rootContainer)", "user-visible URL is not observed")
need("Completion<Result<URL?, Error>>()", "visible URL read has no Completion")
if code.count("callbackTimeout()") < 2:
    raise AssertionError("domain and URL reads must each use callbackTimeout()")
need("sleep(5)", "the watch loop lost its five-second tick")
if re.search(r"sleep\s*\(\s*([6-9]|\d{2,})", code):
    raise AssertionError("watch loop gained a sleep longer than its interval")
PY
pass "getUserVisibleURL observation uses bounded waits"

python3 - "$REGISTRAR" <<'PY'
import re
import sys

src = open(sys.argv[1], encoding="utf-8").read()
code = "\n".join(re.sub(r"//.*$", "", line) for line in src.splitlines())


def need(text, why):
    if text not in code:
        raise AssertionError(why)


# 3. Status files live beside the aliases under a fixed directory,
#    one file per desired drive id, resolved through the App Group.
need('containerURL(', "App Group container is not resolved")
need(
    "forSecurityApplicationGroupIdentifier: AppGroup.identifier",
    "status container does not use AppGroup.identifier",
)
need('"WyrdDomainState"', "status directory name drifted")
need(r'appendingPathComponent("\(id).json")', "per-drive status file name drifted")
need("for (id, name) in desired", "statuses are not derived from the desired drives")
PY
pass "status path is WyrdDomainState/<drive-id>.json"

python3 - "$REGISTRAR" <<'PY'
import re
import sys

src = open(sys.argv[1], encoding="utf-8").read()
code = "\n".join(re.sub(r"//.*$", "", line) for line in src.splitlines())


def need(text, why):
    if text not in code:
        raise AssertionError(why)


# 4. The emitted JSON has exactly four fields in this order, with
#    `url` as a string or null and `name` as the registry value.
need(
    r'\"state\":\(jsonQuoted(state)),\"detail\":\(jsonQuoted(detail)),\"url\":\(urlValue),\"name\":\(jsonQuoted(name))',
    "JSON field order or field set drifted",
)
need('let urlValue = url.map(jsonQuoted) ?? "null"', "url no longer serialises to null")
need("let name: String", "status has no name field")

# 5. Three states with their exact contracts. Pending names the drive
#    from `desired`, ready requires an existing directory, and an
#    observation failure is unknown with a null url.
need('state: "ready"', "ready state string drifted")
need('state: "pending"', "pending state string drifted")
need('state: "unknown"', "unknown state string drifted")
need(
    r'detail: "Click Enable in Finder for \"\(name)\".",',
    "pending detail does not name the display drive",
)
need("isDirectory", "ready is not gated on an existing directory")
need(
    "contentsOfDirectory(atPath: url.path)",
    "ready does not probe that the domain root can be enumerated"
)

# 6. A failed domain read never becomes ready or pending: both the
#    error and timeout branches publish unknown for every drive.
need(
    'domains: .failure("timed out reading File Provider domains")',
    "domain read timeout does not publish unknown",
)
need("domains: .failure(reason)", "domain read error does not publish unknown")
need(
    "domains: .domains(observedDomains)",
    "a successful read does not publish statuses for the observed domains"
)
need(
    'DomainStatus(state: "unknown", detail: readFailure, url: nil, name: name)',
    "read failure is not mapped to unknown with a null url",
)
PY
pass "JSON contract pins state, detail, url and name"

echo "registrar: $PASS checks passed"
