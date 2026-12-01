# Desktop shell: Tauri management UI as a non-owning client

Status: Proposed / Open. This note owns the desktop shell shape: the
split between the Tauri backend crate and the web frontend, the IPC
discipline between them, the Nix GUI-dependency boundary, and the
staging into implementable pieces. Normative invariants live in the
contracts linked below — including the desktop lifecycle contract
(`../contracts/desktop-lifecycle.md`), which owns window close,
application quit, launching, and explicit lock. Nothing here authorizes a contract change; the
drive-owner interface (`../contracts/owner-interface.md`) wins every
conflict with this note.

## Goal

A person installs one artifact, launches it, and creates, sees, and
leaves a drive — settings, drive status, lifecycle controls — without
a terminal and without learning the `wyrd` CLI exists. That sentence
is the v0.4 acceptance test (`ROADMAP.md`, v0.4: "without learning
what the `wyrd` CLI is. The UI talks to the drive-owner interface,
not FUSE").

The UI never owns a drive. It is a non-authoritative client of the
drive-owner interface against the independently installed owner
(OD-06-E shape 3): the owner process holds the store and serves
`owner.sock`; the shell forwards operations and interprets nothing —
the same rule as the interface itself.

## Non-goals

- File Provider extension (issue 17 owns it), native per-platform UI
  reimplementations (rejected by OD-06-C absent demonstrated
  inadequacy), auto-update (v0.8), Windows (out of v0.4 per
  `docs/architecture.md`, "Fixed scope").
- Any second mutation path. DG-1's single mutation queue stays
  enforceable: no mutation route through the UI except `submit`
  against the owner's queue, ever.
- Functional views before the interface's consumer rehearsal lands.
  Shell + IPC discipline + contract gate scaffold in parallel; the
  views go live against the interface, not against mocks that invent
  semantics.
- Views beyond the first three. Drive lifecycle (create/join/leave),
  status/posture, and settings ship here; notifications, storage
  usage, and conflicts render through this shell later (issues 18–26).

## Inherited decisions (not re-argued)

- OD-06-C: Tauri for the shared desktop management UI; scope is
  settings, status, lifecycle.
- OD-06-D: desktop distribution ships the host, no discoverable CLI
  entry; the CLI stays first-class and permanent.
- OD-06-E: independently installed owner + Tauri-as-client is the
  production target; a supervised owner needs an explicit scope
  change.
- 16's contract: thin forwarder over `MutationQueue::submit` plus
  status structs, member-hosted disclosure bound, freshness facts. The
  golden vectors (`crates/wyrd-owner-client/vectors.json`) pin the
  bytes both sides agree on; the shared Rust client
  (`crates/wyrd-owner-client/src/client.rs`, re-exported for historical
  importers at `crates/wyrd-daemon/src/owner/client.rs`) is the only
  transport any
  in-language consumer uses.
- OD-16-F: fail closed on absence; recovery is reconnect-only.
  Transport failure never authorizes retry; an unconfirmed outcome is
  reconciled by re-reading through the owner, never recorded as
  success or failure.
- Rejected shape, enforced not remembered: a Tauri UI that owns the
  drive directly (couples UI lifecycle to store ownership, violates
  owner-independence). The `layer_contracts` gate below fails closed
  on it.

## Prerequisite: which binary serves the socket (P2, decided option A)

The P2 owner-socket issue was load-bearing for every composition this
note describes and has landed: both `wyrd owner` / `wyrd-app` (via
`run_composed_owner`) and `wyrd mount` bind `owner.sock` through the
shared `OwnerService`, so a desktop composition running the drive
under `wyrd mount` leaves the window with its interface — the
"mount breaks the desktop app" failure is gone. The alternative
(marking `wyrd mount` explicitly non-product) was rejected: the
desktop-managed surface includes mounted drives, and `wyrd mount`
stays product. The shell builds against exactly one unambiguous
owner surface; the composition test pinning the decision
(`mounted_owner_serves_socket_alongside_backend`: `lookup`/`read`/`submit`
over `owner.sock` while the backend holds the same shared arcs) is
the shell's precondition, not its work.

## Bootstrap and discovery: registry file plus OS services (proposed)

The first connection is specified here; the scaffold must not begin
until this section is approved, and stage 0 stays blocking until
then. Before any drive exists there is no `<drive_dir>/owner.sock`
to connect to, and the interface runs no discovery service — so the
installation-to-first-drive path needs a bootstrap contract. The
candidate shapes were:

1. A separately installed service owns a stable endpoint and manages
   drive registration; the UI always talks to the stable endpoint
   first.
2. The installer provisions and starts the owner independently, with
   a defined bootstrap endpoint the UI knows without discovery.
3. The UI supervises the owner process itself.

Option 3 changes OD-06-E and requires an explicit scope decision;
it is rejected here — it must not arrive silently as a bootstrap
convenience. The P2 socket-composition decision does not answer this
question either: making `wyrd mount` expose the socket still leaves
a new installation with no owner to discover before anything is
mounted.

The proposed shape is option 2, with the endpoint as a file, not a
socket: no new daemon, no new protocol, no general-purpose control
plane. Three pieces, all precedented in-tree:

- **A per-user drive registry**, created at install time with
  owner-only permissions — and owned, at the filesystem level, by
  the user account, with the desktop application's registration
  flow as its normal writer. It is per-user configuration, not
  privileged system state, so no installer-side registry manager is
  introduced; "owned by the installer" means the installer creates
  and perms the file, nothing more. Each entry holds drive facts
  (`name`, `drive_dir`, relay set, service name, mode) and never
  secrets. Updates are crash-safe: write to a temporary file in the
  same directory, sync it, atomically replace, and sync the
  directory, so an interrupted registration can never leave a
  truncated registry that makes every drive undiscoverable. The UI
  treats every entry as untrusted configuration: it validates paths
  before use and still authenticates each owner connection with the
  existing local peer-credential and protocol checks — registry
  content is discovery metadata, never proof of drive identity or
  authorization. Proposed locations, not frozen:
  `XDG_STATE_HOME/wyrd/drives.json` on Linux,
  `~/Library/Application Support/Wyrd/drives.json` on macOS,
  resolved through the platform path APIs the frontend already uses.
  The provisioning form suggests new drive locations beside the
  registry as `<base>/drives/<name>` (`base` is the registry's own
  directory, derived from the credential base; editable, never a
  second source of truth — the CLI validates the path and the store
  creates missing parents, hardening only the leaf).
  JSON, not TOML, deliberately: the daemon already carries
  `serde_json`, and the registry must add no third-party dependency
  to its closure — the format follows the dependency rule. Two
  writers share the file under one rule, not one writer: the
  registration flow and the desktop shell (hand-editing is never a
  writer). Both hold an exclusive lock on the registry's lockfile
  sibling for the whole read-modify-write, validate every candidate
  or refuse the write, carry forward entries they do not understand
  verbatim — and refuse rather than replace a file they cannot read
  (malformed, or a newer version they must not downgrade) — follow
  the crash-safe order above, and the desktop verifies by rereading
  — so concurrent rewrites serialize instead of losing entries
  (atomic rename alone does not stop lost updates).
- **Per-drive owner services**, installed from a template the
  installer ships: a launchd agent per drive on macOS, a systemd
  user unit per drive on Linux — the same shapes `nix/drive`
  already supervises declaratively, but provisioned imperatively at
  registration time for non-Nix users. The OS service manager owns
  the process lifecycle within the login session: enablement is
  startup-at-login (after authentication, never pre-login), and a UI
  that exits or crashes never takes the owner down with it, because
  launchd/systemd — not the UI — is the parent. Logout ends the
  session and its owners; lingering past logout is forbidden. The service runs
  `wyrd owner start` or `wyrd mount` (at its registered mountpoint) with
  the registration's credential reference (`--identity-file` /
  `--passphrase-file` for file-backed drives, `--credential-backend
  os-store` plus `--credential-account` for store-backed drives;
  never a bare env-keyed binary: the supervised owner must load
  secrets in service context through the loader boundary, never
  from the environment or a pipe),
  routed through the CLI's `wyrd supervise` verb (OD-34-C) in the
  same binary. Managers cannot distinguish the binary's collapsed
  exit codes on their own — every CLI failure is 2 except the
  terminal held-drive 78 — so the verb maps the wait status onto
  the exit the supervisor's policy wants, exactly as the Nix
  services already do: launchd `KeepAlive` restarts the verb's
  exit 0 and never its 78; systemd `Restart=on-failure` with
  `RestartPreventExitStatus=78`, backoff, and start limits. A bare
  owner binary cannot express this distinction, so a managed
  service renders the verb rather than a bare command. Readiness
  is a log line from the posture sidecar, never an exit code; a
  fresh sidecar logs ready, a missing one warns after the bound
  and supervision continues. A stale socket entry
  from an unclean shutdown is reclaimed at bind while the store
  lock is held, so a restarted owner never wedges on its
  predecessor's socket. The UI distinguishes the lifecycle states
  the policy produces: a restarting owner reads as temporarily
  unavailable (starting / retrying, with the loop's pause switch
  and pass count telling quiet apart from dead), while a disabled
  drive stays registered with its service stopped and an
  unregistered drive simply disappears from discovery — disabling
  stops the service without touching drive data, and only an
  explicit shutdown of the service is a deliberate stop, as
  opposed to a crash the manager will retry. The absence drill
  covers the temporary case; the permanent cases get their own
  first-class states, never an error toast.
