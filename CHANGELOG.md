# Changelog

All notable changes to Wyrd are documented here, following [Keep a
Changelog](https://keepachangelog.com/en/1.1.0/). `ngit release publish`
extracts release notes from the level-two section matching the release
version, so each release renames `[Unreleased]` below to its version.

## Compatibility first

The number that decides whether two builds interoperate is the **on-disk
format version**, not the app version. Every envelope carries it
(`wyrd_format::envelope::VERSION`, currently `0x00` = v0); a build rejects
envelopes it does not understand. Newer formats arrive as additive
representations alongside the old ones — or, when a genuine break is
unavoidable, as a snapshot-producing migration — never as in-place rewrites:
old representations stay readable for at least one full release window (see
`docs/contracts/upgrade-contract.md` for the full upgrade rules). Until 1.0, assume **every**
alpha can change the format, the trust protocol, and the CLI: drives created
by one alpha may not open under the next, and the release notes for each
version say exactly what changed.

v0.3.0-alpha notes: no on-disk drive/store format break. The envelope
version is unchanged (`0x00` = v0), and a drive created by v0.2.0-alpha
opens under this build — proven by the previous-release fixture replay
(`upgrade_previous_release_store_replays`). Two fail-closed hardenings
refuse bytes outside any live drive: capabilities naming an off-curve
device no longer decode (durable replay reads the commit as corrupt
rather than installing it; genuine device ids are valid curve points, so
no real v0.2 store contains one), and bootstrap invitation seals now bind
the envelope version and the ephemeral key into the AAD, so seals minted
by older builds (including v0.2.0-alpha) are refused by design. Pairing
is transient — no drive data is affected.

## [Unreleased]

### Added

- Platform-neutral credential-loading boundary
  (`docs/contracts/credential-loading.md`,
  `nostr:nevent1qqsv3cm6pj4xttk9ekcw87sjrgq4lkyavvkf5y2vx06zdgs50qje8hgpz9mhxue69uhkwunpwdczuap49eehgv0uac9`):
  the loader trait and failure taxonomy live beside the secret
  type in `wyrd-sync::keys`, and the CLI file backend conforms
  to it with identical wording and exit codes. The OS
  credential-store backend is specified there and implemented
  by the entry below (reads at the loader; selectors follow).

- OS credential-store backends behind the loader boundary
  (`nostr:nevent1qqs2mmdv6cnl7hjfpmkvn2jhc5lfcypshc87uuja26l0ne8xvp2qf4qpz9mhxue69uhkwunpwdczuap49eehgs5kx24`):
  the `wyrd-credential-store` leaf crate implements
  `CredentialRef::OsStore` reads — Keychain on macOS, Secret
  Service on Linux — through the same failure taxonomy, with no
  fallback between backends. Reads are integrated at the loader
  (the CLI dispatches store references to the new backend);
  production reference selectors (flag, config key, service
  definition) and registration-time Keychain access arrive with
  the desktop-wiring slice. Provisioning, replacement, deletion,
  and migration are specified there and implemented by the entry
  below.

- Failure-safe migration from file credentials to the OS
  credential store
  (`nostr:nevent1qqsytuswfeupvrthe6qzyr05eup9ex79ervqu8g02mk9kfxmqdnhxngpz9mhxue69uhkwunpwdczuap49eehg5r3x6m`):
  the loader trait carries the write half (provision, replace,
  delete under the commit boundary: write, read back, compare),
  both backends implement it (the file backend with backup-guarded
  replacement, the store backend in the contract's canonical
  encoding), and `wyrd drive migrate-credentials` runs the six
  gated steps — read and validate the files, store, verify the
  owner retrieves, rewrite the drive configuration to the store
  reference (`credential_backend` plus `credential_account`: one
  backend per drive), verify the owner opens the existing
  keystore, and only then retire the files. Re-runs converge and
  a completed migration re-verifies; a differing store item
  refuses rather than overwriting. The owner/drive read paths
  honor a migrated configuration; create/join provisioning into
  the store, service-definition re-rendering, store session
  unlock, and registration-time Keychain access arrive with the
  desktop-wiring slice.

- Desktop application lifecycle contract
  (`docs/contracts/desktop-lifecycle.md`, supersedes
  `nostr:nevent1qqs2v8cey0fgkyyqfnyeg66qckky5887n7p43k6mahvr3q66typg65spz9mhxue69uhkwunpwdczuap49eehg870au2`):
  closing the last window quits on macOS and Linux (Windows deferred
  with the platform); a Dock, Spotlight or launcher start is a fresh
  process that re-reads the registry and re-probes each drive's socket.
  Clean termination affects no owner:
  service-backed owners keep their OS-manager parent, session-backed
  owners keep running, and relaunch reattaches without a passphrase —
  quit never locks. Only an explicit lock kills an app-spawned
  session owner and scrubs its secret. The contract states the
  30-second IPC drain, the dirty-quit reconcile-before-retry rule,
  and the post-quit threat model (what stays alive, what secret
  material remains accessible).

- In-UI owner recovery with per-drive service states
  (`nostr:nevent1qqsr74fdjmr6hza7wsmgnj9wlp8w94nfrzyd8mfr2ryuufx7yyg708gpz9mhxue69uhkwunpwdczuap49eehgj6rmyj`):
  the desktop's unavailable screen distinguishes the three causes
  (service definition not installed, installed but stopped, running
  but socket-absent) beside the transport verdict and offers the
  matching recovery through the constrained CLI adapter — Start the
  installed agent (new `wyrd drive <dir> service-start`: start the
  existing definition without touching its login-start preference,
  verify the socket, no keystore, no
  credentials) or Reinstall the definition (existing `drive
  reconfigure` keeping relays and mode). Never auto-start; refused
  recoveries report their outcome on the screen; dev builds without
  managed pieces say so instead of a dead Retry.

- Per-drive auto-start toggle
  (`nostr:nevent1qqs2psl57a4xgd6valvnc8j2t2f6ymsafny245upu0uvg0675sljycgpz9mhxue69uhkwunpwdczuap49eehg8aer9s`):
  one toggle per managed drive ("Start drive service at login")
  recording the login-start preference with the service manager
  without starting anything (`wyrd drive <dir> service-enable` /
  `service-disable`, the latter stopping now but keeping the
  definition). Enablement is observed independently of lifecycle
  (Enabled/Disabled/Unknown, never inferred from loaded state),
  starting never enables, and the preference never implies the
  owner answered. Managed drives only.

- Read-only conflict inspector for File Provider (File Provider
  Stage 3, sub-PR 3, OD-17-B,
  `nostr:nevent1qqs869cm9h882c5nzkfdkdynhw87xkujhasfcsztxj32qfw36j8w0vcpz9mhxue69uhkwunpwdczuap49eehg4glfve`):
  one synthetic read-only report file per conflicted path
  (`<name>.wyrd-conflict.txt`), keyed by drive plus logical
  location, labelled by head snapshot id plus authoring
  timestamp, hydrated from generated text only. No new owner
  mutation operation, no resolution authoring: mutations through
  the inspector fail closed, and reports disappear only when the
  drive state changes. Conflict versions carry the head
  timestamp on the wire (defaulted on parse). Proven by the
  Harness against a two-version stub conflict (plus TSan).

- Live File Provider mutation callbacks (File Provider Stage 3,
  sub-PR 2,
  `nostr:nevent1qqs82n3y0m2f0sdg97qlnz2e40jvxsthjg9k420hw9dyj9c0alvn9gqpz9mhxue69uhkwunpwdczuap49eehg2qcvct`):
  create/modify/delete run through the owner's single queue with
  identity preconditions — capture-parent + CreateFile + CommitFile
  for files (empty supported, `.DS_Store` excluded), Mkdir for
  directories, whole-content CommitFile with baseVersion check for
  modifies, `noReplace` Rename for moves, Unlink/Rmdir for
  permanent deletes (no trash model). `AlreadyExists` renders
  `filenameCollision`, `DirectoryNotEmpty` is preserved,
  `StaleParent` recaptures once, unconfirmed submits reconcile by
  re-reading before retrying, oversize content refuses at 32 MiB,
  symlinks and legacy rows stay read-only, atomicity is not
  declared, and every confirmed mutation signals the working set.
  Proven by the Harness against a stateful stub (plus TSan).
  Remote (peer-originated) writes carry no Finder notification in
  v0.4 (OD-17-C): an already-open Finder window shows them after
  reopen or refresh; enumeration stays authoritative, so delayed
  presentation never authorizes a stale read or mutation.

- Identity-conditional mutations in the owner queue (File Provider
  Stage 3 prerequisite,
  `nostr:nevent1qqs90mu07xgmx9j68nh0fm6xgl6u8dt29pu3urjqcjd3wsk3fqq5lwgpz9mhxue69uhkwunpwdczuap49eehgd8k9qj`):
  every entry-addressed mutation (`CommitFile`, `AppendFile`,
  `Unlink`, `Rmdir`, `Rename` on its `from` path, `SetAttrs`) carries
  the caller's expected `EntryIdentity`, validated inside the
  serialized queue before anything commits. Four outcomes stay
  distinct: same token proceeds (existing content/base checks
  unchanged), a different token — including a legacy entry that
  never had one — refuses as the new `StaleEntry` (FUSE: `ESTALE`),
  a missing path refuses `NotFound` (no longer collapsed into
  `Stale`), and a conflicted path refuses `Conflicted`. In-process
  callers pass no precondition and keep exactly their current
  behavior. Normative rule in
  `docs/contracts/owner-interface.md` (mutation submission).

- Stable entry identity in the owner/model contract
  (`nostr:nevent1qqsxf3d3js87fea6edpk6dyl3zw76de7ku4t6jlll9cz2tua9d40xtcpz9mhxue69uhkwunpwdczuap49eehgzhuu57`,
  OD-17-A gate for File Provider Stage 2): every filesystem entry
  carries an opaque, drive-scoped `EntryIdentity` token — minted once
  per entry by the owner (OS CSPRNG), carried in the tree entry's
  canonical payload (new kinds `0x10`/`0x11`/`0x12`; legacy
  `0x00`-`0x02` entries decode with no token and re-encode
  byte-identically, so old ContentIds are unchanged), preserved across
  renames, content modifications, restarts, and peer-originated
  changes, retired on delete and re-minted on recreate. The owner
  interface exposes the token on `lookup`/`stat`/`readdir` (additive
  optional `identity` wire field), and every backend observes the same
  token — no path-plus-hash identifiers, no adapter-side authoritative
  mapping, no content matching. Normative lifecycle, encoding,
  transfer, and authority rules in `docs/contracts/object-model.md`.

- First-run identity onboarding
  (`nostr:nevent1qqsfawkw0lfuwuh85wzj8ntvp56t93whcx7r2xk68msqukvt0rsd4wspz9mhxue69uhkwunpwdczuap49eehg9wgug4`):
  `wyrd identity generate|new-passphrase|commit|verify` mints and
  commits this device's credential files (0700 dirs, 0600 files,
  O_NOFOLLOW, never overwrite, 120-bit chunked passphrases with a
  12-char floor, hardened read-back), and the desktop shell gates
  first run on them: Identity/Passphrase/Recovery/Ready plus a
  Restore branch and Repair states, with the generated passphrase
  displayed for write-down and committed once at Finish. The
  passphrase's two transits (CLI stdout for display, stdin pipe
  for commit) are the documented onboarding exception to the
  paths-only rule (`docs/design/desktop-shell.md`, "Onboarding
  passphrase handling"); the adopted pair is recorded so later
  launches resolve it. Copy and commit boundary are normative in
  `docs/design/first-run-onboarding.md`.

- Runtime provisioning through the constrained CLI adapter
  (`nostr:nevent1qqsx9357fqqfup9g7kurf7gdcgtjf8qaceay3a90wzxjw6sresg69eqpz9mhxue69uhkwunpwdczuap49eehgcl6hz9`):
  the desktop shell creates, joins, and leaves drives by invoking
  the installed, version-matched `wyrd` CLI through a small
  `std::process`-only Rust adapter — structured argv arrays (never
  shell-constructed), secret paths only (contents never cross IPC or
  argv), non-interactive runs with explicit exit semantics (0
  success, 2 expected failure, 78 terminal held-drive), per-drive
  flight serialization (a second operation refuses `busy`, never
  queues), `__build_info` version match as a hard failure, and
  verification-via-reread (registry re-read plus independent socket
  probe) after every operation — observed state decides the
  display, exit codes only indicate operation outcomes. Join takes
  the sealed invitation file, leave carries the sole-owner terminal
  acknowledgement to the `--yes` boundary, and a non-owner leave
  authors nothing (the re-observation proves it). Mode selection at
  create/join is `vault` or `mount` (`--mountpoint` required for
  mount, refused for vault); unknown modes refuse before anything
  moves. Per-drive mode reconfiguration (`drive reconfigure`) stops,
  clears, rewrites, and restarts supervision in place and verifies
  the socket; vault and mount both reconfigure in either direction.
  The registry rewrite re-resolves under the lock and applies only
  the operator's intent to the fresh entry (a kept relay set never
  reverts a concurrent update); when the lock resolves a fresher
  relay set than the installed definition carries, the definition
  is reinstalled from the written entry. Native file pickers (`tauri-plugin-dialog`,
  `dialog:allow-open`) select credential and invitation paths; the
  layer gate reserves the plugin alongside `tauri`. Frontend:
  create/join/leave forms in the Drives view with outcome plus
  observation display, IPC mirrors and wrapper arg-shape pins.

- Registry-managed `mount` mode with service template and locked
  registry rewrite
  (`nostr:nevent1qqsxctefcnqd8fh7rq04eyr48rnkw7qx4t4zau85rd0jymcrskasgkgpz9mhxue69uhkwunpwdczuap49eehgq2zjd4`,
  `nostr:nevent1qqs9nmxzxp4u4dudamvj4c3qm7k0uuuhywa85n6sjgv3rwfxed2uamgpz9mhxue69uhkwunpwdczuap49eehg4r8n3s`):
  the registry carries an optional `mountpoint` (`ServiceMode::Mount`
  alongside `Vault`; version stays 1, older builds skip mount
  entries loudly and carry them verbatim), and provisioning and
  reconfiguration manage `wyrd mount` services — supervised argv
  with the `mount.posture` sidecar, atomic owner-only install,
  enable/start split, socket-plus-reread verification — through new
  `--mode`/`--mountpoint` flags on `bootstrap` and `drive
  reconfigure` (parsed once, refused before any I/O with
  existence, containment, and pairing rules). Registry call sites
  rewrite under a locked read-modify-write: the updater closure runs
  against the fresh map under the lockfile, so a kept relay set
  never reverts a concurrent update and concurrent same-key updates
  serialize to one whole winner; the installed definition is
  reinstalled from the written entry when the lock resolves a
  fresher relay set. The desktop adapter threads the same pair and
  the lifecycle view carries the mountpoint to the IPC mirror.

- One-command developer install for v0.4 (ad-hoc, no fee)
  (`nostr:nevent1qqsy9xa9x9ctcgteek5u3szvejd5ff8y02juzlre058qhtccm7czmvspz9mhxue69uhkwunpwdczuap49eehg7cdxm2`):
  `packaging/macos/install-dev.sh` builds `Wyrd.app` ad-hoc
  through `build-bundle.sh` (hook stages the appex plus the
  version-matched `wyrd` CLI into `Contents/Resources/wyrd`,
  pairs identities, pins versions; the wrapper reseals the outer
  app shallowly so the staged files verify), verifies
  `codesign --verify --deep --strict` on the built and staged
  copies before the old app is touched, swaps a `ditto` copy into
  `/Applications` (or `~/Applications`) with `--dest`/`DEST`
  override, and re-verifies.
  The desktop resolves the bundled CLI first and version-checks it
  before every run, so UI, owner, registry, and managed service
  reinstall work with no signing assets and no macFUSE: the ad-hoc CLI builds vault-only
  (`WYRD_NO_MOUNT=1`, the manifest's `--no-default-features`
  no-FUSE mode) because the mount stack hard-links macFUSE at load.
  The staged CLI signs without hardened runtime (a mount-enabled
  build must load the third-party dylib); the appex keeps it.
  Finder stays honestly inert ad-hoc
  (`no-group-container`) with the team-signed path in
  `packaging/macos/README.md`. Signed `.dmg` plus notarization
  stays on the release track (which keeps the mount-enabled CLI;
  the wrapper reseal timestamps real-identity signs).

### Changed

- Window lifecycle follows the desktop lifecycle contract
  (`docs/contracts/desktop-lifecycle.md`): the macOS title bar
  is an overlay on the ink header with the native traffic lights, and
  closing the window quits on macOS and Linux alike, leaving no
  running indicator. Quit — close, Cmd+Q or any exit request — still
  drains in-flight operations before exit, and a Dock, Spotlight or
  launcher start is a fresh process that re-reads the registry and
  re-probes each drive's socket. Session-backed owners keep
  running across quit; only an explicit lock ends them.

- Bundle icons follow the Bone Held mark: `apps/shared/brand/held.svg`
  now paints the mark in Bone instead of Amber, matching the in-app
  lockup and the marketing favicon, and
  `crates/wyrd-desktop/icons/` is regenerated from it with
  `cargo tauri icon`. The menu-bar template icon is unchanged.

- Add drive is its own page (`apps/desktop`): the create/join form no
  longer dominates the drive list, which shows skeleton cards while
  the first registry read is in flight. Leaving a drive moved to that
  drive's Settings, behind an acknowledgement and confirmation, and
  reuses the identity pair the start-up gate verified (paths only).

