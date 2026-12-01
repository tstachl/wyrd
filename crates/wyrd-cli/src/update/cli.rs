//! The `Command::Update` arm of the `command()` dispatcher: secretless
//! setup plus the supervision divergence. Update runs the whole
//! transaction below without secrets (the credential reference
//! forwards to the verification child, who opens custody), so it
//! returns before credential loading. Quiescence, staging, swap, verify,
//! commit-or-rollback, hand back: [`update_run`].

use super::{supervise, update_run, CredentialForward, UpdateOutcome, UpdateRequest};
use crate::args::{Credentials, RelayArgs};
use crate::credentials::{effective_backend, EffectiveBackend};
use crate::drive_config::{
    load_drive_config, resolve_credential_path, resolve_relays, update_request_relays, LoadedConfig,
};
use crate::CliError;
use std::path::{Path, PathBuf};

/// Resolve the credential reference the update children take:
/// the file backend's paths (flags, then the drive
/// configuration) or the OS-store account (flags, then the
/// configuration) — one backend per drive, refused on
/// contradiction. The reference forwards as argv, never as secret
/// material: each child resolves it through the normal loader.
pub(crate) fn resolve_update_credentials(
    credentials: &Credentials,
    config: Option<&LoadedConfig>,
) -> Result<CredentialForward, CliError> {
    // The transaction spawns two verify children (and, under
    // `--restart`, a supervised owner): a stdin pipe cannot be
    // forwarded to any of them, and no child reads it — so the
    // flag is refused for every backend rather than silently
    // ignored beside a configured passphrase file.
    if credentials.passphrase_stdin {
        return Err(CliError::Usage(
            "wyrd update never reads the passphrase pipe: --passphrase-stdin names stdin the transaction cannot forward to its verify children; omit it".to_string(),
        ));
    }
    match effective_backend(credentials, config)? {
        EffectiveBackend::File => {
            let identity_file = resolve_credential_path(
                credentials.identity_file.clone(),
                config.and_then(|c| c.identity_file.clone()),
                "--identity-file",
                "identity_file",
            )?;
            let passphrase_file = resolve_credential_path(
                credentials.passphrase_file.clone(),
                config.and_then(|c| c.passphrase_file.clone()),
                "--passphrase-file",
                "passphrase_file",
            )?;
            Ok(CredentialForward::File {
                identity_file,
                passphrase_file,
            })
        }
        EffectiveBackend::OsStore { account } => {
            // File flags beside a store backend are ambiguity, not
            // precedence — the same one-backend refusal the loader
            // applies (see `read_credentials`), so the update
            // parent and the children it spawns can never resolve
            // different backends for one drive.
            if credentials.identity_file.is_some() || credentials.passphrase_file.is_some() {
                return Err(CliError::Usage(
                    "drive credentials name the OS credential store but --identity-file/--passphrase-file name files: one backend per drive".to_string(),
                ));
            }
            Ok(CredentialForward::OsStore { account })
        }
    }
}

/// Run the update transaction from CLI values: resolve the drive
/// config, credential reference, and effective relay set, run
/// [`update_run`], and either finish or diverge
/// into [`supervise()`]. Returns before credential
/// loading by construction — the caller keeps the early return, so
/// no secrets are opened on this path.
pub(crate) fn update_from_cli(
    drive_dir: &Path,
    archive: &Path,
    relays: &RelayArgs,
    restart: bool,
    credentials: &Credentials,
    config_override: Option<&Path>,
    expect_blake3: Option<String>,
) -> Result<(), CliError> {
    let exe = std::env::current_exe().map_err(|source| CliError::Io {
        path: PathBuf::from("<current executable>"),
        source,
    })?;
    // The handoff child never reads the configuration: the
    // parent resolves the effective set and forwards it
    // flattened as `--relay` plus credential-reference argv (file
    // paths or `--credential-backend`/`--credential-account`),
    // so the child takes no `--config` and inherits no
    // file. The two update guards therefore judge different
    // surfaces: "restart needs a relay" judges the effective
    // set (a configured relay satisfies it), while
    // "relay-is-restart-only" judges the flag list (a file the
    // operator adopted for every other subcommand must not
    // fail an update that never consumes relays).
    let update_config = load_drive_config(drive_dir, config_override)?;
    let update_config = update_config.as_ref();
    let credentials = resolve_update_credentials(credentials, update_config)?;
    let resolution = resolve_relays(relays.relay.clone(), update_config);
    // B1 shape: without `--restart` relays travel nowhere, so
    // only explicitly passed flags can be a mistake worth
    // refusing; with `--restart` the handoff consumes the
    // effective set.
    let request_relays = update_request_relays(restart, &relays.relay, &resolution.relays);
    let outcome = update_run(&UpdateRequest {
        drive_dir,
        archive,
        credentials: &credentials,
        relays: request_relays,
        restart,
        exe: &exe,
        expected_blake3: expect_blake3.as_deref(),
    })?;
    // Supervision diverges by design (the wait loop only
    // exits the process), so a returned outcome is either
    // Done or a supervision request — never an Ok from the
    // supervisor itself.
    match outcome {
        UpdateOutcome::Done => Ok(()),
        UpdateOutcome::Supervise {
            exe,
            drive,
            relays,
            credentials,
        } => {
            #[cfg(unix)]
            {
                supervise(&exe, &drive, &relays, &credentials)
            }
            #[cfg(not(unix))]
            {
                let _ = (exe, drive, relays, credentials);
                return Err(CliError::Usage(
                    "--restart needs Unix signal forwarding".into(),
                ));
            }
        }
    }
}