- **Owner credential loading independent of the UI.** The owner
  must obtain its secrets without the UI alive: at login, at
  restart, whenever the session runs and the UI is closed.
  Secrets live in the OS keychain / credential store (issue 25
  owns the mechanism), and the service's loading behavior must
  work in the actual service context — a launchd user agent or
  systemd user unit within the authenticated session, not a login
  shell and never pre-login. The owner is intended to be bounded
  by the login session (see `docs/contracts/desktop-lifecycle.md`):
  logout ends it subject to OS teardown, and lingering past logout
  is forbidden (enforced at enable and start; a lingering change
  while the owner runs is an explicit limitation, not monitored).
  The sharp edge
  is macOS, where keychain access can depend on login and unlock
  state: items carry default access with no per-application trust
  list (see `docs/contracts/credential-loading.md`), so no
  registration-time grant is needed — the first agent read
  succeeds with no prior GUI visit while the login keychain is
  unlocked — but the requirement is fixed here — if the secrets
  are unreachable in service context, the drive reads as
  registered but unavailable, never as broken, and the UI says
  exactly that.
- **A fixed handoff sequence** for create and join, with
  initialization as an explicit owner-side provisioning operation
  that runs before anything is registered. Creating is
  `Engine::create` (new single-device drive; fails if the directory
  already holds one); joining is `Engine::join` (sealed
  invitation file; commits genesis, and the
  admission itself still arrives through normal intake, so the join
  is not complete until the loop confirms it). Both run in the same
  ownership model as everything else — exclusive keystore access,
  no UI-held store — and neither is a mutation through the UI: the
  UI never acquires authoring capability, it only drives the
  provisioning flow whose terminal states the owner defines. The
  order is fixed: initialize → verify the open (`open_keystore`
  succeeds) → write the registry entry → install, enable, and start
  the per-drive service → verify the socket. Registration and
  enablement happen only after initialization succeeds, never
  speculatively. A managed service needs at least one relay: a
  headless `wyrd owner` refuses a relay-less drive, so supervision
  without relays is refused with that pointer instead of installing
  a definition that can never verify. Partial completion has
  explicit recovery, and a drive is reported ready only when its
  socket verifies this session — never because its registry entry
  exists:
  - initialization fails (directory already holds a drive, bad
    invitation) → nothing is registered; the error surfaces, and a
    retry that finds an existing drive reconciles instead of
    re-creating (`create` refuses; the flow detects and re-verifies);
  - initialization succeeds but the registry write fails → the
    drive exists on disk, unregistered; registration retries
    idempotently;
  - registry written but service installation or enablement fails
    → registered but unavailable; enablement retries, readiness
    is withheld;
  - service starts but the socket never verifies → registered but
    unavailable, same handling.
  The UI's drive states mirror exactly this: not registered,
  provisioning incomplete, registered but unavailable, verified
  available. No larger provisioning state machine is invented; the
  owner stays authoritative for actual drive state, and the
  registry entry is a claim to verify, never proof of health.

Why a file instead of the stable-socket endpoint the review
preferred: a socket endpoint needs a always-on manager process
speaking a new protocol with its own auth, lifecycle, and failure
modes — a control plane built solely to solve initial discovery.
The registry file plus the OS service manager provides the same
properties (stable location, installer-provisioned, UI-independent
lifecycle) with two precedented mechanisms and zero new privileged
code. Per-socket peer authentication stays exactly where the
interface puts it: same-UID checks at each drive socket.

P2 interplay (decided option A): the owner server moved into the
shared composition, so registered desktop drives may run mounted;
the non-desktop marking was rejected. The registry records the mode
per drive; it does not re-decide P2.

Stage-0 exit: the handoff runs end to end through the built
command — `wyrd drive … bootstrap` registers, a separately spawned `wyrd
owner … start` owns and serves, a non-owner `OwnerClient` gets a terminal
`observe` answer out of the drive socket, and SIGTERM shuts the
owner down clean — pinned as the `bootstrap_then_owner` CLI
integration test, with the supervise wait-status mapping pinned by
the CLI's supervise tests and the `test-supervise.sh` harness leg.
What stays manual,
documented on the bootstrap issue: enablement and restart under a
real launchd agent / systemd user unit, which no CI sandbox
provides. The installer mechanics (template, enablement UX,
keychain wiring) stay with the installer issue; what stage 0
freezes is the registry shape, the service template's supervision
contract, and the handoff order above.