- Redesigned desktop shell (`apps/desktop`): the three-item sidebar is
  replaced by a device-level Drives home and a drive workspace with
  Status and Settings tabs. Drives and relays render as cards and
  removable badges, secondary explanation moves into hover hints
  (normative onboarding and repair copy stays visible), and the
  shadcn-svelte primitives carry a Bone/Ink/Amber semantic theme.

- Settle the CLI command vocabulary and hierarchy
  (`nostr:nevent1qqsty2n74rneaaqj7peqy3pwuptnmzvvcsfcef07mykactuqc4zw9ygpz9mhxue69uhkwunpwdczuap49eehg4ee4tj`):
  deliberate alpha break, behavior preserved. `init`/`bootstrap` move
  under `drive` (`drive … init`, `drive … bootstrap` with parent
  credential flags before the subcommand); the `vault` process is now
  `owner … start` (default) / `owner … status` (`vault` stays the
  materialization-role value and the headless service-mode value
  only); `policy` is now `materialization`. Owner runtime versus
  Owner membership and the explicit-selection rule (required
  `<drive_dir>`, `--config` as a file override, never implicit or
  across drives) are normative in
  `docs/design/cli.md`, with the old-to-new map there. Supervised
  service argv, the desktop provisioning adapter, `update --restart`,
  and the help contract move with the tree.
- Drive-owner wire v1 to v2 (File Provider Stage 3 prerequisite,
  same issue as above): entry-addressed mutations carry a required
  `expected_identity` precondition, so mixed versions refuse
  loudly with `UnknownVersion` in both directions instead of
  running path-only under an identity-conditional client (or vice
  versa). Clients and servers ship together; a same-release pair
  never sees the refusal, and a mixed pair gets an explicit
  upgrade directive instead of silent downgrade. Nothing else
  changes: reads, parent tokens, folds, and every refusal keep
  their v1 meaning.
- Rename `wyrd-app` to `wyrd-host` (binary too)
  (`nostr:nevent1qqsp69pryzjygnr760tl5gkmwp3eg8g2kxvjh7t6pu8nuhpzj8kqn2qpz9mhxue69uhkwunpwdczuap49eehg3m42y0`):
  the headless owner process already says "host" everywhere
  (`open_host`, `HostError`, `HostView`, "host ready" logs), so the
  crate name was the only outlier. Pure move: `git mv
  crates/wyrd-app crates/wyrd-host`, the package, binary, and lib
  names, the flake package (`packages.<system>.wyrd-host`,
  `mainProgram wyrd-host`), the Flatpak `command`, the
  host-leg closure and binary paths (`WYRD_HOST_BIN`), and the
  crate-name mentions in `docs/architecture.md`, the codebase tour,
  and the layer contracts. No behavior change: workspace check,
  nextest, contract suite, clippy, and fmt are green.
