//! Structured argv builders and the credential-reference vocabulary
//! they share. Secrets never cross this boundary: only paths and store
//! account names become argv elements. The parent module owns the
//! authority contract and the request types.

use std::ffi::OsString;
use std::path::PathBuf;

use super::{
    DeleteRequest, DriveExportRequest, InviteRequest, LeaveRequest, MemberReadRequest,
    MemberReadView, PairingExportRequest, PairingMaterialRequest, ProvisionRequest,
    ReconfigureRequest, ReissueRequest, RemoveRequest, RotateRequest, ServiceDisableRequest,
    ServiceEnableRequest, ServiceStartRequest, SetOwnerRequest, UnlockRequest,
};

/// Where one lifecycle operation reads the drive credential:
/// credential files on disk, or one OS credential-store item named
/// by its account label. References only, in either backend —
/// secret contents never cross IPC or argv.
///
/// The file backend is the CLI and operator-provisioned default.
/// The store backend is the desktop-managed direction
/// (`docs/contracts/credential-loading.md`): the `os-store`
/// account the configuration (or a migrated drive) names, resolved
/// by the CLI through the loader boundary — the adapter never
/// touches the store itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialSource {
    /// Hardened credential files, read once by the CLI. Each
    /// operation consumes what it needs and refuses what is
    /// missing before any process spawns — unlock, for example,
    /// names no passphrase file (the session passphrase rides the
    /// stdin pipe), so it carries `None` there honestly instead of
    /// a dummy path.
    File {
        /// Nostr identity secret file (32 raw bytes or 64 hex chars).
        identity_file: Option<PathBuf>,
        /// Keystore passphrase file (UTF-8 text).
        passphrase_file: Option<PathBuf>,
    },
    /// One OS credential-store item (`wyrd-drive-credential`
    /// service, account label naming the drive's item).
    OsStore {
        /// Store account naming the drive's item (the reference,
        /// never a secret).
        account: String,
        /// One-time seed files for a fresh store-backed bootstrap:
        /// the input material the CLI reads, stores under the
        /// account, and reads back through the production reader.
        /// `None` past provisioning — converged re-runs and every
        /// other operation read the item itself, never files.
        seed: Option<SeedFiles>,
    },
}

/// One-time seed inputs for a fresh store-backed bootstrap: the
/// onboarding-written files the CLI's commit boundary reads before
/// the drive is recorded as store-backed. Bootstrap input only —
/// every other operation refuses a seed before any process spawns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedFiles {
    /// Nostr identity secret file seeding the store item.
    pub identity_file: PathBuf,
    /// Keystore passphrase file seeding the store item.
    pub passphrase_file: PathBuf,
}

/// Render one credential source into the CLI credential flags.
/// File paths ride `--identity-file`/`--passphrase-file`; a store
/// reference rides `--credential-backend os-store` plus
/// `--credential-account`, with the seed files beside them where
/// the operation takes seed input. `seeds_allowed` is bootstrap
/// only: every other operation refuses a seed before any process
/// spawns, mirroring the CLI's one-backend-per-drive refusal.
fn push_credential_flags(
    argv: &mut Vec<OsString>,
    source: &CredentialSource,
    seeds_allowed: bool,
) -> Result<(), String> {
    match source {
        CredentialSource::File {
            identity_file,
            passphrase_file,
        } => {
            let identity = identity_file.as_ref().ok_or_else(|| {
                "no identity file given: pass the credential path the drive reads".to_string()
            })?;
            let passphrase = passphrase_file.as_ref().ok_or_else(|| {
                "no passphrase file given: pass the credential path the drive reads".to_string()
            })?;
            argv.push("--identity-file".into());
            argv.push(identity.as_os_str().to_owned());
            argv.push("--passphrase-file".into());
            argv.push(passphrase.as_os_str().to_owned());
            Ok(())
        }
        CredentialSource::OsStore { account, seed } => {
            if account.is_empty() {
                return Err(
                    "no OS credential-store account: name the drive's store item with --credential-account"
                        .to_string(),
                );
            }
            if let Some(seed) = seed {
                if !seeds_allowed {
                    return Err(
                        "seed files are bootstrap input only: this operation reads the provisioned store item, never files"
                            .to_string(),
                    );
                }
                argv.push("--identity-file".into());
                argv.push(seed.identity_file.as_os_str().to_owned());
                argv.push("--passphrase-file".into());
                argv.push(seed.passphrase_file.as_os_str().to_owned());
            }
            argv.push("--credential-backend".into());
            argv.push("os-store".into());
            argv.push("--credential-account".into());
            argv.push(account.into());
            Ok(())
        }
    }
}