## Shape: backend crate plus frontend directory

Tauri's default nests the web UI and the Rust backend in one folder.
This note splits them:

- `crates/wyrd-desktop`: the Tauri backend. A workspace member like
  every other crate, subject to the `layer_contracts` DAG. It owns
  the app identity (identifier, bundle metadata, `tauri.conf.json`,
  capabilities, icons) and exactly one IPC command surface over the
  shared `OwnerClient`. Named desktop-scoped deliberately: a future
  mobile surface gets its own crate and platform story (v0.6), and
  this crate must not imply cross-platform generality.
- `apps/desktop/`: the web frontend. Toolchain-pure (bun, matching
  the `languages.javascript.bun` toolchain already in `devenv.nix`);
  no Rust code, no Cargo membership, invisible to the dependency-DAG
  checker by construction. The three views live here and talk to the
  backend through Tauri IPC only — never to the socket, never to the
  wire bytes.

`tauri.conf.json` lives with the backend (`crates/wyrd-desktop/`),
with `frontendDist` pointing at the built `apps/desktop/` output and
`beforeDevCommand` (`bun run dev`) / `beforeBuildCommand`
(`bun run build`) executing in `apps/desktop/`. No deno anywhere:
the reference editor runs its frontend under deno, but this
workspace's JavaScript toolchain is bun (`languages.javascript.bun`
in `devenv.nix`) and the desktop frontend follows it.
Rationale: the backend owns the app identity and
the IPC surface, so the config that names both sits with it; the
frontend directory stays free of Rust tooling, and `cargo package` /
`cargo check` never see web assets. `cargo-tauri` accepts a config
path, so the non-default location is one flag, not a fork.

## Backend IPC discipline

One Tauri command per interface operation the shipped UI needs,
forwarding through the shared client: `lookup`, `stat`, `readdir`,
`read`, `observe`, `liveness`, `freshness`, `capture_parent`,
`submit`, plus backend-owned reconciliation after unconfirmed
answers. `pause` and `resume` stay out of the initial surface: the
three first views contain no synchronization controls, and there is
no benefit in exposing every owner operation because the interface
supports it. They arrive with the first UI requirement that names
them. The rules, all inherited from the interface contract:

- Forward, never interpret. Refusals travel through as data with
  their codes intact; two refusals are never collapsed into one.
- The four-way answer taxonomy is preserved end to end:
  `Unavailable` (no transport — the owner is down, which says nothing
  about any drive), `Unconfirmed` (no terminal answer — outcome
  unknown), `Refused` (terminal owner refusal), `Incompatible`
  (protocol mismatch). The frontend distinguishes all four because a
  retry decision depends on which one came back.
- Poison on `Unconfirmed`. The shared client already poisons the
  broken connection; the backend drops it and reconnects. Recovery is
  a new connection, never a resumed stream.
- Dirty-quit discipline. A sent request is not a committed write.
  Two cases, specified separately because only one of them can offer
  any guarantee:
  - Graceful shutdown. Track outstanding requests, and let each
    reach its terminal answer or its defined timeout. The drain
    does not gate admission: a command dispatched during the drain
    still enters. Report nothing as success without the
    owner's authoritative answer. Only then finish orderly shutdown.
  - Forced termination or crash. Make no claim about any outstanding
    mutation: the owner may have committed it even though the answer
    never reached the frontend. On next launch, reconnect and
    reconcile the affected paths through the owner before permitting
    a retry. This case stays possible no matter how carefully the
    graceful path is implemented.
- Reconcile before retry. After `Unconfirmed`, re-read the touched
  paths through the owner (`reconcile_lookup`: absence is data, any
  other refusal propagates, a transport break stays `Unconfirmed`)
  and decide from the re-read. Fold needs extra care: re-read every
  path it touches.
- `OwnerClient` is synchronous. Tauri commands are async. The backend
  runs the client off the async runtime (blocking pool), so a
  120-second `DEFAULT_RESPONSE_TIMEOUT` wait never stalls the event
  loop. No new async runtime edge is introduced for this; the exact
  pool wiring is implementation detail.
- No store opens. The backend never opens a drive directory, never
  links the durable side, never serves presentation. If a future
  contributor reaches for `wyrd-core`, `wyrd-sync`, `wyrd-view`, or
  `wyrd-format` from this crate, the gate (next section) refuses.
- Drive identity rides in every drive-scoped command, never in
  backend state. Each command that touches a drive takes the
  absolute drive directory as an exact string — the same rule as
  the settings keys — and the backend resolves the connection
  from it. The frontend's selected drive is presentation state,
  never an authorization boundary: there is no implicit active
  drive in backend state, and a selection must never authorize
  access to another drive's connection (no confused deputy across
  drives). Authorization stays with the owner connection — the
  socket's same-UID and protocol checks — not with the path
  string, and registry content stays discovery metadata, never
  proof of identity.
- One client per drive connection, held under exclusive access.
  The shared client is sequential (`&mut self` per exchange) and
  poisons itself on the first `Unconfirmed`, so concurrent Tauri
  commands serialize on that drive's single instance; when one
  request poisons the connection, every operation on that drive
  after it resolves `Unconfirmed` without touching the socket,
  and reconnection mints a new instance for that drive only. A
  poisoned connection for one drive leaves every other drive's
  connections untouched — per-drive failure isolation is a
  property of the connection map, not an accident of scheduling.
  Outstanding operations at reconnect time resolve
  `Unconfirmed` — reconnection never replays a mutation and never
  converts an unconfirmed outcome into success. The implementing PR
  demonstrates these properties; the exact blocking-pool wiring is
  implementation detail, but the concurrency contract is not left
  implicit.

## Responsibility boundary: backend owns recovery, frontend owns display

"Forward, never interpret" governs the backend; the frontend's
four-way taxonomy handling governs display and explicit user
decisions. The split:

| Responsibility    | Backend                  | Frontend                    |
| ----------------- | ------------------------ | --------------------------- |
| Transport         | Owns                     | None                        |
| Protocol taxonomy | Preserves typed results  | Receives typed results      |
| Refusal codes     | Preserves exactly        | Displays appropriately      |
| Reconnection      | Owns                     | Requests/observes state     |
| Reconciliation    | Performs through owner   | Presents outcome            |
| Mutation retry    | Never automatic          | Requires explicit decision  |
| UI presentation   | None                     | Owns                        |