- Rename `wyrd-fuse` to `wyrd-view`
  (`nostr:nevent1qqsp69pryzjygnr760tl5gkmwp3eg8g2kxvjh7t6pu8nuhpzj8kqn2qpz9mhxue69uhkwunpwdczuap49eehg3m42y0`):
  the crate holds `DriveView` and never mounts — the FUSE backend
  lives in `wyrd-daemon` — so the name now states its layering role
  instead of its first consumer's technology. Pure move: `git mv
  crates/wyrd-fuse crates/wyrd-view`, the package name, the four
  dependent manifests, every `wyrd_fuse::` path, the `fast-fuse`
  local alias (now `fast-view`), and the crate-name mentions in
  `docs/architecture.md`, the READMEs, the codebase tour, the
  write-path contract, and the mobile platform notes; the
  `wyrd-view` README intro now matches `lib.rs` instead of claiming
  the presentation layer. No behavior change: workspace check,
  nextest, contract suite, clippy, and fmt are green.
- Migrate the gate e2e task from microVM+qemu+ssh to Incus images+agent
  (`nostr:nevent1qqspyt79fyjcvxm7xmz25g6cuwfsx8pxsxtvlva276g5c6ar2xdjjhqpz9mhxue69uhkwunpwdczuap49eehg2j6vx2`):
  each role builds a bootable Incus VM image (`images.peer-o`,
  `images.peer-n`, `images.relay`, each dir holding exactly
  `manifest.json` + `image.tar.gz`) with its shape declared once in
  `gate.box` options (set per role, owned by the gate input's
  `nixosModules.guest`) — the guest network config, the image
  metadata and the `gate.image/v1` manifest all derive from the same
  source, and the gate-owned assembly re-validates the manifest
  fail-closed at build time. `gate.toml` names image builds instead of the retired
  `[tasks.*.topology]` sections; the entry resolves guest IPs from the
  validated manifests, reaches guests only through the agent
  (`guest_exec`/`push`/`pull`), and cross-guest rendezvous rides an
  in-guest HTTP channel instead of the retired state share. No ssh,
  no shared filesystem, no host-built runners: the images carry wyrd
  and nak, and the suite runs the in-image binaries.

### Removed

- Menu-bar and tray presence (superseded by the desktop lifecycle
  contract, `docs/contracts/desktop-lifecycle.md`): no second UI
  surface in v0.4. The tray module, its template icon, its
  five-second refresh loop, the `wyrd:select-provision` routing
  event, the `tray-icon` / `image-png` Tauri features, the
  `core:event:allow-listen` capability, and the Linux appindicator
  packaging dependency are gone. Status stays in the main window;
  the in-window Add-drive button is the only provisioning route.

### Fixed

- File Provider hydration is identity-bound across the
  verify-then-read window
  (`nostr:nevent1qqsqsz2fxmy2p9vj795gw2jpg7hfp9ag44dn6pu46awkmas8zptrpngpz9mhxue69uhkwunpwdczuap49eehg8g93s0`):
  the read op carries the verified entry token and the owner
  refuses a token mismatch as `StaleEntry` instead of serving the
  replacement's bytes under the old identifier and version. Absent
  stays path-only with the long-standing behavior; the adapter maps
  the refusal to not-found. Proven by a Harness negative test that
  replaces the entry inside the read (fails on the old code with
  the replacement served) plus the existing round-trip suite green.

- First-run Repair no longer blames the identity files for a broken
  app pairing
  (`nostr:nevent1qqs028r8cren4pvy2gsp45nu6ahqtkzqhhtem3gnyks27rupatzrc5gpz9mhxue69uhkwunpwdczuap49eehg3d9qvy`):
  a `versionmismatch` from the onboarding gate (a missing or
  mismatched `wyrd` helper beside the desktop binary included) used
  to render under the "cannot use this identity file" headline. It
  now renders its own pairing state — headline, reinstall/build
  fix, and retry — before any credential state, with the
  development-checkout hint shared with the provisioning copy. File
  choosing and new-identity creation stay credential-only.

- Conflict-surface unavailable copy names the resource
  (`nostr:nevent1qqspajuqhkuhyvsnd7umrrcj8wl0wwq9r0rls5pg42erahyw628p5xspz9mhxue69uhkwunpwdczuap49eehgjlfulj`):
  `describe_unavailable` maps each `StoreFailure` variant to its own
  sentence (full disk names freeing space, unwritable store names
  writability, transient keeps the stored-representation sentence)
  instead of reading every resource failure as damaged data. The
  unavailable verdict and the structural `None` mapping are
  unchanged.

- Pin the macOS SDK link order for bundle builds plus a no-Nix-links
  guard
  (`nostr:nevent1qqsgc0hw5xhrelz66xynpjfn8y7nl46uhymhnaz2anjf5ns2yq5gmpspz9mhxue69uhkwunpwdczuap49eehg80dg7t`):
  the team-signed `Wyrd.app` died at launch — the Rust binary linked
  the Nix-store `libiconv`, which hardened runtime rejects
  (`different Team IDs`, dead before main). `packaging/macos/build-bundle.sh`
  is now the one bundle entry point: it appends
  `-C link-arg=-L<MacOSX.sdk>/usr/lib` to `RUSTFLAGS` so the SDK
  `libiconv.tbd` wins, then `packaging/macos/check-no-nix-links.sh`
  fails the build on any `/nix/store` linkage (or nothing to
  inspect). No source or entitlement changes.

- Retransmit delivered-but-never-ingested announcements
  (`nostr:nevent1qqsznh66507emwenfvpllhxp9y9uhkz340zg9mc2st73vzp0qrgaswspz9mhxue69uhkwunpwdczuap49eehgs82uuc`):
  the publish pass re-advertises a delivered head the recipient's
  latest statement evidences as missing — retransmit-only (never
  retired), once per evidencing statement (the `0x1E` per-pair
  per-statement marker quenches repeats), bounded by the publish
  budget, and only on statements. A relay-accepted send the
  recipient never retrieved previously sat discharged forever: the
  response pass's missing set is pending-derived, so the answer
  no-op'd and the publish pass never visited the pair. Transitions
  and capabilities keep the old limit (reconciliation covers
  recipients with no queue fact at all, not sends accepted and
  lost); the contract revision is in `sync-and-peers.md`, the tag
  boundary in `upgrade-contract.md`.

- Solicit reconciliation on late transport attach
  (`nostr:nevent1qqsrpwqeg3pz9xwdr575eleamae8l65fkenuxyxw9cqqqaeeluxstngpz9mhxue69uhkwunpwdczuap49eehg7pvxx7`):
  the live loop latches a reconciliation probe on the
  connected-relays from-zero transition. Recovery attempts only fire
  post-attachment, so a follower whose transport was down at session
  start previously probed once into the void and then stayed silent
  forever — no durable gap (it never learned what it missed), no
  counter edge. Emit side only: pending and never-queued obligations
  now recover through the existing answer path. Retransmitting
  delivered-but-never-ingested pairs still needs the sender half,
  which stays open on the issue.

- Evict permanently-retried held mailbox deliveries relay-held
  (`nostr:nevent1qqsquj8m9y3kc39z949622kg83u9fldnprdepk7u2xkkqmx0u7d3ddspz9mhxue69uhkwunpwdczuap49eehgluvsdp`):
  1024 unknown-epoch envelopes settling `Retry` forever filled the
  held window and pinned the settlement watermark, stalling all
  control intake across restarts. A held handover now evicts after
  100 `Retry` settlements: it leaves the window without joining the
  durable seen log or the session poison cache, and the watermark
  advances past it. Eviction requests no replay by itself, so
  unhealable mail costs no steady-state work; when the engine installs
  an epoch key that may open evicted mail it requests one replay, which
  re-admits the wrap under a fresh id where the key opens it through the
  normal heal. Short-term heals (a handful of passes) never reach the budget. The `Mailbox` trait documents the
  retry-budget exception and the heal-signal replay, and `resource-limits.md` states the trigger.
  Regression tests park the full window and prove fresh mail
  delivers, prove eviction alone triggers no replay while unhealed,
  prove restart redelivery, and prove a keyless announcement heals through the key-install replay
  after its epoch lands.

- Bump `rustls-webpki` 0.103.15 → 0.103.16, `webpki-roots` 1.0.9 →
  1.0.10 and `webpki-root-certs` 1.0.9 → 1.0.10
  (RUSTSEC-2026-0382: certificate verification may accept distrusted
  intermediates; RUSTSEC-2026-0381 and RUSTSEC-2026-0383: the bundled
  root certificates trust distrusted emSign intermediates). Patch
  bumps only, no cascade into `rustls` or `iroh`.

- MicroVM build account and repository name
  (`nostr:nevent1qqsqtdkvhcg95j7xwl647lgruml4fx3ehxf7chv897k7gmfsqx8gk4cpz9mhxue69uhkwunpwdczuap49eehgkhaz6q`):
  the microVM runner takes the account its nix builds run as from the
  host's `E2E_BUILD_USER`, not from the tree it builds. Under the
  source-bound launch that tree is a host-owned snapshot — root-owned —
  so deriving the account from its owner would have run every build as
  root and lost the runner's de-escalation silently: the build would
  still work, just as root. The tree's owner remains the fallback for
  an ordinary checkout, unchanged, and a build that would run as root
  is refused with a message naming the host setting to change, never
  performed — by uid, so a second name for uid 0 does not slip
  through, and, for the account the host names, by that account's
  primary gid, so a build cannot keep the privileged group either. A
  build whose account cannot read the tree it is handed — or write the
  home the nix client caches in — is refused by name too, so the host
  learns it has to hand over a tree the build account can read instead
  of failing minutes into the build. `gate.toml` names the repository
  (`[suite] repo = "wyrd"`), the name the host resolves to the source
  it is willing to build.

- Binary lookup in `readdir_union` merged enumeration
  (`nostr:nevent1qqsy3a20d078zqs4eay0up56ywdsz4htyke99ph3tfk994h77rx7l6gpz9mhxue69uhkwunpwdczuap49eehg39a083`):
  every union name now resolves through the canonical ordered lookup
  (`Tree::get`, binary search) instead of a linear scan of each
  head's entry vector — O(names × trees × log n) with no new limits
  and no semantics change (absence still resolves to `None`, so
  presence-vs-absence still conflicts). Regression test pins a
  20k-name conflicting directory completing with one store load per
  subtree plus oracle agreement with the lookup path.

- Chunk-scoped sparse write overlay past 64 MiB
  (`nostr:nevent1qqsy3qc98khxczerv4rngzqp4dqfn0xnsn50hvqe9nwqfvuug4nu3qgpz9mhxue69uhkwunpwdczuap49eehgqgywvv`):
  positioned handles buffer dirtied ranges only instead of a dense
  logical image, and the write budget charges resident patch bytes
  rather than the logical length — a one-byte edit of a 200 MiB file
  reserves one byte, and the 64 MiB bound caps memory again instead
  of redefining which files exist. Reads stitch base ranges with
  patches, truncate moves only the logical length, and take time
  materializes the full commit image under the existing fold lease.
  An append past the live loop's total cap commits as a full
  `CommitFile` (base-checked) instead of `AppendFile`; the fh-less
  `SetAttrs` size cap stays as the live-loop bound.
  `ENOSPC` still reports resident-budget pressure with the handle
  unchanged. Contract note in `docs/contracts/write-path.md`
  (overlay strategy).

- Lift the fh-less `SetAttrs` size cap to the committable ceiling
  (`nostr:nevent1qqsgshg7f49ap7cc8jy87cnwj0ldq9d30xah08qj6j9ght3mxjn7rgspz9mhxue69uhkwunpwdczuap49eehgdp3qat`):
  a path-addressed resize (`truncate(path, …)`) now commits the same
  sizes a handle truncate commits — the submit leases the full target
  against the aggregate up front (`ENOSPC`, nothing queued, file
  unchanged on refusal), and only targets past the protocol ingest
  ceiling fail `EFBIG`. The loop-side `SetAttrs` apply trusts a
  submitted target the way it trusts a taken commit image. Contract
  rows in `docs/contracts/write-path.md` (overlay strategy) and
  `docs/contracts/resource-limits.md`.

- Linux Flatpak ships the desktop application, not the headless host
  (`nostr:nevent1qqsp757a0zwfz3frf6tjx9hdndu3dd6v2tpfy902ygs702gl9u2w7dgpz9mhxue69uhkwunpwdczuap49eehgnnk6uj`):
  `packaging/linux/md.enesis.wyrd.yaml` commands `wyrd-desktop` and
  installs the version-matched `wyrd` CLI beside it — the same pair
  the AppImage carries — plus the desktop file, metainfo, and icon,
  with the Wayland/X11 sockets the window needs. The release runbook
  stages the desktop pair and verifies by launching the desktop, not
  by headless `--version`/`init` checks.

## [0.3.0-alpha]

### Added

- Frozen public-read subset, release-read v1
  (`nostr:nevent1qqsykx7wc5tv2wu2j7gsee3ml9lygp426f55tlsc43jy37gn6h8e49cpz9mhxue69uhkwunpwdczuap49eehghl83gt`):
  `wyrd-sync/src/public_read.rs` is the keyless release reader — scope
  gate (pinned maintainer, genesis membership, epoch 1), snapshot fetch
  by transport root with id-exchange fallback, manifest and object opens
  under the published epoch-1 secret, all reusing the existing
  construction byte-for-byte. Release drives are explicitly public
  distribution surfaces (per-drive, irreversible confidentiality waiver),
  never a weaker mode for ordinary drives. Byte-exact freeze vectors pin
  the announcement encoding, both signing regions, both epoch-1 key
  families, and the 129-byte release-metadata layout; every scope
  violation fails closed with no fallback to membership replay or
  capability installation. Contract: `docs/contracts/release-read.md`.

- Sync-convergence wave 2
  (`nostr:nevent1qqs050vlflle96xqhm9yke5943dwr0579k86nmf29k8u935mdrhyhxqpz9mhxue69uhkwunpwdczuap49eehgy8qvr2`):
  microvm phase 7 grows a second wave where the member converges with
  headless `sync now` and no mount up, then reads the converged state
  mount-free (`snapshot list` on both peers, diffed byte-identical by
  the host — identical live heads mean identical manifests, hence
  identical bytes by CAS), with one faulted-in wave-2 read tying the
  heads to bytes through the serve route.
- Shared drive-path semantics
  (`nostr:nevent1qqs854dvqpuuqx547p6gmyvxt25lslnrvt76l0zxxswgcayrt9cwd0qpz9mhxue69uhkwunpwdczuap49eehgpwq2qz`):
  `wyrd-contracts` contracts 42-49 run every namespace scenario twice —
  once through the core mutation channel plus `LiveReader`, once through
  `FuseBackend` — and assert identical outcome traces (create/write/read
  incl. multi-window files, rename/delete, error classes, publication
  generations, write-fold coalescing, conflict version reads, materialization classes, restart
  from custody, shutdown). Where the surfaces are documentedly different
  (plain-conflict opens, remote-only and terminal demand failures, stale
  descriptors, closed-channel submits) each side's own tag is pinned, and
  a negative control keeps the comparator from passing vacuously.
- Live mount-free reads
  (`nostr:nevent1qqs9v3gervmm9putjafptv94a0qna9xlllve4s7l4aahej5a0p95wucpz9mhxue69uhkwunpwdczuap49eehg3r8q9l`):
  `wyrd_core::read::LiveReader` is the demand-driven open/read sequence
  over any namespace view — want registration, bounded blocking,
  repair-on-demand entry, terminal fast paths with reopen demand —
  with the same rules the FUSE mount follows, so embedders read
  remote-only content without a kernel mount and both paths share
  one read semantics, proven by equivalence tests over a real
  `DriveView`.
- Embedded consumer boundary
  (`nostr:nevent1qqs9v3gervmm9putjafptv94a0qna9xlllve4s7l4aahej5a0p95wucpz9mhxue69uhkwunpwdczuap49eehg3r8q9l`):
  `crates/wyrd-embed` is the embedder-shaped consumer — a real
  consumer of `wyrd-core` that is not the daemon, the CLI, or a
  mount. Its one named contract,
  `embedded_drive_lifecycle_needs_no_fuse_and_no_daemon`, drives one
  drive through the whole embedded lifecycle (create, direct write,
  loop-driven mutation, stop, reopen from custody, namespace and
  status reads, materialization policy write, second reopen, ordered
  shutdown) with the same heads, durable facts, and durable policy
  across each restart, no want-registry or in-memory state carried
  across, and a late mutation submitter resolved with `Shutdown`
  instead of hanging. The boundary is machine-enforced, not merely
  documented: contract 34's new
  `consumer_link_graph_excludes_presentation` pins the embedder's
  production closure (no daemon, no CLI, no suite, and no
  `fuser`/`libc`/`clap` under any reached member) beside the existing
  direct-edge check, and `workspace_members_are_exact` pins the member
  set the member-wide checks run over. Contract text:
  `docs/architecture.md`, "The embedded consumer boundary".
- Relay-flap forensics
  (`nostr:nevent1qqsxtrye00qccpa6dtsx8xczyjrvn3xm8fwecf06tvt7tvd4wmev56cpz9mhxue69uhkwunpwdczuap49eehgm4t73u`):
  after two ~30s relay outages left neither guest logs nor a host load
  record, the relay guest now dumps its current-boot journal into the
  run logs on a ~60s timer (up to ~90s after a bounded or failed
  dump; a silent heartbeat beside an aging log means dumps keep
  failing — teardown destroys the VM and the relay
  carries no ssh key by design, so this is the only post-mortem
  path), and the runner logs timestamp, host loadavg, and relay TCP
  state every 5s. Pinned by a stub covering the timer, the dump path,
  and the logger's lock-fd and lifecycle wiring.
- Wrapper-only e2e gate entry
  (`nostr:nevent1qqs95k4x4s2cw4c6a95w42xasmw0vegtucj26agj2kzrahgajvwpmzgpz9mhxue69uhkwunpwdczuap49eehghvrm23`):
  each wrapper mints a random per-run token, publishes it in the run's env
  file, and hands it to its direct child; the orchestrator, the guest legs,
  and the Linux e2e suite compare the caller-supplied token against the published
  one via `tests/e2e-guard.sh` and refuse direct execution without it. The
  microVM orchestrator additionally requires the runner's flock to be held,
  so stale tokens from dead or kept runs cannot authorize a suite, and
  binds the token to the minting wrapper's pid. `WYRD_E2E_UNWRAPPED=1`
  is the explicit bypass for deliberate debugging (an accident barrier,
  not an authorization boundary: the token is a bearer value).
- Pre-commit bash syntax gate: a wrapper sweeps `bash -n` over every
  staged shell script (`bash -n` alone parses only its first file
  argument), after a stray `done` shipped and invalidated a 40-minute
  suite run past all its evidence. Pinned by a stub that fails a
  broken fixture even behind clean files.
- Role-narrowing withdrawal driver
  (`nostr:nevent1qqsxsskuhzne6qgv4ndw6hsssmqmdhxu8kaz5mtnx4s49ny53l88f3qpz9mhxue69uhkwunpwdczuap49eehgjpqlyw`):
  an acknowledged narrowing now advances through the route-publication
  gate instead of resting there. While narrowing the live loop announces
  route-less, so the signed route-update channel drops the device from
  peers' maps (never a silent endpoint stop — in-flight fetches keep
  serving); withdrawing a live route redelivers once per pair and
  quenches under a recorded withdrawn sentinel, so re-widening
  re-addresses like any route change. Pending completes to settled
  `mirror` exactly when no own in-scope snapshot still names a route at
  a peer and serving idles; `policy role status` names the outstanding count,
  effective stays vault until that commit, and a stuck withdrawal
  reports pending with its reason.
- Post-upgrade convergence leg
  (`nostr:nevent1qqsr9arqyq4vjvcvtfsqrqf3r5h0wp0zju2zrf7h42uzggl950e0h8qpz9mhxue69uhkwunpwdczuap49eehg57t5zx`):
  microVM phase 8 gains an upgrade-rejoin leg pair — the owner upgrades its
  serving binary in-guest via `wyrd update` against a host-crafted
  same-checkout archive, then re-announces, and the member converges on the
  post-upgrade set (text markers plus a 1 MiB blob verified by published
  hash) with no remount and byte-identical views. The true cross-version
  extension reuses these assertions with a v0.2.0 binary; the fixture-half
  design and blockers are recorded on the issue.
- Persistent relay and replication configuration
  (`nostr:nevent1qqs8x585cx3ut5wr5m6prd0286g3c05mxlm9emqm8v236xl600ew4cqpz9mhxue69uhkwunpwdczuap49eehgk3hyj4`,
  OD-C1..C4 all option A): a drive directory's `default.toml` names its
  relays and credential paths once, and every networked subcommand resolves
  the same file — explicit `--relay` flags replace the configured list, the
  credential flags override the configured paths, and `--config` points at a
  file elsewhere. The empty-means-idle refusal judges the effective set (a
  file declaring no relays still refuses a bare `sync now`; a configured
  relay contradicts `--offline` like a flag), unknown keys are refused with
  their name, the file holds paths never secret material, and it reads
  without the store lock. `sync status` / `sync now` print a `relays from:`
  line and `policy budgets` a `configuration:` section, so precedence is
  debuggable. `toml` joins `wyrd-cli`'s production edges (parse-only),
  allow-listed in the layer contract's policy.
- Validation pins for the serving-endpoint follow-ups
  (`nostr:nevent1qqsr5xjn0nfpwd2dgl4ez6fzt3hurajgdk39nj2d443df5l2utuv9ggpz9mhxue69uhkwunpwdczuap49eehgk382gu`):
  the mailbox-line/exit agreement test now pins the corroborated-communication
  exception both directions (accepted intake and accepted sends keep the honest
  degraded line while the exit completes); the supervisor's sampler-input fold
  (`note_supervisor_observation`: ticks advance every observation, the first
  observed connection latches `relay_attached` permanently) pins deterministically
  without a live relay; a fresh peer converges entirely against a substitute
  serving endpoint over the same vault (fetch-d shape, 0.8 s, no Phase-12 gate);
  and page-check drift/copy failures now print the slot's live copy and rules
  inline instead of an opaque slot id.
- Bounded candidate walk (`docs/design/retry-policy.md`, walk-bound item of
  `nostr:nevent1qqst96hdcjv8y9dj2e87rfesxaxn8lf07cxym2nkck7h4wtjgy3hzjqpz9mhxue69uhkwunpwdczuap49eehggnzphy`):
  each pass attempts at most the first three freshness-ordered
  providers (`FETCH_WALK_CAP`), so a long candidate tail can no
  longer spend the pass's whole dial cost up front. Fault-failing
  heads mark and sink, so consecutive passes page through a failing
  tail (dial hangs page one per pass through the K-th head's
  full-share expiry); un-attempted candidates record nothing — no
  strike, no burn — and retry next pass by republication. The
  accepted limit is a live tail pinned behind three or more
  persistently stalled transfers, which waits on the
  representation's strike/burn cooldowns. Property 8 in
  `docs/design/fetch-on-open.md` now states the bounded walk.
- Bounded incremental admission catch-up (`docs/contracts/resource-limits.md`,
  child 1 of `nostr:nevent1qqsqufuj24ttsndlug9usn904axmy4m2sslgs2hk3u9n592sy0hlvdspz9mhxue69uhkwunpwdczuap49eehg4rsmla`):
  admitting a device no longer commits one batch proportional to
  recorded history. The admission commits one membership batch,
  then fills the lineage-closure announcement obligations in
  batches of at most 1,024 (`ADMISSION_OBLIGATION_BATCH`), so no
  commit's size is a function of history and the 65,536-record
  ceiling can no longer refuse a valid admission for closure
  length. Each obligation is independently durable and idempotent
  per (snapshot, recipient) — the batches are the progress record,
  no checkpoint marker — and a crash between batches resumes to
  exactly the missing suffix. The per-epoch walk horizon stays by
  explicit decision (OD-16-2 A).
- Named admission capacity refusal plus invite rerun-resume (child 2
  of the same issue, same PR): an admission whose membership batch
  cannot fit the per-commit ceiling fails as
  `EngineError::AdmissionBatchOverBudget` — batch count, ceiling,
  and unqueued closure size, stating rerunning cannot help — instead
  of a generic durable failure. Rerunning `member invite` for an
  already-admitted device resumes its catch-up fill (identity-guard:
  supplied key and role verified against the recorded admission)
  and reissues its invitation, reporting `already a member; resumed
  M obligations` or `catch-up already complete; 0 obligations`;
  `AdmitOutcome` carries `obligations_queued` and `batches` for the
  fresh path.
- Device-local materialization roles (`wyrd policy role set|status`,
  `crates/wyrd-core/src/role.rs`): a `mirror`/`vault` posture stored
  in one `role` file beside the keystore — no fact, no snapshot,
  nothing any peer can observe. The role is a retention default, not
  an override: under `vault`, unpinned content is effectively
  retained and `policy status` reports effective numbers;
  `policy evict` under `vault` refuses; narrowing away from `vault`
  requires
  `--yes` and keeps vault-effective posture until withdrawal
  completes. Normative contract in `docs/contracts/sync-and-peers.md`
  (Materialization policy vs peer role).
- Observation × trust-position matrix (`docs/contracts/trust.md`):
  the 18 hidden/observable disclosure classes as normative rows
  over five trust positions (keyless replica, member-hosted
  composition, public relay, drive member, removed device), each
  cell carrying a verdict at guaranteed / best-effort / accepted
  exposure confidence, with vault surfaces bound to the keyless
  column on every composition and conformance clauses (data-flow
  classification, missing-and-misleading detection, derived
  observations classified by disclosure).
- ngit-workflow opencode plugin (spike: issue triage only,
  `.opencode/plugins/ngit-workflow.ts`): a typed `ngit_issue_triage` tool
  that applies exactly one type, one priority, and one `release:*`
  milestone in a single validated call, removing displaced labels in the
  same call, and verifies the end state, so agents stop re-deriving label
  ceremony. Closed label sets are enforced in code (creation-time labels
  are unrepresentable: the tool takes no creation path); pure logic is
  covered by offline deno tests in   `.opencode/plugin-tests/` (run:
  `devenv shell -- deno test --allow-read .opencode/plugin-tests/`).
- Vault-position diagnostics projection (`wyrd-core::vault`,
  `wyrd vault status`): the stopped-drive section now shows the
  keyless-replica subset (outbox/queue counts, reconciliation and
  materialization counts, backlog predicate) through a dedicated
  `VaultStatus` type with no identity-bearing field, instead of
  the member projection's tip, epochs, head authors, peer
  handles, mailbox line, and durability verdict. Pending counts
  come from the same delivered-union-reconciled set difference
  the member projection counts, tallied in the runtime state
  beside the lists so no identity crosses the boundary. The
  surface takes no relay configuration (matrix H9).
- Disclosure conformance inventory (`wyrd-sync::disclosure`,
  `disclosure_map` on every observation struct): each field of the
  member and vault projections plus their nested types maps to
  exactly one matrix row, pinned as golden literals over live
  values. Every map destructures its struct exhaustively, so an
  unmapped field fails the build (OD-18-4 default-deny in
  compile-error form; verified with E0027); a vault-all-observable
  rule rejects any hidden-row mapping on the vault projection.
- Announcement-class reconciliation for late joiners
  (`docs/contracts/sync-and-peers.md`):
  a sender answering a reconciliation statement queues the
  recipient's missing announcements (recorded announcements minus
  evidenced snapshots, installed epochs only — synthesized
  obligations, no prior queue fact needed) for the barrier-gated
  publish pass, so a device admitted epochs later learns
  superseded-epoch snapshot ids through the one reconciliation
  mechanism. The answer pass itself sends no announcements:
  discharge stays behind the serving-readiness barrier like every
  other queued obligation. Retirement commits the new
  `AnnouncementReconciled`
  fact (tag `0x1D`, fixed triple like the other classes) on direct
  statement evidence of the snapshot — no ancestry widening — and
  pending derives as queued minus (delivered ∪ reconciled) for all
  three classes. `sync status` reports announcements retired
  alongside the other classes.
- Freshness ordering in bulk fetch (`docs/design/retry-policy.md`,
  `crates/wyrd-sync/src/bulk.rs`): the candidate walk orders each
  attempt from a per-provider outcome memory — recently failed
  providers sink behind unmarked ones, stably, nobody dropped. Only
  dial-phase failures train the memory (transport failures mark,
  sliced-deadline expiries do not, transfer-phase failures never
  sink other representations, fulfillment clears); marks expire
  after 5 minutes and republication clears nothing. Strike
  counting and engine cooldowns unchanged.
- `wyrd update <drive> --archive <path>` (29, step 1: artifact
  contract only): resolves a local release archive under its
  canonical name (`wyrd-<version>-<os>-<arch>.tar.gz`), validates
  the name before anything is stopped, and reports the artifact
  identity (version, target, blake3, bytes) with an honestly
  unverified compatibility line — the resolve step runs no checks.
  Noncanonical names (including hash-prefixed nix store basenames)
  are usage errors naming the expected shape. No process is
  stopped, no store is opened, no lock is taken.
- `wyrd __update_verify` (29, step 3: hidden internal subcommand,
  the transaction's authoritative check): opens the store with
  this binary, replays every commit through its readers,
  authorizes the live heads, restores epoch keys, and proves
  byte-identical durable state afterwards (keystore, CURRENT,
  DRIVE, commit set — no transition emitted, no commit authored).
  Prints the U4 report and exits 0 if and only if verified;
  unknown control versions fail as invariant 10 with the byte
  named, undecodable versioned formats as invariant 2, while a
  held lock or wrong passphrase refuses with no verdict at all.
  Object payload bytes are the documented residual (no public
  store-enumeration API); the two upgrade-contract gaps ride
  every report as unverified.
- `wyrd update` runs the full transaction (29, step 4): converge
  leftovers, resolve, lock-probe quiescence (`stop the service
  first` on held), stage to `<exe>.next`, advisory preflight,
  early verification refusal before any swap, two-rename swap
  with `<exe>.prev` kept, authoritative `__update_verify` in
  the gap with a 300s bound, commit or atomic rollback, handoff
  (`start the service`) or `--restart` long-running supervision
  with signal forwarding and exit propagation. Every report —
  verified included — names the two blocked upgrade invariants;
  a post-swap rejection under `--restart` starts the restored
  binary (rollback with continuity). Credential paths forward
  to the verification child, never read by the parent. Foreign
  `os`/`arch` archives refuse with both platforms named (macOS
  cross-arch allowed per the release script's Rosetta policy).
  Every terminal outcome records `<exe>.update-verdict` (done,
  rolled-back, or refused) beside the binary, so automation that
  cannot observe stdout still reads the result; `--restart`
  explicitly transfers into long-running supervision (exit
  reports the supervised run, the verdict record and `update`
  lines report the update).
- `wyrd vault <drive> status` (22c): process posture from a
  vault-maintained sidecar (`<drive_dir>/vault.posture`, schema v1)
  beside durable state, strictly separated. The running vault
  publishes instance id, serving id, startup/ready timestamps,
  last-pass timestamp and verdict, and run counters atomically on
  every loop event; status reads them without opening the store, so
  it works while the vault holds the exclusive lock. Fresh means
  recent, stale means last-recorded (threshold: three posture
  intervals, 180s) — both report liveness unverified, and neither
  claims convergence. Durable state reuses `sync status` facts when
  stopped and reports unavailable while running; restarts mint a new
  instance before ready and never inherit. Bare `wyrd vault
  <drive>` still starts the process.

- Step-15 unknown-parent legs report per-probe section timings
  (`step15 probe <name>=<Ns>` in the leg logs): instrument-first
  evidence for the last uninstrumented e2e chunk, no probe behavior
  changed; helper grammar still pinned by
  `tests/test-probe-mark.sh`, which now also pins the step-13 and
  step-15 legs' overrides and exact mark counts.
- Step-13 crash-injection legs report per-probe section timings
  (`step13 probe <name>=<Ns>` in the leg logs, attempt counts where a
  loop retries): instrument-first evidence for the crash-budget work,
  no probe behavior changed; helper grammar still pinned by
  `tests/test-probe-mark.sh`.
- Step-9 fetch-plane legs report per-probe section timings
  (`step<PROBE_STEP> probe <name>=<Ns>` in the leg logs, with the
  recovery attempt count): instrument-first evidence for the
  revival-budget work, no probe behavior changed. A hermetic stub
  (`tests/test-probe-mark.sh`) pins the line grammar.
- `wyrd mount --interval SECS` paces the live loop's idle deadline
  (1-86400s, default 5s): producers still wake the loop
  immediately, so this only bounds how long total silence may delay
  a pass. The e2e suites pass it through from `E2E_INTERVAL`
  (validated at mount time), and the microVM runner now reports
  host-side section timings (`HOST sections: build=… boot=…
  ssh_wait=… relay_wait=…`) alongside the phase headers.

- `wyrd sync now` distinguishes quiescence from convergence (22b):
  a healthy quiet exit that still owes fetch work now reports
  `completed: quiet with N unfulfilled (...)` with the backlog and
  its causes, instead of the bare `completed: quiet` of a fully
  satisfied target. The exit code is unchanged (success, like the
  `unfetchable heads` quiet before it): automate on the unfulfilled
  count and the cause clauses, not the exit status. No loop, pass-
  cap, or backoff behavior changes — the distinction is terminal
  classification only.
- `wyrd vault` lifecycle ownership (22b): one vault or mount per
  drive, enforced by the kernel-held store lock. A second `vault`
  against a held drive exits 2 promptly, naming the drive —
  replacing the unnamed `durable commit failed` wording that said
  nothing about where. The lock dies with its process, so a crash
  leaves no stale record; a held lock proves occupancy only, never
  health. No pidfile, socket, or status file; no
  `start|stop|status` subcommands (those belong to 36-packaging).
  Proven by a refusal process test (exit 2, drive named, drive
  available after the holder exits, SIGKILL-then-replacement
  reaches ready) and a microVM leg where a fresh peer fetches
  against the immediate KILL replacement — re-announcement and
  content service each peer-observed, never read off the ready
  line. The leg caught a real defect on its first run: relay
  acceptance had discharged announcements a dead route stranded,
  so route-scoped redelivery now reopens discharged announcements
  for the current head's reachable closure under a new serving
  endpoint (same route resends nothing; out-of-scope history stays
  discharged, so one restart cannot re-announce the whole outbox
  past; transitions and capabilities stay discharged). Every send
  records the route it went out under, last route wins, so the
  repair repeats on no subsequent pass. The
  replacement serves the closure from the retained vault store, so
  a late peer recovers history, not just the head.
- `wyrd vault` foreground process (22a): the mount's live loop and
  serving surface with no presentation session — the persistent
  process that `sync now` (bounded one-shot, unchanged) is not.
  One `vault ready: serving <id>` line after the first routed pass,
  periodic `vault posture` proof-of-life, failures with the mount's
  shape; stderr always plus an appended `--log-file`, never a
  drive-resident default; SIGTERM exits 0 on a clean stop (durable-
  outbox-first: pending obligations resume on the next run, TERM
  never loses one). No
  retention promise (waits for DG-4), no liveness handle, no
  supervision — those are the 22b and packaging follow-ons. Loop
  composition, the serving install step (flush, route, barrier), and
  the transport tail now live in `wyrd-daemon`'s vault module as one
  copy shared by mount, `sync now --serve`, and vault (route-plus-
  barrier wiring pinned by a test a hand-wired barrier cannot
  satisfy; flush-before-route is the shared code order).
- MicroVM degraded-path legs (G5, tests only — no behavior change):
  crash injection (owner SIGKILL mid-burst reopens clean with
  byte-complete survivors; member SIGKILL with a pending obligation
  under partition replays and re-serves), resource exhaustion
  (filled filesystem fails closed ENOSPC, drive stays readable and
  recovers, offline export holds only byte-complete fills), and
  unknown parent (announcements converge with the owner down;
  reads of unserved bodies fail EIO bounded, never hang; heal
  converges once the owner returns; manifest-missing UnknownParent
  stays pinned at contract level). New suite phases 13-15; the whole-run
  cap moves 90 to 120 minutes with the legs' stated budgets.
  The exhaustion drive lives on a fixed-size ext4 image
  loop-mounted in-guest: filling the shared state dir fills the
  host root fs, which kills guests and the suite silently.

- Tested review helpers (`.ngit/scripts/review.sh`, exposed as `review`
  in dev shells, with a stub-based suite under `.ngit/scripts/tests/`):
  `resolve-pr` maps the
  current branch to its PR id offline-first, `pr-context` prints the PR
  view with its comment thread, and `post-comment` takes the body on
  stdin, posts exactly once as Scout, and verifies. Review
  agents call these instead of re-deriving ngit ceremony.

- Crash-consistency window pins (G4, tests only — no behavior
  change): cross-subsystem reopen agreement (one test per crash
  stage where the object store, vault, and fact log can disagree,
  plus the vault/object-store pair under a post-rename fsync
  failure and the poisoned-lock stays-failed consequence),
  post-corruption projection (a damaged head fails the pass with
  the previous generation still serving; normative rule stays in
  `docs/contracts/epochs.md`), and mirror-queue diagnostics (depth travels
  with the not-ready report; a rejecting queue warns at the
  default level). Inventory in `docs/contracts/crash-consistency.md`.

- Device-local durability levels (DG-2, normative in
  `docs/contracts/write-path.md`): a completed write reports which of Working,
  Committed, or Published it reached, indexed by the DG-1
  commit-forcing event that fired — Working before the first
  snapshot, Committed while an announcement obligation is queued,
  Published once the outbox is quiet. Reported as one field on the
  offline-capable `sync status` (`durability: working | committed |
  published`); no new command, no per-write surface, no format
  change. Working state stays never servable, never announceable,
  and never readable as a head.

- MicroVM step selection (`nix/microvm/run-microvm.sh --step N[,N...]`):
  run the prefix closure over suite phases 1-15 (1-5 shared core,
  6-15 microvm legs), mirroring the earlier host harness's `--step`. An empty
  entry or a non-step is refused; omitting the flag means all phases.

- Owner recovery-snapshot workflow (`wyrd snapshot recover plan/run`):
  republish stranded bytes as a recovery-flagged snapshot parented
  onto the current eligible heads, without adopting the dead fork's
  lineage. Plan first (one row per source root path: ready,
  already-live, undecryptable, missing, each with its reason), then
  run with `--take`, `--all`, or `--content`. Owner-only with an
  up-front CLI pre-check; the engine re-enforces ownership at
  authoring. `snapshot list` and `snapshot heads` mark
  recovery-flagged tips. Selection is root-entry granularity over a
  single source body addressed by id — no historical browsing.

- Warn-once control-plane refusal: the first all-relay refusal of an
  outbox obligation logs at warn (kind only, never identities) so a
  never-flipping policy refusal is operator-visible under the default
  filter; repeats stay at debug. Logging only — obligations still
  pend and no Delivered fact commits on refusal.

- Headless serving composition (`sync now --serve`, OD-23-V/W/X):
  the bounded headless drain optionally binds the mount's serving
  surface (open, bulk, flush, route, barrier) so its announcements
  carry a dialable route and discharge waits on mirror readiness;
  after the drain's own verdict the endpoint serves the converged
  snapshot until SIGINT/SIGTERM and shuts down in mount order. No
  barrier without serving (route-less authoring unchanged);
  `--serve` refuses `--offline`; `docs/contracts/trust.md` names both
  shipped member-hosted shapes. Bridge until `wyrd vault` exists.
- Shed-wait attribution on `sync now` (`17-observability`, OD-17-2
  extension): pending-bound sheds carry their already-classified wait
  into `deferred_shed_unseen` / `deferred_shed_status_blocked`, and
  the shed total renders its wait detail in parentheses when the run
  shed anything (classified waits first, then the unclassified
  budget/quota remainder — a partition of `shed`, and of nothing
  else). Budget, quota, and charge-time sheds stay unclassified by
  design: the shed decision runs before classification to avoid
  spending verification.
- Observation × trust-position matrix (`17-observability`, OD-17-6,
  `docs/contracts/trust.md`): what each diagnostic surface (`sync now` run
  output, `sync status` durable surface, debug log, durable drive
  metadata, the wire) may show and must never show, composed with
  the party table. More classification never widens a surface.
- Explicit no-persistence policy for verification identities
  (`17-observability`, OD-17-1 B): per-representation verification
  identities are intentionally not persisted — deliberate
  privacy/data-minimality policy, documented in
  `docs/design/peer-repair.md` with the evidence hierarchy
  (`VerificationFailure` → debug log → run-report counts →
  identity-free durable metadata). The implementation distinguishes
  a single genuine rejection class, so no cause-taxonomy extension
  was warranted.
- Dial/transfer split in bulk fetch (`docs/design/retry-policy.md`,
  roadmap item 2): each attempt now runs the dial under its own
  allowance and size discovery plus streaming under the leftover,
  with identical timeout instants and error classes — the split
  adds measurement, not new timeout behavior. `IrohBulkSource`
  keeps cumulative `BulkFetchStats` (attempts, dial/transfer
  timeouts, fulfilled bytes, wasted bytes) and every attempt emits
  a forensics line (provider, hash, phase, dial latency, streamed
  bytes), so restart waste is measurable for the deferred resume
  decision. Cross-pass resume stays deferred behind the design
   note; no `BulkSource` trait change.
- `policy` namespace for device-local materialization
  (`nostr:nevent1qqs8kv456kdtuanmcv9gfg3kaly8lnkrvyldv30kdwkat6lsxymyhmqpz9mhxue69uhkwunpwdczuap49eehgxpm29a`,
  Phase A): `pin`, `unpin`, `evict`, `cache`, and the top-level
  `role` command collapse into `wyrd policy <drive>
  (status [path] | budgets | role (set <mirror|vault> [--yes] |
  status) | pin <path> | unpin <path> | evict <path>)`. Behavior
  and exit codes are preserved: `policy status` reads the same
  residency census the old cache surface did, now under the role
  posture it was measured against (one census, one projection), and
  `policy role set` keeps taking neither credential flag — the
  flags ride each policy action, not the parent. No protocol,
  storage, identity, or sync semantics change; old top-level names
  are removed without aliases (pre-alpha, no compatibility
  burden).
- `snapshot heads` absorbs `snapshot list`
  (`nostr:nevent1qqs8kv456kdtuanmcv9gfg3kaly8lnkrvyldv30kdwkat6lsxymyhmqpz9mhxue69uhkwunpwdczuap49eehgxpm29a`,
  Phase B): one head listing — every DAG head with its
  classification and epoch, eligible rows carrying their `@N`
  merge numbers with author, tree, and parent count, non-eligible
  rows their reason with no number. The `@N` contract is pinned:
  `heads` and the default merge selection number the same sorted
  eligible set, an explicit `--head` subset re-bases `@N` onto
  itself, and `recover --from` takes hex ids only. `snapshot
  list` is removed without an alias (pre-alpha, no compatibility
  burden); the wave-2 e2e legs capture `heads` (still tree hashes,
  no timestamps, so the host diff stays exact).
- `snapshot merge --dry-run` and `snapshot recover --dry-run`
  replace `snapshot plan` and `snapshot recover plan/run`
  (same issue, Phase B): preview and commit share one decision
  path — the merge commit runs the preview then authors, the
  recover commit resolves through the same helper the preview
  uses (owner gate stays execution-only, owner-before-locality
  precedence unchanged), pinned by preview/commit
  verdict-identity tests at the engine level. The dry run takes the commit's full
  argument set, prints the rows first and the verdict second (an
  unclosed spec or refusing selection still shows every row),
  and authors nothing. `recover --dry-run` with no selection
  refuses empty like the commit would (`--all --dry-run` is the
  discovery spelling); ownership gates authoring only, so
  non-owners preview clean and commit refused. `plan` and the
  `recover` subcommands are removed without aliases (pre-alpha,
  no compatibility burden).
- `update <drive> <archive>` positional and `member reissue`
   (same issue, Phase C): the release archive moves from
   `--archive <path>` to a second positional beside the drive
   directory, and `member reissue-invitation` shortens to `member
   reissue` — no behavior change, no aliases (pre-alpha, no
   compatibility burden). `docs/design/cli.md` gains the `update`
   synopsis line it was missing and annotates the pairing
   walkthrough with who performs each step and which artifact
   passes between them (`pairing-request` -> `invite` ->
   `join`); the member/device actor boundary is unchanged.
- System-level execution evidence for the declarative drive service
  (`nostr:nevent1qqsy4lmlqq2eqzzux98rn9r6e9zlp3v57wqd0kh2h4g3mnjgy8cxf8qpz9mhxue69uhkwunpwdczuap49eehgmucyw7`):
  a `drive-supervision` gate task boots a NixOS guest declaring one
  vault and one mount through `services.wyrd.drives` and asserts the
  supervisor contract live — both units active after boot, the vault
  back after SIGKILL of the supervised child, exit 78 with no retry
  against a held drive, recovery once the holder releases. The
  task-native shape (own topology box, entry + bats suite under
  `tests/drive/`) rides the established gate runner; nothing executes
  in CI. macOS mirror leg runs the module-generated launchd plist
  locally.

### Fixed

- `member status` names devices with pending admission catch-up
  (`nostr:nevent1qqsqufuj24ttsndlug9usn904axmy4m2sslgs2hk3u9n592sy0hlvdspz9mhxue69uhkwunpwdczuap49eehg4rsmla`,
  child 2): after an invite the newcomer's queued announcement
  obligations were visible only per snapshot in `sync status` — never
  per device, so the operator could not see *who* had not caught up
  without rerunning `member invite` itself. Status now
  reports per-recipient outstanding announcements
  (`announcements pending for {device}: {count}`), read off the
  durable outbox, so the operator sees who has not caught up and
  whether a resume is worthwhile; silence means caught up. Pinned by
  `member_status_names_devices_with_pending_catch_up` (invite with
  history shows the newcomer's line and not the owner's; the
  fresh-drive reports test pins the silent case) and
  `pending_lines_render_exactly_and_scope_to_the_roster` (exact
  counts, reader branch, and roster scoping without an engine).

- Mailbox `send` after shutdown returns a typed error instead of panicking
  (`nostr:nevent1qqsp7k9z65n96p9xa93glsu6ra4zu6lwa25gwfqae4jxjmqgpykwmfqpz9mhxue69uhkwunpwdczuap49eehg4hq3vx`):
  `LiveMailbox::shutdown` takes the runtime, but `send` unwrapped it
  with `.expect`, so the ordering the public API allows panicked the
  process. `rt()` now returns `MailboxError::Shutdown` (new unit
  variant — a shutdown carries no actionable identity, like `Signer`),
  and `send` propagates it through both `block_on` call sites. `recv`
  never touches the runtime: after shutdown it serves whatever the
  channel still holds, then reads empty — shutdown cannot strand
  buffered mail behind an error. The `shutdown` doc comment says exactly
  that. Pinned by `send_after_shutdown_returns_a_typed_error` (panics
  before the fix), `recv_after_shutdown_reads_empty_instead_of_failing`,
  and `recv_after_shutdown_still_serves_held_mail`, plus a new row in
  the fixed-error Display table.

- Release archive smoke test deepens shallow checkouts before export
  (`nostr:nevent1qqsrryqv8g482yq2vqddhsmw9k9yqxvka8suhw8qqltnyu9w8hsuegcpz9mhxue69uhkwunpwdczuap49eehg9k38z9`):
  the CI coordinator clones shallow, and `build.sh`'s worktree export
  inherited it, so nix refused the `git+file://` release input with
  `revCount is not available` on every master merge. `build.sh` now
  runs `git fetch --unshallow` when the checkout is shallow (full
  clones skip it untouched), verifies the deepen landed (a fetch with
  no remote configured succeeds silently without deepening), and
  aborts loudly instead of nix's cryptic failure when deepening fails
  or no-ops. Pinned by the
  hermetic `test-build-shallow.sh` suite (file:// fixture, stub nix),
  which fails on the export's shallowness with the step disabled.
  Local `--strict` release runs are byte-identical.

- Release gate forbids the fast KDF in production artifacts
  (`nostr:nevent1qqszdd7320em6s6ckjc2vymr7uv5u8t35nj9tzan39njw730sjsqmkgpz9mhxue69uhkwunpwdczuap49eehgx8uzpp`):
  contract 56 (`release_manifests_exclude_insecure_fast_kdf`,
  `release_build_args_exclude_insecure_fast_kdf`) pins the release
  posture in-suite: no member's production manifest edge may enable
  `insecure-fast-kdf` (the five current edges stay in
  `[dev-dependencies]`), and the flake's `cargoExtraArgs` may neither
  enable it nor pass `--all-features`, so the shipped `wyrd` binary
  derives through the pinned 64 MiB / t=3 table. The resolved-graph
  backstop (`cargo tree -e normal,features` in workflow.yml) is
  unchanged. KDF tables and `kdf_key` selection are untouched.

- Admission-close race assertion admitted only two of three outcomes
  (`nostr:nevent1qqs2c6zzkudr6lc2xc6r8m52dtt36e77alh6ejaj4xthh94vw5q2qdqpz9mhxue69uhkwunpwdczuap49eehg8su7ks`):
  `submissions_racing_admission_close_resolve_bounded` races eight
  same-path `mkdir` submissions against the admission close, but its
  allowed set named only `Done` and `Shutdown`. Whenever the drain
  won the race, the first mkdir committed and the other seven
  resolved `AlreadyExists` — a legitimate bounded refusal, not a
  strand — and the assertion failed. The test now allows
  `AlreadyExists` alongside the other two and additionally pins that
  at most one racer commits, so every interleaving (close-first,
  drain-first, split) passes by construction. No product change:
  queue, drain, and close semantics are untouched.
- ENOSPC attribution across the write path
  (`nostr:nevent1qqs2rnte3r0tqlfhmtfv56hwuxrqez6z6jrv0hc7usj40puvv0trscqpz9mhxue69uhkwunpwdczuap49eehgmle0y8`):
  every `ENOSPC` source — daemon write budget, open-capture ceiling,
  retained-bytes quota, backing-store capacity — reached the mount as
  the same errno with nothing in the logs saying which refused, so
  exhaustion runs could not tell a full disk from a daemon budget.
  Each refusal site now logs a debug line naming its `layer` (which
  resource) and `stage` (which write-path step it precedes) with the
  deciding numbers — including a `backing-store-capacity` / `commit`
  line on every commit-phase store write that maps to `StorageFull`
  (chunk inserts, tree writes, and the authoring outcome), so the disk
  path names its layer wherever the refusal lands. Errno contract
  unchanged (`ENOSPC` for all), no behavior change, no new error
  variants. Pinned by five log-capture emission tests plus two
  end-to-end wiring tests that drive commits into a write-refusing
  store, documented in `write-path.md` ("ENOSPC attribution"), and the
  exhaustion e2e leg now captures the backend target and asserts the
  failing fill names its layer.
- Review helper names the missing argument on an empty id
  (`nostr:nevent1qqsqgnnlt9akul5d0n7590y7kl2kg8gx97c5aafks8nqy8kaaq4mfncpz9mhxue69uhkwunpwdczuap49eehgae50uz`):
  `review pr-context` / `post-comment` with an unset variable printed only
  the generic usage text, which reads as an arg-parsing failure and sends
  the operator debugging quoting instead of the variable. Both now print
  `missing id (resolve it first: review resolve-pr)` before usage.
  Pinned by two stub cases in `.ngit/scripts/tests/test-review.sh`.
- Fresh-join authorship outwaiting the mutation deadline
  (`crates/wyrd-sync/src/runtime/author/snapshot.rs`,
  `crates/wyrd-core/src/live.rs`,
  `nostr:nevent1qqspxn54twzd3a206lw38vx94scw4nunjy0ahapj6yvzsxt84df0ngqpz9mhxue69uhkwunpwdczuap49eehgvsehv5`):
  the authoring walk named only its first missing chunk per evaluation,
  so a cold device discovered one miss per sync pass and a first-minute
  write routinely outwaited the 30s `max_mutation_wait` while its closure
  drained. The failed walk now collects every miss over the whole tree
  (`EngineError::ChunksUnavailable`) and `MutationError::NeedContent`
  carries the set, so one evaluation registers all of its demand and the
  retry converges over fetch rounds (paced by the per-pass admission cap)
  instead of rediscovering one miss per pass. Fail-closed semantics and
  the 30s value are unchanged: nothing authors until every named chunk
  lands. Chunks a saturated want registry refuses defer with the mutation
  instead of failing it, so a past-bound miss set still converges.
  Single-miss sites (view lookups, the merge locality pre-pass) name one.

- ngit-workflow triage tool success result referenced an undefined
  `removals` binding (every success threw ReferenceError after applying
  labels): the reported shape is now built by `triageSuccessResult` in
  `.opencode/lib/ngit-triage.ts`, pinned by the offline suite, and the
  entry only stringifies it.
- Symlink component budget enforced before per-component allocation
  (`nostr:nevent1qqsrpc37zu6rgcdhw5pu7jeed2s6ygtu0pszrwlymeg858pux3uchkspz9mhxue69uhkwunpwdczuap49eehg4zl90v`):
  `confine_symlink_target_with_budget` collected one `String` per
  path segment before enforcing `MAX_SYMLINK_COMPONENTS`, so a
  separator-heavy target allocated proportionally before failing.
  The segment count is now checked first (allocation-free) — for the
  entry target and for every nested target the resolver materializes
  — with the identical `ComponentLimit` verdict, including the
  combined link-parent-plus-target bound, still enforced per
  component. Separator-flood and combined-bound regression tests pin
  the pre-allocation rejection. No behavior change for legitimate
  targets. Precedence note: an over-limit target that would previously
  have failed earlier with another confinement error now reports
  `ComponentLimit`; every such input was and remains a refusal —
  export maps all confinement errors to `ExportError::Symlink`, and
  the contract suite pins `EscapesRoot` only for a short target.
- CI shell suites run only when the PR is ready
  (`nostr:nevent1qqstms4zyq5jczmvaylp4k4g6jzhjgfh6sn8zx3aj8cvh9g7nwauh7qpz9mhxue69uhkwunpwdczuap49eehgc35fze`):
  the `shell-tests` job ran on every trigger including draft open,
  while `rust` and `nix` already gated on `ready_for_review` or
  `master`. The job carries the same gate now, and the `opened`
  trigger is removed from the workflow — every job skipped on it,
  so it minted no-op runs that spent a workflow slot and reported
  nothing. Draft pushes spend no CI; the failure reporter (which
  only reads these logs on PR failures) is unaffected, and the
  stale comment naming removed draft jobs is corrected.
- CI failure reporter carries the shell tail
  (`nostr:nevent1qqstvarumdw8nk35vdvhh3g4tms9lfmdz4k6lzu49x0jymsh7d53qacpz9mhxue69uhkwunpwdczuap49eehg7qn6hs`):
  when the `shell-tests` job failed on a ready PR, the reporter posted
  its comment and returned the PR to draft with no shell output — the
  job uploaded no log and the reporter was invoked with only
  `rust.log` and `nix.log`. Both shell steps now capture to
  `/tmp/shell.log` (uploaded `if: always()` as `shell-log`, matching
  the rust/nix shape), the download pattern already matches it, and
  the reporter invocation passes `/tmp/logs/shell.log` through — a
  missing sibling stays skipped, never fatal. Step failure semantics
  are unchanged (`pipefail` preserves the suite exit through `tee`).
- Upgrade contracts keep a previous-release fixture beside the live
  baseline (SD-3, Option B): one constant did two jobs — the
  generator's destination and the replay test's target — so
  regenerating before repointing would delete the previous release's
  evidence. `PREVIOUS_RELEASE_FIXTURE` now names the tag the current
  build must still replay (`upgrade_previous_release_store_replays`,
  v0.2 digest unchanged), and `upgrade_release_baseline_is_frozen`
  pins the current tag's bytes (fresh v0.3.0-alpha fixture generated
  through the public delivery path). The generator refuses a
  destination equal to the previous release's directory, making the
  repoint-before-generate order machine-checked. "One live baseline"
  means one authoritative current-release fixture, not one fixture
  total; `docs/contracts/upgrade-contract.md` invariant 3 already required the
  previous-release replay this restores.

