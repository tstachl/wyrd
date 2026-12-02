//! The `drive` command: local drive lifecycle beyond membership —
//! deleting this drive's local copy after authoring your own removal,
//! reconfiguring a registered drive's supervision in place, and
//! starting an installed service without rewriting anything.
//!
//! Delete composes two operations: the owner authors `Remove(self)`
//! through the engine (which enforces owner-only, the terminal
//! acknowledgement, and the frozen-drive refusal), then the runner
//! removes the local directory and every local artifact that named
//! it — the registry entry, the service definition, the store-backed
//! credential item, and the group socket, alias, and label. The
//! directory and those artifacts are removed only after the
//! transition commits, so every refusal — non-owner, unacknowledged
//! terminal, frozen, held store — leaves them untouched. With the
//! terminal acknowledgement, this drive's managed service is stopped
//! before the commit and resumed on a refusal, so the person need not
//! stop it by hand. An unmanaged live owner still holds the store and
//! refuses with exit 78. Each cleanup step is independent: failures
//! are warned about on stderr, never reported as a failed directory
//! removal.
//!
//! Service-start resolves the registry entry by drive directory
//! (exact match; zero or duplicate matches refuse without writing),
//! refuses where no definition file exists (reinstall is the recovery
//! there), then enables and starts the existing definition and
//! verifies the socket. No keystore opens: starting proves nothing
//! about membership and needs no credentials. Against a live drive
//! it restarts the owner by design, turning in-flight work
//! `Unconfirmed` — offer it only for stopped and wedged drives.
//!
//! One operator at a time: concurrent direct CLI invocations can
//! interleave past the store open (the desktop flight serializes
//! only its own calls), so serialize service-starts and
//! reconfigurations against any other lifecycle operation on the
//! drive — a start writes nothing, but its restart still races
//! another writer's stop the way any two managers would, and the
//! last writer wins the entry whole, never a torn mix.
//!
//! Reconfigure resolves the registry entry by drive directory (exact
//! match; zero or duplicate matches refuse without writing), proves
//! the keystore still opens (retrying once past a live managed
//! lock, while any other open failure refuses with everything
//! untouched), stops and clears the old service definition, installs
//! the new definition when managed from the updated entry, rewrites
//! the entry carrying skipped entries forward, and verifies the
//! socket.
//! One operator at a time: concurrent direct CLI invocations can
//! interleave past the store open (the desktop flight serializes
//! only its own calls), so serialize reconfigurations against any
//! other lifecycle operation on the drive — the last writer wins the
//! entry while each rewrite stays atomic.

use std::path::{Path, PathBuf};
use std::time::Duration;

use wyrd_core::lifecycle_surface::{render_deletion_confirmation, render_leave_refusal};
use wyrd_credential_store::OsStoreBackend;
use wyrd_daemon::bootstrap::{
    default_registry_path, disable_service, forget_registry_entry, read_registry, reconfigure,
    service_definition_path_for_service, set_service_enabled, start_managed_service,
    start_service_only, stop_service_only, ReconfigureConfig, RegistryEntry, StartServiceConfig,
};
use wyrd_daemon::owner::{
    group_label_path, group_socket_path, group_symlink_path, production_group_container,
};
use wyrd_format::{Change, DeviceId, DriveId, MembershipTransition};
use wyrd_sync::keys::{CredentialError, CredentialLoader, CredentialRef, DeviceIdentitySecret};
use wyrd_sync::runtime::Engine;

use crate::args::{Credentials, DriveAction};
use crate::commands::bootstrap::{absolutize, canonicalize, warn_skipped};
use crate::commands::member::{carry_pending, require_last_owner_confirmation};
use crate::drive_config::LoadedConfig;
use crate::CliError;

/// What the post-commit local cleanup managed to remove. Each step
/// is independent: a failure is warned about on stderr and recorded
/// here, it never turns the already-committed directory removal
/// into a claimed failure. Tests assert these facts without needing
/// a drive directory that no longer exists.
#[derive(Debug, Default)]
pub(crate) struct CleanupReport {
    /// The exact-match registry entry was forgotten.
    pub(crate) registry_removed: bool,
    /// The per-drive service was disabled and its definition cleared.
    pub(crate) service_cleared: bool,
    /// The store-backed credential item was deleted (or was absent).
    pub(crate) credential_removed: bool,
    /// How many of the three group-container artifacts were removed.
    pub(crate) group_artifacts_removed: usize,
    /// Loud, non-fatal failures from individual cleanup steps.
    pub(crate) warnings: Vec<String>,
}