/// Pure argv builder for `wyrd drive <dir> bootstrap …`: every argument is a
/// separate argv element, never shell-constructed. Mirrors
/// `crates/wyrd-cli/src/args.rs` (`DriveAction::Bootstrap`).
pub fn bootstrap_argv(request: &ProvisionRequest) -> Result<Vec<OsString>, String> {
    match request.mode.as_str() {
        "vault" => {
            if request.mountpoint.is_some() {
                return Err(
                    "vault mode carries no mountpoint: remove the mountpoint for a vault entry"
                        .to_string(),
                );
            }
        }
        "mount" => {
            if request.mountpoint.is_none() {
                return Err(
                    "mount mode needs a mountpoint: pass a mountpoint with an absolute path"
                        .to_string(),
                );
            }
        }
        other => {
            return Err(format!(
                "unknown service mode {other:?}: this build manages `vault` and `mount`"
            ));
        }
    }
    let mut argv: Vec<OsString> = vec!["drive".into(), request.drive_dir.as_os_str().to_owned()];
    // Fresh store-backed bootstraps seed the item from the
    // one-time input files; every other source combination renders
    // the same flags the CLI's dispatcher routes on.
    push_credential_flags(&mut argv, &request.credentials, true)?;
    argv.push("bootstrap".into());
    argv.push("--name".into());
    argv.push(request.name.clone().into());
    argv.push("--mode".into());
    argv.push(request.mode.clone().into());
    if let Some(mountpoint) = &request.mountpoint {
        argv.push("--mountpoint".into());
        argv.push(mountpoint.as_os_str().to_owned());
    }
    for relay in &request.relays {
        argv.push("--relay".into());
        argv.push(relay.into());
    }
    if let Some(invitation) = &request.invitation_file {
        argv.push("--invitation-file".into());
        argv.push(invitation.as_os_str().to_owned());
    }
    if let Some(owner) = &request.expected_owner {
        argv.push("--expected-owner".into());
        argv.push(owner.into());
    }
    if let Some(drive) = &request.expected_drive {
        argv.push("--expected-drive".into());
        argv.push(drive.into());
    }
    if let Some(genesis) = &request.expected_genesis {
        argv.push("--expected-genesis".into());
        argv.push(genesis.into());
    }
    if let Some(registry) = &request.registry_path {
        argv.push("--registry".into());
        argv.push(registry.as_os_str().to_owned());
    }
    if let Some(owner) = &request.owner_bin {
        argv.push("--owner-bin".into());
        argv.push(owner.as_os_str().to_owned());
    }
    if request.no_service {
        argv.push("--no-service".into());
    }
    Ok(argv)
}

/// Pure argv builder for `wyrd member <drive> leave [--yes] …`.
/// Credentials ride as file paths or one store reference, never
/// contents. `Credentials` is
/// flattened on the parent (`Command::Member`), not global, so the
/// credential flags must precede the `leave` verb — clap rejects them
/// after it. A seed beside a store reference refuses: leave reads
/// the provisioned credential, never bootstrap input.
pub fn leave_argv(request: &LeaveRequest) -> Result<Vec<OsString>, String> {
    let mut argv: Vec<OsString> = vec!["member".into(), request.drive_dir.as_os_str().to_owned()];
    push_credential_flags(&mut argv, &request.credentials, false)?;
    argv.push("leave".into());
    if request.acknowledged {
        argv.push("--yes".into());
    }
    Ok(argv)
}

