//! Runtime provisioning through the installed CLI: the constrained
//! adapter the multi-drive commitment requires.
//!
//! Authority contract (issue `nevent1qqsx9357fqqfup9g7kurf7gdcgtjf8qaceay3a90wzxjw6sresg69eqpz9mhxue69uhkwunpwdczuap49eehgcl6hz9`,
//! architecture in `docs/design/desktop-shell.md`):
//!
//! - The desktop launches operations but never becomes the source of
//!   truth. It invokes the installed, version-matched CLI through this
//!   adapter with structured arguments (argv arrays, never
//!   shell-constructed), waits for process completion, then re-reads
//!   the registry through the existing observation path and probes the
//!   owner socket independently. Observed state determines the
//!   display; exit codes indicate operation outcomes, never
//!   authoritative lifecycle state.
//! - Secret contents never cross IPC or argv (paths only).
//! - Operations are non-interactive, with explicit exit semantics
//!   (0 success, 2 usage-or-expected-failure, 78 terminal held-drive,
//!   79 bootstrap socket absent while a consent wait may be pending).
//! - No overlapping lifecycle operations on the same drive: a second
//!   request while one is in flight is refused with an explicit
//!   per-drive busy state, never queued.
//! - No implicit retries of destructive operations: timeout or process
//!   failure triggers observation, never re-execution.
//! - Version mismatch is a hard failure, never silent fallback.
//!
//! Layering: `std::process` only — no new Cargo edge, so the
//! `wyrd-desktop` dependency-DAG policy is untouched. CLI stdout and
//! stderr travel as opaque display detail and are never parsed for
//! lifecycle facts; the only stable signal is the exit code (0
//! success, 2 usage-or-expected-failure, 78 terminal held-drive, 79
//! bootstrap socket absent), paired with independent re-observation.

use std::path::PathBuf;
use std::time::Duration;

mod argv;
mod lifecycle;
mod process;
mod reobserve;
mod unlock;

pub use argv::{
    bootstrap_argv, delete_argv, drive_export_argv, invite_argv, leave_argv, member_read_argv,
    pairing_export_argv, pairing_material_argv, reconfigure_argv, reissue_argv, remove_argv,
    rotate_argv, service_disable_argv, service_enable_argv, service_start_argv, set_owner_argv,
    unlock_argv, CredentialSource, SeedFiles,
};
pub use lifecycle::{
    run_bootstrap, run_delete, run_drive_export, run_invite, run_leave, run_member_read,
    run_pairing_export, run_pairing_material, run_reconfigure, run_reissue, run_remove, run_rotate,
    run_service_disable, run_service_enable, run_service_start, run_set_owner,
};
pub use process::{
    bundled_cli_path, check_cli_version, desktop_build_version, parse_build_info, resolve_cli_bin,
};
#[cfg(test)]
pub(crate) use process::{map_exit_output, MAX_CLI_CAPTURE_BYTES};
pub(crate) use process::{run_cli, truncate, CliOutput};
pub use reobserve::{
    await_pending_owner, should_reobserve, PENDING_REOBSERVE_ATTEMPTS, PENDING_REOBSERVE_INTERVAL,
    PENDING_REOBSERVE_WINDOW,
};
pub use unlock::{
    collect_unlock_exit_detail, spawn_unlock, validate_unlock_passphrase, SpawnedUnlock,
    UnlockRequest, MAX_UNLOCK_PASSPHRASE_BYTES, UNLOCK_VERIFY_TIMEOUT,
};

/// How long one CLI lifecycle operation may run before the adapter
/// gives up waiting. Expiry triggers observation, never re-execution:
/// the CLI may have committed before the timeout, so the outcome is
/// unknown and only the re-read decides what the display says.
pub const PROVISION_TIMEOUT: Duration = Duration::from_secs(120);

/// Exit codes the CLI contract pins (`lib.rs`, `docs/design/cli.md`):
/// 0 success (including `--help`/`--version` and the non-owner leave
/// refusal, which authors nothing), 78 terminal held-drive (another
/// process holds the store — the supervisor must not retry), 2
/// everything else. 79 is the bootstrap-only socket-absence code
/// defined below.
const EXIT_HELD_DRIVE: i32 = 78;

/// Exit code `bootstrap` reports when the owner socket never
/// appeared within its bounded wait. On macOS a first-run consent
/// prompt can hold the owner back, so the desktop shows an
/// actionable pending state from the code alone; CLI text still
/// rides as opaque display detail. Only `bootstrap` emits it.
pub const EXIT_PERMISSION_PENDING: i32 = 79;