impl CleanupReport {
    fn warn(&mut self, step: &str, error: impl std::fmt::Display) {
        let message = format!("{step}: {error}");
        eprintln!("warning: {message}");
        self.warnings.push(message);
    }
}

/// What `drive delete` did: the authored self-removal plus the
/// carried count, the terminal flag, and the local cleanup outcome,
/// returned so tests assert the transition shape without reopening
/// a directory that is gone.
pub(crate) struct DeleteReport {
    pub(crate) device: DeviceId,
    pub(crate) transition: MembershipTransition,
    pub(crate) carried: usize,
    pub(crate) terminal: bool,
    pub(crate) cleanup: CleanupReport,
}

/// Temporary service control around a delete. A live managed owner
/// holds the store lock, so its service must be stopped before the
/// keystore opens; a refusal must leave it running again. Production
/// delegates to the daemon's service manager. Tests inject a recorder
/// so no real launchd or systemd unit is touched.
pub(crate) trait DeleteServiceControl {
    /// Stop this drive's managed service without persisting a
    /// login-start change. Returns whether a running unit was stopped.
    fn stop(&self, entry: &RegistryEntry, definition: &Path) -> Result<bool, String>;
    /// Resume a service that `stop` stopped, leaving the login-start
    /// preference as found.
    fn resume(&self, entry: &RegistryEntry, definition: &Path) -> Result<(), String>;
}

/// The production service control: a plain stop and a plain start,
/// neither of which persists a login-start preference.
pub(crate) struct ManagedServiceControl;

/// How long a stopped managed owner may take to release the
/// store before the CLI opens it anyway and reports what it finds.
/// Teardown runs past the manager's stop: the socket, mailbox and
/// lock release over roughly a second, while the open would
/// otherwise race it and lose with a stale 78.
const STORE_RELEASE_TIMEOUT: Duration = Duration::from_secs(30);

/// Poll interval for the store-release wait: one lock probe per
/// beat, no keystore derivation, no state reads.
const STORE_RELEASE_POLL: Duration = Duration::from_millis(100);

/// Wait until no live process holds the drive's store lock, or the
/// bound expires. A stopped manager's teardown releases the lock
/// asynchronously after the stop returns; opening without waiting
/// races it and reports a contention that is already gone. Any
/// probe failure proceeds: the open itself is the authority, and
/// an out-of-band holder still refuses honestly.
pub(crate) fn wait_for_store_release(drive_dir: &Path) {
    use wyrd_sync::durable::{probe_lock, LockProbe};
    let deadline = std::time::Instant::now() + STORE_RELEASE_TIMEOUT;
    loop {
        match probe_lock(drive_dir) {
            Ok(LockProbe::Free) | Err(_) => return,
            Ok(LockProbe::Held) => {}
        }
        if std::time::Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(STORE_RELEASE_POLL);
    }
}

impl DeleteServiceControl for ManagedServiceControl {
    fn stop(&self, entry: &RegistryEntry, definition: &Path) -> Result<bool, String> {
        stop_service_only(entry, definition).map_err(|error| error.to_string())
    }

    fn resume(&self, entry: &RegistryEntry, definition: &Path) -> Result<(), String> {
        start_service_only(entry, definition).map_err(|error| error.to_string())
    }
}

/// Resolve the managed-service stop target for an offline writer:
/// the single registry entry naming this drive directory whose
/// service definition still exists. Zero matches (unregistered or
/// session-posture drive), duplicates (hand-resolve), an unreadable
/// registry, or a missing definition all read `None` — the caller
/// runs the operation directly and a live owner still refuses with
/// the held-drive exit.
pub(crate) fn resolve_managed_stop_target(
    drive_dir: &Path,
    registry_path: Option<PathBuf>,
    definition_override: Option<PathBuf>,
) -> Option<(RegistryEntry, PathBuf)> {
    let registry = read_registry(&registry_path.unwrap_or_else(default_registry_path)).ok()?;
    let mut matches: Vec<RegistryEntry> = registry
        .drives
        .values()
        .filter(|entry| entry.drive_dir == drive_dir)
        .cloned()
        .collect();
    matches.sort_by(|left, right| left.name.cmp(&right.name));
    if matches.len() != 1 {
        return None;
    }
    let entry = matches.pop().expect("one match");
    let definition =
        definition_override.unwrap_or_else(|| service_definition_path_for_service(&entry.service));
    if !definition.exists() {
        return None;
    }
    Some((entry, definition))
}

