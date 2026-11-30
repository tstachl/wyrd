# Gate task selection matrix

**Status: Operational.** This page says which automated test to run for a
given change. It does not own product behavior; the contracts in
`docs/contracts/` do.

All Linux VM work runs on Incus through gate tasks. macOS guests run on
Tart. Never bypass a harness with ad-hoc VM commands: gate owns the
Linux host, the shape, the lock and the evidence.

## The matrix

| Change touches | Run | What it proves | Why this one |
|---|---|---|---|
| Mount write path, commit boundaries, credential hardening, owner lifecycle, offline export, device/member flow, or the guest contract scripts | `gate task run guest-contract` | The full seven-step contract on one NixOS guest: init, local mount, the 39-case write matrix, member/device, export, live relay convergence, honest leave | One guest, its own in-guest relay; fastest full-path evidence |
| Sync protocol, peer roles, epochs, convergence, announcement handling, fault/partition phases, restart behavior | `gate task run convergence-e2e` | Two peers plus a relay: bidirectional convergence, serving restart, shutdown, and the fault phases 02–11 | Only suite with two guests and an external relay |
| `services.wyrd.drives` NixOS module, vault/mount declarations, boot activation, service supervision, exit-78 hold, Darwin launchd shape | `gate task run drive-supervision` | One provisioned guest with a declared vault and mount; controlled reboot proves units activate from persisted state | Supervision is the subject, not convergence |
| Mount internals that need real kernel FUSE or local networking, and the `#[ignore]`d libtests | `gate task run live-mount` | The live-mount libtests on peer-o | Only task that runs the harness; the package is baked into every peer-o image |
| macOS app, File Provider, onboarding views, drive Unlock/Unavailable UI, CloudStorage | Tart legs in `tests/macos/` | Packaged-app filesystem acceptance plus five UI legs on disposable macOS 27 clones | macOS VM technology is fixed by the guest, not by choice |
| Rust code, format contracts, CLI surface | `cargo fast-all`, `cargo nextest run`, shell suites in CI | Unit and contract checks on the host; no VM | Cheap, deterministic, runs on every PR |

Run the cheapest layer that covers the change first. A broad protocol
change often warrants both `guest-contract` and `convergence-e2e`: the first
proves the single-guest path, the second proves the multi-guest path.

## Before a run

- Treat E2E infrastructure as single occupancy. Check `gate task list`
  for live runs before launching; do not run two full suites at once.
- `gate task describe <name>` shows the declared shape. `gate task
  validate <name>` checks it against host caps. `gate task doctor <name>`
  reports host tools. All three are read-only.
- A task ships the exact checkout revision to the host. A new task, or a
  change to its declaration, needs human approver sign-off at that
  revision before launch; ask, do not assume a past approval carries over.
  Code-only revisions reuse the existing approval.
- `gate task run <name>` launches the whole suite. The task entries accept
  `--step` and `--host-leg`, but `gate task run` does not pass them through;
  use a host-side launch when a prefix is needed.

## After a run

- `gate task logs <name> [--follow]` streams one prefixed stream per file:
  provisioning, image build, host run, declared guest logs, console
  evidence and the unit journal. Filter a source with its `[<src>]: ` prefix.
- `gate task status <name>` reads the outcome. A unit that deactivated
  while the host still lists the run can report `unregistered-live`;
  inspect `gate task status` and `gate task logs` before anything else.
  `gate task stop <name>` clears a stale registration and tears down its
  instances; it never changes the recorded outcome.
- Evidence lives in the host run directory named by the status output.
  Pulled guest logs are under its `logs/` tree. Record the run id and the
  verdict in the PR; a bare "green" is not evidence.

## Adding or renaming a task

Declare the task in `gate.toml` with an `entryPoint`, `requires`, optional
`guest_log_dir`, and one `builds` entry per image. A different topology
owns a different entry, not a flag. Add the entry to the shape manifest so
approval binds its bytes, bake any guest scripts through
`nix/microvm/common.nix`, and update this matrix in the same change.

A rename changes the shape hash, so it needs fresh human approval and one
validation run at the new tip before merge.