/// Create (no invitation) or join (sealed invitation file) one drive.
#[derive(Debug, Clone)]
pub struct ProvisionRequest {
    /// Registry entry name, 1–58 chars of `[a-z0-9-]`.
    pub name: String,
    /// Absolute drive directory, exact string (shared drive-identity rule).
    pub drive_dir: PathBuf,
    /// Relays for the managed service. Empty is refused for managed
    /// services before anything is created.
    pub relays: Vec<String>,
    /// Where the CLI reads the drive credential: files, or one OS
    /// credential-store item (fresh store-backed bootstraps carry
    /// the one-time seed files beside the store reference).
    pub credentials: CredentialSource,
    /// `None` = create, `Some(path)` = join from that invitation file.
    pub invitation_file: Option<PathBuf>,
    /// Out-of-band join expectations (64-hex pins, join only):
    /// every `Some` value must match the opened invitation before
    /// anything touches disk. `None` per field = unchecked.
    pub expected_owner: Option<String>,
    /// Expected drive id pin (join only).
    pub expected_drive: Option<String>,
    /// Expected genesis transition pin (join only).
    pub expected_genesis: Option<String>,
    /// Explicit registry path (tests); `None` = platform default.
    pub registry_path: Option<PathBuf>,
    /// Explicit owner binary (tests / non-standard layout);
    /// `None` = sibling-of-CLI default the CLI applies. The same
    /// binary hosts the supervise verb, so no second path exists.
    pub owner_bin: Option<PathBuf>,
    /// `false` (default) installs, enables, and starts the per-drive
    /// service; `true` registers only.
    pub no_service: bool,
    /// Service mode display string: `vault` serves headless, `mount`
    /// serves the FUSE projection at `mountpoint`. Any other value
    /// refuses before any process spawns — the adapter never
    /// provisions a service the registry reader would skip.
    pub mode: String,
    /// FUSE mountpoint. Required in `mount` mode, refused in `vault`
    /// mode.
    pub mountpoint: Option<PathBuf>,
}

/// Leave the drive: end this device's participation where the trust
/// contract admits it. A non-owner authors nothing (the CLI reports
/// the refusal at exit 0); a sole owner freezes the drive permanently
/// and needs `acknowledged = true` (`--yes` at the CLI boundary — a
/// frontend omitting the dialog cannot bypass the requirement).
#[derive(Debug, Clone)]
pub struct LeaveRequest {
    /// Absolute drive directory, exact string (shared drive-identity rule).
    pub drive_dir: PathBuf,
    /// Where the CLI reads the drive credential: files, or one OS
    /// credential-store item. Seeds never apply — leave reads the
    /// provisioned credential, and a seed beside it refuses before
    /// any process spawns.
    pub credentials: CredentialSource,
    /// Sole-owner terminal confirmation. The UI explains the
    /// consequences; this flag carries the acknowledgement to the CLI.
    pub acknowledged: bool,
}

/// Invite a device: admit its staged pairing key into the
/// membership and seal the invitation file the new device joins
/// from. A rerun against an already-admitted device resumes the
/// interrupted fill and reissues the invitation (the CLI verifies
/// the supplied key and role first); a reissue-only recovery lives
/// in [`ReissueRequest`].
#[derive(Debug, Clone)]
pub struct InviteRequest {
    /// Absolute drive directory, exact string (shared drive-identity rule).
    pub drive_dir: PathBuf,
    /// Where the CLI reads the drive credential: files, or one OS
    /// credential-store item. Seeds never apply — invite reads the
    /// provisioned credential, never bootstrap input.
    pub credentials: CredentialSource,
    /// Device id to admit, 64 hex characters (the pairing material's
    /// `device` line). Public, never a secret.
    pub device: String,
    /// Registered encryption key for the device, 64 hex characters
    /// (the pairing material's `encryption-key` line). Public,
    /// never a secret.
    pub encryption_key: String,
    /// Where to write the sealed invitation. An existing file is
    /// refused before any process spawns — mirroring the CLI's
    /// claim policy, which never silently overwrites.
    pub out: PathBuf,
    /// Admit as a reader instead of a full member.
    pub reader: bool,
}