Concretely: `reconcile_lookup` is a backend-owned recovery
operation, not an ordinary frontend-facing command. The frontend
asks the backend to reconcile a path and receives the verdict; it
never performs reconciliation itself. The frontend must never
translate `Unconfirmed` into an ordinary failed mutation, and the
backend never retries a mutation on its own — retry follows an
explicit decision (ultimately the user's) taken from the reconciled
verdict.

## Frontend: three views and the unavailable state

- Drive lifecycle: registered drives, each verified this
  session, and the drive this shell serves — creation, joining,
  and leaving stay outside the shell in stage 2 per the
  lifecycle-authority OD below (discovery and availability here,
  execution in the provisioning and membership flows). Stage 5
  adds the constrained launcher; the shell never becomes the
  authority.
- Status/posture: durable observation, liveness, freshness — the
  three kept distinct (a live socket is not a durable fact; a paused
  owner is reachable and quiet, not down).
- Settings: what the app persists, handed off to the settings
  surface (issue 25) and its configuration shown read-only per the
  settings-ownership OD below. The owner holds secrets; the UI
  never sees key material beyond the member-hosted disclosure
  bound, and the credential path uses no env vars and no terminal.
- The drive list is the device-level home. Selecting a drive opens
  its workspace, where Status and Settings are tabs and an explicit
  return goes back to every drive. Creating or joining opens a
  separate Add a drive page rather than a modal; leaving a drive
  sits in that drive's Settings, behind an acknowledgement and a
  confirmation, because membership is drive-scoped and does not
  belong in an add flow. Leaving reuses the identity pair the
  start-up gate verified — paths only, never contents.
- The unavailable state is a first-class view, not an error toast.
  Owner down means an explicit unavailable screen; the shell never
  opens the store itself. Owner back means the shell resumes without
  restart. The screen always means "something changed since ready"
  (a completed create ends at a verified socket, so the drive was
  verified before) — never that the drive is broken. Beside the
  transport verdict the view names the service-manager fact the
  probes observe without supervising: definition not installed,
  installed but stopped, or running but socket-absent (wedged, with
  a pointer at the drive's service log on macOS and the user
  journal on Linux). A probe timeout reads unknown (retry the
  probe; nothing changed), and a build without manager tooling
  reads unsupported ("no managed service verdict in this build").
  The matching recovery runs through the constrained CLI adapter —
  start the installed agent, reinstall the definition, or unlock
  the drive for the session where no definition exists (per-session
  posture) — never a terminal, never auto-start: a stopped or
  locked drive is a stable first-class state until the person
  starts or unlocks it, and a refused recovery reports its outcome
  on the screen instead of failing silently. Locked is the
  exception that keeps local surfaces: a locked drive's Settings
  tab still renders — configured bounds read from the settings
  file and the identity-pair Leave card need no owner — while
  Status stays gated on the unlock card. Device-level
  Nostr/identity surfaces never gate on a drive's lock state: the
  drive list with its per-drive session badges and relay facts,
  and the device-identity gate with its onboarding and repair, all
  work with every drive locked.
- Framework choice, decided: Svelte 5 + shadcn-svelte, no SvelteKit
  (local desktop app: no SSR, routing infrastructure, or server
  endpoints). The main window opens 1120x800 (min 960x640) so the
  first-run flow fits without resizing. Svelte components styled with Tailwind, built with
  Vite, against the backend IPC surface; no store
  of drive state outside what the owner reports. No mocks that invent
  interface semantics in tests; test against the real client types. The
  frontend keeps no direct filesystem access to the drive, no direct
  owner-socket access, and no networking of its own to implement
  protocol operations; every interface response keeps its typed
  semantics end to end. Runes-based presentation cache only — never a
  second drive model (see the presentation-cache section below).
- Menu-bar extra (not shipping in v0.4): a tray presence was staged during development and withdrawn before release by the desktop
  lifecycle decision (`../contracts/desktop-lifecycle.md`), which
  supersedes the landed tray shape. There is no second UI surface:
  status lives in the main window only, and closing the window quits
  on macOS and Linux alike, leaving no running indicator. Quit —
  Cmd+Q, a close request or any exit request — drains in-flight work
  through the graceful-shutdown rule. A Dock, Spotlight or launcher
  start is always a fresh process that re-reads the registry and
  re-probes each drive's socket.
- First-run discovery is an observational local query
  (`external_drives`), not a second owner surface. It reads the
  per-user drive registry and the App Group `Sockets/by-drive/*.label`
  aliases the domain registrar uses, probes each owner through the
  shared client, and reports discovery facts with their source —
  never secrets, never a writable drive identity unless the registry
  named one, and never an opened store. An unreadable input is an
  explicit `unreadable` state with its reason; it never resolves to
  an empty list, so a credential-free device with an unreadable
  registry stays in the explicit retry state instead of receiving a
  fresh-device welcome. The first-run gate takes both credential
  paths and this answer: a discovered drive replaces the welcome
  invitation with an adoption choice that uses the existing
  `onboardingAdopt` command. Adoption records paths through that
  boundary; it never generates a credential or rewrites the registry.
- Frontend state is a presentation cache, never a second drive
  model. Transient presentation state is fine and expected: selected
  view, open dialogs, form input, pending-request indicators, last
  observed response. Independently authoritative state is forbidden:
  drive membership, drive lifecycle, materialization policy, durable
  status, mutation outcomes. The frontend displays what the owner
  last reported and marks it as such; when the reports change, the
  display follows. This distinction carries the later views
  (notifications, conflicts, storage usage in issues 18–26), so the
  scaffold sets the precedent now.
- Cached-state semantics are normative for the shell, not a style
  preference (OD, decided stage 2): a last successful observation
  displays as historical/stale information, stamped with when it was
  observed; current availability derives only from live socket
  outcomes (a fresh terminal success marks available, an
  `Unavailable` answer marks unavailable, an `Unconfirmed` outcome
  changes nothing); owner unavailable never means the drive is
  empty, a failed observation never means membership is absent,
  cached posture is never current posture, and a past success never
  proves the next operation. The presentation model enforces these
  rules; individual views do not re-decide them.
- Drive lifecycle is observational in stage 2 (OD, decided option
  B): the lifecycle view discovers registered drives, probes each
  owner's availability this session, and shows membership and
  posture facts from `observe` — it never creates, joins, or
  leaves. Creation and joining belong to the provisioning workflow,
  leaving belongs to membership authorship, and in stage 2 both
  stay with their existing authorities and follow-up work
  (installer issue for provisioning UX, service enablement, and
  credential handling). The view guides toward those flows instead
  of executing them. Spawning the CLI from the backend was rejected
  for stage 2: binary discovery, version skew, process lifecycle,
  secrets-adjacent paths, dialog permissions, and CLI-output-as-UX
  would establish a second integration surface that the stage
  exists to avoid. Stage 5 supersedes that rejection under the
  multi-drive commitment below — not by re-arguing it, but because
  each cited concern gets an explicit control: the installer ships
  the version-matched CLI beside the UI (no discovery); mismatch
  is a hard failure (no skew); the adapter waits for process
  completion and the desktop exiting mid-operation is a forced
  termination that reconciles on next launch (no lifecycle);
  secret contents never cross IPC or argv — only file paths, plus
  the two bounded passphrase pipes recorded under "Passphrase
  handling" below (onboarding write-down/commit and the
  per-session unlock handoff; no secrets-adjacent surfaces beyond
  those two); the dialog plugin links only with
  the shipped view that needs it (no open capability); and the
  adapter uses only exit codes plus independent re-observation
  (the onboarding write-down display excepted — one shape-validated
  line, per "Passphrase handling" below), with CLI
  stderr as opaque display detail that is never parsed
  (no CLI-output-as-UX).
