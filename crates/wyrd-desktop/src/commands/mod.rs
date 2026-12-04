//! The Tauri command surface: one command per backend operation,
//! forwarding through one [`DesktopBackend`] per drive, keyed by
//! explicit drive identity.
//!
//! Discipline, inherited from the backend and the interface
//! contract:
//!
//! - Forward, never interpret. Every command calls exactly one
//!   [`DesktopBackend`] method with the caller's arguments and
//!   returns its answer untouched — taxonomy, refusal codes, and
//!   result shapes verbatim. No command exists that is not a
//!   backend method.
//! - Off-runtime exchanges. [`wyrd_owner_client::OwnerClient`] is synchronous with a
//!   long response wait, so every exchange runs on the blocking
//!   pool ([`tauri::async_runtime::spawn_blocking`]), never on a
//!   Tauri async executor thread. The state mutex is never held
//!   across an async await: the blocking task acquires an owned
//!   handle ([`tauri::AppHandle`]), locks inside, and returns.
//! - Owned arguments only (`String`, deserialized request types).
//!   Borrowed command arguments would force a `Result` return
//!   through the command macro; owned arguments keep every
//!   signature uniform instead.
//! - A failed worker is an unconfirmed outcome, never success and
//!   never a refusal: if the blocking task dies after dispatch,
//!   the outcome is unknown by definition.
//!
//! Command names are the backend method names verbatim (`lookup`,
//! `stat`, …): the frontend in `apps/desktop` invokes exactly
//! these, and the per-operation wrappers there land against this
//! list — never against invented names.

use std::path::PathBuf;
use tauri::{AppHandle, Manager, Runtime};
use wyrd_owner_client::wire::WireRoster;
use wyrd_owner_client::{
    WireAttr, WireDiagnosticLevel, WireDirEntry, WireFreshness, WireLiveness, WireMutationKind,
    WireMutationOutcome, WireNode, WireParentToken, WirePolicyStatus, WireSyncStatus,
};
use wyrd_settings::SparseUpdate;

use crate::credential_ref::CredentialReference;
use crate::diagnostics_bundle::{self, DiagnosticsExport, SocketResolution};
use crate::diagnostics_view::{self, Diagnostics};
use crate::external_drives::{self, ExternalDriveStatus, ExternalDrivesState};
use crate::finder_integration::{self, FinderIntegration};
use crate::registry::{self, RegistryState, RegistryStatus};
use crate::settings_apply::{
    self, SettingsApplyRequest, SettingsApplyResult, SETTINGS_APPLY_TIMEOUT,
};
use crate::settings_view::{self, DriveSettings};
use crate::{AppState, BackendError, DesktopBackend, FlightTracker};

mod delete;
mod export;
mod membership;
mod onboarding;
mod provision;
mod sharing;
mod unlock;

pub use delete::{provision_delete, ProvisionDeleteArgs};
pub use export::{drive_export, DriveExportArgs};
pub use membership::{
    provision_leave, provision_member_read, provision_remove, provision_rotate,
    provision_set_owner, MembershipObservation, ProvisionLeaveArgs, ProvisionMemberReadArgs,
    ProvisionRemoveArgs, ProvisionRotateArgs, ProvisionSetOwnerArgs,
};
pub use onboarding::{
    onboarding_adopt, onboarding_commit, onboarding_defaults, onboarding_new_passphrase,
    onboarding_verify, reveal_in_folder, OnboardingAdoptArgs, OnboardingCommitArgs,
    OnboardingVerifyArgs, RevealArgs,
};
#[cfg(test)]
pub(crate) use provision::{combine_restart, credential_source};
pub use provision::{
    provision_create, provision_join, provision_reconfigure, provision_service_disable,
    provision_service_enable, provision_service_start, ProvisionCreateArgs, ProvisionJoinArgs,
    ProvisionReconfigureArgs, ProvisionServiceDisableArgs, ProvisionServiceEnableArgs,
    ProvisionServiceStartArgs,
};
pub use sharing::{
    pairing_export, pairing_material, provision_invite, provision_reissue, PairingExportArgs,
    PairingMaterialArgs, ProvisionInviteArgs, ProvisionReissueArgs, SharingCredentials,
};
pub use unlock::{drive_lock, drive_unlock, DriveLockArgs, DriveUnlockArgs};

/// Run one backend exchange on the blocking pool and report a dead
/// worker as [`BackendError::Unconfirmed`]: after dispatch the
/// outcome is unknown, so success and refusal are both dishonest.
///
/// The drive's connection is cloned out of the map under a short
/// lock, then the exchange runs without holding the map: one
/// drive's poisoned connection or slow owner never blocks another
/// drive's commands.
async fn exchange<T, F, R>(
    app: AppHandle<R>,
    op: &'static str,
    drive_dir: String,
    call: F,
) -> Result<T, BackendError>
where
    F: FnOnce(&DesktopBackend) -> Result<T, BackendError> + Send + 'static,
    T: Send + 'static,
    R: Runtime,
{
    // Counted from dispatch so the quit drain waits for work the
    // runtime accepted but has not run yet. The guard owns its
    // count, so the app handle still moves into the blocking task.
    let _flight = app.state::<FlightTracker>().enter();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let backend = state.connection_for(&drive_dir)?;
        call(&backend)
    })
    .await
    .unwrap_or_else(|join| Err(worker_failed(op, join)))
}

/// A dead blocking worker means the exchange was dispatched but no
/// terminal answer was observed: [`BackendError::Unconfirmed`] by
/// definition, never success, never a refusal.
fn worker_failed(op: &'static str, join: impl std::fmt::Display) -> BackendError {
    BackendError::Unconfirmed {
        op: op.into(),
        detail: format!("ipc worker failed: {join}"),
    }
}

/// Run one local query on the blocking pool and count it in
/// flight. Unlike [`exchange`], the answer is a state struct, never
/// the owner taxonomy: these queries read local files and probe
/// sockets but forward no owner operation, so a dead worker is a
/// shell bug and surfaces as an explicit unreadable state inside the
/// payload — never success, never the taxonomy. Local queries hold
/// no owner connection and take no map lock: one slow registry
/// probe never wedges another drive's exchanges, bounded by the
/// probe timeout, and the count covers dispatch-queue time too.
async fn query<T, F, B, R>(app: AppHandle<R>, op: &'static str, build_unreadable: B, call: F) -> T
where
    F: FnOnce() -> T + Send + 'static,
    B: FnOnce(String) -> T + Send + 'static,
    T: Send + 'static,
    R: Runtime,
{
    let _flight = app.state::<FlightTracker>().enter();
    tauri::async_runtime::spawn_blocking(call)
        .await
        .unwrap_or_else(|join| build_unreadable(format!("ipc worker failed for {op}: {join}")))
}

/// Look up one path: the node plus the serving generation and
/// durable revision it was served from. `drive_dir` names the drive
/// explicitly — the backend keeps no implicit active drive.
#[tauri::command]
pub async fn lookup<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    path: String,
) -> Result<(WireNode, u64, u64), BackendError> {
    exchange(app, "lookup", drive_dir, move |backend| {
        backend.lookup(&path)
    })
    .await
}

/// Stat one path: attributes plus serving generation and durable
/// revision.
#[tauri::command]
pub async fn stat<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    path: String,
) -> Result<(WireAttr, u64, u64), BackendError> {
    exchange(app, "stat", drive_dir, move |backend| backend.stat(&path)).await
}

/// List one directory: entries plus serving generation and durable
/// revision.
#[tauri::command]
pub async fn readdir<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    path: String,
) -> Result<(Vec<WireDirEntry>, u64, u64), BackendError> {
    exchange(app, "readdir", drive_dir, move |backend| {
        backend.readdir(&path)
    })
    .await
}

/// Read one whole file, plus serving generation and durable
/// revision.
#[tauri::command]
pub async fn read<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    path: String,
) -> Result<(Vec<u8>, u64, u64), BackendError> {
    exchange(app, "read", drive_dir, move |backend| backend.read(&path)).await
}

/// The owner's durable observation: what a member may observe,
/// never liveness.
#[tauri::command]
pub async fn observe<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
) -> Result<WireSyncStatus, BackendError> {
    exchange(app, "observe", drive_dir, move |backend| backend.observe()).await
}

