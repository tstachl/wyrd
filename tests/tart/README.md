# macOS File Provider acceptance scenario (Tart)

This scenario runs the packaged-app filesystem acceptance test on a real macOS
27 guest. It is deliberately separate from the Linux/FUSE suite in
`tests/guest-contract`: File Provider callbacks, App Group containers and Finder's
CloudStorage mount cannot be exercised by the Linux path.

Tart owns the VM lifecycle. The patched Lima fork and its GUI DMG installer
are gone; see the migration issue for why.

## Files

- `run-acceptance.sh` — host half. Clones the golden VM, boots it, waits for
  a deterministic baseline, deploys the exact build artifact over SSH,
  registers the appex, creates a fresh drive, runs the guest driver, copies
  evidence back and destroys the clone. `--show-gui` leaves the VM window
  visible; `--keep` leaves the clone for debugging.
- `filesystem-acceptance.sh` — guest half, moved unchanged from the Lima leg:
  Finder AppleScript navigation and filesystem operations with per-step
  assertions, owner-view verification via the Wyrd CLI, and an app+owner
  restart subset.

## Golden image (one-time)

The golden VM must contain the account, an Aqua login session, SSH, the TCC /
PPPC grants and the test prerequisites — and **no Wyrd File Provider domains
or registry state**. Seeding domains hides the disabled-domain product gap and
produces false passes.

1. Pull the macOS 27 base image. Its build script pre-seeds TCC grants for
   `sshd-keygen-wrapper` (Accessibility, ScreenCapture, PostEvent and Apple
   Events to System Events) and for the Tart Guest Agent, and configures
   auto-login as `admin` / `admin`:

   ```sh
   tart pull ghcr.io/cirruslabs/macos-golden-gate-base:latest
   tart clone ghcr.io/cirruslabs/macos-golden-gate-base:latest wyrd-macos-golden
   tart run wyrd-macos-golden
   ```

2. Approve the remaining Apple Events prompt once: over SSH, run

   ```sh
   osascript -e 'tell application "Finder" to get name of front window'
   ```

   and click **Allow** in the guest window. On macOS 27 this grant is written
   to the per-user TCC database in the `ProtectedSystem` container. Tart
   clones inherit it: a fresh clone runs both Finder and System Events
   AppleScript with no prompt. Verify this explicitly — loss of the grant is
   a baseline failure, not something a run should repair.

3. `tart stop wyrd-macos-golden`. Do not install Wyrd in the golden image.

Local alternative: `tart create <name> --from-ipsw latest` then
`tart run <name> --provisioning-opts fullName=Wyrd-Acceptance,username=wyrd,password=wyrd-acceptance,logsInAutomatically=true,enablesRemoteLogin=true`.
Apple's `VZMacGuestProvisioningOptions` handles first boot on macOS 27; the
value for `fullName` must not contain a comma, which separates options. This
path was verified to produce a logged-in Aqua session, but it does not carry
the pre-seeded TCC grants, so the Cirrus base remains the preferred golden.

## Run

```sh
WYRD_APP_GROUP=<team-prefixed-short-group> \
  ./tests/tart/run-acceptance.sh \
    --app /path/to/rc-stage/Wyrd.app \
    --revision <git-sha>
```

Use a short, team-prefixed group: a long group plus a long home path makes the
owner's AF_UNIX socket path exceed macOS's 104-byte limit. The team
identifier is a local deployment input and is never checked in.

The runner refuses to claim a pass if the baseline check fails, keeps the
clone alive on failure until the trap destroys it, and records the appex hash,
create mode and the `Connected` precondition in `metadata.json`. A run with
`Connected=false` does **not** claim the acceptance issue's full pass, even
when every filesystem check succeeds; that flag remains a product issue.

## Caveats

- A usable CloudStorage mount and real Finder writes are verified. The domain
  plist's `Connected` flag has stayed `false` even on successful runs.
- mtime-only `update-item` stale-base refusals can produce `-2005` lines that
  macOS re-drives; file create/rename/move/delete must produce none.
- Apple allows two macOS VMs to run at once. Stop one before starting a third.