/// Pure argv builder for `wyrd drive <dir> delete --yes`.
/// Credentials are flattened on `Command::Drive`, so the flags precede
/// the `delete` verb. Seeds never apply: deletion reads the
/// provisioned credential. The CLI authors `Remove(self)` before it
/// removes the directory, and refuses unacknowledged, non-owner and
/// frozen drives without touching anything.
pub fn delete_argv(request: &DeleteRequest) -> Result<Vec<OsString>, String> {
    let mut argv: Vec<OsString> = vec!["drive".into(), request.drive_dir.as_os_str().to_owned()];
    push_credential_flags(&mut argv, &request.credentials, false)?;
    argv.push("delete".into());
    if request.acknowledged {
        argv.push("--yes".into());
    }
    Ok(argv)
}

/// Pure argv builder for `wyrd drive <dir> reconfigure …`: every
/// argument is a separate argv element, never shell-constructed.
/// Mirrors `crates/wyrd-cli/src/args.rs` (`DriveAction::Reconfigure`).
/// Empty `relays` emit no `--relay` flags (the CLI keeps the
/// registered set); non-empty relays replace it.
pub fn reconfigure_argv(request: &ReconfigureRequest) -> Result<Vec<OsString>, String> {
    match request.mode.as_str() {
        "vault" => {
            if request.mountpoint.is_some() {
                return Err(
                    "vault mode carries no mountpoint: remove the mountpoint for a vault entry"
                        .to_string(),
                );
            }
        }
        "mount" => {
            if request.mountpoint.is_none() {
                return Err(
                    "mount mode needs a mountpoint: pass a mountpoint with an absolute path"
                        .to_string(),
                );
            }
        }
        other => {
            return Err(format!(
                "unknown service mode {other:?}: this build manages `vault` and `mount`"
            ));
        }
    }
    let mut argv: Vec<OsString> = vec!["drive".into(), request.drive_dir.as_os_str().to_owned()];
    // Seeds refuse here: reconfigure reads the provisioned
    // credential (files or the store item), never bootstrap input.
    push_credential_flags(&mut argv, &request.credentials, false)?;
    argv.push("reconfigure".into());
    argv.push("--mode".into());
    argv.push(request.mode.clone().into());
    if let Some(mountpoint) = &request.mountpoint {
        argv.push("--mountpoint".into());
        argv.push(mountpoint.as_os_str().to_owned());
    }
    for relay in &request.relays {
        argv.push("--relay".into());
        argv.push(relay.into());
    }
    if let Some(registry) = &request.registry_path {
        argv.push("--registry".into());
        argv.push(registry.as_os_str().to_owned());
    }
    if let Some(owner) = &request.owner_bin {
        argv.push("--owner-bin".into());
        argv.push(owner.as_os_str().to_owned());
    }
    if request.no_service {
        argv.push("--no-service".into());
    }
    Ok(argv)
}

/// Pure argv builder for `wyrd drive <dir> service-start …`: every
/// argument is a separate argv element, never shell-constructed.
/// Mirrors `crates/wyrd-cli/src/args.rs`
/// (`DriveAction::ServiceStart`). No credentials: starting opens no
/// keystore and proves nothing about membership.
pub fn service_start_argv(request: &ServiceStartRequest) -> Vec<OsString> {
    let mut argv: Vec<OsString> = vec![
        "drive".into(),
        request.drive_dir.as_os_str().to_owned(),
        "service-start".into(),
    ];
    if let Some(registry) = &request.registry_path {
        argv.push("--registry".into());
        argv.push(registry.as_os_str().to_owned());
    }
    argv
}

/// Pure argv builder for `wyrd drive <dir> service-enable …`: every
/// argument is a separate argv element, never shell-constructed.
/// Mirrors `crates/wyrd-cli/src/args.rs`
/// (`DriveAction::ServiceEnable`). No credentials: enabling records
/// a login-start preference and opens no keystore.
pub fn service_enable_argv(request: &ServiceEnableRequest) -> Vec<OsString> {
    let mut argv: Vec<OsString> = vec![
        "drive".into(),
        request.drive_dir.as_os_str().to_owned(),
        "service-enable".into(),
    ];
    if let Some(registry) = &request.registry_path {
        argv.push("--registry".into());
        argv.push(registry.as_os_str().to_owned());
    }
    argv
}