/// Run an offline store mutation with the managed owner stopped:
/// stop the service the resolver names, wait for the dying owner
/// to release the store, run `op`, then resume — on every path,
/// including a refused or failed operation. The wait matters: the
/// manager's stop returns while teardown still releases the lock,
/// and an immediate open would race the dying owner and report a
/// contention that is already gone. A failed stop warns and runs
/// the operation anyway, so a live owner the stop did not release
/// still refuses with the held-drive exit. A failed resume after a
/// commit never reports success: it returns the restart failure
/// with the restart pointer. A failed operation that also failed
/// to resume keeps the operation's own error (and its exit code —
/// 78 stays 78 for the supervisor mapping) with the resume
/// failure warned on stderr, mirroring the delete path.
pub(crate) fn with_managed_owner_stopped<T>(
    drive_dir: &Path,
    registry_path: Option<PathBuf>,
    definition_override: Option<PathBuf>,
    control: Option<&dyn DeleteServiceControl>,
    op: impl FnOnce() -> Result<T, CliError>,
) -> Result<T, CliError> {
    let target = control
        .and_then(|_| resolve_managed_stop_target(drive_dir, registry_path, definition_override));
    let (target, control) = match (target, control) {
        (Some(target), Some(control)) => (Some(target), Some(control)),
        _ => (None, None),
    };
    let (entry, definition, stopped) = match (target, control) {
        (Some((entry, definition)), Some(control)) => match control.stop(&entry, &definition) {
            Ok(stopped) => {
                // A stopped manager's teardown releases the lock
                // asynchronously: wait for the release before the
                // open, or the open races the dying owner and
                // reports a contention that is already gone.
                if stopped {
                    wait_for_store_release(drive_dir);
                }
                (Some(entry), Some(definition), stopped)
            }
            Err(error) => {
                eprintln!("warning: service stop: {error}");
                (None, None, false)
            }
        },
        _ => (None, None, false),
    };
    let outcome = op();
    if !stopped {
        return outcome;
    }
    let (entry, definition) = (
        entry.expect("stopped with a target"),
        definition.expect("stopped with a definition"),
    );
    let control = control.expect("stopped with a control");
    if let Err(error) = control.resume(&entry, &definition) {
        let pointer = format!(
            "restart it with `wyrd drive \"{}\" service-start`",
            drive_dir.display()
        );
        match outcome {
            Ok(_) => {
                return Err(CliError::Usage(format!(
                    "operation committed but the managed service could not be restarted: {error}; {pointer}"
                )));
            }
            Err(op_error) => {
                eprintln!("warning: service resume after a failed operation: {error}; {pointer}");
                return Err(op_error);
            }
        }
    }
    outcome
}

/// Inputs to the post-commit local cleanup. Production fills these
/// from the resolved registry flag and credential backend; tests
/// pass hermetic temp paths and a recording credential loader so no
/// real service manager or OS keychain is touched.
pub(crate) struct DeleteCleanup<'a> {
    /// Registry file to forget the exact-match entry from.
    pub(crate) registry_path: PathBuf,
    /// Store-backed credential to retire. `None` for a file-backed
    /// drive: the operator owns those files, not the drive.
    pub(crate) credential: Option<CredentialRef>,
    /// Backend used to delete the store item.
    pub(crate) credential_loader: &'a dyn CredentialLoader,
    /// Group container holding the File Provider artifacts. `None`
    /// resolves the production container.
    pub(crate) group_container: Option<PathBuf>,
    /// Service definition file override (hermetic tests only).
    pub(crate) service_definition: Option<PathBuf>,
    /// Temporary stop/resume of this drive's service around the store
    /// open. `None` in hermetic tests: no real manager is touched.
    pub(crate) service_control: Option<&'a dyn DeleteServiceControl>,
}

