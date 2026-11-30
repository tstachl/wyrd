# Test tree

Folders are named for the job they do. `docs/testing/gate-tasks.md` says
which task to run for a change. No script here is a second copy of another
folder's coverage.

| Folder | Job | Called by |
|---|---|---|
| `convergence/` | Multi-peer convergence and the live-mount evidence leg: gate entry, bats phases 01–11, guest-side legs, owner-socket client | `convergence-e2e` and `live-mount` gate tasks |
| `drive/` | Drive-service supervision on a provisioned guest, plus the macOS launchd mirror leg | `drive-supervision` gate task; the launchd leg runs by hand from the checkout |
| `guest-contract/` | Full seven-step contract in one guest: init, local mount, write matrix, member/device, export, relay convergence, leave | `guest-contract` gate task |
| `macos/` | Packaged-app filesystem acceptance and five UI legs on disposable macOS guests | `run-acceptance.sh` on a host with Tart; not a gate task |
| `shell/` | Stub unit suites for harness grammar and declarations, plus helpers shared by guest scripts | CI shell workflow; the helpers are also baked into guest images |

## Naming rules

- A folder name says what is tested, not which runner executes it.
- A gate task name says the job, not the suite that produced it. The
  declarations live in `gate.toml`.
- Script names say their role. A script baked into a guest keeps one name
  in the checkout and in `/etc/wyrd-tests`, so the shape pin and the
  harness test can find it by basename.

## Changing this tree

A path or task rename touches more than the folder:

1. `gate.toml` entry points and the task declarations.
2. `.ngit/nix/workflows/default.nix` suite list.
3. `nix/microvm/shape-manifest.sh` pins and `locate()` homes.
4. `nix/microvm/common.nix` baked-script paths.
5. This README and `docs/testing/gate-tasks.md`.

A rename changes the shape hash. The renamed tasks need fresh approver
sign-off and one validation run at the new tip before merge.