/// Reissue a device's sealed invitation from durable state: the
/// recovery path for an admission whose invitation never reached a
/// file. Authors nothing new.
#[derive(Debug, Clone)]
pub struct ReissueRequest {
    /// Absolute drive directory, exact string (shared drive-identity rule).
    pub drive_dir: PathBuf,
    /// Where the CLI reads the drive credential: files, or one OS
    /// credential-store item. Seeds never apply.
    pub credentials: CredentialSource,
    /// Device whose invitation to reissue, 64 hex characters.
    /// Public, never a secret.
    pub device: String,
    /// Where to write the sealed invitation. An existing file is
    /// refused before any process spawns.
    pub out: PathBuf,
}

/// Remove a device from the membership (owner-only). Removing the
/// sole owner is valid but terminal — it empties the owner set and
/// no future transition can be authorized — so `acknowledged` must
/// be true (`--yes` at the CLI boundary); the CLI refuses without
/// it. A frontend omitting the dialog cannot bypass the
/// requirement.
#[derive(Debug, Clone)]
pub struct RemoveRequest {
    /// Absolute drive directory, exact string (shared drive-identity rule).
    pub drive_dir: PathBuf,
    /// Where the CLI reads the drive credential: files, or one OS
    /// credential-store item. Seeds never apply.
    pub credentials: CredentialSource,
    /// Device to remove, 64 hex characters. Public, never a secret.
    pub device: String,
    /// Last-owner terminal confirmation. The UI explains the
    /// consequences; this flag carries the acknowledgement to the CLI.
    pub acknowledged: bool,
}

/// Force a fresh epoch secret (owner-only). Membership unchanged.
#[derive(Debug, Clone)]
pub struct RotateRequest {
    /// Absolute drive directory, exact string (shared drive-identity rule).
    pub drive_dir: PathBuf,
    /// Where the CLI reads the drive credential: files, or one OS
    /// credential-store item. Seeds never apply.
    pub credentials: CredentialSource,
}

/// Hand ownership to a member (owner-only). Authority comes from the
/// pre-transition owner set, so the transition author is the
/// outgoing owner signing the handover — never the incoming one.
#[derive(Debug, Clone)]
pub struct SetOwnerRequest {
    /// Absolute drive directory, exact string (shared drive-identity rule).
    pub drive_dir: PathBuf,
    /// Where the CLI reads the drive credential: files, or one OS
    /// credential-store item. Seeds never apply.
    pub credentials: CredentialSource,
    /// The new owner, 64 hex characters. Public, never a secret.
    pub device: String,
}

/// Which offline membership projection to read. Reads are offline
/// projections of the keystore; like the mutating arms they need
/// exclusive store access, so they ride the same session-stop
/// discipline — a live owner otherwise refuses with the held-drive
/// exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemberReadView {
    /// Members and owners at the canonical tip.
    List,
    /// Every observed transition with its canonical status.
    Log,
    /// Known tip, frozen conflicts, and held epoch secrets.
    Status,
}

/// Read one offline membership projection. Authors nothing; the
/// report travels as opaque display detail, never parsed — the
/// paired membership re-observation decides what the display says
/// about membership, exactly like every other provision report.
#[derive(Debug, Clone)]
pub struct MemberReadRequest {
    /// Absolute drive directory, exact string (shared drive-identity rule).
    pub drive_dir: PathBuf,
    /// Where the CLI reads the drive credential: files, or one OS
    /// credential-store item. Seeds never apply.
    pub credentials: CredentialSource,
    /// Which projection to read.
    pub view: MemberReadView,
}

/// Stage (or reuse) this device's pairing secret and write the
/// public pairing material (device plus encryption key, no secrets)
/// the owner admits via [`InviteRequest`]. Re-running returns the
/// same key, never a fresh one — safe to retry. The file travels
/// out-of-band to the owner.
#[derive(Debug, Clone)]
pub struct PairingExportRequest {
    /// Directory holding the drive's keystore and object store.
    pub drive_dir: PathBuf,
    /// Where the CLI reads the drive credential: files, or one OS
    /// credential-store item. Seeds never apply.
    pub credentials: CredentialSource,
    /// Where to write the pairing material. An existing file is
    /// refused before any process spawns: the CLI itself would
    /// overwrite it silently, so the adapter refuses first.
    pub out: PathBuf,
}

/// Read this device's pairing material text without writing a
/// file: the same staging call as [`PairingExportRequest`] with
/// the CLI printing to stdout instead. Two public lines (device
/// plus encryption key, no secrets), bounded and shape-checked
/// by the runner — display or copy only, never a secret, never
/// membership.
#[derive(Debug, Clone)]
pub struct PairingMaterialRequest {
    /// Directory holding the drive's keystore and object store.
    pub drive_dir: PathBuf,
    /// Where the CLI reads the drive credential: files, or one OS
    /// credential-store item. Seeds never apply.
    pub credentials: CredentialSource,
}

