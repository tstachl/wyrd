//! First-drive provisioning: `wyrd bootstrap` runs the fixed
//! handoff from the desktop-shell bootstrap contract — initialize,
//! register, supervise, verify — and reports exactly which stage a
//! partial run reached. Ready means the socket verified this
//! session; a registry entry alone never reports ready.

use std::path::{Path, PathBuf};
use std::time::Duration;

use wyrd_credential_store::OsStoreBackend;
use wyrd_daemon::bootstrap::{
    default_registry_path, provision, Init, ProvisionConfig, ProvisionFailureKind, ProvisionState,
    ServiceCredential,
};
use wyrd_sync::keys::{CredentialError, CredentialLoader, CredentialRef, LoadedCredential};
use zeroize::Zeroizing;

use crate::args::{Credentials, RelayArgs};
use crate::credentials::{effective_backend, loader_to_cli, EffectiveBackend};
use crate::drive_config::{
    resolve_relays, write_os_store_config, LoadedConfig, DEFAULT_CONFIG_NAME,
};
use crate::CliError;

/// Provision one drive from nothing and hand it to OS supervision.
/// Create needs only credentials; join additionally needs the sealed
/// invitation file the inviter's `member invite` wrote.
pub(crate) struct BootstrapArgs {
    pub(crate) name: String,
    pub(crate) drive_dir: PathBuf,
    pub(crate) mode: String,
    pub(crate) mountpoint: Option<PathBuf>,
    pub(crate) relays: RelayArgs,
    pub(crate) credentials: Credentials,
    pub(crate) invitation_file: Option<PathBuf>,
    pub(crate) expected_owner: Option<String>,
    pub(crate) expected_drive: Option<String>,
    pub(crate) expected_genesis: Option<String>,
    pub(crate) registry: Option<PathBuf>,
    pub(crate) owner_bin: Option<PathBuf>,
    pub(crate) no_service: bool,
}

/// Parse the `--mode`/`--mountpoint` pair both provisioning and
/// reconfiguration share: `vault` serves headless and refuses a
/// mountpoint, `mount` serves the FUSE projection and requires one.
/// Anything else refuses as usage before anything is created,
/// stopped, or written. Mountpoint shape (absolute, no escapes) is
/// validated by the daemon at the `validate` stage, not here — the
/// CLI keeps the operator's spelling for the registry.
pub(crate) fn parse_service_mode(
    mode: &str,
    mountpoint: Option<PathBuf>,
) -> Result<(wyrd_daemon::bootstrap::ServiceMode, Option<PathBuf>), CliError> {
    use wyrd_daemon::bootstrap::ServiceMode;
    match mode {
        "vault" => {
            if mountpoint.is_some() {
                return Err(CliError::Usage(
                    "vault mode carries no mountpoint: remove --mountpoint for a vault entry"
                        .to_string(),
                ));
            }
            Ok((ServiceMode::Vault, None))
        }
        "mount" => {
            if mountpoint.is_none() {
                return Err(CliError::Usage(
                    "mount mode needs a mountpoint: pass --mountpoint with an absolute path"
                        .to_string(),
                ));
            }
            Ok((ServiceMode::Mount, mountpoint))
        }
        other => Err(CliError::Usage(format!(
            "unknown service mode {other:?}: this build manages `vault` and `mount`"
        ))),
    }
}