impl Default for DeleteCleanup<'static> {
    fn default() -> Self {
        Self {
            registry_path: default_registry_path(),
            credential: None,
            credential_loader: &OsStoreBackend,
            group_container: None,
            service_definition: None,
            service_control: None,
        }
    }
}

/// Run one `drive` action over the keystore.
pub(crate) fn drive(
    drive_dir: PathBuf,
    action: DriveAction,
    passphrase: &str,
    identity: DeviceIdentitySecret,
    credentials: &Credentials,
    config: Option<&LoadedConfig>,
) -> Result<(), CliError> {
    match action {
        DriveAction::Init | DriveAction::Bootstrap { .. } => {
            unreachable!("init/bootstrap resolve in the dispatcher before drive()")
        }
        DriveAction::Delete { yes, registry } => {
            // A store-backed credential belongs to this drive's
            // account and is retired after the commit. File-backed
            // paths are operator-owned and deliberately kept: see
            // the comment in `delete_drive`.
            let credential = match crate::credentials::effective_backend(credentials, config)? {
                crate::credentials::EffectiveBackend::OsStore { account } => {
                    Some(CredentialRef::OsStore { account })
                }
                crate::credentials::EffectiveBackend::File => None,
            };
            let cleanup = DeleteCleanup {
                registry_path: registry.unwrap_or_else(default_registry_path),
                credential,
                credential_loader: &OsStoreBackend,
                group_container: None,
                service_definition: None,
                service_control: Some(&ManagedServiceControl),
            };
            let report = delete_drive(drive_dir.clone(), passphrase, identity, yes, &cleanup)?;
            print!(
                "{}",
                render_deletion_confirmation(
                    &report.device,
                    report.transition.epoch,
                    report.carried,
                    &drive_dir,
                    report.terminal
                )
            );
            Ok(())
        }
        DriveAction::Reconfigure {
            mode,
            mountpoint,
            relay,
            registry,
            owner_bin,
            no_service,
        } => reconfigure_drive(
            drive_dir,
            mode,
            mountpoint,
            relay,
            registry,
            owner_bin,
            no_service,
            credentials,
            config,
            passphrase,
            identity,
        ),
        DriveAction::ServiceStart { .. } => {
            unreachable!("service-start resolves in the dispatcher before drive()")
        }
        DriveAction::ServiceEnable { .. } => {
            unreachable!("service-enable resolves in the dispatcher before drive()")
        }
        DriveAction::ServiceDisable { .. } => {
            unreachable!("service-disable resolves in the dispatcher before drive()")
        }
        DriveAction::Unlock { .. } => {
            unreachable!("unlock runs the owner in the dispatcher before drive()")
        }
        DriveAction::MigrateCredentials { .. } => {
            unreachable!("migrate-credentials resolves in the dispatcher before drive()")
        }
    }
}

/// Start this registered drive's installed service without rewriting
/// anything and without touching its login-start preference: start
/// the existing definition now, then verify the socket. A disabled
/// drive started manually stays disabled at the next login. No
/// keystore opens and no credentials load — the dispatcher calls
/// this before credential loading, so a stopped service starts even
/// where the operator's key files are momentarily unavailable.
/// Ready is reported only when the socket verifies this session.
pub(crate) fn service_start_drive(
    drive_dir: PathBuf,
    registry: Option<PathBuf>,
) -> Result<(), CliError> {
    let report = start_managed_service(StartServiceConfig {
        drive_dir: drive_dir.clone(),
        registry_path: registry.unwrap_or_else(default_registry_path),
        service_definition: None,
        verify_timeout: Duration::from_secs(30),
    });
    match report {
        wyrd_daemon::bootstrap::ProvisionState::VerifiedAvailable { entry, skipped } => {
            warn_skipped(&skipped);
            println!(
                "drive {} service started and verified available (socket {})",
                entry.name,
                entry.drive_dir.join("owner.sock").display()
            );
            Ok(())
        }
        wyrd_daemon::bootstrap::ProvisionState::RegisteredButUnavailable {
            entry,
            reason,
            skipped,
            ..
        } => {
            warn_skipped(&skipped);
            Err(CliError::Usage(format!(
                "drive {} service started but unavailable: {reason}",
                entry.name
            )))
        }
        // No store ever opens on this path, so the terminal
        // held-drive kind cannot occur here: every incomplete stage
        // is a usage error with its stage.
        wyrd_daemon::bootstrap::ProvisionState::ProvisioningIncomplete {
            stage, reason, ..
        } => Err(CliError::Usage(format!(
            "service start incomplete at {stage}: {reason}"
        ))),
    }
}

