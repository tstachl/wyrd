//! Drive export: materialize the drive's namespace to a plain
//! directory tree through the installed CLI, then re-observe.
//! Offline by construction — no relays, no serving, no FUSE — so a
//! failed export leaves no partial tree and a populated destination
//! refuses before anything spawns. CLI stdout and stderr travel as
//! opaque display detail and are never parsed: the paired membership
//! re-observation decides the display.

use tauri::{AppHandle, Runtime};

use super::provision::{credential_source, run_provision};
use super::sharing::SharingCredentials;
use super::ProvisionReport;

/// Export one drive's namespace through the installed CLI
/// (`export`). `out` is where the plain tree lands: it must not
/// exist or must be empty — a populated destination refuses before
/// any process spawns, mirroring the CLI's own populated-destination
/// refusal. Destination picking is native where the dialog
/// capability answers (an existing empty directory), with manual
/// path entry as the fallback; only the path string travels.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveExportArgs {
    /// Shared credential reference: paths, never contents.
    #[serde(flatten)]
    pub credentials: SharingCredentials,
    /// Where to write the plain tree.
    pub out: String,
}

/// Export one drive's namespace through the installed CLI
/// (`export`), then re-observe membership and lifecycle
/// (unchanged by design — export authors nothing).
#[tauri::command]
pub async fn drive_export<R: Runtime>(app: AppHandle<R>, args: DriveExportArgs) -> ProvisionReport {
    run_provision(
        app,
        "drive_export",
        args.credentials.drive_dir.clone(),
        true,
        true,
        false,
        move |state, dir| {
            let credentials = match credential_source(
                args.credentials.credential_backend,
                args.credentials.credential_account,
                args.credentials.identity_file,
                args.credentials.passphrase_file,
                false,
            ) {
                Ok(source) => source,
                Err(reason) => {
                    return crate::provision::ProvisionOutcome {
                        result: crate::provision::ProvisionResult::ExpectedFailure {
                            detail: reason,
                        },
                        stderr: String::new(),
                        code: None,
                    };
                }
            };
            let request = crate::provision::DriveExportRequest {
                drive_dir: dir,
                credentials,
                out: std::path::PathBuf::from(args.out),
            };
            let cli = state.cli_bin();
            match cli {
                Ok(bin) => crate::provision::run_drive_export(
                    &bin,
                    &request,
                    crate::provision::PROVISION_TIMEOUT,
                ),
                Err(reason) => crate::provision::ProvisionOutcome {
                    result: crate::provision::ProvisionResult::VersionMismatch { reason },
                    stderr: String::new(),
                    code: None,
                },
            }
        },
    )
    .await
}