/// The membership projection with the invitation ledger joined
/// in: the viewing device, its explicit permissions, and one row
/// per tip member. Read-only; the ledger writes ride their own ops.
#[tauri::command]
pub async fn roster<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
) -> Result<WireRoster, BackendError> {
    exchange(app, "roster", drive_dir, move |backend| backend.roster()).await
}

/// Record an invitation in this app's local ledger: the invited
/// device, where the invitation file went, and the optional display
/// label from the pairing material. Answers with the server-stamped
/// write time as `(device, written_at)`.
#[tauri::command]
pub async fn record_invitation<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    device: String,
    out_path: String,
    label: Option<String>,
) -> Result<(String, u64), BackendError> {
    exchange(app, "record_invitation", drive_dir, move |backend| {
        backend.record_invitation(&device, &out_path, label)
    })
    .await
}

/// Forget one invitation: delete its ledger entry. Absence is still
/// a success (`false`), never a refusal.
#[tauri::command]
pub async fn dismiss_invitation<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    device: String,
) -> Result<bool, BackendError> {
    exchange(app, "dismiss_invitation", drive_dir, move |backend| {
        backend.dismiss_invitation(&device)
    })
    .await
}

/// Transport health plus the last pass report, pinned to the pass
/// count. A separate object from the durable observation.
#[tauri::command]
pub async fn liveness<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
) -> Result<WireLiveness, BackendError> {
    exchange(app, "liveness", drive_dir, move |backend| {
        backend.liveness()
    })
    .await
}

/// The projection freshness judgment.
#[tauri::command]
pub async fn freshness<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
) -> Result<WireFreshness, BackendError> {
    exchange(app, "freshness", drive_dir, move |backend| {
        backend.freshness()
    })
    .await
}

/// Capture the parent-directory incarnation a create must send
/// against. `path` is the parent directory — `""` for the drive
/// root — not the file path itself.
#[tauri::command]
pub async fn capture_parent<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    path: String,
) -> Result<WireParentToken, BackendError> {
    exchange(app, "capture_parent", drive_dir, move |backend| {
        backend.capture_parent(&path)
    })
    .await
}

/// Forward one mutation to the owner's single queue and block for
/// its terminal answer. The only mutation path.
#[tauri::command]
pub async fn submit<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    kind: WireMutationKind,
) -> Result<WireMutationOutcome, BackendError> {
    exchange(app, "submit", drive_dir, move |backend| {
        backend.submit(kind)
    })
    .await
}

/// Defer network work and obligation discharge from the next pass.
/// Idempotent; answers with the switch as it reads back.
#[tauri::command]
pub async fn pause<R: Runtime>(app: AppHandle<R>, drive_dir: String) -> Result<bool, BackendError> {
    exchange(app, "pause", drive_dir, move |backend| backend.pause()).await
}

/// Return to an ordinary pass. Idempotent; answers with the switch
/// as it reads back.
#[tauri::command]
pub async fn resume<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
) -> Result<bool, BackendError> {
    exchange(app, "resume", drive_dir, move |backend| backend.resume()).await
}

/// Backend-owned recovery: reconcile a path after an unconfirmed
/// outcome and receive the verdict. The frontend never reconciles
/// itself; absence is `Ok(None)`, never a refusal.
#[tauri::command]
pub async fn reconcile_lookup<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    path: String,
) -> Result<Option<(WireNode, u64, u64)>, BackendError> {
    exchange(app, "reconcile_lookup", drive_dir, move |backend| {
        backend.reconcile_lookup(&path)
    })
    .await
}

/// Promise retention for every chunk under a path: `(pinned,
/// already_pinned, files, dirs)`. A policy-executor operation, not
/// the mutation queue.
#[tauri::command]
pub async fn policy_pin<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    path: String,
) -> Result<(u64, u64, u64, u64), BackendError> {
    exchange(app, "policy_pin", drive_dir, move |backend| {
        backend.policy_pin(&path)
    })
    .await
}

/// Release the retention promise for every pinned chunk under a
/// path: `(released, already_unpinned, files, dirs)`.
#[tauri::command]
pub async fn policy_unpin<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    path: String,
) -> Result<(u64, u64, u64, u64), BackendError> {
    exchange(app, "policy_unpin", drive_dir, move |backend| {
        backend.policy_unpin(&path)
    })
    .await
}

/// Return unpinned content under a path to `REMOTE_ONLY`: local
/// availability only, never deletion. A pinned subtree refuses
/// with `PinnedPresent` before committing anything.
#[tauri::command]
pub async fn policy_evict<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    path: String,
) -> Result<(u64, u64, u64, u64), BackendError> {
    exchange(app, "policy_evict", drive_dir, move |backend| {
        backend.policy_evict(&path)
    })
    .await
}

/// One on-demand policy status read: reachable rows plus walk
/// coverage, with serving generation and durable revision.
/// `complete: false` is a prefix, never the whole.
#[tauri::command]
pub async fn policy_status<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    path: String,
) -> Result<(WirePolicyStatus, u64, u64), BackendError> {
    exchange(app, "policy_status", drive_dir, move |backend| {
        backend.policy_status(&path)
    })
    .await
}

/// Drop the connection for one drive and mint a new instance
/// against the same drive — that drive only. The frontend calls
/// this explicitly (the unavailable view's retry) after an
/// [`BackendError::Unconfirmed`] answer; nothing calls it
/// automatically, and recovery proves nothing about the prior
/// operation. Where no connection exists yet, this establishes one.
#[tauri::command]
pub async fn reconnect<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
) -> Result<(), BackendError> {
    let _flight = app.state::<FlightTracker>().enter();
    let drive = drive_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.reconnect_drive(&drive)
    })
    .await
    .unwrap_or_else(|join| Err(worker_failed("reconnect", join)))
}

/// The persisted application-wide diagnostics level. A local query
/// like [`drive_settings`]: it reads `settings.json` through the
/// shared parser and never opens an owner connection, so the shell
/// shows the saved state even while every drive is locked. Absence
/// reads as `default` but stays distinguishable from an explicit
/// choice; malformed files are an explicit unreadable state.
#[tauri::command]
pub async fn diagnostics_level<R: Runtime>(app: AppHandle<R>) -> Diagnostics {
    query(
        app,
        "diagnostics_level",
        |reason| Diagnostics::Unreadable { reason },
        diagnostics_view::diagnostics,
    )
    .await
}

/// Set the application-wide diagnostics level on one drive's running
/// owner and read it back over the same connection. `drive_dir` is
/// explicit — the setting is app-wide, but delivery is an owner
/// exchange and the shell keeps no implicit active drive. A dead
/// worker is unconfirmed by definition; a refusal keeps its code.
/// The level is configuration only: no queue, no policy, no store
/// state. The shell re-reads the persisted level to decide what the
/// UI shows, never this answer.
#[tauri::command]
pub async fn diagnostics_set<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    level: WireDiagnosticLevel,
) -> Result<WireDiagnosticLevel, BackendError> {
    exchange(app, "diagnostics_set", drive_dir, move |backend| {
        backend.diagnostics_set(level)
    })
    .await
}

/// Build one temporary local diagnostics bundle. A local query like
/// [`diagnostics_level`]: no owner connection, no drive identity, and
/// no network path. The user asked for this artifact explicitly; the
/// shell never collects or sends one on its own.
#[tauri::command]
pub async fn diagnostics_export<R: Runtime>(app: AppHandle<R>) -> DiagnosticsExport {
    query(
        app,
        "diagnostics_export",
        |reason| DiagnosticsExport::Failed { reason },
        diagnostics_bundle::export_bundle,
    )
    .await
}

/// The latest structured File Provider socket resolution. A local
/// query like [`diagnostics_export`]: it reads the extension's
/// allowlisted record sink, never an opaque log line, an owner, or a
/// network path. `Absent` means no resolution record is observable.
#[tauri::command]
pub fn diagnostics_socket_resolution() -> SocketResolution {
    diagnostics_bundle::socket_resolution()
}