/// Resolve the registry entry and definition file a service-toggle
/// operates on: managed drives only. A missing definition refuses
/// with the reinstall pointer — session-posture (`--no-service`)
/// drives have no unit to enable, disable, or start, and a removed
/// definition is the reinstall recovery, never a toggle.
fn resolve_service_toggle_target(
    drive_dir: &Path,
    registry: Option<PathBuf>,
) -> Result<(RegistryEntry, PathBuf), CliError> {
    let registry = read_registry(&registry.unwrap_or_else(default_registry_path)).map_err(|error| {
        CliError::Usage(format!(
            "service toggle cannot read the registry: {error} (register with `wyrd bootstrap` first)"
        ))
    })?;
    let mut matches: Vec<RegistryEntry> = registry
        .drives
        .values()
        .filter(|entry| entry.drive_dir == drive_dir)
        .cloned()
        .collect();
    matches.sort_by(|left, right| left.name.cmp(&right.name));
    let entry = match matches.len() {
        0 => {
            return Err(CliError::Usage(format!(
                "no registry entry for {}: register with `wyrd bootstrap` first",
                drive_dir.display()
            )));
        }
        1 => matches.pop().expect("one match"),
        _ => {
            let names: Vec<&str> = matches.iter().map(|entry| entry.name.as_str()).collect();
            return Err(CliError::Usage(format!(
                "conflicting registry entries for {}: {} — resolve the duplicate by hand first",
                drive_dir.display(),
                names.join(", ")
            )));
        }
    };
    let definition = service_definition_path_for_service(&entry.service);
    if !definition.exists() {
        return Err(CliError::Usage(format!(
            "no service definition installed for {} ({} missing): reinstall with `wyrd drive {} reconfigure --mode <vault|mount>`, or start a session directly with `wyrd drive {} unlock`",
            entry.name,
            definition.display(),
            drive_dir.display(),
            drive_dir.display()
        )));
    }
    Ok((entry, definition))
}

/// Enable this registered drive's login start without starting it:
/// record the preference with the service manager, then verify the
/// record — the running state is unchanged either way. Managed
/// drives only (see [`resolve_service_toggle_target`]).
pub(crate) fn service_enable_drive(
    drive_dir: PathBuf,
    registry: Option<PathBuf>,
) -> Result<(), CliError> {
    let (entry, definition) = resolve_service_toggle_target(&drive_dir, registry)?;
    set_service_enabled(&entry, &definition, true).map_err(|error| {
        CliError::Usage(format!(
            "drive {} login start could not be enabled: {error}",
            entry.name
        ))
    })?;
    println!(
        "drive {} login start enabled (starts at next login; running state unchanged)",
        entry.name
    );
    Ok(())
}

/// Disable this registered drive's login start and stop it now,
/// keeping the definition file: record the preference with the
/// service manager, then verify the record and the stopped state.
/// Managed drives only (see [`resolve_service_toggle_target`]).
pub(crate) fn service_disable_drive(
    drive_dir: PathBuf,
    registry: Option<PathBuf>,
) -> Result<(), CliError> {
    let (entry, definition) = resolve_service_toggle_target(&drive_dir, registry)?;
    set_service_enabled(&entry, &definition, false).map_err(|error| {
        CliError::Usage(format!(
            "drive {} login start could not be disabled: {error}",
            entry.name
        ))
    })?;
    println!(
        "drive {} login start disabled (service stopped; stays stopped at login)",
        entry.name
    );
    Ok(())
}

