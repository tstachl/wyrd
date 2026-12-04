# First-run identity ensure (v0.4)

Status: normative for the v0.4 first-run implementation. Frozen
from `planning/v0.4/first-run-identity-onboarding-DRAFT.md` v5
(local working draft, not tracked); this file is the canonical
home the implementation and its fixtures cite.

## Decisions

- The device identity is ensured inline in the first drive
  create (or join), never as a standalone wizard. Where no verified
  identity exists, the Add drive page opens with the identity step
  above the drive decision: create (generate or choose a passphrase,
  write-down proof, recovery acknowledgement, atomic commit) or
  restore (pick files, verify, adopt) — the same backend boundary
  and the same gates the wizard carried, minus the stages. The
  drive actions stay blocked until the step verifies; the verified
  identity then seeds the first drive. Quitting the step discards
  back to the start: nothing commits before the explicit finish.
- The identity step persists the device identity + passphrase
  files on this device (0600, owner-only, never overwrite). Managed
  drives provision into the OS credential store by default: the
  store item exists, so the service manager starts and restarts the
  owner within the login session without interaction and the device
  remembers — with no passphrase file on disk for the manager to
  read. The owner is intended to be bounded by the login session
  (see `docs/contracts/desktop-lifecycle.md`): logout stops it
  subject to OS teardown, and the next login makes an enabled drive
  eligible to start again.
- The credential-store choice is surfaced in the identity step
  with the OS credential store preselected: new drives unlock at
  login with no passphrase file on disk, seeded from the verified
  identity. Credential files stay for operator deployments. The
  backend contract (seeding rule, either/or invariant) is unchanged.
  The file-backed posture stays supported for
  operator-provisioned deployments (the drive passphrase file
  exists and the service definition names it). The per-session
  posture persists no drive passphrase file and renders no
  service definition, so the drive is locked-until-unlock from
  registration — reboot, explicit lock, or stopping the drive
  relocks it (quitting the app leaves a running session drive
  unlocked: quit never locks, per
  `docs/contracts/desktop-lifecycle.md`), and only a typed
  passphrase opens it for the session — including for
  store-backed drives, where unlock loads the store identity and
  the operator types the session passphrase. The mandate
  below (write-down proof, backup acknowledgement, never overwrite,
  read-back) binds in both postures. Migrating an existing
  file-backed drive to the store is `wyrd drive
  migrate-credentials` followed by `drive reconfigure` to reinstall
  the service definition (per
  `docs/contracts/credential-loading.md`).
- Terminology is always "this device's identity", never "your
  identity". Entry is named "Restore from backup" (never Import,
  never a Recommended nudge). The passphrase section keeps its
  name; the relaunch verb keeps Unlock. Generation is preselected.
- T14 halves, DeviceId display, raw nsec/hex, and QR codes never
  appear in this flow. "Removed" is the word; "retired" never
  appears.
- The first-run gate also reads drive presence, not only credential
  paths. A drive set up outside the shell — created by the CLI with
  explicit credential files, with a live owner and a File Provider
  domain — is discovered through the drive registry and the App
  Group `Sockets/by-drive/*.label` aliases. The gate then offers
  adoption instead of a welcome guide that invites a second
  identity. Adoption uses the existing verify-and-record boundary,
  generates no credential, and rewrites no registry entry. An
  unreadable discovery input stays an explicit retry state.

## Security boundary (non-negotiable copy constraint)

A 0600 file stops other unprivileged local users. It does not
stop same-user malware, a compromised session, processes with the
user's file access, or anyone holding an unencrypted backup. With
the passphrase remembered on disk, someone holding both
credential files holds everything. The UI states the
on-this-device / on-another-device split plainly and never
implies the remembered passphrase authenticates anyone or stops
same-user attackers:

- On this device: Wyrd remembers the passphrase; the files are
  accessible to the user account; full-disk encryption and the
  login are the actual protection.
- On another device: the backed-up identity files plus the
  passphrase restore the identity.

## Flow (identity ensure, then the drive)

There is no standalone wizard. The first drive create (or join)
carries an identity step above the drive decision; the drive
actions stay blocked until it verifies:

```
Add drive
 \- Device identity (first run only): create or restore, then verify
     \- Create: passphrase (generate or choose) -> write-down proof ->
        recovery acknowledgement -> atomic commit
     \- Restore: pick files -> verify -> adopt
 \- Create a drive / Join with an invitation (unchanged once verified)
```

Back always allowed; the drive actions validate on press with
helper text (never greyed-out silence). Discarding the identity
step resets it: the identity is not saved yet and anything
generated dies with the session. No progress stages — one card,
sections unlocking in order.

### Identity

"This device needs its own identity to join drives." Choices:
"Create a new identity for this device." / "Restore from backup".
Before it, the mental model: the identity's two parts (identity
key: generated randomly, cannot be recreated from the passphrase;
unlock passphrase: protects access, does not replace or recover
the key), "You need both", and the on-device / on-another-device
split above.

Generation happens in the CLI, never in the UI or the desktop
backend: the passphrase is minted for display in the passphrase
section (`identity new-passphrase`) and held in memory; the
identity scalar is minted in-process by `identity commit` at the
step's finish and never leaves the CLI. Nothing is written before
the finish. No public identifier, no copy button.