### Changed

- OD-1 coalescing policy pinned at the FUSE-edge submission seam
  (`nostr:nevent1qqst2cp8rlacd3hpfaq4yz5pg69dw33v8mrl0gl2ajn48ks8mydg52qpz9mhxue69uhkwunpwdczuap49eehgy73j8e`):
  the fold machinery and forcing entry points already implement the
  decided table, and the loop-level coalescing suite
  (`core/tests_coalescing.rs`) already pins the same policy
  end-to-end — so this change pins only what that suite cannot see:
  the raw submission shape (one `Fold` per forcing event, forcer
  identity, explicit member set including accumulated content) at the
  backend seam. New pins: accumulation with exact committed content,
  per-forcer folds, namespace/create/rename forcers with members,
  dirty-release forcer kind, O_SYNC, and the no-op row. Explicit
  checkpoint remains reserved with no CLI surface (deferred).

- Export staging split by protocol
  (`nostr:nevent1qqs8n8vmjpvgdq4c6gntcjaza7zn07jv6afjvm7gw6u26uejds9fgfspz9mhxue69uhkwunpwdczuap49eehgcl5r4d`):
  the 688-line `export.rs` becomes `export/` with the namespace walk
  (`export_tree`, `run_export`, `ExportState`, `export_node`,
  `stream_file`, `set_executable`, `create_symlink`, `is_populated`,
  `READ_WINDOW`) in `walk.rs` and the concurrent-runs staging protocol
  (`claim_staging`, the sweep with its test seam, `is_stale`,
  `read_marker`, `Heartbeat`, the staging-shape and marker constants)
  in `staging.rs`, with `ExportReport`, `ExportError`, the module doc,
  and the re-exports in `mod.rs`. The already extracted
  `tests_export.rs` splits into `tests_walk.rs` (walk, symlink,
  conflict-sibling, short-read, and depth tests), `tests_staging.rs`
  (the seven heartbeat/sweep tests plus the two failed-export tests),
  and `tests_harness.rs` holding the shared `FakeView` fixture with
  `tmp`, `drive`, and `assert_no_staging`. Pure move: the public paths
  `wyrd_core::export::{export_tree, ExportReport, ExportError}` resolve
  as before and sibling- and test-shared names take `pub(super)`. No
  behavior change: workspace check, nextest (2007 passed / 21 skipped),
  doctests, clippy, and fmt are green.