/// Pure argv builder for `wyrd drive <dir> service-disable …`:
/// every argument is a separate argv element, never
/// shell-constructed. Mirrors `crates/wyrd-cli/src/args.rs`
/// (`DriveAction::ServiceDisable`). No credentials: disabling stops
/// the unit now and records no login start, and opens no keystore.
pub fn service_disable_argv(request: &ServiceDisableRequest) -> Vec<OsString> {
    let mut argv: Vec<OsString> = vec![
        "drive".into(),
        request.drive_dir.as_os_str().to_owned(),
        "service-disable".into(),
    ];
    if let Some(registry) = &request.registry_path {
        argv.push("--registry".into());
        argv.push(registry.as_os_str().to_owned());
    }
    argv
}

/// Pure argv builder for `wyrd drive <dir> unlock …`: every
/// argument is a separate argv element, never shell-constructed.
/// Mirrors `crates/wyrd-cli/src/args.rs` (`DriveAction::Unlock`).
/// Credential flags ride the `drive` parent (flattened, not
/// global), so they precede the `unlock` verb — clap rejects them
/// after it, like the `leave` argv above. The session passphrase
/// always rides the stdin pipe (`--passphrase-stdin`): no
/// `--passphrase-file` ever, in either backend. A file-backed
/// unlock names `--identity-file`; a store-backed unlock names the
/// store reference and loads the identity from the item. Seeds
/// refuse: unlock reads the provisioned identity, never bootstrap
/// input.
pub fn unlock_argv(request: &UnlockRequest) -> Result<Vec<OsString>, String> {
    let mut argv: Vec<OsString> = vec!["drive".into(), request.drive_dir.as_os_str().to_owned()];
    match &request.credentials {
        CredentialSource::File { identity_file, .. } => {
            let identity = identity_file.as_ref().ok_or_else(|| {
                "no identity file given: pass the credential path the drive reads".to_string()
            })?;
            argv.push("--identity-file".into());
            argv.push(identity.as_os_str().to_owned());
        }
        CredentialSource::OsStore { account, seed } => {
            if account.is_empty() {
                return Err(
                    "no OS credential-store account: name the drive's store item with --credential-account"
                        .to_string(),
                );
            }
            if seed.is_some() {
                return Err(
                    "seed files are bootstrap input only: unlock reads the provisioned store identity"
                        .to_string(),
                );
            }
            argv.push("--credential-backend".into());
            argv.push("os-store".into());
            argv.push("--credential-account".into());
            argv.push(account.into());
        }
    }
    argv.push("--passphrase-stdin".into());
    argv.push("unlock".into());
    for relay in &request.relays {
        argv.push("--relay".into());
        argv.push(relay.into());
    }
    if let Some(quota) = request.retained_quota {
        argv.push("--retained-quota".into());
        argv.push(quota.to_string().into());
    }
    Ok(argv)
}

/// One 32-byte public value as 64 lowercase hex characters (a
/// device id or a registered encryption key). The CLI parses both
/// strictly; the adapter refuses the obvious miss before any
/// process spawns so the form error names the field, not the exit
/// code. Public values only — never secrets.
pub(crate) fn validate_public_hex(field: &str, value: &str) -> Result<(), String> {
    if value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Ok(());
    }
    Err(format!(
        "{field} must be 64 hex characters: paste the pairing material's `{field}` line"
    ))
}

/// Claim an invitation or pairing destination before any process
/// spawns. Mirrors the CLI's claim policy for invite/reissue (an
/// existing file is refused, never silently overwritten) and
/// extends it to pairing export, where the CLI itself would
/// overwrite silently — so the adapter refuses first, uniformly.
fn claim_out_path(out: &std::path::Path) -> Result<(), String> {
    if out.exists() {
        return Err("destination already exists; remove it or choose another path".to_string());
    }
    Ok(())
}