- Settings edit through the stage-2 restricted writer (OD
  `docs/design/settings-ownership.md`, decided): the settings view
  deserializes the existing `settings.json` schema through a
  private presentation model (`DriveSettingsView`) and presents one
  drive's configured bounds — never defaults, never effective
  runtime posture, relays untouched. Edits commit one sparse update
  (set-list plus clear-list for this drive only) through the
  installed CLI and the shared transaction; saving and applying
  stay separate — saved bounds apply at the next owner start, via
  the existing lifecycle (managed restart, session lock/unlock),
  never live.

## Layer gate (two tiers, honestly described)

`wyrd-desktop` gets a `MemberPolicy` entry in
`crates/wyrd-contracts/src/layer_contracts.rs`
(`policy_for`, alongside the `wyrd-host` entry): the single direct
workspace edge is `wyrd-owner-client` — the extraction the closure
decision rule below required has landed, so the desktop policy
points at the consumer surface instead of `wyrd-daemon` — and
externals are limited to the reserved `tauri` toolkit edge,
`serde`/`serde_json`, and error/`thiserror` plumbing. Every other
direct workspace edge — `wyrd-core`, `wyrd-sync`, `wyrd-view`,
`wyrd-format`, `wyrd-host`, `wyrd-cli`, `wyrd-daemon` — is a
violation, with a negative test that names each prohibited edge the
way the existing host-composition checks do. Unknown members already
fail closed ("add it deliberately, do not work around this test"),
so the crate cannot exist in the workspace without its policy.

The direct tier is not the whole invariant, and the note does not
pretend it is. The intended property is reachability: the desktop
dependency closure must not reach `wyrd-core` or any authoring
capability, even transitively. A direct-edge allow on `wyrd-daemon`
cannot establish that, because the daemon's own manifest reaches
`wyrd-core` — `desktop → daemon → core` is three allowed edges that
link the authoring surface into the desktop crate. The gate has
precedent for exactly this shape:
`view_link_graph_excludes_sync_and_iroh` and
`consumer_link_graph_excludes_presentation` walk the
member-declared production closure, not just direct edges. The
scaffold therefore adds a third check of the same kind — a desktop
transitive Cargo dependency-closure test excluding `wyrd-core`
(and, through it, the sync authoring surface) from the desktop
closure — so the policy looks green only when the architecture
claim holds. Like its precedents it walks member-declared
production edges, not the final linked binary; the name says
exactly that, and `cargo tree` in CI remains the full-graph
backstop.

Decision rule, applied before the desktop crate is wired (stage 1):
resolve the closure against the intended invariant. Consuming the
shared client through `wyrd-daemon` reached daemon composition and
core authoring capabilities (`desktop → daemon → core`), as the
closure test confirmed mechanically — so the narrowly scoped
`wyrd-owner-client` crate was extracted first (shared client and
wire types; `wyrd-daemon` keeps the server and composition,
`wyrd-desktop` depends only on the consumer surface) and the desktop
policy points at that edge instead. No green closure test, no
desktop wiring.

## Nix GUI dependencies (ported from the enesis editor)

Reference implementation: `~/workspace/enesis/editor/devenv.nix`
(package set, env vars, `enterShell` stanza) and
`apps/tauri/src-tauri/Cargo.toml` (Tauri v2, Linux `webkit2gtk`
pin). Port the mechanics, not the extras (no Android SDK, no
GStreamer/media stack — Wyrd v0.4 has no camera or media path).

- `devenv.nix`: add `cargo-tauri` to the unconditional package set
  (dev-only CLI, like `bats`/`nextest`). Add the Linux-only GUI set
  beside the existing `optionals isLinux` block: `glib`,
  `glib-networking`, `gsettings-desktop-schemas`, `gtk3`,
  `webkitgtk_4_1`, `libsoup_3`, `gdk-pixbuf`, `cairo`, `pango`,
  `harfbuzz`, `atk`, `dbus`, `librsvg` (no `libayatana-appindicator`:
retired with the tray — nothing dlopens it anymore).
  Add the two Linux-only env vars verbatim in purpose:
  `GIO_MODULE_DIR` →
  `glib-networking` modules (without it WebKitGTK fails every HTTPS
  request with "TLS support is not available"); and
  `GSETTINGS_SCHEMAS_PATH` → `gsettings-desktop-schemas` + `gtk3`
  (FileChooser and desktop schemas), with the `enterShell` prepend
  to `XDG_DATA_DIRS` for binaries the wrapper hooks never see.
  Naming note, verified against the reference: the plural
  `GSETTINGS_SCHEMAS_PATH` is a devenv-local intermediate, not a
  GLib standard — the actual GLib mechanism is `XDG_DATA_DIRS`, and
  the variable is only ever consumed by the `enterShell` prepend. An
  implementation that copies the stanza must preserve the data flow
  (schema dirs into `XDG_DATA_DIRS`), not the name, and must prove
  the resulting desktop package in a clean Nix environment rather
  than relying on the developer shell to conceal missing runtime
  dependencies.
- macOS: no Nix WebKit. System WKWebView via Xcode, same split as
  FUSE today (stubs for build, system facility at runtime). The
  backend crate carries the macOS-only WebKit glue (enesis uses
  `objc2-web-kit`); nothing Nix-side changes for darwin.
- App-package-only rule (OD-06-C Linux policy): the GUI set enters
  the desktop package closure only. `wyrd`, `wyrd-host`, contracts,
  and headless closures stay GUI-system-dependency-free. In
  `flake.nix` the desktop package is opt-in (a new
  `wyrd-desktop`-style package beside `wyrd`/`wyrd-host`), and the
  flake contract keeps `-p wyrd-cli` as the distribution build.