### Restore

"Choose the files belonging to the identity you want to restore
on this machine." Plus the cloning rule: "A second device that
stays in use needs its own identity". No paste-a-secret textbox:
paths only. Wrong-passphrase vs damaged-file is one combined
message (OD-24-D) — the UI never promises a distinction the
contract forbids. Clone-vs-replace: two live machines holding the
same secret are one device (same DeviceId, shared fate); a
removed key can never be re-admitted.

### Passphrase

"Choose a passphrase": Generate one for me / Choose my own.
"This device will remember it so you don't type it each launch.
Short passphrases can be guessed if someone gets a copy of your
files — 12 characters is the floor; longer is better."
Generated branch (inline, visible until Finish commits): "Your
generated passphrase — generated locally on this device", Copy
for the password manager, Generate another. "Write it down or
save it somewhere safe: this copy is for a new machine or a
reinstall." Clipboard clears best-effort where the platform
allows; the stored copy is the backup, not the clipboard.

### Recovery (two layers)

Primary (always shown): "Wyrd cannot recover this device's
identity for you. To restore it, you need a backup of your
identity files and your passphrase. If you lose either one,
Wyrd cannot restore your identity. Keep your identity files and
passphrase in separate places." The path shown pre-commit is the
*intended* location, labeled created-on-finish — never presented
as an existing file.

Expandable detail: restoring the identity alone doesn't bring
back drive contents (need a surviving copy or a fresh
invitation); a removed identity cannot regain access (that drive
needs a new admitted identity); guardian recovery is planned for
a later release.

Either/or nuance: the fatal case is the *backup* pair. An
existing installation keeps working on its remembered credential
even if the user forgets the passphrase; restoration anywhere
else needs both backups.

One acknowledgement checkbox covering both the stored-passphrase
confirmation and the comprehension statement, plus a confirm entry:
the recovery section asks the person to re-type the passphrase from
their stored copy, and the step's finish refuses where it does not
match the effective passphrase ("That does not match the passphrase
— check your stored copy and re-type it."). The confirm proves the
stored copy is right before anything commits — a mismatch means the
backup is wrong, never the commit. The finish validates on press.

### Verified

The step collapses to a summary once the pair verifies:
"Identity files — Stored on this device" with the actual paths
and Show in Finder. Created-vs-backed-up stays explicit: showing
the folder claims no backup. No recovery/backup status beyond the
confirm-entry match — backup is acknowledged and matched, never
independently verified. The drive form below unblocks; creating
the first drive is the rest of first run.

## Commit boundary

1. Generate or validate identity in memory.
2. Choose and validate the passphrase.
3. Display the generated passphrase where applicable.
4. Explain recovery, obtain acknowledgement.
5. Explicitly commit credential files atomically (0700 dirs, 0600
   files, O_NOFOLLOW, never overwrite an existing file).
6. Read back through the production hardened reader, both files.
7. Record the pair as adopted (so the gate and later launches
   resolve it), then report success.

No verified identity state exists before step 6 passes.
Discarding the step before step 5 leaves nothing behind. Failure
at 5–6 is a designed state: inline error, retry from retained
memory, passphrase never persisted by a failed commit. Secrets
travel as file paths, never as argv contents; the two documented
passphrase transits (write-down display, stdin-pipe commit) are
the onboarding exception recorded in `desktop-shell.md`.

## Entry and broken-identity states

| Condition | Experience |
|---|---|
| No identity exists | Add drive with the identity step above the drive decision |
| Valid identity exists | Unlock (automatic where remembered), then Drives |
| Exists but permissions wrong | Device identity section in settings: human-first copy, Fix-guidance, Verify again, Choose different files, technical detail expandable. At first run (no settings yet) the identity step's fix mode offers the same adopt-or-create-new choice inline |
| Exists but format invalid | Settings repair-or-restore, same pattern; single combined passphrase/damage message |
| Incomplete (one file missing) | First run: the identity step names the state and offers adopt-a-pair or create-new. Later: the settings section |
| Helper missing or mismatched (`versionmismatch` from the gate, including an unbuilt sibling CLI) | Pairing state, never a credential verdict: own headline, reinstall/build fix, Verify again only — no file choosing, no new identity, credential paths not shown |
| Gate unreadable (transport, unusable paths) | Explicit unknown state with Retry, never an open gate |
| Drive found outside this shell (live owner or registered drive, credential files not at the shell's defaults) | Adopt: name the discovered drive and ask for the identity file and passphrase file it uses. Verify and record the pair through `onboardingAdopt`; no new identity is generated and no registry entry is rewritten. |
| Discovery input unreadable on a credential-free device | Explicit unknown state with Retry — never welcome, never a silent fresh-device decision |

Never let an inaccessible identity silently become an invitation
to generate. A new identity from a broken state requires explicit
destructive confirmation stating preservation (old file kept
where it is, never overwritten) and consequence (old drives will
not recognize the new device). The adopted record is what makes
the new pair stick: without it the next launch re-enters Repair
against the old defaults.