/// Pure argv builder for `wyrd member <dir> invite …`: every
/// argument is a separate argv element, never shell-constructed.
/// Mirrors `crates/wyrd-cli/src/args.rs` (`MemberAction::Invite`):
/// device, key and destination are positionals, in that order —
/// only `--reader` is a flag. Credentials ride the `member` parent
/// (flattened, not global), so the flags precede the `invite` verb —
/// clap rejects them after it, like the `leave` argv above. Seeds
/// refuse: invite reads the provisioned credential, never bootstrap
/// input.
pub fn invite_argv(request: &InviteRequest) -> Result<Vec<OsString>, String> {
    validate_public_hex("device", &request.device)?;
    validate_public_hex("encryption-key", &request.encryption_key)?;
    claim_out_path(&request.out)?;
    let mut argv: Vec<OsString> = vec!["member".into(), request.drive_dir.as_os_str().to_owned()];
    push_credential_flags(&mut argv, &request.credentials, false)?;
    argv.push("invite".into());
    argv.push(request.device.clone().into());
    argv.push(request.encryption_key.clone().into());
    argv.push(request.out.as_os_str().to_owned());
    if request.reader {
        argv.push("--reader".into());
    }
    Ok(argv)
}

/// Pure argv builder for `wyrd member <dir> reissue …`: every
/// argument is a separate argv element, never shell-constructed.
/// Mirrors `crates/wyrd-cli/src/args.rs`
/// (`MemberAction::Reissue`): device and destination are
/// positionals, in that order. Same credential placement and
/// destination claim as [`invite_argv`].
pub fn reissue_argv(request: &ReissueRequest) -> Result<Vec<OsString>, String> {
    validate_public_hex("device", &request.device)?;
    claim_out_path(&request.out)?;
    let mut argv: Vec<OsString> = vec!["member".into(), request.drive_dir.as_os_str().to_owned()];
    push_credential_flags(&mut argv, &request.credentials, false)?;
    argv.push("reissue".into());
    argv.push(request.device.clone().into());
    argv.push(request.out.as_os_str().to_owned());
    Ok(argv)
}

/// Pure argv builder for `wyrd device <dir> pairing-request …`:
/// every argument is a separate argv element, never
/// shell-constructed. Mirrors `crates/wyrd-cli/src/args.rs`
/// (`DeviceAction::PairingRequest`): the destination is a
/// positional, not a flag. Credentials ride the `device`
/// parent (flattened, not global), so the flags precede the verb.
/// The material written is public (device plus encryption key, no
/// secrets — `args.rs` states it); re-running returns the same key.
pub fn pairing_export_argv(request: &PairingExportRequest) -> Result<Vec<OsString>, String> {
    claim_out_path(&request.out)?;
    let mut argv: Vec<OsString> = vec!["device".into(), request.drive_dir.as_os_str().to_owned()];
    push_credential_flags(&mut argv, &request.credentials, false)?;
    argv.push("pairing-request".into());
    argv.push(request.out.as_os_str().to_owned());
    Ok(argv)
}

/// Pure argv builder for display-mode `device pairing-request`:
/// the same staging call with no `out` path, so the CLI prints
/// the public material to stdout instead of writing a file. No
/// claim check: nothing is written. Mirrors
/// `crates/wyrd-cli/src/args.rs` (`DeviceAction::PairingRequest`
/// with `out: None`). Same credential placement as
/// [`pairing_export_argv`]. Seeds refuse.
pub fn pairing_material_argv(request: &PairingMaterialRequest) -> Result<Vec<OsString>, String> {
    let mut argv: Vec<OsString> = vec!["device".into(), request.drive_dir.as_os_str().to_owned()];
    push_credential_flags(&mut argv, &request.credentials, false)?;
    argv.push("pairing-request".into());
    Ok(argv)
}

/// Pure argv builder for `wyrd member <dir> remove …`: every
/// argument is a separate argv element, never shell-constructed.
/// Mirrors `crates/wyrd-cli/src/args.rs`
/// (`MemberAction::Remove`): the device is a positional, `--yes`
/// carries the last-owner terminal acknowledgement. Same
/// credential placement as [`invite_argv`]. Seeds refuse.
pub fn remove_argv(request: &RemoveRequest) -> Result<Vec<OsString>, String> {
    validate_public_hex("device", &request.device)?;
    let mut argv: Vec<OsString> = vec!["member".into(), request.drive_dir.as_os_str().to_owned()];
    push_credential_flags(&mut argv, &request.credentials, false)?;
    argv.push("remove".into());
    argv.push(request.device.clone().into());
    if request.acknowledged {
        argv.push("--yes".into());
    }
    Ok(argv)
}