- Backend `Cargo.toml` (Rust side): the shared `wyrd-owner-client`
  (never `wyrd-daemon`: the `desktop → daemon → core` composition the
  closure test rejects is exactly what the extraction removed),
  `serde`/`serde_json`, error/`thiserror` plumbing, and the reserved
  `tauri` toolkit edge; the `tauri` crate itself (plus `tauri-build`
  as a build-dependency, invisible to the layer gate) links with the
  command layer — the Linux GUI closure rides with it and is proven
  by the Linux builder, not from macOS. Only the plugins a shipped
  view needs link with the first view. Linux-only `webkit2gtk` +
  `glib` pins match the reference when the link lands.
  Reviewers: flag any plugin beyond `dialog`/`store`/`opener` scope
  creep at review time.

## Packaging inputs for the installer (issue 07)

"One artifact" means one user-facing installer that provisions two
independently running processes — not one process. The installer
owns installing, upgrading, starting, and stopping both the owner
and the UI, and the two lifecycles stay independent afterwards: the
UI exiting or crashing never affects the owner, and the owner going
down never promotes the UI into an owner. The installer must not
turn the UI into the owner merely to achieve the one-artifact
experience; that would reintroduce the rejected shape through
packaging.

The shell fixes the per-platform start/stop/recovery story for owner
plus UI under shape 3 (independent installs that find each other
through `<drive_dir>/owner.sock`, no discovery service): startup at
login, owner-first ordering, and the File-Provider-before-UI case
documented as behavior (issue 17 owns the extension, not this note).
Per-session drives restate that case as locked-until-unlock: the
domain surfaces the locked state, never prompts for the passphrase
itself, never caches it, and materializes only after the app's
explicit unlock opens the owner. Owner-first ordering still holds
for managed drives; per-session drives have no manager ordering to
hold — unlock is the order.
Distribution mechanics (archives, signing, updates) stay with the
installer issue; auto-update is explicitly v0.8.

The installer also ships the `wyrd` CLI beside the UI as a
version-matched pair: stage 5 drives lifecycle operations through
it, so the rehearsal cannot pass unless the installed CLI answers
the shell's version check. A missing or mismatched CLI is a hard
failure at the first lifecycle operation, never a silent fallback
— discovery is by fixed co-installation path, never `PATH`
search.

## Verification

- `layer_contracts` gate green on the new crate, including the
  negative tests for the rejected `wyrd-core` authoring edge.
- Absence/recovery drill: owner down shows the explicit unavailable
  state and the backend never opens the store; owner back resumes
  without restart (OD-16-F explicitness, UI side).
- Dirty-quit parity: quit with an in-flight operation under graceful
  shutdown. Outstanding operations drain until terminal answers or
  defined timeouts; nothing is reported successful without an
  authoritative owner answer; timed-out operations remain
  `Unconfirmed`, never recast as failures. Forced termination leaves
  every outstanding outcome unknown and requires reconciliation
  after reconnect.
- Human-path rehearsal (packaging in stage 3, completion in
  stage 5): install, create drive, see it, quit cleanly — no
  terminal. The create step belongs to runtime provisioning
  (constrained CLI adapter plus independent verification): stage
  2 proves the shell observes, presents, and shuts down
  gracefully, the multi-drive shell proves per-drive observation
  and first-run, and the integrated rehearsal proves install →
  create → discover → quit once provisioning lands in stage 5.
- Multi-drive acceptance (stage 4): one owner's socket dying
  invalidates neither other drives' snapshots nor their
  connections (per-drive isolation proof against two live
  owners); every drive-scoped command carries the absolute drive
  directory and the backend keeps no implicit active drive
  (selection-as-presentation proof); driveless first-run renders
  the empty lifecycle view instead of exiting.