- Commit codec split by layer
  (`nostr:nevent1qqsdkewxxnpumay79klcpda7lufmmg4fg34v3yrsmggfhljzug6afccpz9mhxue69uhkwunpwdczuap49eehgwzkd7z`):
  the 1160-line `durable/codec.rs` becomes `durable/codec/` with the
  tag registry (`TAG_*`, `KNOWN_TAGS`, limits, AAD domains,
  `HEADER_LEN`) in `tags.rs`, the commit envelope (`commit_hash`,
  `encode_commit`, `decode_commit_file`) in `framing.rs`, and the fact
  codecs (`encode_fact`, `decode_record`, reconciliation encoders,
  `parse_manifest_record`, `DecodedFact`) in `facts.rs`, re-exported
  from `mod.rs`. Pure move: every used `durable::codec::*` path
  resolves as before (durable-internal items take `pub(crate)`, the
  crate seams keep theirs; the never-used `COMMIT_VERSION` path is
  intentionally not re-exported), the test-only surface is
  `#[cfg(test)]` gated, and the already extracted `tests_codec.rs`
  stays byte-identical. No behavior
  change: workspace check, nextest (2007 passed / 21 skipped),
  doctests, clippy, and fmt are green.

- Drive bootstrap split by protocol
  (`nostr:nevent1qqsgm9cqmxy74vwwyphyq9flswvn2yhdxfhcnp7lztz9eql0r6a2l6cpz9mhxue69uhkwunpwdczuap49eehgpl09vm`):
  the 938-line `runtime/bootstrap.rs` becomes `runtime/bootstrap/` with
  the owner custody record and lifecycle (`create`, `open_keystore`,
  `genesis_transition`, encode/decode, `rollback`, read helpers) in
  `keystore.rs`, the invitee flow (`accept_invitation`,
  `verify_invitation`, `accept_with_store`, `install_invitation_keys`)
  in `invitation.rs`, and pairing (`pairing_request`, `PairingRequest`,
  `join`, the staged-secret helpers) in `pairing.rs`, re-exported from
  `mod.rs`. The already extracted `tests_bootstrap.rs` splits into
  `tests_keystore.rs`, `tests_invitation.rs`, and `tests_pairing.rs`
  with bodies byte-identical; the two helpers shared across them
  (`drive_id`, `invitation`) move to `mod.rs` under `#[cfg(test)]`.
  Pure move: engine-facing paths keep their exact visibility
  (`pub(in crate::runtime)`, `pub` for `PairingRequest`), sibling- and
  test-shared names take `pub(super)`, and the `Engine` method
  signatures are unchanged. No behavior
  change: workspace check, nextest (2007 passed / 21 skipped),
  doctests, clippy, and fmt are green.

- Mailbox supervision split from the relay adapter
  (`nostr:nevent1qqspr9cys8gunnx6gtrp2g8pwsrgw5mensrdkewgdgjy2gxlf9y3v2gpz9mhxue69uhkwunpwdczuap49eehg52pxs4`):
  the 1841-line `mailbox/mod.rs` keeps the `LiveMailbox` relay adapter
  (construction, handover, the `Mailbox` trait) while the background
  supervision tasks move to `mailbox/supervision.rs`: the tick loop,
  stream and relay recovery episodes, the drainer lifecycle, the
  resubscribe transaction, and the shared `SupervisorState` /
  `SupervisorContext` / `MailboxHealth` vocabulary. Pure move: all
  function signatures are unchanged (moved items take `pub(super)`,
  the health type keeps its `mailbox::MailboxHealth` path), and the
  test modules resolve the moved names through `super::*` as before.
  No behavior change: the full core suite passes unmodified.

- Bulk transport split by backend
  (`nostr:nevent1qqstx87tcsy8mmfedl570ukmt3wlccvk73tzagauvgpr04dcpjzghqqpz9mhxue69uhkwunpwdczuap49eehg8jcky8`):
  the 1395-line `sync/bulk.rs` becomes `sync/bulk/` with the fetch
  contract (`SealedManifest`, `BulkError`, `AttemptBudget`,
  `BulkSource`) in `mod.rs`, the network backend (`IrohBulkSource`,
  candidate walk, provider memory, dial/transfer allowances, bounded
  blob accumulator) in `iroh.rs`, and the in-memory double
  (`MemoryBulkSource`) in `memory.rs`, ungated — the workspace suites
  name it directly, so gating stays a follow-up. Pure move: every
  `wyrd_sync::bulk::{BulkSource, AttemptBudget, BulkError,
  SealedManifest, IrohBulkSource, MemoryBulkSource}` path is unchanged,
  and the 2113-line unit suite now resolves from the already extracted
  `tests_bulk.rs`, taking only the `::iroh` disambiguation. The
  walk/timeout helpers the tests probe
  take `pub(crate)` (fields, methods, and probe functions in `iroh.rs`);
  `iroh::` paths take the `::` head where the new child module would
  otherwise shadow the external crate. No behavior change: workspace
  check, nextest (2007 passed / 21 skipped), doctests, clippy, and fmt
  green.

- Runtime state split by accounting concern
  (`nostr:nevent1qqswvpnd3kw744wy54puey5mqnzl2f4a4d90a7yutvcdn7utx8khlccpz9mhxue69uhkwunpwdczuap49eehglvxvpt`):
  the 1388-line `runtime/state.rs` becomes `runtime/state/` with one
  module per obligation class (`announcements`, `transitions`,
  `capabilities`, `carries`), plus `records` (manifest/snapshot intake)
  and `materialization` (locality, residency policy, restart
  reconcile), keeping the `RuntimeState` struct, its error type, and
  the route-less-send sentinel in the root. Pure move: all 64 methods
  keep their signatures, the `pub(super)` fields stay visible to the
  whole `runtime` tree, and the sibling modules' field accesses are
  untouched. No behavior change: the full sync suite passes unmodified.

- CLI update split
  (`nostr:nevent1qqs2fgewlxc8cl0qpygqeaumxrudlzqnm49zdrhyaea39t2w3aty52gpz9mhxue69uhkwunpwdczuap49eehgc0c9ej`):
  `cli/update.rs` becomes the `cli/update/` directory: archive
  identity and platform compat move to `identity.rs`,
  durable-snapshot reads to `snapshot.rs`, update verification to
  `verify.rs`, the phased state machine (paths, fs helpers, converge,
  stage, swap) to `state.rs`, verify-child/commit/rollback/verdict/
  supervise to `supervise.rs`, the `update_run` orchestration to
  `run.rs`, and preflight plus build info to `preflight.rs`. Pure
  move. Items called across the new boundary take `pub(crate)`
  (path helpers, `Phase`, `UpdateState`, snapshot/error surfaces,
  record and clock helpers); the `main.rs` paths (`update_run`,
  `UpdateRequest`, `UpdateOutcome`, `supervise`, build-info and
  verify entry points) are unchanged. The whole CLI update suite
  moves verbatim to `tests.rs` (39 tests, names intact). No behavior
  change.

- FUSE backend split by concern
  (`nostr:nevent1qqsw0hd8phl0udfr8v3s9pzly8q80yhyemkaa5ux4cdgpz4wsmwxw2gpz9mhxue69uhkwunpwdczuap49eehgnct839`):
  the 3867-line `fuse/backend.rs` becomes `fuse/backend/` with one
  module per area (`setup`, `projection`, `handles`, `read`, `write`,
  `fold`, `attr`, `ops`), keeping the `FuseBackend` struct, its
  constructors, and the shared helpers in the root. Pure move. Items
  called across the new boundary take `pub(super)` (the cross-cluster
  helpers, the fold bookkeeping types, the shared-mount helpers);
  the eight test-pinned entry points the `fuse/tests_*` modules call
  take `pub(crate)`. The `Filesystem` adapters move untouched to
  `ops.rs`; the repair-window helper moves to the root beside the
  errno helpers. No behavior change: daemon, CLI, and contract
  suites pass unmodified.

- Mutation channel split
  (`nostr:nevent1qqsgzj5zd26vrruzcs065kl8azes500efzzmv98ffhxxv2u7kyyx7mcpz9mhxue69uhkwunpwdczuap49eehg3fayms`):
  `core/mutation.rs` becomes the `core/mutation/` directory: the parent
  registry (`FileIdentity`, `ParentToken`, `ParentRegistry`,
  `is_blocked`) moves to `parents.rs`, the request vocabulary
  (`MutationOutcome`, fold outcomes, `CommitSource`, `WriteStats`,
  `MutationError`, `MutationKind`, `FoldMember`, `MutationRequest`,
  `MutationId`, `QueuedMutation`) to `kind.rs`, the channel
  (`MutationQueue`, admission, saturation, shutdown) to `queue.rs`, and
  the completion guard (`MutationBatch`, `BatchEntry`, `Drop`) to
  `batch.rs`. Pure move. Items called across the new boundary take
  `pub(super)`; `QueuedMutation` keeps its `pub` shape. The channel
  tests follow the concern: `mkdir` and `take_batch_blocking` move to
  `tests_harness.rs`, the four parent-token tests to `tests_parents.rs`,
  the seven defer/drop/want/timeout mechanics tests to
  `tests_batch.rs`, and the gauge/admission/shutdown/redaction tests to
  `tests_queue.rs`. All 27 tests keep their names and pass untouched.
  No behavior change.