/// Provision one drive straight into the OS credential store:
/// the input identity and passphrase come from files or the pipe
/// (read once through the hardened file readers), the drive is
/// recorded as store-backed, and the installed service definition
/// names the store account — no credential files on disk for the
/// manager to read.
///
/// The commit boundary holds end to end: the material validates in
/// memory (the store write reads it back through the production
/// reader), the daemon initializes and verifies the drive on the
/// same material, and only then does the configuration record the
/// backend. A failed read-back never leaves a drive appearing
/// provisioned, and an incomplete daemon run never leaves a
/// half-adopted configuration: re-runs converge where the store
/// holds identical material and refuse where it holds differing
/// material, never overwriting.
///
/// Input rule: `--identity-file` names the one-time input; without
/// it the run reads the already-provisioned store item (a
/// converged re-run or a re-registration, never a fresh drive).
/// `--passphrase-stdin` is honored for the input passphrase — the
/// manager never sees the pipe, only the store item it fills.
pub(crate) fn bootstrap_store(
    args: BootstrapArgs,
    config_override: Option<PathBuf>,
) -> Result<(), CliError> {
    let drive_dir = args.drive_dir.clone();
    let config = crate::drive_config::load_drive_config(&drive_dir, config_override.as_deref())?;
    let account = match effective_backend(&args.credentials, config.as_ref())? {
        EffectiveBackend::OsStore { account } => account,
        EffectiveBackend::File => {
            return Err(CliError::Usage(
                "store-backed bootstrap resolved the file backend: pass --credential-backend os-store with --credential-account".to_string(),
            ));
        }
    };
    let store_ref = CredentialRef::OsStore {
        account: account.clone(),
    };
    // Input material: files or the pipe for a fresh drive, the
    // store item itself for a converged re-run. Either way the
    // same material provisions the store and initializes the
    // drive, so both paths open the same keystore.
    let (identity, passphrase) = if args.credentials.identity_file.is_some() {
        store_input_from_files(&args.credentials)?
    } else {
        if args.credentials.passphrase_stdin || args.credentials.passphrase_file.is_some() {
            return Err(CliError::Usage(
                "store-backed bootstrap without --identity-file reads the provisioned store item: omit the passphrase surfaces".to_string(),
            ));
        }
        let loaded = crate::credentials::load_credential(&store_ref).map_err(loader_to_cli)?;
        let passphrase = loaded.passphrase.ok_or_else(|| {
            CliError::Usage(
                "OS credential-store item names no passphrase: pass --identity-file/--passphrase-file to provision it".to_string(),
            )
        })?;
        (loaded.identity, passphrase)
    };
    // Commit boundary, first half: the store holds identical
    // material before anything records the drive as store-backed.
    // A re-run converges where the item matches and refuses where
    // it differs — provisioning never overwrites.
    let material = LoadedCredential {
        identity: identity.clone(),
        passphrase: Some(passphrase.clone()),
    };
    match OsStoreBackend.store(&store_ref, &material) {
        Ok(()) => {}
        Err(CredentialError::Invalid { .. }) => {
            let existing =
                crate::credentials::load_credential(&store_ref).map_err(loader_to_cli)?;
            if !crate::migrate::materials_match(&existing, &material) {
                return Err(CliError::Usage(format!(
                    "OS credential-store item for account {account} already exists with different material: replace it explicitly, bootstrap never overwrites"
                )));
            }
        }
        Err(error) => return Err(loader_to_cli(error)),
    }
    // Second half: the daemon initializes and verifies the drive
    // on the same material and installs the store-backed service
    // definition. The daemon never reads the configuration here —
    // it takes the explicit reference — so the file records the
    // backend only after the daemon accepted the material.
    let relays = resolve_relays(args.relays.relay.clone(), config.as_ref()).relays;
    let manage_service = !args.no_service;
    let owner_bin = args.owner_bin.clone().map(absolutize);
    let init = match &args.invitation_file {
        None => Init::Create,
        Some(path) => {
            // Pins parse before the invitation is read: a malformed
            // pin refuses as usage however corrupt the file is.
            let expected = super::device::join_expectation(
                args.expected_owner.clone(),
                args.expected_drive.clone(),
                args.expected_genesis.clone(),
            )?;
            let bytes = read_bounded(path, 1024 * 1024)?;
            Init::Join {
                sealed_invitation: bytes,
                expected,
            }
        }
    };
    let registry_path = args.registry.clone().unwrap_or_else(default_registry_path);
    let (mode, mountpoint) = parse_service_mode(&args.mode, args.mountpoint)?;
    let report = provision(ProvisionConfig {
        name: args.name,
        drive_dir: drive_dir.clone(),
        relays: relays.clone(),
        mode,
        mountpoint,
        identity,
        passphrase: passphrase.to_string(),
        init,
        registry_path,
        wyrd_bin: owner_bin,
        credential: ServiceCredential::OsStore {
            account: account.clone(),
        },
        manage_service,
        verify_timeout: Duration::from_secs(30),
    });
    // The configuration names the resolved path — the `--config`
    // override where one was given, else the drive directory
    // default — so a later run with the same override resolves the
    // backend it just adopted. Whether that write happens at all
    // depends on the service-context proof below.
    let config_path = config
        .as_ref()
        .map(|loaded| loaded.path.clone())
        .unwrap_or_else(|| drive_dir.join(DEFAULT_CONFIG_NAME));
    commit_os_store_backend(report, &config_path, &relays, &account, manage_service)
}