- Per-session posture matrix (R1/R2 above): each row names the
  claim, its automated pin (`cargo test -p wyrd-desktop` for the
  backend pins, `bun run test` in `apps/desktop/` for the
  frontend pins), and its manual step against installed artifacts.

  | Claim | Automated pin | Manual step |
  |---|---|---|
  | Cold boot, no passphrase file: nothing owner-shaped runs before unlock; a typed passphrase starts the owner; no passphrase file is created | Startup probes but never starts: the first touch is a socket probe plus a manager status probe (`launchctl list` / `systemctl is-active` — observation only), and per-session drives have no definition to start (`managed_definition_gate_fails_open_to_unlock`); a down definition-less drive reads `Locked` (`session_gate_pins_the_posture_rule`) | Boot to login, confirm no owner process, unlock by typing, grep the drive dir for a passphrase file |
  | Owner death under supervision: no manager unit exists to restart it; the app restarts bounded, then falls back to manual unlock | `crash_loop_burns_the_budget_then_gives_up` (3 supervised respawns, then locked) | Kill the owner, observe the budget spend then the locked state, unlock manually |
  | App crash with the owner running: survival + reattach | `crash_drop_leaves_the_owner_running_for_reattach`, plus the reattach rule (`session_gate_pins_the_posture_rule`: `Available` reads `Unlocked` with no session held) | Terminate the app, confirm the owner still serves, relaunch — open without a prompt |
  | Both dead: re-prompt | `session_gate_pins_the_posture_rule` (a down definition-less drive reads `Locked`) | Terminate both, relaunch — locked, prompt |
  | Absent-app owner death: nothing restarts it; reopen prompts then starts | `removed_entry_reads_gone` (lock wins, the sweeper exits) plus monitor threads dying with the app by construction | Stop the app, kill the owner, confirm nothing restarts, reopen — prompt-then-start |
  | Credential isolation: the secret crosses only as stdin pipe bytes | `unlock_argv_is_structured_with_the_pipe_flag`, `spawn_unlock_confines_the_secret_to_stdin`, `Debug` redactions (`unlock_args_debug_redacts_the_passphrase`, `debug_redacts_the_secret`), pipe-shape validation (`unlock_passphrase_validation_fails_closed_before_spawning`, CLI-side `read_passphrase_stdin` pins). The three remaining sub-items hold by construction, pinned to the code that establishes them: no `Stdio::inherit` exists in the crate — every spawn configures all three stdio (piped for unlock in `provision/unlock.rs`'s `spawn_unlock`, null for probes and local queries), and no fd-passing API is used, so no unintended descriptor is inherited; `Zeroizing` wraps the secret at both boundaries (`unlock_exchange` in `commands/unlock.rs`, `UnlockSession.secret` scrubbed on drop and on lock-removal at `session.rs:67-87`); sessions live only in the in-memory `AppState` map (`lib.rs:95`) with no persistence path, so termination leaves nothing cached | `ps e` shows no secret; logs, traces, temp files, and persistent state carry none; no passphrase file appears after unlock; the unlock child's fd table holds only stdio; no secret files persist after lock or after app termination |
  | Transport abuse: malformed and prematurely closed pipes fail closed | Pipe-shape pins above (empty, overlong, non-UTF-8, and line-break passphrases refuse before any spawn) | Feed a truncated pipe and a 4097-byte pipe at `drive unlock --passphrase-stdin`: both refuse, the owner never starts partially initialized |
  | Headless file-backed start unchanged | Existing `owner start` CLI tests — the pipe handoff adds a surface, changes none | Start file-backed headless as before |
- No new wire bytes, so no new golden vectors: the backend speaks
  through the shared client, already pinned by `vectors.json`. Any
  drift in the mapped types fails the existing field-name snapshot,
  not a new test. The snapshot proves the mapping is complete; the
  IPC layer still needs its own behavioral proof, because a complete
  mapping can still collapse two outcomes in transit:
  - every refusal retains its original code through the IPC round
    trip;
  - `Unavailable` and `Unconfirmed` remain distinct at the frontend;
  - reconnection never replays a mutation;
  - an unconfirmed mutation cannot become a success through frontend
    mapping;
  - the UI cannot invoke any mutation path except `submit` against
    the owner's queue.

## Staging

0. Prerequisite gate (blocks everything below): the P2
   socket-composition decision (landed: option A, mount serves the
   socket through the shared `OwnerService`), then the bootstrap/discovery
   contract from the section above — endpoint, provisioning, and
   the installation-to-first-drive path. Nothing scaffolds until
   both are specified.
1. Scaffold: `crates/wyrd-desktop` with the IPC surface over
   `OwnerClient`, the frontend directory with `tauri.conf.json`
   wiring, the `layer_contracts` policy plus negatives, the desktop
   transitive dependency-closure test (member-declared production
   edges, after the `view`/`embed` precedent — not a linked-binary
   audit; `cargo tree` in CI remains the full-graph backstop), and
   the Nix stanzas. No views; the shell compiles
   and the gate holds. The `wyrd-owner-client` extraction the
   closure decision rule required has landed, so the desktop crate
   wires straight to the consumer surface. The
   IPC behavioral tests above land here, against the real client
   types on a real owner. The `tauri` crate link and the command
   wrappers land with the command layer against the already-pinned
   surface, proven by the Linux builder; plugins a shipped view
   needs wait for the first view.
2. Three views against the live interface — never against mocked
   owner behavior. The lifecycle view is observational (registry
   plus per-drive availability probes; provisioning execution
   arrives with runtime provisioning below) and the settings view
   is read-only; the unavailable state, graceful-quit drain, and
   presentation-cache discipline ship here. (Landed.)
3. Packaging inputs consumed by the installer issue; human-path
   rehearsal.
4. Multi-drive shell (nostr:nevent1qqsta3wx4nfzx5md5ww9649nvlunrht8wewa605vkzgc68z682rsjqcpz9mhxue69uhkwunpwdczuap49eehgvfc4fr):
   one window, one backend connection per drive, explicit drive
   identity (absolute drive directory) in every drive-scoped
   command with no implicit active drive and no authorization from
   frontend selection, per-drive failure isolation, drive
   selection, per-drive snapshots, driveless first-run. No process
   spawning, no new plugins.
5. Runtime provisioning (nostr:nevent1qqsx9357fqqfup9g7kurf7gdcgtjf8qaceay3a90wzxjw6sresg69eqpz9mhxue69uhkwunpwdczuap49eehgcl6hz9):
   the constrained CLI adapter for create/join/leave with
   verification-via-reread, OS-store-by-default credential sourcing
   (account derived from the drive name, seeds from the verified
   device identity; file-backed operator flows kept), sole-owner
   confirmation as operation contract (`--yes` at the CLI boundary),
   and per-drive mode selection and reconfiguration.

## Multi-drive commitment (decided, v0.4)

One application instance manages multiple independently managed
drives: one backend connection and independently observed
lifecycle state per drive. Drive creation, joining, leaving, and
materialization configuration are runtime, per-drive operations;
installation provisions application artifacts and
service/credential infrastructure, not a permanently singular
drive. The wire protocol and identity contracts are unchanged,
and the layer gate, the observer-only settings rule, and the
normative cache semantics all carry over unmodified.

`mode` below is the registry entry's service mode — how this
device runs and surfaces the drive (`vault` headless owner,
`mount` FUSE projection, File Provider when issue 17 lands) — not
the contract's materialization policy (`docs/contracts/sync-and-peers.md`,
"Materialization policy vs peer role": what the device retains —
`full`, `partial`, `on-demand`). The two axes are independent: a
device may surface a drive through FUSE while retaining it fully,
or through File Provider while retaining on demand. "The
materializer" below means whichever service-mode integration
currently surfaces the drive.

The desktop may launch constrained, version-matched CLI lifecycle
operations but never becomes a lifecycle or durable-store
authority. The contract: the desktop invokes the installed CLI
through a small Rust adapter with structured arguments (never
shell-constructed); secret contents never cross IPC or argv — only
credential file paths, plus the two bounded passphrase pipes
recorded under "Passphrase handling" below (onboarding
write-down/commit and the per-session unlock handoff); operations are non-interactive with
explicit exit semantics; the desktop waits, then re-reads the
registry and probes the socket independently, and observed state
alone determines the display. The adapter uses only the CLI's
exit codes (0 success, 2 usage-or-expected-failure, 78 terminal
held-drive, 79 bootstrap owner-socket absent while a macOS consent
wait may be pending) plus re-observation: CLI stderr travels as opaque
display detail and is never parsed, so a refusal the adapter
cannot distinguish still resolves through what the owner and
registry actually say afterwards. No overlapping lifecycle
operations on one drive — a second request while one is in flight
is refused with an explicit per-drive busy state, never queued
behind a service restart; no implicit retries of destructive
operations — a timeout or process failure triggers observation,
never re-execution; version mismatch is a hard failure. Match
policy (decided): exact equality on the workspace build version —
the desktop's `CARGO_PKG_VERSION` against the CLI's `update
build:` line. Major.minor matching is rejected: pre-1.0 versions
carry no compatibility promise across minor or patch, so only an
exact pair may operate. The bundle product version (`0.4.0` in
`package.json`/`Info.plist` while the workspace is `0.3.0-alpha`)
is not the match key — it names the installer artifact, and the
two Rust halves always ship from one workspace version. An
interrupted mode change recovers like the bootstrap
partial-completion model: every stage (stop, clear, reconfigure,
restart, verify) is a registry-plus-socket claim the next
observation re-verifies, never an assumed step. Authority stays
where it is: CLI/core hold lifecycle authority, the desktop is
launcher plus observer, registry and socket are observed evidence,
the frontend is presentation.

Sole-owner leave confirmation is operation contract, not UI
convention: the UI explains the consequences and the CLI boundary
requires `--yes`, so a frontend that omits the dialog cannot
bypass the destructive-operation requirement. After completion
the desktop independently re-observes membership and lifecycle
state either way.

### Passphrase handling (bounded exceptions to the paths-only rule)

First-run onboarding is the first place the passphrase crosses the
two boundaries named above, and only in the two directions the
write-down step requires:

- CLI stdout to the backend (`identity new-passphrase`, one line),
  then backend to the webview for display until Finish commits.
  The backend validates the shape before displaying anything and
  treats malformed output as unknown.
- Webview to backend to CLI stdin (`identity commit`, the pipe —
  never argv) at Finish. The identity secret never leaves the CLI
  process that mints it.

The second place is the per-session unlock handoff (open question
8, R1/R2): backend to CLI stdin (`--passphrase-stdin`, the pipe —
never argv, never a file) at explicit unlock. The identity secret
still comes from its file; only the passphrase rides the pipe.

Rationale: the write-down step fundamentally requires the
frontend to show the text — generated or user-chosen — and the
commit step fundamentally requires the bytes; the unlock step
fundamentally requires the bytes without persisting them; argv must
never carry any of them. Controls: the passphrase lives in frontend state
only from write-down to Finish (never persisted there), the
commit reads it from the stdin pipe and the CLI re-validates
before writing, both files are owner-only with no-overwrite, and
the read-back goes through the hardened reader. The unlock pipe is
one bounded line (4096 bytes, single trailing newline stripped,
EOF/overlong/non-UTF-8 fail closed, `Zeroizing`, never persisted,
never logged). The adapter's
usual exit-codes-only contract holds everywhere except the
write-down display, whose single stdout line the backend
shape-validates instead of parsing for lifecycle facts. The
passphrase is the only secret that ever crosses IPC, and the
onboarding report's `Debug` is redacted so no log line carries
it. Everything else — lifecycle operations, provisioning,
membership — keeps the paths-only rule with no exception.

Mode is a display string end to end: the shell shows the
registry's service mode and never interprets it. Service mode is
mutable per-device per-drive. Drive identity is
immutable; membership is lifecycle; mode and relays are mutable
device-by-drive configuration; credential files and secrets are
replaceable while device identity stays immutable — replacing a
device means removing the old membership and admitting the new
key, never rotating identity in place; the platform default
applies only at create/join and never silently overrides an
existing choice. Changing mode is a lifecycle operation (stop the
materializer, clear conflicting registrations, reconfigure,
restart the service, verify), not a settings mutation. A drive's
identity and membership stay uncoupled from how any particular
device materializes it.

Canonical homes: the two staged issues hold the operation
contract (identity strings, confirmation enforcement, busy
states, recovery steps); this note holds the architecture
(connection map, authority split, staging, verification). The
guardrails repeated above point at their issue-canonical
wording; on any divergence the issues win for operations and
this note wins for architecture.

## Open questions for reviewers

1. P2 owner socket: decided (option A, landed) — prerequisite met
   before the scaffold (stage 0).
2. First-drive bootstrap and discovery: decided as proposed in
   the bootstrap section (registry file + OS per-drive services,
   option 3 rejected without an OD-06-E scope change). Stays
   blocking until the stage-0 rehearsal runs green and the review
   approves; the installer mechanics stay with the installer issue.
3. Frontend framework: decided with the implementing PR (Svelte 5 +
   shadcn-svelte, no SvelteKit), under the constraints in the note
   (no drive model, no socket or filesystem access, no protocol
   networking, presentation cache only).
4. App identifier and bundle metadata: decided — `md.enesis.wyrd`
   is the desktop bundle identifier, not a placeholder (productName
   `Wyrd`, version `0.4.0`, all three in
   `crates/wyrd-desktop/tauri.conf.json`). There is no distinct
   desktop id: the Linux Flatpak manifest
   (`packaging/linux/md.enesis.wyrd.yaml`) ships the desktop
   application under the same app-id,
   the appex nests as `md.enesis.wyrd.fileprovider`, and the group
   is a generic local placeholder, overridable at build and run time
   with `WYRD_APP_GROUP`; an Apple Team ID is a local deployment
   input, never a committed default. The existing app-id marker check
   (`tests/shell/test-appex-embedding.sh`, bundle-identifiers
   check) covers the chosen id plus the product metadata, and the
   appex stage hook takes the version from the same config (single
   version source, fails closed on drift).
5. Settings hand-off (issue 25): reference that issue; duplicate no
   field definitions here.
6. `wyrd-owner-client` extraction: landed — the closure decision
   rule in the layer-gate section required it (`desktop → daemon →
   core`), and the desktop policy points at the consumer surface.
7. UI login items and owner-first ordering: decided — the login
   story is a launchd agent on macOS
   (`packaging/macos/launchd/md.enesis.wyrd.desktop.plist`, `open -a`
   the installed app, `RunAtLoad`, no respawn key) and a systemd
   user unit on Linux (`packaging/linux/systemd/wyrd-desktop.service`,
   `WantedBy=default.target`, `Restart=on-failure`, crash-only).
   The Apple login-item API (SMAppService) is rejected for v0.4: it needs UI-side
   registration code plus a new dependency edge the `wyrd-desktop`
   layer gate refuses; the OS service manager stays the single
   parent (OD-06-E). There is deliberately no manager-level
   ordering: owner units are dynamic per-drive state the login
   artifacts must never hard-code, so ordering stays a UI behavior
   — unavailable until the owner answers, explicit reconnect, and
   resume without restart (landed: per-drive service observation,
   the unavailable view with Retry/Start/Reinstall refreshing on
   Retry). The stop and recovery story per platform lives where
   the installer consumes it (`packaging/macos/README.md`, "Login
   items and recovery").
8. Per-session passphrase posture: decided (file-backed stays the
   default; per-session is the tracked follow-up now landing its
   transport). Two fixed terms the issue text already uses, defined
   here because they have no other repo home:
   R1 — the app owns the unlock lifecycle: in per-session posture
   no manager auto-start or restart exists (no manager definition
   exists — a `no_service` registration plus `drive unlock` — so
   there is nothing to auto-start or restart), the app spawns the
   owner directly with the piped passphrase, restarts unexpected
   death a bounded number of times while the app lives, then falls
   back to manual unlock (the locked state).
   R2 — app lifetime stays separate from owner lifetime: an app
   crash never takes a running owner down (reattach on relaunch),
   both dead re-prompts, and an app-stopped owner killed stays
   dead until the app prompts and starts again. The CLI transport
   for both is one stdin-pipe handoff (`--passphrase-stdin`,
   bounded 4096, single trailing newline stripped, EOF/overlong/
   non-UTF-8 fail closed, `Zeroizing`, never argv/env/temp/log,
   never persisted).

## Persistent-format impact

The per-user registry file (`drives.json`, schema version 1, reader
refuses newer versions loudly). Nothing else: the shell and its
provisioning forward existing mutation and status shapes and add no
durable drive fact, envelope, or protocol byte. New service-mode
values are data under the unchanged schema: a reader that does not
know a mode skips that entry with a reason, so an older desktop
omits the drive from its list (with the skip shown) rather than
reporting it unavailable — forward compatibility holds at entry
granularity.