/// Resolve the one registry entry naming this drive directory by
/// exact match. Zero matches is an unregistered drive (nothing was
/// ever provisioned here); duplicates are a conflict to resolve by
/// hand, never a guess about which service or item to retire. A
/// registry that cannot be read is warned about and skipped — a
/// rotten config must not block the membership transition.
fn resolve_delete_target(
    drive_dir: &Path,
    cleanup: &DeleteCleanup<'_>,
    report: &mut CleanupReport,
) -> Option<RegistryEntry> {
    let registry = match read_registry(&cleanup.registry_path) {
        Ok(registry) => registry,
        Err(error) => {
            report.warn(
                &format!("registry {}", cleanup.registry_path.display()),
                error,
            );
            return None;
        }
    };
    let mut matches: Vec<RegistryEntry> = registry
        .drives
        .values()
        .filter(|entry| entry.drive_dir == drive_dir)
        .cloned()
        .collect();
    matches.sort_by(|left, right| left.name.cmp(&right.name));
    match matches.len() {
        0 => None,
        1 => matches.pop(),
        _ => {
            let names: Vec<&str> = matches.iter().map(|entry| entry.name.as_str()).collect();
            report.warn(
                "registry entry",
                format!(
                    "conflicting entries {} — resolve the duplicate by hand before cleanup",
                    names.join(", ")
                ),
            );
            None
        }
    }
}

/// Remove every local artifact that named the deleted drive. Runs
/// only after the removal transition commits and the directory is
/// gone; each step is independent, and a failure is reported loudly
/// without undoing the directory removal or skipping the rest.
fn forget_local_artifacts(
    entry: Option<&RegistryEntry>,
    drive: &DriveId,
    cleanup: &DeleteCleanup<'_>,
    report: &mut CleanupReport,
) {
    if let Some(entry) = entry {
        match forget_registry_entry(&cleanup.registry_path, &entry.name) {
            Ok(()) => report.registry_removed = true,
            Err(error) => report.warn("registry entry", error),
        }
        // Idempotent after the delete's temporary stop: the unit is
        // already inactive, so this only persists the disable and
        // clears the definition file.
        match disable_service(entry, cleanup.service_definition.as_ref()) {
            Ok(()) => report.service_cleared = true,
            Err(error) => report.warn("service definition", error),
        }
    }
    if let Some(reference) = &cleanup.credential {
        // `Missing` is an already-retired item, not a failed cleanup.
        match cleanup.credential_loader.delete(reference) {
            Ok(()) | Err(CredentialError::Missing { .. }) => report.credential_removed = true,
            Err(error) => report.warn("OS credential item", error),
        }
    }
    // File-backed credentials are operator files: they may be shared
    // with other drives, rotated by hand, or simply not owned by
    // this drive, so deletion never touches them. Only the OS-store
    // item, scoped to this drive's account, is retired above.
    if let Some(container) = cleanup
        .group_container
        .clone()
        .or_else(production_group_container)
    {
        let paths = [
            group_socket_path(&container, drive),
            group_symlink_path(&container, drive),
            group_label_path(&container, drive),
        ];
        let mut removed = 0;
        for path in paths {
            match std::fs::remove_file(&path) {
                Ok(()) => removed += 1,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => report.warn(&format!("group artifact {}", path.display()), error),
            }
        }
        report.group_artifacts_removed = removed;
    }
}