/// Finder integration state of this installed build. A local query
/// like [`diagnostics_level`]: it reads the bundled appex's profile and
/// the installer's staged capability fact, not a drive, an owner or a
/// domain. An ad-hoc dev build reports `unprovisioned` and Finder shows
/// a generic server/network error. A profile-free install that signs
/// the appex reports `team-signed`; a profile-backed one reports
/// `provisioned`. A dev-server run is `not-applicable`.
#[tauri::command]
pub fn finder_integration() -> FinderIntegration {
    finder_integration::finder_integration()
}

/// Every registered drive plus per-drive reachability, verified
/// this session. A local query, not an owner operation: the answer
/// is a state struct (never the taxonomy), unreadable states ride
/// inside the payload, and any other rejection is a transport
/// failure. It takes no drive identity — it lists every drive — and
/// holds no owner connection: one slow probe never wedges another
/// drive's exchanges. The view carries no implicit active drive.
#[tauri::command]
pub async fn list_drives<R: Runtime>(app: AppHandle<R>) -> RegistryState {
    query(
        app,
        "list_drives",
        |reason| RegistryState {
            status: RegistryStatus::Unreadable { reason },
            drives: Vec::new(),
            skipped: Vec::new(),
        },
        registry::list_drives,
    )
    .await
}

/// Drives found outside this shell, for the first-run gate. Reads the
/// registry and the published App Group aliases, and probes owner
/// reachability; it never opens a drive or reads a credential. An
/// unreadable input rides inside the payload as `Unreadable`, never as
/// an empty list that would present a fresh-device welcome. A local
/// query like [`list_drives`], with the same off-runtime discipline.
#[tauri::command]
pub async fn external_drives<R: Runtime>(app: AppHandle<R>) -> ExternalDrivesState {
    query(
        app,
        "external_drives",
        |reason| ExternalDrivesState {
            status: ExternalDriveStatus::Unreadable { reason },
            drives: Vec::new(),
        },
        external_drives::discover_external_drives,
    )
    .await
}

/// One drive's configured bounds, as configured — never defaults,
/// never effective posture. A local query like [`list_drives`]:
/// unknown states ride inside the payload, and only an explicit
/// `Configured` carries values. `drive_dir` selects the section
/// without touching any owner connection. An invalid drive identity
/// answers the explicit unreadable state, never the taxonomy and
/// never a silent resolution against the process directory.
#[tauri::command]
pub async fn drive_settings<R: Runtime>(app: AppHandle<R>, drive_dir: String) -> DriveSettings {
    let dir = match super::validate_drive_path(&drive_dir, "drive_dir") {
        Ok(dir) => dir,
        Err(reason) => {
            return DriveSettings::Unreadable { reason };
        }
    };
    query(
        app,
        "drive_settings",
        |reason| DriveSettings::Unreadable { reason },
        move || settings_view::drive_settings(&dir),
    )
    .await
}

/// One drive's credential backend as observed from its deployment
/// config through the installed CLI: a reference — backend kind,
/// store account, or credential paths — never secret contents. A
/// read-only query: no keystore opens, no owner connection is
/// claimed, and every failure is an explicit `Unknown` with a
/// reason so the shell keeps its operator choice. The CLI is the
/// one parser of `default.toml`; this command invents no shape.
#[tauri::command]
pub async fn drive_credential_reference<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
) -> CredentialReference {
    let dir = match super::validate_drive_path(&drive_dir, "drive_dir") {
        Ok(dir) => dir,
        Err(reason) => return CredentialReference::Unknown { reason },
    };
    let _flight = app.state::<FlightTracker>().enter();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<crate::AppState>();
        let cli_bin = match state.cli_bin() {
            Ok(bin) => bin,
            Err(reason) => return CredentialReference::Unknown { reason },
        };
        crate::credential_ref::run_credential_reference(
            &cli_bin,
            &dir,
            crate::credential_ref::CREDENTIAL_REF_TIMEOUT,
        )
    })
    .await
    .unwrap_or_else(|join| CredentialReference::Unknown {
        reason: format!("ipc worker failed: {join}"),
    })
}

/// One completed settings edit plus the observed settings state
/// that decides the display. Infallible like the other local
/// queries: `result` carries the operation outcome (exit codes only
/// — CLI stderr travels as opaque display detail and is never parsed
/// for configured state), `observed` is the settings re-read taken
/// after the process completed, and only that observed section
/// decides what the display says.
///
/// The command shape is one drive identity plus one sparse update
/// (set-list with values, clear-list) — never a whole-document
/// replacement. Invalid identities and invalid updates refuse before
/// any process spawns; overlapping edits on one drive serialize
/// through the file lock (atomic commits, last writer wins per key),
/// so no per-drive busy state exists, unlike lifecycle operations.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SettingsWriteReport {
    /// Operation verdict: exit codes only, never configured state.
    pub result: SettingsApplyResult,
    /// The settings re-read taken after the run, deciding display.
    pub observed: DriveSettings,
}

/// Apply one sparse update to one drive's settings section through
/// the installed CLI, then re-read. The CLI runs the shared
/// transaction in-process, so the save works whether the drive's
/// owner runs or not; a saved edit applies at the next owner start
/// (restart-to-apply), never live.
#[tauri::command]
pub async fn drive_settings_write<R: Runtime>(
    app: AppHandle<R>,
    drive_dir: String,
    update: SparseUpdate,
) -> SettingsWriteReport {
    run_settings_write(app, "drive_settings_write", drive_dir, update).await
}

async fn run_settings_write<R>(
    app: AppHandle<R>,
    op: &'static str,
    drive_dir: String,
    update: SparseUpdate,
) -> SettingsWriteReport
where
    R: Runtime,
{
    let _flight = app.state::<FlightTracker>().enter();
    tauri::async_runtime::spawn_blocking(move || {
        // Validate the drive identity before anything spawns: a
        // non-canonical spelling must never key a second section
        // for one drive.
        let dir = match super::validate_drive_path(&drive_dir, "drive_dir") {
            Ok(dir) => dir,
            Err(reason) => {
                return SettingsWriteReport {
                    result: SettingsApplyResult::Refused { reason },
                    observed: DriveSettings::Unreadable {
                        reason: format!(
                            "refused before reading: invalid drive identity {}",
                            drive_dir
                        ),
                    },
                };
            }
        };
        let state = app.state::<super::AppState>();
        // No per-drive flight claim: lifecycle operations overlap
        // dangerously, but sparse edits serialize through the
        // settings file lock with atomic commits, so overlapping
        // saves converge per key instead of wedging.
        let outcome = match state.cli_bin() {
            Ok(bin) => settings_apply::run_settings_apply(
                &bin,
                &SettingsApplyRequest {
                    drive_dir: dir.clone(),
                    update,
                    cli_bin: None,
                    settings_path: None,
                },
                SETTINGS_APPLY_TIMEOUT,
            ),
            Err(reason) => settings_apply::SettingsApplyOutcome {
                result: SettingsApplyResult::Failed { reason },
                stderr: String::new(),
                code: None,
            },
        };
        // The paired re-read decides the display on every path: the
        // outcome carries the exit-code verdict, never configured
        // state.
        SettingsWriteReport {
            result: outcome.result,
            observed: settings_view::drive_settings(&dir),
        }
    })
    .await
    .unwrap_or_else(|join| SettingsWriteReport {
        result: SettingsApplyResult::Failed {
            reason: format!("ipc worker failed for {op}: {join}"),
        },
        // A dead worker is a shell bug, never a settings answer:
        // report the read as unreadable with the reason.
        observed: DriveSettings::Unreadable {
            reason: format!("ipc worker failed for {op}: {join}"),
        },
    })
}

/// One completed lifecycle operation plus the observed state that
/// decides the display. Infallible like the other local queries:
/// `result` carries the operation outcome (exit codes only — CLI
/// stderr travels as opaque display detail and is never parsed for
/// lifecycle facts), `observed` is the registry re-read plus
/// per-drive socket probe taken *after* the process completed, and
/// `membership` is the operated drive's membership tip re-observed
/// through the owner. Observed state determines the display; the
/// result indicates the operation outcome, never authoritative
/// lifecycle state.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ProvisionReport {
    /// Operation outcome: exit codes only, never lifecycle state.
    pub result: super::provision::ProvisionResult,
    /// Registry re-read plus per-drive socket probe taken after the process completed.
    pub observed: RegistryState,
    /// The operated drive's membership as the owner reports it now:
    /// the tip epoch and member count from a terminal `observe`
    /// answer, or `None` where the owner did not answer. The leave
    /// contract's independent membership check — exit 0 alone never
    /// means "left", and CLI text never decides membership.
    pub membership: Option<MembershipObservation>,
}