- Outbox delivery split: rotation extraction
  (`nostr:nevent1qqsrdtwq9seytyxmtgumfl2ckv0s0d4ymz0atlt07tw244t3egu7degpz9mhxue69uhkwunpwdczuap49eehgc7m8vd`):
  the rotation arm moves from `author/deliver.rs` to `author/rotation.rs`
  (`Reused`, `verify_reused_rotation`, `mint_fresh_rotation`,
  `supersede_stale_rotation`, `mint_fresh_rotation_bytes`,
  `epoch_secrets`, `mint_wrap`); the delivery half stays as
  `author/delivery.rs` (entry points, sealed-outbox primitives, the two
  loops). Pure move. Items called across the new boundary take
  `pub(super)` (the three delivery-called arms, the test-called mint
  entry, and `Reused`); `announce.rs` re-points its shared-primitive
  import at `delivery`. The outbox tests follow the code:
  `mint_setup` moves to `tests_harness.rs` as shared fixture, the
  warn-marker test becomes `tests_delivery.rs`, and the session and
  supersede rotation-arm tests join `tests_rotation.rs`. The
  engine crash-matrix tests are untouched. No behavior change.

- Bump `negentropy` 0.5.1 → 0.5.2 (RUSTSEC-2026-0365: remote DoS
  through unchecked `IdList` allocation in reconciliation parsing).

- Live sync loop split, phase 4: apply extraction
  (`nostr:nevent1qqsgarlva47x5muhk2sme5n86fguuayqwdjx24d0wqa2fvyvas4pvxqpz9mhxue69uhkwunpwdczuap49eehg2t3g3c`):
  the mutation half moves from `live/mod.rs` to `live/apply.rs`
  (`apply_entry`, `apply_mutation`, the fold machinery, `build_root`,
  demand resolution, the quota gates, the commit error-mapping
  helpers, `ApplyEntry`, `authoring_error`). Pure move in one `impl
  LiveNode` block plus the free items. Items called across the new
  boundary take `pub(super)` (nine: the pass-called entry point, the
  test-pinned evaluators, the shared sweep type and its two
  error-mapping helpers); a private `use` in `live` keeps the free
  items reachable through `super::*` without widening past the
  module. `docs/contracts/write-path.md` numeric refs re-pointed at the new
  homes (including the `ConflictedHeads` → `Conflicted` rename the
  refs predated). `wyrd_core::live::X` paths preserved. No behavior
  change.
- Live sync loop split, phase 3: pass extraction
  (`nostr:nevent1qqsgarlva47x5muhk2sme5n86fguuayqwdjx24d0wqa2fvyvas4pvxqpz9mhxue69uhkwunpwdczuap49eehg2t3g3c`):
  the sync half moves from `live/mod.rs` to `live/pass.rs`
  (`sync_pass`, `publish`, `flush_serving_barrier`, `sync_once`,
  `run_loop`, `drain_until_closed`, plus the `partition_heads`
  closure gate and its `HeadPartition` helper). Pure move in one
  `impl LiveNode` block; `partition_heads` is re-exported through
  `live` for `node.rs` and the prereq tests. One method takes
  `pub(super)` (`flush_serving_barrier`, called from the staying
  `drive_withdrawal` and the mirror-diagnostics tests); the
  `config.rs` `pub(super)` helpers stay as the issue specifies —
  the backoff test imports them from `config`, so collapsing them
  to private would require moving the test, which the rescope
  defers. `wyrd_core::live::X` paths preserved. No behavior change.
- Live sync loop split, phase 2: config extraction
  (`nostr:nevent1qqsgarlva47x5muhk2sme5n86fguuayqwdjx24d0wqa2fvyvas4pvxqpz9mhxue69uhkwunpwdczuap49eehg2t3g3c`):
  the no-engine types move from `live/mod.rs` to `live/config.rs`
  (`LiveConfig`, `FailureClass`, `LiveError`, `SyncReport`/`LiveSummary`,
  quota and barrier types, `PendingObligations`, `CompositionError`,
  the jitter/backoff helpers, `check_retained_ceiling`). Pure move;
  `wyrd_core::live::X` paths are preserved via re-exports. The three
  cross-module helpers take the narrowest compiling visibility
  (`backoff`, `jitter_below`, `FailureClass::index` are `pub(super)`);
  the backoff test gains one import line, every other test is
  untouched. No behavior change.
- Live sync loop split, phase 1: module file rename
  (`nostr:nevent1qqsgarlva47x5muhk2sme5n86fguuayqwdjx24d0wqa2fvyvas4pvxqpz9mhxue69uhkwunpwdczuap49eehg2t3g3c`):
  `crates/wyrd-core/src/live.rs` becomes `live/mod.rs` with the ten
  `#[path]` test attributes shortened accordingly (the `tests_*.rs`
  files were already extracted). Pure rename: no signature, behavior,
  or visibility change; all `wyrd_core::live::X` paths are untouched.
- Live-head projection memoized per durable tip
  (`nostr:nevent1qqsv5z8jrudzpuv8n4f367lrjp4xjvh6zlkszd4gen7d4ccyggs9cmspz9mhxue69uhkwunpwdczuap49eehgu4lj9x`):
  `Engine::live_heads` re-serves the cached verified heads while the
  durable tip has not advanced instead of replaying history,
  rebuilding the DAG, and re-verifying on every call (about 50us per
  snapshot of history before: 5.5ms at depth 100, 80ms at depth 1600;
  repeated reads at a tip are now sub-microsecond). The memo is keyed
  on the store tip so every durable commit retires it with no explicit
  invalidation, and a reopen starts empty like every other live
  projection. Pinned by a replay-count test and a post-commit
   invalidation test; `live_heads_at_epoch` keeps the uncached path
   (`snapshot_heads` now shares the eligible-heads rebuild and warms
   the memo — see the read-path entry below).
- Snapshot read paths replay durable state once per projection
  (`nostr:nevent1qqsyqz48qa80tn2vkr04ffakt62d9ra8mag4e8ae5jkzdcsyhkxqzugpz9mhxue69uhkwunpwdczuap49eehgv48wd9`):
  `snapshot_heads` builds the classified listing over the shared
  eligible-heads rebuild and warms the live-heads memo, so the
  `heads` report's listing plus live join cost one rebuild instead
  of two; merge and recovery `plan` split into a rebuild plus a pure
  `plan_over`, and each `preview` runs classification and its
  locality gate over one rebuild, so `merge --dry-run` costs three
  rebuilds instead of four and `recover --dry-run` two instead of
  three. Preview and commit still share the same decision functions
  (`plan_over`, `select`, `check_local`), and the trust boundary is
  unchanged: non-eligible rows keep their reason with no
  author/tree detail. Pinned by per-path rebuild-count tests.
- Device ids validated as secp256k1 curve points at the parse boundary
  (`nostr:nevent1qqs857qucehn206t5lc2ksyg3var5cr047lg2sp977gpudclta3dn4gpz9mhxue69uhkwunpwdczuap49eehge5xkfs`):
  `Capability::new` rejects a non-curve-point `device` with the new
  `CapabilityError::InvalidDevice` (beside the existing
  `InvalidEncryptionKey` check), and `LiveMailbox::send` refuses an
  off-curve recipient with `MailboxError::InvalidKey` before building
  any gift wrap. One shared `device_id_is_curve_point` gate in
  `wyrd-sync` keys, so `wyrd-core`'s runtime dependencies gain no new
  crypto crate; the bound transition id is a BLAKE3 hash, not a key,
  and stays unchecked. Fail-closed note: a capability committed by an
  older build with an off-curve device no longer decodes (durable
  replay reads the commit as corrupt rather than installing it).
- CLI hex parsers consolidated
  (`nostr:nevent1qqsgzquxttceqlxke6hnmqwn264myw5jn8zg9gryc0mmnsa7gm8jalcpz9mhxue69uhkwunpwdczuap49eehga8888v`,
  follow-up to
  `nostr:nevent1qqsyfxq3flw7nx0slwkvmvpuau47a9xmfsgstk5leulu297af7fvkqgpz9mhxue69uhkwunpwdczuap49eehgfncncm`):
  the five `parse_*` helpers in `commands/device.rs` share one private
  `parse_32_byte_hex` decode-or-usage-error shape; names, signatures,
  and usage messages are unchanged. No behavior change.
- Plan execution replays the durable store once per run instead of once
  per convergence pass
  (`nostr:nevent1qqspuma5u2cne26swr9qxv2aly54ul4n2mk9p4pg25zy6yrl44mdhacpz9mhxue69uhkwunpwdczuap49eehgw6jpj8`):
  the executor commits only snapshot-body, manifest, and local-object
  facts and applies each through the same mutator a replay uses, so a
  landed commit leaves the held projection equal to a rebuild and the
  next pass reconciles from memory. A torn (crash-hooked) commit still
  replays from disk before the next pass, so the in-memory projection
  can never drive work on facts the store never took. Pinned by a
  replay-count test and a crash-stage-by-batch-position equivalence
  test; report counters and recovery behavior are unchanged.
- CLI command tree hardened after the `main.rs` split
  (`nostr:nevent1qqsyfxq3flw7nx0slwkvmvpuau47a9xmfsgstk5leulu297af7fvkqgpz9mhxue69uhkwunpwdczuap49eehgfncncm`,
  follow-up): sixteen single-module helpers return to private
  visibility, the `every_src_file_is_a_declared_module` pin descends
  into `src/commands/`, `docs/design/cli.md` names `commands.rs`, and the new
  `tests/help_contract.rs` verifies the full `--help` tree plus error
  paths against the committed `help-contract.blake3` (46 pages) inside
  the normal cargo gate. No behavior change.
- CLI vault/member/snapshot/device families extracted from `main.rs`
  (`nostr:nevent1qqsyfxq3flw7nx0slwkvmvpuau47a9xmfsgstk5leulu297af7fvkqgpz9mhxue69uhkwunpwdczuap49eehgfncncm`,
  phase 4): `vault` with the status renderer, durable-probe helpers,
  and vault-position report, `member` with the invite/resume renderers,
  carry/invitation-file helpers, and member reports, `snapshot` with
  the merge-path guards and snapshot/recovery renderers, and `device`
  with the bounded reader, identity reports, and the shared `parse_*`
  hex helpers (moved as-is; consolidation stays a follow-up) move to
  `cli/src/commands/`, one module per family. `main.rs` (1,941 → 595
  lines) keeps the dispatcher, `CliError`, and the process host. Pure
  move with `pub(crate)` visibility: no dispatch, lifecycle,
  exit-code, ordering, or error-path change, and the full `--help`
  tree plus error paths are byte-identical before and after.
- Sync engine split by responsibility family
  (`nostr:nevent1qqszz92kdwfwxcle7fdphp5gzcugflfyhmjtdqxza5kh5cv4fzs6yzcpz9mhxue69uhkwunpwdczuap49eehg2zxjr3`):
  the 2755-line `engine/mod.rs` keeps the module doc, `EngineError`, all
  shared types, the `Engine` struct, and the observation accessors, while
  the `impl Engine` verb groups move verbatim to one submodule each
  (`membership`, `authoring`, `delivery`, `carry`, `outbox`, `intake`,
  `materialization`, `plan`, `terminal`) and `impl PendingQueue` moves to
  `pending`. Pure move: every method keeps its signature and reach —
  `pub(super)` becomes the identical `pub(in crate::runtime)` across the
  module boundary — all `engine::` paths resolve unchanged, and the full
  nextest gate passes with no behavior diff.
- CLI sync family extracted from `main.rs`
  (`nostr:nevent1qqsyfxq3flw7nx0slwkvmvpuau47a9xmfsgstk5leulu297af7fvkqgpz9mhxue69uhkwunpwdczuap49eehgfncncm`,
  phase 3): `sync` / `sync_now` with `SyncRunReport`, the pass cap and
  settle constants, the stopping-verdict helpers, and the status/now
  renderers move to `cli/src/commands/sync.rs`. `SyncRunReport` fields
  (plus `accumulate`) are `pub(crate)` for the untouched `tests_sync`
  tree. Pure move: no dispatch, lifecycle, exit-code, ordering, or
  error-path change, and the full `--help` tree plus error paths are
  byte-identical before and after.
- CLI small command families extracted from `main.rs`
  (`nostr:nevent1qqsyfxq3flw7nx0slwkvmvpuau47a9xmfsgstk5leulu297af7fvkqgpz9mhxue69uhkwunpwdczuap49eehgfncncm`,
  phase 2): `mount`, `export` (with the shared offline policy-node
  opener), `pin`/`unpin`/`evict` with their renderers, `role` with its
  renderer and role-file error mapper, and `cache` with its residency
  renderers and `RetentionAccounting` move to `cli/src/commands/`, one
  module per family. Pure move with `pub(crate)` visibility: no
  dispatch, lifecycle, exit-code, ordering, or error-path change, and
  the full `--help` tree plus error paths are byte-identical before
  and after.
- CLI argument and runtime helpers extracted from `main.rs`
  (`nostr:nevent1qqsyfxq3flw7nx0slwkvmvpuau47a9xmfsgstk5leulu297af7fvkqgpz9mhxue69uhkwunpwdczuap49eehgfncncm`,
  phase 1): the clap types (`Cli`, `Credentials`, `RelayArgs`, `Command`,
  the eight action enums) move to `cli/src/args.rs`, the credential and
  identity readers (plus `current_uid`, which only they use) to
  `cli/src/credentials.rs`, and the live-node plumbing (shutdown latch
  and installer, teardown bounds, retention cross-check, loop config,
  bulk binding, serving park/shutdown) to `cli/src/live.rs`. Pure move
  with `pub(crate)` visibility: no dispatch, exit-code, ordering, or
  error-path change, and the full `--help` tree plus error paths are
  byte-identical before and after.
- No-op inserts skip the revalidation read for verified objects
  (`nostr:nevent1qqsrvaekqjr6tpp3426lsm2mjc0ehrnx8z3gcmls7wccqg24rd5kz7gpz9mhxue69uhkwunpwdczuap49eehgd9hdgt`):
  the store keeps a bounded in-process map of length-plus-mtime stamps for
  objects it has already verified, so a repeated insert of unchanged bytes
  pays a `stat` instead of a full file read and BLAKE3 re-derive (about
  half the per-op cost at 1-16 MiB on the measured path; the remaining
  cost is hashing the caller's input, which the `insert` API needs to
  address the object). Any stamp drift falls back to the full re-derive
  that heals bitrot, and a `get` that observes corruption retires the
  stamp so the next insert heals rather than trusting it.
- Tree lookups binary-search the canonical entry order
  (`nostr:nevent1qqsx6h0h9ztknvcyc6e76d5sgzymlednsp4vey4tmnqjl573qnpexzgpz9mhxue69uhkwunpwdczuap49eehgglwlpu`):
  `Tree::get` resolves a component with `binary_search_by` over the same
  bytewise `Component` order entries are sorted by at construction, and
  the mount-free view's per-component path walk uses it in place of a
  linear `iter().find`. A lookup on an N-entry directory drops from O(N)
  to O(log N) per component; the comparator is the construction sort, so
  it can never disagree with a scan. `Tree::get` is additive; no format
  or canonicalization change.
- Manifest entry sort keys compare in place
  (`nostr:nevent1qqsyla3wxrcnnasvw7uh28cqwgcu8thuaue7kcasam9lxltk42jxjrspz9mhxue69uhkwunpwdczuap49eehgzm5sem`):
  `ManifestEntry::sort_key` borrows the 32-byte content identity instead
  of allocating a `Vec<u8>` per call, so canonicalizing a manifest and
  verifying its sortedness no longer allocate. The key order is
  untouched.
- Sync and mailbox test suites split by topic
  (`nostr:nevent1qqsgjnygyl3wqz8ujfwvwvervlet4sn6e5kn0f4kwmvps63jeeev7hcpz9mhxue69uhkwunpwdczuap49eehg9ccgw9`):
  the six oversized suites are split along their existing clusters —
  `engine/tests_delivery.rs` into delivery, stale obligations,
  registration, preframing, and crash stages (shared plant fixtures
  into `tests_harness.rs`); `plan/tests_execution.rs` into convergence
  and bounded execution; `author/tests_admission.rs` into admission,
  reissue, epoch rotation, fill, and admission failures
  (`mint_bare_chain`/`bare_tree`/`relay_catch_up` into
  `tests_harness.rs`); the fetch strike/cooldown cluster into the
  existing `tests_attempts.rs`; `durable/tests.rs` into lifecycle,
  corruption, rebuild, capability, outbox, rotation, reconciliation,
  and permissions (shared fixtures into a new `tests_harness.rs`); and
  `mailbox/tests_delivery.rs` into delivery, outage, and shutdown.
  Pure move: no test renamed, no assertion edited, and the nextest
  test-name set is identical before and after.
- Sync contracts split by theme
  (`nostr:nevent1qqsvq5j5lmgvgzy7x4ay22zmcj4hc530u09eyardhzvs2qd8sjagwdcpz9mhxue69uhkwunpwdczuap49eehgmqylse`):
  `wyrd-contracts`' 3,096-line `sync_contracts.rs` is now a
  `sync_contracts/` directory: `heads.rs` (verified-head classification
  and mounting), `write_path.rs` (publication, carry, and closure),
  `queue_pressure.rs` (deferred delivery and bulk ceilings), and
  `recovery.rs` (conflicted drives, grafting, and owner proofs), with the
  cross-cutting `serving_backend`/`epoch3_child` fixtures in
  `harness.rs`. Pure move: contract names and count unchanged, shared
  `support` rig use unchanged.