/// Read one store-bootstrap input from files or the pipe: the
/// identity through the hardened file reader, the passphrase from
/// the named file or stdin — never the store, which may not hold
/// the item yet. Mirrors the session-posture input shape, so the
/// provisioned material opens the same keystore every other
/// surface opens.
fn store_input_from_files(
    creds: &Credentials,
) -> Result<(wyrd_sync::keys::DeviceIdentitySecret, Zeroizing<String>), CliError> {
    if creds.passphrase_stdin && creds.passphrase_file.is_some() {
        return Err(CliError::Usage(
            "--passphrase-stdin conflicts with --passphrase-file: pass one passphrase surface"
                .to_string(),
        ));
    }
    let identity_file = creds.identity_file.clone().ok_or_else(|| {
        CliError::Usage(
            "store-backed bootstrap needs --identity-file for the input identity (read once, then the store serves it)".to_string(),
        )
    })?;
    let loaded = crate::credentials::load_credential(&CredentialRef::File {
        identity: identity_file,
        passphrase: creds.passphrase_file.clone(),
    })
    .map_err(loader_to_cli)?;
    if creds.passphrase_stdin {
        let passphrase = crate::credentials::read_passphrase_stdin(std::io::stdin().lock())?;
        return Ok((loaded.identity, passphrase));
    }
    let passphrase = loaded.passphrase.ok_or_else(|| {
        CliError::Usage(
            "store-backed bootstrap needs a passphrase: pass --passphrase-file or pipe it with --passphrase-stdin".to_string(),
        )
    })?;
    Ok((loaded.identity, passphrase))
}

/// Whether a socket-absence failure ends as the permission-pending
/// exit instead of a plain usage failure. Only a managed owner on
/// macOS can be held back by a first-run consent prompt:
/// `--no-service` never launches an owner, so its absent socket is
/// an operator-supervised outcome, not a pending prompt. The
/// platform is passed in so the mapping is testable on every host.
pub(crate) fn provision_permission_pending(
    kind: ProvisionFailureKind,
    is_macos: bool,
    manage_service: bool,
) -> bool {
    manage_service && is_macos && matches!(kind, ProvisionFailureKind::VerifySocketAbsent)
}

/// Surface the provisioning report the way every bootstrap does:
/// ready only where the socket verified this session, every other
/// stage naming what stopped. `manage_service` says whether an
/// owner was launched at all; only then can a missing socket be a
/// pending consent wait.
pub(crate) fn report_bootstrap(
    report: ProvisionState,
    manage_service: bool,
) -> Result<(), CliError> {
    match report {
        ProvisionState::VerifiedAvailable { entry, skipped } => {
            warn_skipped(&skipped);
            println!(
                "drive {} verified available (socket {})",
                entry.name,
                entry.drive_dir.join("owner.sock").display()
            );
            Ok(())
        }
        ProvisionState::RegisteredButUnavailable {
            entry,
            reason,
            skipped,
            kind,
        } => {
            warn_skipped(&skipped);
            if provision_permission_pending(kind, cfg!(target_os = "macos"), manage_service) {
                Err(CliError::ProvisionPermissionPending {
                    reason: format!(
                        "drive {} registered but unavailable: {reason}. If macOS is asking for permission, accept the request so the owner can serve this drive.",
                        entry.name
                    ),
                })
            } else {
                Err(CliError::Usage(format!(
                    "drive {} registered but unavailable: {reason}",
                    entry.name
                )))
            }
        }
        ProvisionState::ProvisioningIncomplete { stage, reason, .. } => Err(CliError::Usage(
            format!("provisioning incomplete at {stage}: {reason}"),
        )),
    }
}