/// Releases one drive's lifecycle flight when dropped: the flight
/// frees on every path through the exchange — normal return and
/// panic alike — so a failed exchange can never wedge the drive as
/// `Busy` until restart. Created only after a successful claim, and
/// dropped explicitly before the post-run observation (double release
/// is a harmless no-op).
struct FlightRelease<'a> {
    state: &'a super::AppState,
    drive: PathBuf,
}
impl<'a> FlightRelease<'a> {
    fn claim(state: &'a super::AppState, drive: PathBuf) -> Self {
        FlightRelease { state, drive }
    }
}

impl Drop for FlightRelease<'_> {
    fn drop(&mut self) {
        self.state.release_flight(&self.drive);
    }
}

/// The one registered IPC handler: every `#[tauri::command]` in this
/// module and its four feature submodules, listed once. The paths name
/// the defining modules because Tauri's macro resolves its generated
/// helper macros relative to each command's path.
///
/// Generic over the runtime so the mock runtime drives the same surface
/// as the shipped app. The crate root's [`crate::invoke_handler`] is the
/// thin public entry point.
pub fn handler<R: Runtime>() -> impl Fn(tauri::ipc::Invoke<R>) -> bool {
    tauri::generate_handler![
        lookup,
        stat,
        readdir,
        read,
        observe,
        roster,
        record_invitation,
        dismiss_invitation,
        liveness,
        freshness,
        capture_parent,
        submit,
        pause,
        resume,
        reconcile_lookup,
        policy_pin,
        policy_unpin,
        policy_evict,
        policy_status,
        reconnect,
        diagnostics_level,
        diagnostics_set,
        diagnostics_export,
        diagnostics_socket_resolution,
        finder_integration,
        list_drives,
        external_drives,
        drive_settings,
        drive_credential_reference,
        drive_settings_write,
        provision::provision_create,
        provision::provision_join,
        delete::provision_delete,
        membership::provision_leave,
        membership::provision_remove,
        membership::provision_rotate,
        membership::provision_set_owner,
        membership::provision_member_read,
        sharing::provision_invite,
        sharing::provision_reissue,
        sharing::pairing_export,
        sharing::pairing_material,
        export::drive_export,
        provision::provision_reconfigure,
        provision::provision_service_start,
        provision::provision_service_enable,
        provision::provision_service_disable,
        unlock::drive_unlock,
        unlock::drive_lock,
        onboarding::onboarding_defaults,
        onboarding::onboarding_new_passphrase,
        onboarding::onboarding_commit,
        onboarding::onboarding_verify,
        onboarding::onboarding_adopt,
        onboarding::reveal_in_folder,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use wyrd_owner_client::wire::{
        WireRoster, WireRosterEntry, WireRosterRole, WireRosterStatus, WireRosterViewer,
    };
    use wyrd_owner_client::{
        WireError, WireErrorCode, WireFileIdentity, WireFreshnessState, WireKind, WirePolicyRow,
        WirePolicyStatus, WirePresence, WireRetentionPolicy,
    };

    /// Every result shape the commands return, serialized once: the
    /// frontend mirrors in `apps/desktop/src/lib/ipc/results.ts`
    /// must read exactly this. Tuples become arrays, enums stay
    /// externally tagged, `Option` becomes `null` — any wrapper,
    /// rename, or flattening here breaks the mirror, and this test
    /// is where that breakage shows. The JSON below is copied into
    /// `results.test.ts` verbatim.
    #[test]
    fn result_shapes_serialize_verbatim() {
        let node = WireNode::File {
            size: 11,
            executable: false,
            chunks: vec!["9be2".to_string()],
            identity: Some("ab".repeat(32)),
        };
        let served = serde_json::to_value((&node, 3u64, 7u64)).unwrap();
        assert_eq!(
            served,
            serde_json::json!([{"File": {"size": 11, "executable": false, "chunks": ["9be2"], "identity": "ab".repeat(32)}}, 3, 7])
        );

        let attr = WireAttr {
            kind: WireKind::File,
            size: 11,
            executable: false,
            identity: None,
        };
        assert_eq!(
            serde_json::to_value((&attr, 3u64, 7u64)).unwrap(),
            serde_json::json!([{"kind": "File", "size": 11, "executable": false, "identity": null}, 3, 7])
        );

        let entries = vec![WireDirEntry {
            name: "notes.txt".to_string(),
            node: node.clone(),
        }];
        assert_eq!(
            serde_json::to_value((&entries, 3u64, 7u64)).unwrap()[0],
            serde_json::json!([{"name": "notes.txt", "node": {"File": {"size": 11, "executable": false, "chunks": ["9be2"], "identity": "ab".repeat(32)}}}])
        );

        // Policy status rides the same tuple envelope: rows plus
        // walk coverage, then generation and revision. Bare
        // uppercase policy/presence strings, `complete: false` as a
        // prefix marker.
        let policy = WirePolicyStatus {
            files: vec![WirePolicyRow {
                path: "notes.txt".to_string(),
                policy: WireRetentionPolicy::Pinned,
                presence: WirePresence::Present,
            }],
            conflicts: vec!["duel.txt".to_string()],
            dirs: 2,
            symlinks_skipped: 1,
            complete: false,
        };
        assert_eq!(
            serde_json::to_value((&policy, 3u64, 7u64)).unwrap(),
            serde_json::json!([{"files": [{"path": "notes.txt", "policy": "PINNED", "presence": "PRESENT"}], "conflicts": ["duel.txt"], "dirs": 2, "symlinks_skipped": 1, "complete": false}, 3, 7])
        );

        let bytes = vec![104u8, 105u8];
        assert_eq!(
            serde_json::to_value((&bytes, 3u64, 7u64)).unwrap(),
            serde_json::json!([[104, 105], 3, 7])
        );

        let freshness = WireFreshness {
            state: WireFreshnessState::RetainedLastGood {
                detail: "relay quiet".to_string(),
            },
            revision: 9,
            generation: 4,
            published_unix_secs: 1_700_000_000,
        };
        assert_eq!(
            serde_json::to_value(&freshness).unwrap(),
            serde_json::json!({"state": {"RetainedLastGood": {"detail": "relay quiet"}}, "revision": 9, "generation": 4, "published_unix_secs": 1700000000})
        );

        let token = WireParentToken {
            instance: 2,
            counter: 5,
        };
        assert_eq!(
            serde_json::to_value(token).unwrap(),
            serde_json::json!({"instance": 2, "counter": 5})
        );

        // `SetAttrs` pins `Option` handling: absent fields are
        // `null`, never dropped keys. The identity precondition is
        // required since v2: absent fails parse, never a silent
        // path-only mutation.
        let kind = WireMutationKind::SetAttrs {
            path: "notes.txt".to_string(),
            size: None,
            executable: Some(true),
            base: None,
            expected_identity: "ab".repeat(32),
        };
        assert_eq!(
            serde_json::to_value(&kind).unwrap(),
            serde_json::json!({"SetAttrs": {"path": "notes.txt", "size": null, "executable": true, "base": null, "expected_identity": "abababababababababababababababababababababababababababababababab"}})
        );

        let outcome = WireMutationOutcome::Created(WireFileIdentity {
            size: 11,
            executable: false,
            chunks: vec!["9be2".to_string()],
        });
        assert_eq!(
            serde_json::to_value(&outcome).unwrap(),
            serde_json::json!({"Created": {"size": 11, "executable": false, "chunks": ["9be2"]}})
        );
        assert_eq!(
            serde_json::to_value(WireMutationOutcome::Done).unwrap(),
            serde_json::json!("Done")
        );

        // Absence is `null` data, never a refusal shape.
        let absent: Option<(WireNode, u64, u64)> = None;
        assert_eq!(
            serde_json::to_value(&absent).unwrap(),
            serde_json::Value::Null
        );
        let present: Option<(WireNode, u64, u64)> = Some((node, 3, 7));
        assert!(serde_json::to_value(&present).unwrap().is_array());

        // The unit answer serializes as `null`.
        assert_eq!(serde_json::to_value(()).unwrap(), serde_json::Value::Null);

        // The pass-loop switch answers with the switch as it reads
        // back: a bare boolean, never a shaped payload. The
        // frontend's `pauseDrive`/`resumeDrive` rely on exactly this.
        assert_eq!(serde_json::to_value(true).unwrap(), serde_json::json!(true));
        assert_eq!(
            serde_json::to_value(false).unwrap(),
            serde_json::json!(false)
        );

        // A refusal-shaped error keeps its code even here, so the
        // mirror's `WireMutationError` stays honest.
        let refusal = WireError {
            code: WireErrorCode::NotFound,
            message: "no such path".to_string(),
        };
        assert_eq!(
            serde_json::to_value(&refusal).unwrap(),
            serde_json::json!({"code": "NotFound", "message": "no such path"})
        );
    }

    /// The roster shapes serialize verbatim for the Devices tab.
    /// The frontend mirrors in `apps/desktop/src/lib/ipc/results.ts`
    /// must read exactly this. Roles and roster status are bare
    /// strings, never tagged objects; `invited_at`/`label` absent
    /// from an uninvited row arrive as `null`, never dropped; the
    /// record answer is a `(device, written_at)` tuple array; the
    /// dismiss answer is a bare boolean. The JSON below is copied
    /// into `results.test.ts` verbatim.
    #[test]
    fn roster_shapes_serialize_verbatim() {
        let roster = WireRoster {
            observed_at: 1_700_000_000,
            status: WireRosterStatus::Known,
            viewer: WireRosterViewer {
                device_id: "a".repeat(64),
                can_invite: true,
                can_remove: true,
                can_transfer: true,
                can_delete: true,
            },
            entries: vec![
                WireRosterEntry {
                    device_id: "a".repeat(64),
                    role: WireRosterRole::Owner,
                    invited_from_here: false,
                    invited_at: None,
                    label: Some("alpha".to_string()),
                },
                WireRosterEntry {
                    device_id: "b".repeat(64),
                    role: WireRosterRole::Member,
                    invited_from_here: true,
                    invited_at: Some(1_700_000_001),
                    label: None,
                },
            ],
        };
        assert_eq!(
            serde_json::to_value(&roster).unwrap(),
            serde_json::json!({
                "observed_at": 1700000000,
                "status": "Known",
                "viewer": {
                    "device_id": "a".repeat(64),
                    "can_invite": true,
                    "can_remove": true,
                    "can_transfer": true,
                    "can_delete": true,
                },
                "entries": [
                    {
                        "device_id": "a".repeat(64),
                        "role": "Owner",
                        "invited_from_here": false,
                        "invited_at": null,
                        "label": "alpha",
                    },
                    {
                        "device_id": "b".repeat(64),
                        "role": "Member",
                        "invited_from_here": true,
                        "invited_at": 1700000001,
                        "label": null,
                    },
                ],
            })
        );
        // `Unknown` is the default so a reader from before this
        // operation parses an older answer without inventing a claim.
        assert_eq!(
            serde_json::to_value(WireRosterStatus::Unknown).unwrap(),
            serde_json::json!("Unknown")
        );
        // The record answer is the ledger entry as stored: the tuple
        // rides as an array, never an object.
        let recorded = ("b".repeat(64), 1_700_000_001u64);
        assert_eq!(
            serde_json::to_value(&recorded).unwrap(),
            serde_json::json!(["b".repeat(64), 1700000001])
        );
        // The dismiss answer is a bare boolean: absence is still a
        // success (`false`), never a refusal.
        assert_eq!(
            serde_json::to_value(false).unwrap(),
            serde_json::json!(false)
        );
        assert_eq!(serde_json::to_value(true).unwrap(), serde_json::json!(true));
    }

    /// The diagnostics shapes serialize verbatim for the shell. The
    /// level uses the same closed lowercase spelling on both sides
    /// of the interface; the persisted view is internally tagged,
    /// and absence is reported as `explicit: false` rather than a
    /// guessed value. The JSON below is copied into `results.test.ts`.
    #[test]
    fn diagnostics_shapes_serialize_verbatim() {
        use wyrd_settings::DiagnosticLevel;

        assert_eq!(
            serde_json::to_value(WireDiagnosticLevel::Default).unwrap(),
            serde_json::json!("default")
        );
        assert_eq!(
            serde_json::to_value(WireDiagnosticLevel::Detailed).unwrap(),
            serde_json::json!("detailed")
        );
        assert_eq!(
            serde_json::to_value(Diagnostics::Configured {
                level: DiagnosticLevel::Detailed,
                explicit: true,
                path: "/x/settings.json".to_string(),
            })
            .unwrap(),
            serde_json::json!({"state": "configured", "level": "detailed", "explicit": true, "path": "/x/settings.json"})
        );
        assert_eq!(
            serde_json::to_value(Diagnostics::Nofile {
                path: "/x/settings.json".to_string(),
            })
            .unwrap(),
            serde_json::json!({"state": "nofile", "path": "/x/settings.json"})
        );
        assert_eq!(
            serde_json::to_value(Diagnostics::Unreadable {
                reason: "parse settings.json".to_string(),
            })
            .unwrap(),
            serde_json::json!({"state": "unreadable", "reason": "parse settings.json"})
        );
        // The `level` argument arrives as the closed spelling; a
        // value outside the pair is a parse error at the command
        // boundary, which the typed error surface reports.
        assert_eq!(
            serde_json::from_value::<WireDiagnosticLevel>(serde_json::json!("detailed")).unwrap(),
            WireDiagnosticLevel::Detailed
        );
        assert!(
            serde_json::from_value::<WireDiagnosticLevel>(serde_json::json!("verbose")).is_err()
        );

        // The export result is an internally tagged local state, not
        // an owner answer. Mirrored verbatim in `results.test.ts`.
        assert_eq!(
            serde_json::to_value(DiagnosticsExport::Written {
                path: "/tmp/wyrd-diagnostics-ab.json".to_string(),
                records: 3,
                generated_at: 1_700_000_000,
            })
            .unwrap(),
            serde_json::json!({"state": "written", "path": "/tmp/wyrd-diagnostics-ab.json", "records": 3, "generated_at": 1700000000})
        );
        assert_eq!(
            serde_json::to_value(DiagnosticsExport::Failed {
                reason: "no temp dir".to_string()
            })
            .unwrap(),
            serde_json::json!({"state": "failed", "reason": "no temp dir"})
        );

        // Socket resolution is an internally tagged local state with
        // deployment-fact fields only. Mirrored in `results.test.ts`.
        assert_eq!(
            serde_json::to_value(SocketResolution::Resolved {
                group: "team.group.md.enesis.wyrd".to_string(),
                container: Some("/Users/me/Group Containers/g".to_string()),
                socket_path: "/Users/me/Group Containers/g/Sockets/399a8bbca022f440.sock"
                    .to_string(),
                drive_id: String::from_utf8(vec![b'a'; 64]).unwrap(),
            })
            .unwrap(),
            serde_json::json!({
                "state": "resolved",
                "group": "team.group.md.enesis.wyrd",
                "container": "/Users/me/Group Containers/g",
                "socket_path": "/Users/me/Group Containers/g/Sockets/399a8bbca022f440.sock",
                "drive_id": "a".repeat(64),
            })
        );
        assert_eq!(
            serde_json::to_value(SocketResolution::Unresolvable {
                group: "team.group.md.enesis.wyrd".to_string(),
                container: None,
                socket_path: None,
                drive_id: String::from_utf8(vec![b'a'; 64]).unwrap(),
                failure_class: "aliasMissing".to_string(),
            })
            .unwrap(),
            serde_json::json!({
                "state": "unresolvable",
                "group": "team.group.md.enesis.wyrd",
                "container": null,
                "socket_path": null,
                "drive_id": "a".repeat(64),
                "failure_class": "aliasMissing",
            })
        );
        assert_eq!(
            serde_json::to_value(SocketResolution::Absent).unwrap(),
            serde_json::json!({"state": "absent"})
        );
    }

    /// Every local-query shape the commands return, serialized once:
    /// the frontend mirrors in `apps/desktop/src/lib/ipc/results.ts`
    /// must read exactly this. Internally tagged enums carry their
    /// tag alongside flattened content — any wrapper, rename, or
    /// flattening here breaks the mirror, and this test is where
    /// that breakage shows. The JSON below is copied into
    /// `results.test.ts` verbatim.
    #[test]
    fn local_query_shapes_serialize_verbatim() {
        use super::super::service::EnablementState;
        use super::super::service::ServiceState;
        use super::super::{DriveAvailability, DriveSettings, DriveSettingsView};
        use super::super::{DriveView, RegistryState, RegistryStatus};

        assert_eq!(
            serde_json::to_value(DriveAvailability::Available).unwrap(),
            serde_json::json!({"state": "available"})
        );
        assert_eq!(
            serde_json::to_value(DriveAvailability::Unavailable {
                detail: "no owner".to_string()
            })
            .unwrap(),
            serde_json::json!({"state": "unavailable", "detail": "no owner"})
        );
        assert_eq!(
            serde_json::to_value(DriveAvailability::Unknown {
                detail: "no terminal answer".to_string()
            })
            .unwrap(),
            serde_json::json!({"state": "unknown", "detail": "no terminal answer"})
        );
        // The service-state taxonomy beside availability: the frontend
        // tells every branching state apart from the JSON alone, and
        // the recovery buttons branch on it. Every state the
        // unavailable screen branches on is pinned here.
        assert_eq!(
            serde_json::to_value(ServiceState::Stopped {
                detail: "installed but stopped".to_string()
            })
            .unwrap(),
            serde_json::json!({"state": "stopped", "detail": "installed but stopped"})
        );
        assert_eq!(
            serde_json::to_value(ServiceState::Wedged {
                detail: "running but socket-absent".to_string()
            })
            .unwrap(),
            serde_json::json!({"state": "wedged", "detail": "running but socket-absent"})
        );
        assert_eq!(
            serde_json::to_value(ServiceState::Unknown {
                detail: "the manager did not answer".to_string()
            })
            .unwrap(),
            serde_json::json!({"state": "unknown", "detail": "the manager did not answer"})
        );
        assert_eq!(
            serde_json::to_value(ServiceState::NotInstalled {
                detail: "no definition".to_string()
            })
            .unwrap(),
            serde_json::json!({"state": "notinstalled", "detail": "no definition"})
        );
        assert_eq!(
            serde_json::to_value(ServiceState::Unsupported {
                detail: "no managed service in this build".to_string()
            })
            .unwrap(),
            serde_json::json!({"state": "unsupported", "detail": "no managed service in this build"})
        );

        // The enablement taxonomy beside the lifecycle state: the
        // frontend tells the toggle position apart from the JSON
        // alone. Independent of the lifecycle observation — a
        // manually started service may run while disabled.
        assert_eq!(
            serde_json::to_value(EnablementState::Enabled {
                detail: "login start recorded".to_string()
            })
            .unwrap(),
            serde_json::json!({"enablement": "enabled", "detail": "login start recorded"})
        );
        assert_eq!(
            serde_json::to_value(EnablementState::Disabled {
                detail: "no login start".to_string()
            })
            .unwrap(),
            serde_json::json!({"enablement": "disabled", "detail": "no login start"})
        );
        assert_eq!(
            serde_json::to_value(EnablementState::Unknown {
                detail: "the manager did not answer".to_string()
            })
            .unwrap(),
            serde_json::json!({"enablement": "unknown", "detail": "the manager did not answer"})
        );

        let drive = DriveView {
            name: "alpha".to_string(),
            drive_dir: "/drives/alpha".to_string(),
            relays: vec!["wss://relay.example".to_string()],
            service: "drive-alpha".to_string(),
            mode: "vault".to_string(),
            mountpoint: None,
            availability: DriveAvailability::Available,
            service_state: ServiceState::Running {
                detail: "the service manager reports the owner running".to_string(),
            },
            enablement: EnablementState::Enabled {
                detail: "login start recorded".to_string(),
            },
            finder_domain: super::super::finder_domain::FinderDomainState::Ready {
                detail: "the domain serves".to_string(),
                url: Some("/CloudStorage/Wyrd-alpha".to_string()),
                name: "alpha".to_string(),
            },
            session: Some(super::super::SessionState::Unlocked {
                detail: "the owner answered this session — the drive is open".to_string(),
            }),
        };
        assert_eq!(
            serde_json::to_value(&drive).unwrap(),
            serde_json::json!({
                "name": "alpha",
                "drive_dir": "/drives/alpha",
                "relays": ["wss://relay.example"],
                "service": "drive-alpha",
                "mode": "vault",
                "mountpoint": null,
                "availability": {"state": "available"},
                "service_state": {"state": "running", "detail": "the service manager reports the owner running"},
                "enablement": {"enablement": "enabled", "detail": "login start recorded"},
                "finder_domain": {"state": "ready", "detail": "the domain serves", "url": "/CloudStorage/Wyrd-alpha", "name": "alpha"},
                "session": {"state": "unlocked", "detail": "the owner answered this session — the drive is open"},
            })
        );

        let ready = RegistryState {
            status: RegistryStatus::Ready,
            drives: vec![drive],
            skipped: vec![
                "entry \"bad\": key \"bad\" does not match entry name \"other\"".to_string(),
            ],
        };
        assert_eq!(
            serde_json::to_value(&ready).unwrap(),
            serde_json::json!({
                "status": "ready",
                "drives": [{
                    "name": "alpha",
                    "drive_dir": "/drives/alpha",
                    "relays": ["wss://relay.example"],
                    "service": "drive-alpha",
                    "mode": "vault",
                    "mountpoint": null,
                    "availability": {"state": "available"},
                    "service_state": {"state": "running", "detail": "the service manager reports the owner running"},
                    "enablement": {"enablement": "enabled", "detail": "login start recorded"},
                    "finder_domain": {"state": "ready", "detail": "the domain serves", "url": "/CloudStorage/Wyrd-alpha", "name": "alpha"},
                "session": {"state": "unlocked", "detail": "the owner answered this session — the drive is open"},
                }],
                "skipped": ["entry \"bad\": key \"bad\" does not match entry name \"other\""],
            })
        );
        assert_eq!(
            serde_json::to_value(RegistryState {
                status: RegistryStatus::Nofile,
                drives: Vec::new(),
                skipped: Vec::new(),
            })
            .unwrap(),
            serde_json::json!({"status": "nofile", "drives": [], "skipped": []})
        );
        assert_eq!(
            serde_json::to_value(RegistryStatus::Unreadable {
                reason: "registry /x/drives.json is version 2, this shell reads 1".to_string()
            })
            .unwrap(),
            serde_json::json!({"status": "unreadable", "reason": "registry /x/drives.json is version 2, this shell reads 1"})
        );

        // First-run discovery mirrors: provenance is a closed pair,
        // optional facts are null (never dropped), and an unreadable
        // input carries its reason instead of an empty drive list.
        use super::super::external_drives::{ExternalDriveSource, ExternalDriveView};
        assert_eq!(
            serde_json::to_value(ExternalDrivesState {
                status: ExternalDriveStatus::Ready,
                drives: vec![ExternalDriveView {
                    name: "outside".to_string(),
                    source: ExternalDriveSource::Alias,
                    drive_dir: None,
                    drive_id: Some("ab".repeat(32)),
                    reachable: true,
                }],
            })
            .unwrap(),
            serde_json::json!({
                "status": "ready",
                "drives": [{
                    "name": "outside",
                    "source": "alias",
                    "drive_dir": null,
                    "drive_id": "ab".repeat(32),
                    "reachable": true,
                }],
            })
        );
        assert_eq!(
            serde_json::to_value(ExternalDrivesState {
                status: ExternalDriveStatus::Unreadable {
                    reason: "drive registry: parse /x/drives.json".to_string(),
                },
                drives: Vec::new(),
            })
            .unwrap(),
            serde_json::json!({
                "status": "unreadable",
                "reason": "drive registry: parse /x/drives.json",
                "drives": [],
            })
        );

        assert_eq!(
            serde_json::to_value(DriveSettings::Configured(DriveSettingsView {
                retained_bytes_quota: Some(0),
                max_admit_per_pass: Some(50),
                fetch_pass_budget_secs: None,
                max_mutation_wait_secs: None,
                open_timeout_secs: Some(45),
            }))
            .unwrap(),
            serde_json::json!({"state": "configured", "retained_bytes_quota": 0, "max_admit_per_pass": 50, "fetch_pass_budget_secs": null, "max_mutation_wait_secs": null, "open_timeout_secs": 45})
        );
        assert_eq!(
            serde_json::to_value(DriveSettings::Nosection {
                path: "/x/settings.json".to_string(),
            })
            .unwrap(),
            serde_json::json!({"state": "nosection", "path": "/x/settings.json"})
        );
        assert_eq!(
            serde_json::to_value(DriveSettings::Nofile {
                path: "/x/settings.json".to_string(),
            })
            .unwrap(),
            serde_json::json!({"state": "nofile", "path": "/x/settings.json"})
        );
        assert_eq!(
            serde_json::to_value(DriveSettings::Unreadable {
                reason: "settings /x/settings.json is version 2, this shell reads 1".to_string()
            })
            .unwrap(),
            serde_json::json!({"state": "unreadable", "reason": "settings /x/settings.json is version 2, this shell reads 1"})
        );
    }

    /// The session gate serializes verbatim: locked and unlocked
    /// stay tagged and distinct, and a managed drive (definition
    /// installed) carries an explicit `null` — never an absent
    /// key the frontend could misread. The JSON below is copied
    /// into `results.test.ts` verbatim.
    #[test]
    fn session_state_serializes_verbatim() {
        use super::super::SessionState;
        assert_eq!(
            serde_json::to_value(SessionState::Unlocked {
                detail: "the owner answered this session — the drive is open".to_string(),
            })
            .unwrap(),
            serde_json::json!({"state": "unlocked", "detail": "the owner answered this session — the drive is open"})
        );
        assert_eq!(
            serde_json::to_value(SessionState::Locked {
                detail: "no owner serves and no service definition exists: unlock the drive for this session with its passphrase, or reinstall the managed definition".to_string(),
            })
            .unwrap(),
            serde_json::json!({"state": "locked", "detail": "no owner serves and no service definition exists: unlock the drive for this session with its passphrase, or reinstall the managed definition"})
        );
        let managed: Option<SessionState> = None;
        assert_eq!(
            serde_json::to_value(&managed).unwrap(),
            serde_json::Value::Null
        );
    }

    /// Unlock args never leak the passphrase through `Debug`: the
    /// redacted marker shows, the bytes do not.
    #[test]
    fn unlock_args_debug_redacts_the_passphrase() {
        let args = DriveUnlockArgs {
            drive_dir: "/drives/alpha".to_string(),
            identity_file: Some("/keys/identity".to_string()),
            credential_backend: None,
            credential_account: None,
            passphrase: "hunter2-hunter2".to_string(),
        };
        let rendered = format!("{args:?}");
        assert!(rendered.contains("REDACTED"), "rendered: {rendered}");
        assert!(!rendered.contains("hunter2"), "rendered: {rendered}");
        assert!(
            rendered.contains("/drives/alpha") && rendered.contains("/keys/identity"),
            "identities stay visible: {rendered}"
        );
    }

    /// IPC credential mapping: absent backend is the file backend
    /// (paths pass through for the argv builders to consume);
    /// `os-store` needs the account, with seeds only where the
    /// operation takes them; anything else refuses with its name —
    /// all before any process spawns.
    #[test]
    fn credential_source_mapping_pins_both_backends() {
        use super::super::provision::{CredentialSource, SeedFiles};
        let file = |backend: Option<String>| {
            credential_source(
                backend,
                None,
                Some("/keys/identity".to_string()),
                Some("/keys/passphrase".to_string()),
                true,
            )
        };
        assert_eq!(
            file(None).unwrap(),
            CredentialSource::File {
                identity_file: Some(PathBuf::from("/keys/identity")),
                passphrase_file: Some(PathBuf::from("/keys/passphrase")),
            }
        );
        assert_eq!(
            file(Some("file".to_string())).unwrap(),
            file(None).unwrap(),
            "an explicit file backend matches the absent default"
        );
        // A store create seeds from the input files; a converged
        // re-run names only the item.
        let seeded = credential_source(
            Some("os-store".to_string()),
            Some("wyrd-drive-alpha".to_string()),
            Some("/keys/identity".to_string()),
            Some("/keys/passphrase".to_string()),
            true,
        )
        .unwrap();
        assert_eq!(
            seeded,
            CredentialSource::OsStore {
                account: "wyrd-drive-alpha".to_string(),
                seed: Some(SeedFiles {
                    identity_file: PathBuf::from("/keys/identity"),
                    passphrase_file: PathBuf::from("/keys/passphrase"),
                }),
            }
        );
        let converged = credential_source(
            Some("os-store".to_string()),
            Some("wyrd-drive-alpha".to_string()),
            None,
            None,
            true,
        )
        .unwrap();
        assert_eq!(
            converged,
            CredentialSource::OsStore {
                account: "wyrd-drive-alpha".to_string(),
                seed: None,
            }
        );
        // Partial seeds refuse (one path without the other is
        // never a drive credential), and seeds refuse where the
        // operation never takes them.
        let partial = credential_source(
            Some("os-store".to_string()),
            Some("wyrd-drive-alpha".to_string()),
            Some("/keys/identity".to_string()),
            None,
            true,
        )
        .unwrap_err();
        assert!(partial.contains("partial seed"), "{partial}");
        let misplaced = credential_source(
            Some("os-store".to_string()),
            Some("wyrd-drive-alpha".to_string()),
            Some("/keys/identity".to_string()),
            Some("/keys/passphrase".to_string()),
            false,
        )
        .unwrap_err();
        assert!(misplaced.contains("bootstrap input only"), "{misplaced}");
        // A store backend without an account, an account without
        // the store backend, and an unknown backend all refuse
        // with their names.
        let no_account =
            credential_source(Some("os-store".to_string()), None, None, None, true).unwrap_err();
        assert!(no_account.contains("no credential account"), "{no_account}");
        let stray_account = credential_source(
            None,
            Some("wyrd-drive-alpha".to_string()),
            Some("/keys/identity".to_string()),
            Some("/keys/passphrase".to_string()),
            true,
        )
        .unwrap_err();
        assert!(
            stray_account.contains("one backend per drive"),
            "{stray_account}"
        );
        let unknown = credential_source(
            Some("vault".to_string()),
            None,
            Some("/keys/identity".to_string()),
            Some("/keys/passphrase".to_string()),
            true,
        )
        .unwrap_err();
        assert!(unknown.contains("unknown credential backend"), "{unknown}");
    }

    /// IPC wire agreement: the credential fields deserialize from
    /// the frontend's camelCase keys, and absent keys default to
    /// `None` — an older frontend sending paths only keeps working.
    /// This pins the Rust half of the boundary the `mockIPC` store
    /// test pins from the TS half (`operations.test.ts`).
    #[test]
    fn credential_ipc_fields_deserialize_from_camel_case() {
        let create: ProvisionCreateArgs = serde_json::from_value(serde_json::json!({
            "name": "alpha",
            "driveDir": "/drives/alpha",
            "relays": [],
            "identityFile": "/keys/identity",
            "passphraseFile": "/keys/passphrase",
            "credentialBackend": "os-store",
            "credentialAccount": "wyrd-drive-alpha",
            "mode": "vault",
            "noService": false,
        }))
        .expect("store-backed create deserializes");
        assert_eq!(
            create.credential_backend.as_deref(),
            Some("os-store"),
            "backend rides credentialBackend"
        );
        assert_eq!(
            create.credential_account.as_deref(),
            Some("wyrd-drive-alpha"),
            "account rides credentialAccount"
        );
        // Absent keys are the file-backend default, never an error.
        let leave: ProvisionLeaveArgs = serde_json::from_value(serde_json::json!({
            "driveDir": "/drives/alpha",
            "identityFile": "/keys/identity",
            "passphraseFile": "/keys/passphrase",
            "acknowledged": true,
        }))
        .expect("a paths-only leave deserializes");
        assert_eq!(leave.credential_backend, None);
        assert_eq!(leave.credential_account, None);
        assert_eq!(leave.identity_file.as_deref(), Some("/keys/identity"));
        let unlock: DriveUnlockArgs = serde_json::from_value(serde_json::json!({
            "driveDir": "/drives/alpha",
            "credentialBackend": "os-store",
            "credentialAccount": "wyrd-drive-alpha",
            "passphrase": "hunter2-hunter2",
        }))
        .expect("a store unlock deserializes with no identity file");
        assert_eq!(unlock.identity_file, None);
        assert_eq!(
            unlock.credential_account.as_deref(),
            Some("wyrd-drive-alpha")
        );
    }

    /// The settings-write report serializes verbatim for the shell:
    /// the tagged result plus the observed read state, so the
    /// frontend mirrors this shape without invention.
    #[test]
    fn settings_write_report_serializes_verbatim() {
        use super::super::{DriveSettings, DriveSettingsView, SettingsApplyResult};
        use super::SettingsWriteReport;

        let applied = SettingsWriteReport {
            result: SettingsApplyResult::Applied {
                detail: "settings applied".to_string(),
            },
            observed: DriveSettings::Configured(DriveSettingsView {
                retained_bytes_quota: None,
                max_admit_per_pass: Some(64),
                fetch_pass_budget_secs: None,
                max_mutation_wait_secs: None,
                open_timeout_secs: Some(30),
            }),
        };
        assert_eq!(
            serde_json::to_value(&applied).unwrap(),
            serde_json::json!({
                "result": {"result": "applied", "detail": "settings applied"},
                "observed": {"state": "configured", "retained_bytes_quota": null, "max_admit_per_pass": 64, "fetch_pass_budget_secs": null, "max_mutation_wait_secs": null, "open_timeout_secs": 30},
            })
        );
        for (result, name) in [
            (
                SettingsApplyResult::Refused {
                    reason: "unknown settings key".to_string(),
                },
                "refused",
            ),
            (
                SettingsApplyResult::Conflict {
                    reason: "changed under".to_string(),
                },
                "conflict",
            ),
            (
                SettingsApplyResult::Unverified {
                    reason: "verification read failed".to_string(),
                },
                "unverified",
            ),
            (
                SettingsApplyResult::Failed {
                    reason: "no cli".to_string(),
                },
                "failed",
            ),
        ] {
            let report = SettingsWriteReport {
                result,
                observed: DriveSettings::Nosection {
                    path: "/x/settings.json".to_string(),
                },
            };
            assert_eq!(
                serde_json::to_value(&report).unwrap()["result"]["result"],
                serde_json::json!(name),
                "the result tag names the outcome"
            );
        }
    }

    /// A dead blocking worker is unconfirmed by definition: the
    /// exchange was dispatched, no terminal answer was observed, so
    /// success and refusal are both dishonest. The `JoinError` here
    /// is real — a blocking task that actually panicked — not a
    /// fabricated error value.
    #[test]
    fn dead_worker_is_unconfirmed() {
        let join = tauri::async_runtime::block_on(async {
            tauri::async_runtime::spawn_blocking(|| panic!("worker died"))
                .await
                .unwrap_err()
        });
        match worker_failed("lookup", join) {
            BackendError::Unconfirmed { op, detail } => {
                assert_eq!(op, "lookup");
                assert!(detail.contains("ipc worker failed"), "detail: {detail}");
            }
            other => panic!("a dead worker is unconfirmed: {other:?}"),
        }
    }

    /// The provisioning report serializes verbatim: the frontend
    /// mirror in `apps/desktop/src/lib/ipc/results.ts` must read
    /// exactly this. Internally tagged result kinds stay lowercase
    /// (matching the `BackendError` kind vocabulary); the observed
    /// registry nests under `observed` and the membership tip under
    /// `membership`. The JSON below is copied into `results.test.ts`
    /// verbatim.
    #[test]
    fn provision_report_serializes_verbatim() {
        use super::super::provision::ProvisionResult;
        use super::super::{RegistryState, RegistryStatus};
        let report = super::ProvisionReport {
            result: ProvisionResult::Completed {
                detail: "drive alpha verified available (socket /drives/alpha/owner.sock)"
                    .to_string(),
            },
            observed: RegistryState {
                status: RegistryStatus::Nofile,
                drives: Vec::new(),
                skipped: Vec::new(),
            },
            membership: Some(super::MembershipObservation {
                epoch: Some(2),
                known_members: 1,
            }),
        };
        assert_eq!(
            serde_json::to_value(&report).unwrap(),
            serde_json::json!({
                "result": {"result": "completed", "detail": "drive alpha verified available (socket /drives/alpha/owner.sock)"},
                "observed": {"status": "nofile", "drives": [], "skipped": []},
                "membership": {"epoch": 2, "known_members": 1},
            })
        );
        let busy = super::ProvisionReport {
            result: ProvisionResult::Busy {
                drive_dir: "/drives/alpha".to_string(),
            },
            observed: RegistryState {
                status: RegistryStatus::Nofile,
                drives: Vec::new(),
                skipped: Vec::new(),
            },
            membership: None,
        };
        assert_eq!(
            serde_json::to_value(&busy).unwrap(),
            serde_json::json!({
                "result": {"result": "busy", "drive_dir": "/drives/alpha"},
                "observed": {"status": "nofile", "drives": [], "skipped": []},
                "membership": null,
            })
        );
        // The restart-failure state serializes with both halves:
        // what the operation did and why the drive is down. Copied
        // into `results.test.ts` verbatim.
        let restarted = super::ProvisionReport {
            result: ProvisionResult::RestartFailed {
                operation: "committed".to_string(),
                detail: "connection refused; unlock the drive again to resume serving".to_string(),
            },
            observed: RegistryState {
                status: RegistryStatus::Nofile,
                drives: Vec::new(),
                skipped: Vec::new(),
            },
            membership: None,
        };
        assert_eq!(
            serde_json::to_value(&restarted).unwrap(),
            serde_json::json!({
                "result": {"result": "restartfailed", "operation": "committed", "detail": "connection refused; unlock the drive again to resume serving"},
                "observed": {"status": "nofile", "drives": [], "skipped": []},
                "membership": null,
            })
        );
        // Args arrive camelCase on the wire (Tauri maps them) and the
        // struct renames accordingly: a frontend-shaped payload must
        // deserialize.
        let args: super::ProvisionCreateArgs = serde_json::from_value(serde_json::json!({
            "name": "alpha",
            "driveDir": "/drives/alpha",
            "relays": ["wss://relay.example"],
            "identityFile": "/keys/identity",
            "passphraseFile": "/keys/passphrase",
            "mode": "vault",
            "noService": true,
        }))
        .expect("camelCase args deserialize");
        assert_eq!(args.drive_dir, "/drives/alpha");
        assert!(args.no_service);
        // Onboarding args arrive the same way: credential paths
        // camelCase, the commit passphrase as a plain field (it
        // rides the stdin pipe from here, never argv).
        let commit: super::OnboardingCommitArgs = serde_json::from_value(serde_json::json!({
            "identityFile": "/keys/identity",
            "passphraseFile": "/keys/passphrase",
            "passphrase": "abcd6e-789abc-d6e789-abcd6e",
        }))
        .expect("camelCase commit args deserialize");
        assert_eq!(commit.identity_file, "/keys/identity");
        assert_eq!(commit.passphrase, "abcd6e-789abc-d6e789-abcd6e");
        let adopt: super::OnboardingAdoptArgs = serde_json::from_value(serde_json::json!({
            "identityFile": "/keys/identity",
            "passphraseFile": "/keys/passphrase",
        }))
        .expect("camelCase adopt args deserialize");
        assert_eq!(adopt.passphrase_file, "/keys/passphrase");
    }
}