/// Materialize the drive's namespace to a plain directory tree
/// through the installed CLI (`export`). Offline by construction:
/// no relays, no serving, no FUSE — the walk reads the local store
/// only, so remote-only content fails the export closed instead of
/// fetching. The output needs no wyrd software to read afterward.
/// Like the member reads, export opens the keystore directly, so
/// it rides the same session-stop discipline — a live owner
/// otherwise refuses with the held-drive exit. Destination may not
/// exist or must be empty: a populated tree refuses before any
/// process spawns, mirroring the CLI's own populated-destination
/// refusal, so no run ever merges into another tree.
#[derive(Debug, Clone)]
pub struct DriveExportRequest {
    /// Directory holding the drive's keystore and object store.
    pub drive_dir: PathBuf,
    /// Where the CLI reads the drive credential: files, or one OS
    /// credential-store item. Seeds never apply.
    pub credentials: CredentialSource,
    /// Where to write the plain tree. Must not exist or must be
    /// empty — a populated destination refuses before any process
    /// spawns.
    pub out: PathBuf,
}

/// Remove this drive's local data: author `Remove(self)` through the
/// CLI and then remove the local directory. Same authority and
/// acknowledgement boundary as [`LeaveRequest`], plus the local
/// directory removal the CLI performs after the transition commits.
#[derive(Debug, Clone)]
pub struct DeleteRequest {
    /// Absolute drive directory, exact string (shared drive-identity rule).
    pub drive_dir: PathBuf,
    /// Where the CLI reads the drive credential: files, or one OS
    /// credential-store item. Seeds never apply.
    pub credentials: CredentialSource,
    /// Terminal confirmation. The UI explains the consequences; this
    /// flag carries the acknowledgement to the CLI's `--yes`.
    pub acknowledged: bool,
}

/// Reconfigure a registered drive's supervision in place: stop and
/// clear the old service definition, rewrite the registry entry,
/// reinstall and restart when managed, and verify the socket.
/// `relays` replaces the registered set when non-empty and keeps the
/// fresh set when empty (a credential-path-only reconfigure never
/// clears relays by accident); `mode` is `vault` or `mount` (`mount`
/// needs `mountpoint`), and any other value refuses before any
/// process spawns, like creation.
#[derive(Debug, Clone)]
pub struct ReconfigureRequest {
    /// Absolute drive directory, exact string (shared drive-identity rule).
    pub drive_dir: PathBuf,
    /// Replacement relays when non-empty; empty keeps the registered set.
    pub relays: Vec<String>,
    /// Where the CLI reads the drive credential: files, or one OS
    /// credential-store item. Seeds never apply — reconfigure reads
    /// the provisioned credential, and a seed beside it refuses
    /// before any process spawns.
    pub credentials: CredentialSource,
    /// Explicit registry path (tests); `None` = platform default.
    pub registry_path: Option<PathBuf>,
    /// Explicit owner binary (tests / non-standard layout);
    /// `None` = sibling-of-CLI default the CLI applies. The same
    /// binary hosts the supervise verb, so no second path exists.
    pub owner_bin: Option<PathBuf>,
    /// `false` (default) disables the old service, rewrites the
    /// entry, and reinstalls, enables, and restarts; `true`
    /// rewrites without installing any OS service.
    pub no_service: bool,
    /// Service mode display string: `vault` serves headless, `mount`
    /// serves the FUSE projection at `mountpoint`. Any other value
    /// refuses before any process spawns.
    pub mode: String,
    /// FUSE mountpoint. Required in `mount` mode, refused in `vault`
    /// mode.
    pub mountpoint: Option<PathBuf>,
}

/// Start one registered drive's installed service without
/// rewriting anything and without touching its login-start
/// preference: the recovery for "installed but stopped". No
/// credentials travel — starting proves nothing about membership
/// and the CLI opens no keystore — only the drive directory plus the
/// registry override (tests and non-standard layouts).
#[derive(Debug, Clone)]
pub struct ServiceStartRequest {
    /// Absolute drive directory, exact string (shared drive-identity rule).
    pub drive_dir: PathBuf,
    /// Explicit registry path (tests); `None` = platform default.
    pub registry_path: Option<PathBuf>,
}

/// Enable one registered drive's login start without starting it:
/// record the preference with the service manager, then verify the
/// record. No credentials travel — enabling opens no keystore —
/// only the drive directory plus the registry override.
#[derive(Debug, Clone)]
pub struct ServiceEnableRequest {
    /// Absolute drive directory, exact string (shared drive-identity rule).
    pub drive_dir: PathBuf,
    /// Explicit registry path (tests); `None` = platform default.
    pub registry_path: Option<PathBuf>,
}