/// Whether one provisioning run proved the item is retrievable by
/// the owner and may record the `os-store` backend.
///
/// A managed run records the backend only on `VerifiedAvailable`:
/// the supervised owner's argv names this account with
/// `--credential-backend os-store`, and it loads the credential and
/// opens the keystore before binding its socket. A socket answer is
/// therefore proof of retrieval from the actual service context —
/// the only proof the contract accepts. `OsStoreBackend::store`'s
/// in-process readback proves only that the creating process can
/// see the item, and GUI-side access never proves service-side
/// access (`docs/contracts/credential-loading.md`).
///
/// `--no-service` has no service context to probe: it keeps its
/// operator-supervised behavior and records the backend on a
/// registered-but-unavailable run so later invocations resolve it.
/// An incomplete run never records anything.
pub(crate) fn may_record_os_store(manage_service: bool, report: &ProvisionState) -> bool {
    if matches!(report, ProvisionState::ProvisioningIncomplete { .. }) {
        return false;
    }
    !manage_service || matches!(report, ProvisionState::VerifiedAvailable { .. })
}

/// Commit the credential backend the run proved, then surface the
/// report every bootstrap surfaces. A managed run that did not
/// verify refuses with an account-naming error and leaves the
/// configuration untouched: a drive must never claim `os-store`
/// when the owner could not retrieve the item in its own service
/// context. An incomplete run writes nothing — the input files and
/// the converged store item are the re-run path, never a
/// half-adopted configuration.
///
/// Recovery: a refused managed run leaves the registered entry
/// (keystore plus registry entry) with no `os-store` configuration.
/// Re-run bootstrap with the same seed files to converge where the
/// store holds identical material. A drive with no store item and
/// no credential files is unopenable: restore the seed files from
/// backup and re-run, or delete the registered drive and recreate.
pub(crate) fn commit_os_store_backend(
    report: ProvisionState,
    config_path: &Path,
    relays: &[String],
    account: &str,
    manage_service: bool,
) -> Result<(), CliError> {
    let record = may_record_os_store(manage_service, &report);
    if !record && manage_service {
        if let ProvisionState::RegisteredButUnavailable { entry, reason, .. } = &report {
            return Err(CliError::Usage(format!(
                "drive {} was not recorded as os-store: the owner did not verify in its service context, so the OS credential-store item for account {account} is not proven retrievable by the owner ({reason}). The item must load with no desktop process alive; nothing was written to the drive configuration. Re-run bootstrap with the same seed files to converge, or delete the registered drive and recreate.",
                entry.name
            )));
        }
    }
    if record {
        write_os_store_config(config_path, relays, account)?;
    }
    report_bootstrap(report, manage_service)
}