- View and backend test suites split by topic
  (`nostr:nevent1qqs9ntumnt0l5fcycq7vxct2m2947j28a4mdmxslg359llprkchdccspz9mhxue69uhkwunpwdczuap49eehg0yykgn`):
  `wyrd-fuse`'s `view/tests.rs` is now `tests_harness.rs` (fixtures only)
  plus `tests_read.rs`, `tests_merge.rs`, `tests_symlink.rs`,
  `tests_chunks.rs`, and `tests_grammar.rs`; `wyrd-daemon`'s
  `fuse/tests_backend.rs` is now `tests_readonly.rs`, `tests_budget.rs`,
  `tests_write.rs`, and `tests_handles.rs`, with the backend-level inode
  lifecycle tests appended to the existing `tests_inode.rs` and the
  cross-cluster `kind_changing_backend`/`publish` fixtures moved into
  `tests_harness.rs`. Pure move: no test renamed, no assertion edited,
  and the nextest test-name set is identical before and after.
- Signing-domain home (`crates/wyrd-format/src/signing.rs`,
  `nostr:nevent1qqs2eg9qr56egtqz8k7jvuarlkm8gjn0lgkuq3j6arsmxvkvxec46lgpz9mhxue69uhkwunpwdczuap49eehgyn7anc`):
  `SignDomain` and the membership/snapshot/owner-proof challenge
  contexts plus finalizations move from `wyrd-sync` into `wyrd-format`,
  so a minimal remote signer recomputes digests depending only on
  `wyrd-format` plus `secp256k1`/`blake3`. `wyrd-sync` re-exports every
  publicly reachable moved path, so no public spelling changes. The v2 request/response
  envelope codec stays sync-side (session framing, per the review
  amendment), as do the epoch-secret vector commitment and the
  owner-proof preimage builder (sync-side key material and `Zeroizing`
  buffers). Pinned bytes identical: no contract change. A scratch crate
  on `wyrd-format` + `blake3` recomputes all three challenges,
  including the full canonical owner-proof preimage.
- Serving surface split (`crates/wyrd-sync/src/serving/`): the 1,145-line
  `serving.rs` is now `vault.rs` (raw byte CAS, no iroh/tokio dependency),
  `mirror.rs` (bounded write-through queue, backpressure, readiness
  barrier), `endpoint.rs` (iroh router, loopback mode, bounded shutdown),
  and `source.rs` (runtime-state adapter), with `mod.rs` carrying the
  module doc and re-exports. No public path changes and no behavior
  change; the conformance tests stay in one file with explicit imports
  instead of three copies of the loopback/poison/tempdir helpers.
  `Vault` keeps the mirror attachment slot (`mirror_slot` /
  `attach_mirror`): the write-through needs an attachment point and
  removing it would change shutdown-detach semantics, so `vault.rs`
  names the mirror types without depending on the transport.
- Issue triage labels (`ROADMAP.md`, `CONTRIBUTING.md`,
  `docs/collaboration-workflow.md`, `AGENTS.md`): `release:backlog` is the
  parked state and every triaged issue carries exactly one `release:*`
  label — an absent milestone is invisible to the label-filtered queries
  release planning depends on. Project labels must never be passed at issue
  creation: creation-time labels are permanent and cannot be retracted
  through a later `ngit label` event (`--remove-label` only covers
  triage-applied labels).
- Wall-clock accounting in the e2e harnesses (`tests/alpha-common.sh`):
  every step header, every check line, and a closing summary now carry
  elapsed seconds, taken from bash's `SECONDS` builtin so no check forks
  a `date`. Three deltas, kept distinct on purpose: run-relative arrival
  on a step header, the cost of one check on its PASS line, and a step
  total so a slow phase is attributed to its own header rather than to
  whatever step follows it. Both harnesses share the helper, so the host harness and
  the gate report the same shape, and the summary is guarded to
  print once per shell even though the harness calls it from both `main`
  and its EXIT trap.
  The gate had no timing at all outside `stop_mount`, so no claim about
  where its minutes went could be checked against anything. First
  measurement, full Linux suite: step 6 is 133s of a 152s run and steps
  1-5 together are 19s, so the offline contract is free and the cost is
  entirely the network phase.
- E2e harness hygiene, all locally provable (the host entry script,
  `tests/alpha-common.sh`, `tests/contract.sh`, new
  `tests/step-grammar.sh` with `tests/test-step-grammar.sh`).
  `run-alpha.sh` skips the ~92MiB closure export when the guest already
  carries the exact binary, mirroring `provision.sh`'s import gate so the
  two cannot disagree into a missing import; a flapping probe falls
  through to the export. `check_no_leaks` scans each log once for all
  secrets instead of once per secret, and fails closed on an empty secret
  set or an unreadable log rather than passing vacuously. The `--step` comma-list grammar is
  one shared `step_max` function with 40 stub checks (1-6/1-15,
  malformed inputs, glob safety, base-10 canonicalization); the guest suite adopts
  it, and the microVM runner and host orchestrator adopt it in the entry
  below. The stub suite runs in CI (shell-tests), so that claim is
  revision-bound; the green full Linux suite (106 checks, 156s) and the two
  end-to-end refusal proofs (`--step 99`, `--step 4,,5`) are
  local-operator evidence, not attached to a revision.
- MicroVM gate batch 2: parallel builds, host phase timing, one `--step`
  grammar (`nix/microvm/run-microvm.sh`, `tests/alpha-microvm.sh`). The
  five builds (wyrd, nak, three runners) run in the background behind one
  fail-fast wait each: the first failed wait kills its siblings before dying,
  so a dead build never burns CPU through teardown, and wall time is the
  slowest build rather than the sum. The runner and the host orchestrator
  both adopt the shared `step_max` grammar, so `--step 01` canonicalizes
  to 1 everywhere and the refusals (`--step 99`, `--step 4,,5`,
  whitespace) hold with one message shape; the `step-grammar.sh` header
  no longer claims a single harness. Host phase headers and PASS lines carry the
  same `SECONDS`-based deltas as the guest helper, closing the last
  timing blind spot the interval-knob decision needs. Build and timing
  proof needs odin (neither runs on macOS); the grammar refusals are
  proven locally below, and the stub suites still pass. Review round:
  backgrounded builds close fd 9 (run-lock discipline, stub-pinned by
  the new `tests/test-runner-fd.sh`), build logs move to
  `$STATE_DIR/build-logs` outside the phase-1 pre-clean (host leak check
  covers both dirs), stubs pin the 1-15 range (40 checks).
- CI `rust` and `nix` jobs run in parallel (the `needs: rust` ordering
  is dropped): wall time is the slower job, not the sum. Wasted nix
  compute when `rust` fails fast is accepted.
- CI's `nix` job no longer assembles the microVM runner disk images on
  every PR (bare `nix flake check` OOMed the runner building
  `microvm-store-disk.erofs`): it builds the `wyrd` and `wyrd-dist`
  checks and evaluates the whole flake with `--no-build`, proving the
  VM topology still evaluates. The runner closures build when a
  microVM run needs them (`nix/microvm/run-microvm.sh`).
- Local quarantine with re-want (peer-repair Part 1, second child;
  OD-12-1 A remove, OD-12-2 A re-want-on-next-waiter, SD-1 A
  client-plane-only): a read that observes verification-rejected
  bytes names the representation to the loop's drain, which emits
  the diagnostic, discards the bytes (new narrow
  `DiscardRejectedRepresentation` operation — verify-then-unlink,
  never a general store `remove`), clears the possession claim via
  an `ObjectRemoved` commit, and leaves the `Cached` policy
  and the waiting reader to re-demand a fresh generation. New
  `ViewError::RejectedRepresentation` verdict (identity + kind);
  structural corruption keeps its unrepairable shape. No durable
  quarantine state; the vault is untouched.
- Local scrub for out-of-band loss (peer-repair Part 1, third
  child): claimed-but-absent bytes are observed at read time (new
  `ViewError::LostRepresentation` verdict, identity + kind — a
  stale `Available` no longer reads as an unreachable peer) and by
  a bounded per-pass presence walk over locally claimed
  identities from a rotating in-memory cursor. The loop's drain
  emits the diagnostic, re-verifies presence (a concurrent heal
  keeps its claim with no redundant fetch), clears the stale
  claim via the second `ObjectRemoved` writer
  (`Engine::record_missing_objects`, resolving each cleared
  identity's retained size from its manifest entry in one batch
  pass), and leaves the intact `Cached` policy for the background
  plan to refetch with no waiter synthesized. The walk runs after
  admission (reusing its snapshot) and the drain clears ahead of
  fetching, so walk-found losses clear on the same pass they are
  observed. No bytes are unlinked, no protocol change, no new
  durable-fact kind; the vault is untouched.
- CI draft and reporter jobs persist the per-repo ngit event cache
  (`.git/nostr-cache.lmdb`) through the actions/cache steps alongside
  the global cache: fresh checkouts discarded the bulk of relay sync
  state every run, so auto-draft cold-synced past the resolution
  deadline on every new PR. Resolution deadline 180s to 480s and the
  per-call bound 120s to 300s as cold-seed cover; scan and publish
  calls are each capped at the time left on a shared per-step budget
  (60s under the 10-minute job ceiling), so a slow run can never
  stall into cancellation and skip the cache save. The reporter save
  step runs unconditionally like the draft one. A hermetic shell-test
  job (`bash .ngit/scripts/tests/run-all.sh`) pins the bound
   arithmetic. Warm runs finish in seconds.
- Local writes pay one durable rebuild instead of four
  (`nostr:nevent1qqsd2mkn4gxkplcxxvkz9gtvgphajy8tg7663xccsxgkeeq6l65679spz9mhxue69uhkwunpwdczuap49eehgscysnc`):
  `put_file`/`remove` rebuilt the durable runtime state and
  reclassified the snapshot DAG once to pick the write base, once more
  to author, and twice again in the head-projection refresh
  (`runtime_state` plus `live_heads`).
  `Engine::begin_write` now captures the eligible heads with the
  rebuilt state that classified them in a linear `PendingWrite`
  session, and `Engine::author_pending_write` reuses it instead of
  replaying; the authored snapshot installs directly as the only head
  (the path admits zero or one prior heads, and a member-authored
  snapshot under canonical membership is eligible with a closure the
  authoring just verified). Parent selection stays engine-side — the
  node only counts heads and mutates the engine-resolved base — and a
  session naming several heads fails closed
  (`EngineError::WriteConflicted`) rather than extending one side.
  Measured on a 200-snapshot drive, release build: per-write 81ms to
  63ms (about a fifth off, growing with history since each rebuild
  replays O(history) facts). No snapshot, membership, restart, or
  multi-head-resolution semantic change.


### Fixed