/// Disable one registered drive's login start and stop it now,
/// keeping the definition file: record the preference with the
/// service manager, then verify the record and the stopped state.
/// No credentials travel — only the drive directory plus the
/// registry override.
#[derive(Debug, Clone)]
pub struct ServiceDisableRequest {
    /// Absolute drive directory, exact string (shared drive-identity rule).
    pub drive_dir: PathBuf,
    /// Explicit registry path (tests); `None` = platform default.
    pub registry_path: Option<PathBuf>,
}

/// The adapter's verdict on the *operation*. Never lifecycle state:
/// the caller pairs every variant with a registry re-read, a socket
/// probe, and (for the operated drive) a membership observation, and
/// only that observed state decides the display.
///
/// Deliberately coarse, per the settled contract
/// (`docs/design/desktop-shell.md`): only the exit code decides.
/// CLI stdout/stderr travel as opaque display detail and are never
/// parsed for lifecycle facts — not even the fixed success line.
/// Exit 0 reports no error (including the non-owner leave refusal,
/// which authors nothing); exit 2 reports an expected failure; 78
/// is the terminal held-drive; 79 is a bootstrap whose owner socket
/// was not observed and where a macOS consent wait may be pending.
/// None of them claims authoritative lifecycle state — the paired
/// observation still decides what the display says.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "result", rename_all = "lowercase")]
pub enum ProvisionResult {
    /// Exit 0: the CLI reported no error. What actually happened is
    /// decided by the paired observation alone — this never claims a
    /// lifecycle state.
    Completed {
        /// Opaque display detail; the paired observation decides what happened.
        detail: String,
    },
    /// Exit 2 or an adapter-side refusal: usage, expected failure,
    /// or a validation refusal that never spawned a process. Opaque
    /// detail; the paired observation says what actually exists.
    ExpectedFailure {
        /// Opaque display detail; the paired observation says what actually exists.
        detail: String,
    },
    /// Exit 78: another process holds the drive. Terminal — the
    /// supervisor must not retry.
    HeldDrive {
        /// Opaque display detail naming the terminal held-drive.
        detail: String,
    },
    /// Exit 79: a bootstrap registered the drive but observed no
    /// owner socket within its bounded wait. A macOS consent
    /// prompt may be open; the state invites the operator to
    /// accept it and stays pending until observation says more.
    /// The adapter keeps observing for one bounded window after
    /// this outcome (`provision::reobserve`), so a late answer is
    /// picked up without another step. Never a claim that a prompt
    /// is definitely open, and never a committed or verified drive.
    PermissionPending {
        /// Opaque display detail with the actionable next step.
        detail: String,
    },
    /// CLI binary missing, version-mismatched, or unparsable
    /// `__build_info`: hard failure, never silent fallback.
    VersionMismatch {
        /// Why the CLI binary is unusable; never a silent fallback.
        reason: String,
    },
    /// A lifecycle operation is already in flight on this drive.
    Busy {
        /// Drive refused as busy, as an exact directory string.
        drive_dir: String,
    },
    /// Timeout, spawn failure, or signal death: the outcome is
    /// unknown. Triggers observation, never re-execution.
    Unknown {
        /// Why the outcome is unknown; triggers observation, never re-execution.
        detail: String,
    },
    /// The operation finished but the administered owner could not
    /// be restarted: the drive is down and nothing supervises it.
    /// `operation` summarizes what the CLI did (committed, refused,
    /// or unknown); `detail` names the restart failure and the
    /// unlock recovery. Never success and never the operation's own
    /// error — a committed mutation with a dead owner reads
    /// exactly this, so the shell can branch its recovery on the
    /// tag instead of parsing text.
    RestartFailed {
        /// What the CLI operation did before the restart failed.
        operation: String,
        /// Why the restart failed and how to recover (unlock again).
        detail: String,
    },
}

/// One completed operation: the opaque outcome plus the raw CLI
/// stderr (display detail, never parsed) and the exit code observed.
#[derive(Debug, Clone)]
pub struct ProvisionOutcome {
    /// Operation verdict: exit codes only, never lifecycle state.
    pub result: ProvisionResult,
    /// Raw CLI stderr as opaque display detail, never parsed for lifecycle facts.
    pub stderr: String,
    /// Observed exit code, absent where no process completed.
    pub code: Option<i32>,
}