/// Delete this drive locally: refuse a non-owner before anything is
/// authored or touched, require acknowledgement of the terminal
/// consequence, author `Remove(self)` through the owner, then remove
/// the local directory and every local artifact that named it. The
/// engine owns the frozen-drive refusal (nothing commits while
/// frozen, so the directory survives); every artifact is removed
/// only after the commit. With `--yes`, this drive's managed service
/// is stopped without persisting a login-start change before the
/// store opens, and resumed if the engine refuses — so a refusal
/// leaves no state change. An owner the app did not start still
/// holds the lock and refuses with exit 78. Each cleanup failure is
/// warned about on stderr and never reported as a failed directory
/// removal.
pub(crate) fn delete_drive(
    drive_dir: PathBuf,
    passphrase: &str,
    identity: DeviceIdentitySecret,
    yes: bool,
    cleanup: &DeleteCleanup<'_>,
) -> Result<DeleteReport, CliError> {
    let mut cleanup_report = CleanupReport::default();
    let target = resolve_delete_target(&drive_dir, cleanup, &mut cleanup_report);

    let service = target.as_ref().map(|entry| {
        (
            entry,
            cleanup
                .service_definition
                .clone()
                .unwrap_or_else(|| service_definition_path_for_service(&entry.service)),
        )
    });

    // Gate the stop on the terminal acknowledgement: without `--yes`
    // the engine refuses below and no service state changes. A failed
    // stop is warned about and ignored — an owner the app did not
    // start still holds the lock and must still refuse with 78.
    let stopped = match (yes, service.as_ref(), cleanup.service_control) {
        (true, Some((entry, definition)), Some(control)) => match control.stop(entry, definition) {
            Ok(stopped) => stopped,
            Err(error) => {
                cleanup_report.warn("service stop", error);
                false
            }
        },
        _ => false,
    };

    // Set once the self-removal commits: after that point an error is
    // a partial success, not a refusal, and there is nothing to put
    // back — resuming a service against a terminal drive would be
    // wrong.
    let mut committed = false;
    let outcome = (|| -> Result<DeleteReport, CliError> {
        // A live owner the stop did not release still refuses without
        // touching anything; every other refusal here does the same.
        let mut engine = Engine::open_keystore(drive_dir.clone(), passphrase, identity)?;
        let this = engine.device();
        // Group artifacts are named by drive id, not by registry name:
        // capture it while the engine still holds the store.
        let drive = engine.drive();
        // OD-12-C, option A: a non-owner authors nothing and loses
        // nothing — the refusal names the owner-run command, like the
        // `member leave` refusal, and the directory is never touched.
        let owners = engine
            .membership_log()
            .known_state()
            .and_then(|tip| engine.membership_log().owners_of(&tip.transition_id))
            .unwrap_or_default();
        if !owners.contains(&this) {
            return Err(CliError::Usage(render_leave_refusal(&this)));
        }
        // Terminal acknowledgement first: without `--yes` the refusal
        // carries the terminal consequence and authors nothing.
        require_last_owner_confirmation(&engine, &this, yes)?;
        // Stage the carry, then commit the self-removal. From here the
        // membership half is durable: every error below leaves a
        // committed terminal transition behind, so the forget half must
        // not depend on the drain. The carry is a no-op for a removed
        // author (it holds no new-epoch material and drains nothing), so
        // a drain failure is reported loudly and forgotten anyway —
        // stranding a terminal drive with its directory present and no
        // retry would be worse than a warning on stderr.
        engine.stage_carry_heads()?;
        let transition = engine.remove_device(this)?;
        committed = true;
        let carried = match carry_pending(&mut engine, &drive_dir) {
            Ok(carried) => carried,
            Err(error) => {
                eprintln!("warning: carry drain failed after the removal committed: {error}");
                0
            }
        };
        // The deletion transition names exactly one change: this device's
        // own removal. The engine constructs it literally, and the named
        // contract test pins the shape; anything else would mean the
        // surface authored work the person never asked for.
        debug_assert!(
            transition.changes() == [Change::Remove(this)],
            "deletion authors only its own removal"
        );
        let terminal = engine
            .membership_log()
            .owners_of(&transition.transition_id())
            .map(|owners| owners.is_empty())
            .unwrap_or(false);
        let mut report = DeleteReport {
            device: this,
            transition,
            carried,
            terminal,
            cleanup: CleanupReport::default(),
        };
        // Release the store before removing its directory: the lock dies
        // with the engine, and the removal is a plain filesystem walk
        // afterwards.
        drop(engine);
        if let Err(source) = std::fs::remove_dir_all(&drive_dir) {
            // The removal already committed: the membership half stands
            // and the directory half is the operator's manual step now.
            // Report loudly rather than printing a confirmation that
            // would be a lie.
            return Err(CliError::Io {
                path: drive_dir.clone(),
                source,
            });
        }
        forget_local_artifacts(target.as_ref(), &drive, cleanup, &mut cleanup_report);
        report.cleanup = cleanup_report;
        Ok(report)
    })();

    // A refusal authors nothing and removes nothing, so put back only
    // what this call stopped. Once committed, the definition is
    // cleared by cleanup (or the operator finishes by hand on a
    // partial failure) and there is nothing to resume.
    if outcome.is_err() && stopped && !committed {
        if let (Some((entry, definition)), Some(control)) =
            (service.as_ref(), cleanup.service_control)
        {
            if let Err(error) = control.resume(entry, definition) {
                eprintln!("warning: service resume after a refused removal: {error}");
            }
        }
    }

    outcome
}