- `sync now` mailbox verdict requires observation-validity: a
  zero-connected sample with zero supervisor ticks no longer fails
  the run (that is the mailbox's initial state, not a measurement),
  and relay communication in either direction with no observed
  attachment exempts an "unreachable relay" diagnosis — delivered
  intake or relay-accepted sends both prove the relay talked to
  this run, so a stale zero-connected sample cannot convict.
  Attached-then-lost still fails, so a genuinely dead relay keeps
  its verdict — with one residual window: the attachment latch flips
  only on a supervisor-tick observation, so an attachment and loss
  both landing between ticks reads as never-attached. Fixes quiet headless restarts (e.g. `sync now
  --serve` re-park) exiting degraded within a second of startup,
  including runs that attached and delivered mid-run before any
  supervisor tick observed the attachment.
- Release `dist/` archives are copied under canonical names
  (`wyrd-<version>-<os>-<arch>.tar.gz`): one mapping serves the
  build copy, `--verify`, and the `--strict` gate, so the gate can
  no longer drift from what the copy step produces. Unblocks
  archive resolution by name for `wyrd update` and every `--strict`
  release cut.

### Added

- Fetch-failure diagnostics on `sync now` (peer-repair Part 1, fourth
  and last child; OD-14-1 A sync-now-only, OD-14-2 C total-always
  with conditional breakdown and unconditional deadlines, OD-14-3 A
  counts-only): the run prints one line per fired fetch class
  (`transport_errors`, `missing`, `invalid`, `unavailable_keys`,
  `local_failures`) when work is left behind, plus unconditional
  `deadlines` (budget-pressure discards) and `terminal` (identities
  holding a completed terminal generation, a live gauge read once
  at run end) lines, and `quarantine` / `scrub` lines when the run
  did   repair work. Class counters are diagnostic counts, never a
  decomposition of `unfulfilled`; the surface is client-position
  (counts by reason, never identities). `sync status` stays
  durable-only. The step-9 leg scopes `wyrd_core=debug` to its own
  mount (step-6 style) for the pass-line grep; suite-wide
  debug would suppress the `wyrd`-target warn step 2 requires.
- The host harness guards the checkout path: the host entry script verifies the
  guest serves this checkout before building (the instance yaml's
  recorded path, plus a guest mount check — no guest toolchain needed)
  and refuses on a stale share instead of silently testing the wrong
  code; `--re-share` re-points the instance at the current checkout
  and restarts it.
- Explicit convergence-over-delivery invariants (docs only, no behavior
  change): `docs/architecture.md` gains transport-is-never-evidence
  and identity-layering invariants pointing at the DG-3 forget
  contract and `docs/contracts/crash-consistency.md`; `docs/contracts/sync-and-peers.md`
  states recovery attaches to the semantic class (transitions and
  capabilities are state-essential, announcements and content objects
  recover independently); `docs/contracts/resource-limits.md` states locally
  authoritative does not mean locally unbounded.
- Reconciliation view fact kind (`0x18`) and replay arm
  (`21a-reconciliation-fact`): the recipient's per-class durable
  evidence (committed transitions, held snapshots, installed
  capability epochs) commits as a stated view and replays verbatim;
  derivation ignores stated views, torn commits leave the previous
  view, and retirement on an in-memory-only view is refused. A
  statement claiming more than the base facts hold is dropped at
  load with a warning — the claim fails closed while the store stays
  open. Recorded in `docs/contracts/upgrade-contract.md`; no wire behavior yet
  (21b/21c wire the statement and the retire condition).
- Restart-equivalence relation (DG-5): `docs/contracts/crash-consistency.md`
  gains the normative predicate over durable externally meaningful
  state as a per-surface table — survives, rebuilt, lost-correctly,
  or excluded by name — where every row names its observable, its
  verdict, and the strongest pin available (a direct test where one
  can be written, a named derivation where it cannot). Serving
  endpoint identity is excluded by name (residency in, address out);
  the restart-loss rule for memory-only state not yet written
  (peer-repair generations) is normative now, rows land with the
  code. Pinned by nine row and crash-stage tests plus the
  whole-relation invariant
  `a_crash_loses_ephemeral_state_but_no_durable_obligation`
  (asserted across a real mid-flight reopen), the named
  suppression-loss pin, the new status row test alongside the
  pre-existing whole-status tripwire, and the want-registry
  loss test.
- Reconciliation request message and intake (`21b-reconciliation-request`):
  the recipient-originated pull statement as a new control kind
  (`ReconciliationRequest`, `0x04`: requester plus canonical evidence
  bytes, no nonce so redelivery/reseal/re-request converge by content),
  a received-request durable fact (`0x19`: requester plus evidence,
  no subset check — the sender cannot validate another device's
  holdings), and an intake arm that commits the pair on first sight
  inside the existing per-pass budget, dedupes on (requester,
  statement digest) so transport seen-log eviction is safe, suppresses
  requester≠sender disagreement and undecodable evidence memory-only,
  and sheds floods relay-held. The send-side trigger (OD-21-4: durable
  gap — parked deferrals today, unfetchable-head deferred — or
  reconnect edge, never a timer, coalesced to one request,
  volatile already-asked marker, frozen drives silent) derives the
  view live and fans it out without committing — the send path never
  authors facts, so triggers advance no sequence; the live loop feeds
  it the mailbox reconnect edge. Nothing retires yet (21c). Recorded in
  `docs/contracts/upgrade-contract.md`, `docs/contracts/object-model.md`,
  `docs/contracts/resource-limits.md`.
- Reconciliation response and retire condition
  (`21c-reconciliation-response`): the sender answers each received
  statement once per lifetime (volatile answered set, restarts
  re-answer idempotently) — retiring what the evidence covers
  (direct hold, validated-successor ancestry for transitions, exact
  install match for capabilities) by committing `TransitionReconciled`
  (`0x1A`) / `CapabilityReconciled` (`0x1B`) facts naming the
  obligation, recipient, and proving statement digest, and
  retransmitting what it does not through the existing deliver path
  (at most 32 sends per statement, no new wire kind, transitions
  past the recipient's newest evidenced install skipped). Pending
  derives as queued-minus-(delivered ∪ reconciled). Scope boundary:
  transitions and capabilities only — announcement obligations stay
  pending, pinned by test. Recorded in `docs/contracts/upgrade-contract.md`,
  `docs/contracts/object-model.md`, `docs/contracts/resource-limits.md`,
  `docs/design/storage-growth.md`, `docs/contracts/sync-and-peers.md`.
- Reconciliation diagnostics (`21d-reconciliation-diagnostics`):
  `sync status` gains a `reconciliation` row — statements received
  plus transitions and capabilities retired, all from committed
  facts, classes and counts only (no identities, pinned by test) —
  and `sync now` reports the open gap as two gauges
  (`reconciliation: U statements awaiting answer, S stalled`) and
  fails the run while either is open, even with a quiet outbox, so
  automation keying on exit status sees it. The stall half fires if
  and only if an evaluated statement made zero progress and its
  obligations are still owed at end of run (unresolvable
  transition, missing sealing key, a relay that accepts nothing); a scoped
  skip the pass's unscoped delivery then discharges reads zero by
  design. Recorded in `docs/design/cli.md`, `docs/contracts/sync-and-peers.md`.
- Normative DG-3 control-message recovery / forget contract in
  `docs/contracts/sync-and-peers.md`: retire an obligation only on durable
  evidence the recipient's state subsumes it (per-class predicates),
  recipient-originated reconciliation pull, bounded-retention
  assumption, seven normative acceptance scenarios. Qualifies the
  "relay retains every unacked envelope" sentence in
  `docs/contracts/crash-consistency.md` and records the `*Reconciled` fact-tag
  pattern in `docs/contracts/upgrade-contract.md`. Decision only; no behavior
  change. Implementation is gated on this artefact.
- Observability PR 1 (expose what is computed): `sync now` splits
  deferred holds by cause (unseen / status-blocked / shed), accumulates
  every fetch counter plus per-pass sends across all passes, and adds a
  write-path section (snapshot rate, per-source share, admission-to-commit
  latency — process-local; zero for headless runs, which submit no
  mutations); the mailbox line names saturation recoveries; `mount.log`
  dispatch lines carry the mutation-queue backlog beside the latency.
  Lifetime `WriteStats` accumulate at the mutation seam (counts only,
  never paths). `FsStoreError::Corrupt` and `IdentityMismatch` no longer
  carry the object identity (concealment is absence).
- Observability PR 2 (the four missing projections): `sync status`
  names peers as opaque handles (`peer-N`, stable for the rendering —
  never a persisted namespace), reports the durable queue depth
  (outstanding outbox pairs plus reconciliation gaps, from committed
  facts only), convergence from durable facts, and materialization as
  counts; connectivity reads `not observed` because status never
  connects. Live-head author `DeviceId`s render as handles now, not
  raw ids. `sync now` names the senders its intake actually heard, by
  full `DeviceId` — any key that mailed us, member or not. Staged
  carries count in the queue total and render on their own line, on
  no peer line. Deferral-cause attribution is pinned stable across
  redelivery and restart.
- Normative DG-1 mutation/commit boundary table in `docs/contracts/write-path.md`:
  one snapshot per commit-forcing event (folding all pending), dirty-handle
  release as a forcing event, namespace operations as folding forcing events,
  no idle-window commit in v0.3. Decision only; no behavior change and no
  format impact. Implementation is gated on this artefact.
- Local test lane: `[profile.local]` in `.config/nextest.toml` (cheap
  deterministic tests; excludes the contracts binary, the relay cover,
  floods, and the individually slowest tests measured in the P0
  baseline) plus per-area `cargo fast-*` shortcuts in
  `.cargo/config.toml`. The existing default profile is now documented
  as the PR gate; no test was added, removed, or modified.
- DG-1 pending-set coalescing: buffered writes across handles and paths
  accumulate in the daemon's handle overlays, and a commit-forcing event
  folds the whole pending set plus itself into one snapshot
  (`MutationKind::Fold`, per-member dispositions, same-path tie-break with
  forcer privilege, aborted folds restore members to pending). Same-path
  append sequences concatenate in buffering order. The debounce-save
  workload commits one snapshot per save (50 to 10 across the committed
  workload test) with byte-identical final content. No format impact:
  only when the snapshot boundary fires changes, not what a snapshot is.
- Normative DG-4 retention/refusal contract in `docs/design/storage-growth.md`
  with the authorization half as `docs/contracts/trust.md` T18: serving members and
  vaults may decline to retain what an authorized member authored, at the
  enforcement points the contract names (receive-path pre-admission gate;
  residency refusal after durability — announcement barrier on the
  authoring device, mirror admission and serving maps on a receiving
  peer). Eviction and unbounded-growth-as-contract are refused for v0.3.
  Decision only; neither ceiling is enforced yet, no behavior change, and
  no format impact. Enforcement, the accounting prerequisites
  (vault-seeing counter, durable refusal state, `RetainedBytes`
  decrement), and the acceptance tests are the implementation follow-up
  gated on this artefact.
- Retention constraints v0.x must preserve in
  `docs/contracts/retention-constraints.md`: retention vs residency model, the
  transition-churn adversary, refusal semantics over the DG-4 A/B bridge,
  accounting prerequisites as contract, and what v0.3-v0.4 must not
  introduce (no eviction, no pruning, no rate limiting of durable
  commits, no wire refusal signal, no quota-pressure reclamation).
  Decision only; no behavior change and no format impact. GC
  implementation stays post-v1.
- Generation-scoped terminal fetch state with waiter completion
  (`docs/design/peer-repair.md` Part 1, first child; OD-11-1/11-2/11-3 all
  option A): `FetchStatus::Unavailable` carries the completed
  generation; the engine tracks per-identity attempt generations fed
  by the representation-level strike ledgers and completes a
  generation when every representation is cooled on failure evidence
  (attempted generations only — never on budget backoff, absence,
  missing keys, or local refusals). The corrupt   verdict is reserved
  for all-invalid evidence. Terminal generations complete their
  waiters with bounded `EIO`, retire from want admission, reopen as a
  new generation on observed demand (sticky reopen notes — a waiter
  never blocks on an existing verdict), and publish through the
  serving projection via the revision gate. Memory-only throughout: no
  durable fact, nothing survives reopen. No format impact and no
  protocol change; quarantine, scrub, and diagnostics are the
  following children.
- Retention accounting follow-through (OD-26, `feat(cli): predictable
  retention`): `RetainedBytes::subtract` (saturating, removal paths only —
  quarantine is a decrement only where it actually removes bytes);
  `check_retained_ceiling` startup diagnosis for a quota below current
  retention; `wyrd policy budgets` reports retained content (quota-enforced),
  fact log and sync vault (observational) plus an explicitly
  non-authoritative advisory ceiling when no quota is configured; and a
  committed measurement showing 100 opens of unavailable content commit
  1 fact in 1 commit file with no amplification (4 fsyncs per commit is
  derived from the commit protocol, not counted). No CLI quota flag,
  no default ceiling, no enforcement change: fetched bytes, the vault,
  and the fact log still cross no ceiling.
- Negative contract for the reader-set format break (contract 55):
  a synthetic pre-`readers_root` transition document refuses with
  `MembershipError::Truncated` instead of reinterpreting the tail,
  and a commit carrying the short record fails load with
  `DurableError::CorruptCommit` while a fresh handle still refuses
  it identically — pinning the 0.2.0-alpha compatibility claim
  (tests only, no behavior change).

### Fixed

- Bootstrap seal binds the envelope version and the ephemeral key into
  the AEAD tag: the AAD is now `"wyrd bootstrap v1" ‖ version ‖ drive ‖
  recipient ‖ encryption key ‖ inviter ‖ ephemeral pk` (mirroring the
  rotation fix in 7060570), and the signed plaintext repeats the full
  header instead of omitting the version and the ephemeral key.
  Wire-affecting: bytes sealed by an older build no longer open, which
  is the new construction refusing the old encoding by design
  (nothing deployed, alpha).
- Bulk transport shutdown is graceful-or-abort instead of fail-on-wedge:
  the endpoint close gets a short bounded graceful attempt (5s,
  `wyrd_sync::GRACEFUL_CLOSE_DEADLINE`); on expiry the endpoint
  is aborted, a warning names the graceful-close timeout, and shutdown
  still exits 0. Shutdown success means Wyrd stopped its own work and
  released its resources — it no longer requires relay infrastructure
  to acknowledge graceful closure, which intermittently held TERM
  shutdown past the 60s bound (step 6) with live relay connections
  that had no reason to drain.
- Drive custody files are created with explicit restrictive modes on
  Unix, independent of the process umask: `store-key.wrap`, `keystore`,
  `pairing.secret`, and `LOCK` at `0o600`, the drive directory (and
  `commits/`) at no wider than `0o700`, `DRIVE` at no wider than
  `0o644`. Modes are never loosened — a replaced custody file takes
  the hardened mode — and only the leaf directory this call creates is
  restricted, except that establishing fresh drive state restricts the
  directory it is given (missing parents above the leaf keep the
  operator's modes); pre-existing files, directories, and established
  drives are otherwise untouched (inspect a pre-fix drive with `stat`,
  repair by hand).
- Disambiguate the bare invariant refs in the upgrade-contracts index
  (`crates/wyrd-contracts/src/lib.rs`) to name `docs/contracts/upgrade-contract.md`
  explicitly (comment only): `docs/architecture.md` now also carries ten
  invariants, so the bare counts were ambiguous. The orphan-ignore half
  of entry 32 additionally points at `docs/contracts/crash-consistency.md`, where
  `orphan_files_are_ignored` is pinned.
- Correct entry 28's wording in the upgrade-contracts index and its test:
  the gate-half probe forges a sealed control version and fails closed
  with `ControlError::UnknownVersion`, not a forged envelope version
  failing open (comment only).
- Refresh two stale control-plane wiring comments
  (`crates/wyrd-sync/src/control/mod.rs`, `message.rs`): relay delivery
  via `wyrd-core`'s `LiveMailbox` has landed, so they no longer read
  as pending work (comment only).
- Drop the unused `nostr-connect` workspace pin and its pre-granted
  `wyrd-daemon` allow-list entry: no member declares it, nothing
  imports it, and the pre-grant would let a future addition slide
  past the layer check silently. Re-add both with the NIP-46 session
  wiring (trust.md T16).
- Operational state directories land owner-only from creation
  (`nostr:nevent1qqsyfct79g8mzw84wf6uq6snw20sg97xsngx8gxyp8rnyt8qez49zdcpz9mhxue69uhkwunpwdczuap49eehg5u9vq7`):
  the custody fix left the `escrow/`, `vault/`, and `serve/`
  subdirectories umask-derived; they now follow the same
  creation-only contract as the custody files. The escrow write
  establishes its directory through `ensure_owner_only_dir` and writes
  the epoch sidecar through `atomic_write_mode` at `0o600` (a crash
  between temp and rename no longer strands a group-readable sidecar
  holding a wrapped epoch secret), and `Vault::open` and the serving
  endpoint's `serve/` creation harden their leaves the same way.
  Modes are chosen, not umask-derived — pinned under umask `0o000`
  and `0o077` — and opening never chmods: a pre-fix drive's loose
  directories keep their modes until repaired by hand. No durable
  bytes change.

## [0.2.0-alpha]

### Added

- Headless synchronization without a mount: `wyrd sync status` reports
  durable sync state (pending outbox obligations, known membership tip
  against held epoch secrets, live heads with classification counts,
  mailbox posture) and never connects; `wyrd sync now` runs the mount's
  sync machinery with no FUSE session, bounding the run at 32 passes
  and reporting quiet, quiet-with-unfetchable-heads, or the pass cap.
- `wyrd sync now --offline`: explicit opt-in to a relay-less local run
  (idle intake, local obligations only).
- `wyrd member list | log | status | remove | rotate | set-owner`: offline membership-log projection plus owner-gated
  authoring of removal, key rotation, and ownership change.
- `wyrd member invite` and `wyrd device pairing-request | join`: a
  file-based pairing and invitation flow for adding a device across two
  drive directories, including reader invitations.
- `wyrd member resolve <winner> --void <sibling>...`: owner-signed
  resolution of a frozen membership-conflict epoch.
- `wyrd snapshot list | heads | plan | merge`: offline snapshot-DAG
  projection and deterministic merge of conflicted live heads over an
  explicit per-path spec (`--take path=@N`, `--drop path`,
  `--default @N`), with a dry-run `plan`.
- `wyrd pin | unpin | evict | cache status|policy`: durable per-subtree
  materialization policy, two independent columns (retention POLICY vs
  LOCAL presence), offline and idempotent, never altering a snapshot.
- `wyrd export`: guaranteed offline data egress — files, directories (empty
  included), symlinks, and the executable bit as an ordinary tree,
  conflicts as `name@N` siblings, staged and renamed so a failure leaves
  no partial tree.
- Read-only **reader** membership role: admitted readers receive the same
  capabilities as members and converge past admission, but author
  nothing and have their announcements suppressed at intake.
- Post-invitation epoch keys are delivered by ECDH rotation framing
  (`ROTATION_VERSION` 0x01 → 0x02, owner-proofed), so a newcomer joins
  into the current epoch rather than the invitation's epoch.
- Durable control-plane delivery obligations: transitions and
  capabilities are queued with their authoring, sealed once for
  byte-identical retries, and marked delivered only when at least one
  **relay accepts** the write (`SendReport.accepted > 0`).
- Multi-relay supervised mailbox: repeatable `--relay`, per-relay
  health polling into `MailboxHealth`, capped-backoff
  drainer/relay recovery, one stable subscription per mailbox with
  CLOSE+REQ resubscribe transactions, and relay-sent subscription
  closures counted in `closed_subscriptions` instead of reading as an
  idle mailbox.
- Per-relay send forensics on the control-plane send path
  (`mailbox send relay outcome`, debug): accepted and non-accepted
  relays are named with the relay's own message.
- Supervised live loop: per-class failure supervision (mailbox, store,
  engine) with equal-jittered capped backoff and a separate consecutive
  cap per class, event-driven pacing woken by inbound mail, and
  composer-owned ordered teardown (session join, admission close, loop
  join, then transport under bounded deadlines).
- Runtime resource budgets (`ResourceBudgets`): want registry, want
  admission per pass, mutation queue, parent tokens,
  per-handle and aggregate write buffers, dirty handles, open handles,
  open-capture bytes. Defaults only — the binary takes no flags.
- `crates/wyrd-core` and `crates/wyrd-namespace` extracted from
  `wyrd-daemon`: the embeddable node is presentation-agnostic, and the
  namespace value model and verification-proof token are
  provider-neutral. `wyrd-fuse`'s production link graph reaches neither
  `wyrd-sync` nor any iroh crate, now machine-enforced transitively by
  contract 34.
- Per-syscall diagnostics: `tracing` events plus per-request FUSE
  request probes (opcode, latency, errno) on stderr and in
  `mount.log`, and a teardown phase line per shutdown stage.

### Changed

- **Membership transition encoding (format break).** The canonical
  transition document gained a `readers_root` field and a
  `0x04 AdmitReader` change tag. **A drive created by v0.1.0-alpha.1
  does not open under this build.** Old records are refused, not
  reinterpreted (see `docs/contracts/upgrade-contract.md`).
- Bare `wyrd sync now` without `--relay` is refused with a usage error
  instead of exiting 0 with an idle intake; pass `--offline` for the
  relay-less local run.
- Closure of the mounted write path: the daemon-owned mutation queue
  now drains admitted mutations after the live loop returns instead of
  settling them, so unmount-time commits of still-dirty handles execute
  against a still-open queue.
- The serving endpoint is member-hosted in the shipped composition
  (`WyrdNode::open_serving`), so a serving peer in v0.2 holds the
  identity, epoch keys, and live mailbox — the keyless-replica posture
  is the design target for future serving surfaces, not today's
  composer (`docs/contracts/trust.md` T17).
- Resigned identical capabilities are deduplicated at intake against the
  committed-capability projection before the per-pass fact budget is
  charged.

### Fixed

- A dirty handle torn down at unmount committed a truncated image and
  reported success. The commit now fails closed when the buffered image
  is absent, and the full-image-across-teardown case is pinned
  (`live_mount_preserves_dirty_handle_across_shutdown`).
- `establish_drainer` no longer `expect`s drainer readiness; a drainer
  that dies before signalling is a reported transport error, and the
  supervisor rebuilds (`dropped_readiness_reports_a_transport_error_not_a_panic`).
- Removal of an unreadable or non-file custody record is refused before
  the store opens.
- Capability `unwrap` no longer accepts a secret vector shorter than the
  transition's epoch.

## [0.1.0-alpha.1]

### Added

- Local drive lifecycle in the `wyrd` binary: `wyrd init` creates identity,
  root custody, and genesis membership; `wyrd mount` serves a live
  read-write projection with clean shutdown on SIGINT/SIGTERM.
- Mounted write path: daemon-owned mutation queue, namespace operations,
  and append-handle semantics behind the FUSE mount.
- Demand-driven fetch: opening non-local content registers a want and
  blocks bounded (`EIO` on expiry), with read-side chunk demand and a
  real-iroh serving endpoint answering peer fetches by transport root.
- Encrypted control plane: NIP-44 mailbox sealing with a durable
  seen-event-id dedupe log, supervised live NIP-59 relay mailbox, and
  per-pass route publication into the fetch plane.
- Typed-error convention across daemon and sync boundaries (one
  `thiserror` enum per module; fail-closed authorization with
  restore-then-report recovery), documented in
  `docs/contracts/error-conventions.md`.
- Nix flake distribution: `packages.wyrd` / `apps.wyrd` (`nix build .#wyrd`,
  `nix run .#wyrd -- --help`) built from the committed `Cargo.lock` with the
  toolchain pinned in `rust-toolchain.toml`, for `aarch64-darwin`,
  `aarch64-linux`, and `x86_64-linux`. `devenv.nix` stays the development
  environment; the flake is distribution only.
- Deterministic per-platform release archives: `packages.wyrd-dist`
  (`nix build .#wyrd-dist`) produces the `wyrd-{version}-{platform}.tar.gz`
  named in `.ngit/release.yaml`, so a main release always covers every
  application platform.
- `nix` CI gate (`.ngit/act/workflows/workflow.yml`): `nix flake check` on push to
  `master` and on `ready_for_review` for PRs touching the flake, the Rust
  workspace, or the workflow itself.
- Release manifest (`.ngit/release.yaml`): per-platform `wyrd-{version}`
  archives for ngit releases, with notes extracted from this changelog.