/// Pure argv builder for `wyrd member <dir> rotate`: every argument
/// is a separate argv element, never shell-constructed. Mirrors
/// `crates/wyrd-cli/src/args.rs` (`MemberAction::Rotate`): no
/// device, no flag. Same credential placement as [`invite_argv`].
/// Seeds refuse.
pub fn rotate_argv(request: &RotateRequest) -> Result<Vec<OsString>, String> {
    let mut argv: Vec<OsString> = vec!["member".into(), request.drive_dir.as_os_str().to_owned()];
    push_credential_flags(&mut argv, &request.credentials, false)?;
    argv.push("rotate".into());
    Ok(argv)
}

/// Pure argv builder for `wyrd member <dir> set-owner …`: every
/// argument is a separate argv element, never shell-constructed.
/// Mirrors `crates/wyrd-cli/src/args.rs`
/// (`MemberAction::SetOwner`): the new owner is a positional.
/// Same credential placement as [`invite_argv`]. Seeds refuse.
pub fn set_owner_argv(request: &SetOwnerRequest) -> Result<Vec<OsString>, String> {
    validate_public_hex("device", &request.device)?;
    let mut argv: Vec<OsString> = vec!["member".into(), request.drive_dir.as_os_str().to_owned()];
    push_credential_flags(&mut argv, &request.credentials, false)?;
    argv.push("set-owner".into());
    argv.push(request.device.clone().into());
    Ok(argv)
}

/// Pure argv builder for `wyrd member <dir> list|log|status`:
/// every argument is a separate argv element, never
/// shell-constructed. Mirrors `crates/wyrd-cli/src/args.rs`
/// (`MemberAction::List|Log|Status`): the view is the verb. Same
/// credential placement as [`invite_argv`]. Seeds refuse.
pub fn member_read_argv(request: &MemberReadRequest) -> Result<Vec<OsString>, String> {
    let mut argv: Vec<OsString> = vec!["member".into(), request.drive_dir.as_os_str().to_owned()];
    push_credential_flags(&mut argv, &request.credentials, false)?;
    argv.push(
        match request.view {
            MemberReadView::List => "list",
            MemberReadView::Log => "log",
            MemberReadView::Status => "status",
        }
        .into(),
    );
    Ok(argv)
}

/// Claim an export destination before any process spawns. Mirrors
/// the CLI's populated-destination refusal (`export_tree`): a path
/// that does not exist is claimed; an existing empty directory is
/// claimed (the native directory picker's shape); anything else — a
/// file, or a directory holding entries — refuses with the CLI's
/// own wording, so the frontend names the obstacle before the
/// adapter ever spawns.
fn claim_export_dest(out: &std::path::Path) -> Result<(), String> {
    if !out.exists() {
        return Ok(());
    }
    if out.is_dir() {
        if let Ok(entries) = out.read_dir() {
            let mut entries = entries;
            if entries.next().is_none() {
                return Ok(());
            }
        }
    }
    Err(format!(
        "destination {} exists and is not empty",
        out.display()
    ))
}

/// Pure argv builder for `wyrd export <drive> <out> …`: every
/// argument is a separate argv element, never shell-constructed.
/// Mirrors `crates/wyrd-cli/src/args.rs` (`Command::Export`): the
/// drive directory and the destination are positionals, in that
/// order, with the credential flags after them (the flattened
/// `Credentials` beside the positionals). Credentials ride as file
/// paths or one store reference, never contents. Seeds refuse:
/// export reads the provisioned credential, never bootstrap input.
pub fn drive_export_argv(request: &DriveExportRequest) -> Result<Vec<OsString>, String> {
    claim_export_dest(&request.out)?;
    let mut argv: Vec<OsString> = vec![
        "export".into(),
        request.drive_dir.as_os_str().to_owned(),
        request.out.as_os_str().to_owned(),
    ];
    push_credential_flags(&mut argv, &request.credentials, false)?;
    Ok(argv)
}