/// Reconfigure one registered drive in place: resolve the
/// credential paths the service definition names, then run the
/// daemon's stop-clear-reconfigure-restart-verify handoff and
/// report exactly which stage a partial run reached. Ready is
/// reported only when the socket verifies this session — a
/// rewritten entry alone never reports ready.
#[allow(clippy::too_many_arguments)]
fn reconfigure_drive(
    drive_dir: PathBuf,
    mode: String,
    mountpoint: Option<PathBuf>,
    relay: Vec<String>,
    registry: Option<PathBuf>,
    owner_bin: Option<PathBuf>,
    no_service: bool,
    credentials: &Credentials,
    config: Option<&LoadedConfig>,
    passphrase: &str,
    identity: DeviceIdentitySecret,
) -> Result<(), CliError> {
    // Credential reference for the definition: file paths where
    // the backend is the file backend (the identity file always,
    // the passphrase file only when a definition will actually
    // render one — session posture with `--no-service` skips the
    // file entirely), the store account where the backend is the
    // OS credential store.
    let credential =
        crate::credentials::resolve_service_credential(credentials, config, !no_service)?;
    let credential = match credential {
        wyrd_daemon::bootstrap::ServiceCredential::File {
            identity_file,
            passphrase_file,
        } => {
            let identity_file = canonicalize(&identity_file)?;
            let passphrase_file = passphrase_file
                .map(|path| canonicalize(&path))
                .transpose()?;
            wyrd_daemon::bootstrap::ServiceCredential::File {
                identity_file,
                passphrase_file,
            }
        }
        store => store,
    };
    let owner_bin = owner_bin.map(absolutize);
    // Flags replace the registered set; no flags keep it, so a
    // credential-path-only reconfigure never clears relays by
    // accident.
    let relays = if relay.is_empty() { None } else { Some(relay) };
    let registry_path = registry.clone().unwrap_or_else(default_registry_path);
    let (mode, mountpoint) = super::bootstrap::parse_service_mode(&mode, mountpoint)?;
    // The daemon reports the lock refusal as data (the state shape
    // carries kinds, never typed errors); the CLI restores the
    // terminal held-drive exit the supervisor keys on, so keep the
    // directory for that arm.
    let report = reconfigure(ReconfigureConfig {
        drive_dir: drive_dir.clone(),
        relays,
        mode,
        mountpoint,
        identity,
        passphrase: passphrase.to_string(),
        registry_path,
        wyrd_bin: owner_bin,
        credential,
        service_definition: None,
        manage_service: !no_service,
        verify_timeout: Duration::from_secs(30),
    });
    match report {
        wyrd_daemon::bootstrap::ProvisionState::VerifiedAvailable { entry, skipped } => {
            warn_skipped(&skipped);
            println!(
                "drive {} reconfigured and verified available (socket {})",
                entry.name,
                entry.drive_dir.join("owner.sock").display()
            );
            Ok(())
        }
        wyrd_daemon::bootstrap::ProvisionState::RegisteredButUnavailable {
            entry,
            reason,
            skipped,
            ..
        } => {
            warn_skipped(&skipped);
            Err(CliError::Usage(format!(
                "drive {} reconfigured but unavailable: {reason}",
                entry.name
            )))
        }
        wyrd_daemon::bootstrap::ProvisionState::ProvisioningIncomplete {
            stage,
            kind,
            reason,
        } => {
            if matches!(
                kind,
                wyrd_daemon::bootstrap::ProvisionFailureKind::StoreLocked
            ) {
                // A live owner holding the drive is the terminal
                // held-drive case (exit 78, never retried by the
                // supervisor): stop the service first, the same rule
                // every other offline writer states.
                return Err(CliError::OwnerLocked { drive: drive_dir });
            }
            Err(CliError::Usage(format!(
                "reconfiguration incomplete at {stage}: {reason}"
            )))
        }
    }
}