/// Resolve, then provision (file-backed drives and converged
/// store-backed re-provisions whose material already loaded):
/// credentials were already loaded once by the dispatcher for its
/// own routing; here only the resolved credential *reference*
/// travels to the service definition so the supervised owner
/// reads the same backend.
pub(crate) fn bootstrap(
    args: BootstrapArgs,
    identity: wyrd_sync::keys::DeviceIdentitySecret,
    passphrase: &str,
    config: Option<&LoadedConfig>,
) -> Result<(), CliError> {
    let drive_dir = args.drive_dir.clone();
    let relays = resolve_relays(args.relays.relay, config).relays;
    let manage_service = !args.no_service;
    // Credential reference for the definition: file paths where
    // the backend is the file backend (the identity file always,
    // the passphrase file only when a definition will actually
    // render one — session posture with `--no-service` skips the
    // file entirely), the store account where the backend is the
    // OS credential store.
    let credential =
        crate::credentials::resolve_service_credential(&args.credentials, config, manage_service)?;
    // Services run with a fixed working directory, so every path
    // the definition carries is absolute: canonicalize what must
    // exist (the credential files were just read) and absolutize
    // the binaries without requiring them (a missing supervise
    // wrapper is its own actionable error at provision time).
    // Store references name an account, not a path: nothing to
    // canonicalize, and nothing secret travels.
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
    let owner_bin = args.owner_bin.map(absolutize);
    let init = match &args.invitation_file {
        None => Init::Create,
        Some(path) => {
            // Pins parse before the invitation is read: a malformed
            // pin refuses as usage however corrupt the file is.
            let expected = super::device::join_expectation(
                args.expected_owner.clone(),
                args.expected_drive.clone(),
                args.expected_genesis.clone(),
            )?;
            let bytes = read_bounded(path, 1024 * 1024)?;
            Init::Join {
                sealed_invitation: bytes,
                expected,
            }
        }
    };
    let registry_path = args.registry.clone().unwrap_or_else(default_registry_path);
    let (mode, mountpoint) = parse_service_mode(&args.mode, args.mountpoint)?;
    let report = provision(ProvisionConfig {
        name: args.name,
        drive_dir,
        relays,
        mode,
        mountpoint,
        identity,
        passphrase: passphrase.to_string(),
        init,
        registry_path,
        wyrd_bin: owner_bin,
        credential,
        manage_service,
        verify_timeout: Duration::from_secs(30),
    });
    report_bootstrap(report, manage_service)
}

/// Surface registry entries the read skipped: the writer carries
/// the valid set plus the skipped raws forward, so a rotten entry
/// would otherwise vanish without any user-visible signal. Non-fatal
/// — discovery keeps working — but loud. The list travels in the
/// provisioning result itself, because re-reading after the write
/// would find nothing left to report.
pub(crate) fn warn_skipped(skipped: &[String]) {
    for skipped in skipped {
        eprintln!("warning: registry entry skipped: {skipped}");
    }
}

/// Canonicalize a file that must exist (credential files were
/// just read): resolves symlinks and guarantees absoluteness, so
/// the service definition names one unambiguous path.
pub(crate) fn canonicalize(path: &PathBuf) -> Result<PathBuf, CliError> {
    std::fs::canonicalize(path).map_err(|source| CliError::Io {
        path: path.clone(),
        source,
    })
}

/// Absolutize a path that need not exist yet (binaries): joins
/// relative paths onto the working directory without touching the
/// filesystem.
pub(crate) fn absolutize(path: PathBuf) -> PathBuf {
    if path.is_absolute() {
        return path;
    }
    std::env::current_dir()
        .map(|dir| dir.join(&path))
        .unwrap_or(path)
}
/// sealed, not secret, so no ownership hardening applies — but an
/// unbounded read lets a corrupt file exhaust memory before decode
/// refuses it. Mirrors the member invite-claim bound; duplicated
/// rather than shared because the two commands must stay able to
/// diverge their limits without coupling.
fn read_bounded(path: &PathBuf, max: usize) -> Result<Vec<u8>, CliError> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|source| CliError::Io {
        path: path.clone(),
        source,
    })?;
    let mut bytes = Vec::new();
    std::io::Read::by_ref(&mut file)
        .take((max + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|source| CliError::Io {
            path: path.clone(),
            source,
        })?;
    if bytes.len() > max {
        return Err(CliError::InvitationTooLarge);
    }
    Ok(bytes)
}
