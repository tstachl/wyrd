//! Second-device sharing commands: invite, reissue, and pairing
//! export. All three run through the installed CLI and
//! [`super::provision::run_provision`]'s per-drive flight and
//! re-observation — the same constrained adapter as every other
//! lifecycle command. Invite authors a membership transition (the
//! admission, or a resumed fill on rerun); reissue authors nothing
//! new; pairing export stages a secret and writes public material,
//! authoring no membership at all. CLI stdout and stderr travel as
//! opaque display detail and are never parsed: the paired
//! membership re-observation decides the display.

use tauri::{AppHandle, Runtime};

use super::provision::{credential_source, run_provision};

/// Shared credential fields: paths, never contents; one backend
/// per drive, mirroring [`super::membership::ProvisionLeaveArgs`].
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharingCredentials {
    /// Absolute drive directory as an exact string.
    pub drive_dir: String,
    /// Credential path, never contents: required with the file
    /// backend, refused beside a store reference (sharing reads the
    /// provisioned credential, never seed inputs).
    pub identity_file: Option<String>,
    /// Credential path, never contents: required with the file
    /// backend, refused beside a store reference.
    pub passphrase_file: Option<String>,
    /// Credential backend selector: absent or `"file"` reads the
    /// hardened credential files; `"os-store"` resolves the drive
    /// through the OS credential store.
    pub credential_backend: Option<String>,
    /// OS credential-store account naming the drive's item (the
    /// reference, never a secret). Required exactly where the
    /// backend is `"os-store"`, refused everywhere else.
    pub credential_account: Option<String>,
}

/// Invite one device through the installed CLI (`member invite`),
/// then re-observe membership. `device` and `encryption_key` are
/// the pairing material's public lines (64 hex each); `out` is
/// where the sealed invitation lands — an existing file refuses
/// before any process spawns. `reader` admits as a reader instead
/// of a full member.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvisionInviteArgs {
    /// Shared credential reference: paths, never contents.
    #[serde(flatten)]
    pub credentials: SharingCredentials,
    /// Device id to admit, 64 hex characters. Public, never a secret.
    pub device: String,
    /// Registered encryption key, 64 hex characters. Public, never a secret.
    pub encryption_key: String,
    /// Where to write the sealed invitation file.
    pub out: String,
    /// Admit as a reader instead of a full member.
    pub reader: bool,
}

/// Invite one device through the installed CLI (`member invite`),
/// then re-observe membership and lifecycle.
#[tauri::command]
pub async fn provision_invite<R: Runtime>(
    app: AppHandle<R>,
    args: ProvisionInviteArgs,
) -> super::ProvisionReport {
    run_provision(
        app,
        "provision_invite",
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
            let request = crate::provision::InviteRequest {
                drive_dir: dir,
                credentials,
                device: args.device,
                encryption_key: args.encryption_key,
                out: std::path::PathBuf::from(args.out),
                reader: args.reader,
            };
            let cli = state.cli_bin();
            match cli {
                Ok(bin) => crate::provision::run_invite(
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

/// Reissue one device's sealed invitation through the installed CLI
/// (`member reissue`), then re-observe membership. Authors nothing
/// new — the recovery path for an admission whose invitation never
/// reached a file. `out` refuses where the file already exists.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvisionReissueArgs {
    /// Shared credential reference: paths, never contents.
    #[serde(flatten)]
    pub credentials: SharingCredentials,
    /// Device whose invitation to reissue, 64 hex characters. Public.
    pub device: String,
    /// Where to write the sealed invitation file.
    pub out: String,
}

/// Reissue one device's sealed invitation through the installed CLI
/// (`member reissue`), then re-observe membership and lifecycle.
#[tauri::command]
pub async fn provision_reissue<R: Runtime>(
    app: AppHandle<R>,
    args: ProvisionReissueArgs,
) -> super::ProvisionReport {
    run_provision(
        app,
        "provision_reissue",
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
            let request = crate::provision::ReissueRequest {
                drive_dir: dir,
                credentials,
                device: args.device,
                out: std::path::PathBuf::from(args.out),
            };
            let cli = state.cli_bin();
            match cli {
                Ok(bin) => crate::provision::run_reissue(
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

/// Stage (or reuse) this device's pairing secret and write the
/// public pairing material through the installed CLI (`device
/// pairing-request`), then re-observe. The material file holds two
/// public lines (device plus encryption key, no secrets), plus an
/// optional third `label` line when the newcomer named itself, and
/// travels out-of-band to the owner; `out` refuses where the file
/// already exists, because the CLI would overwrite it silently.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingExportArgs {
    /// Shared credential reference: paths, never contents.
    #[serde(flatten)]
    pub credentials: SharingCredentials,
    /// Where to write the pairing material file.
    pub out: String,
}

/// Export this device's pairing material through the installed CLI
/// (`device pairing-request`), then re-observe membership and
/// lifecycle (unchanged by design — no membership is authored).
#[tauri::command]
pub async fn pairing_export<R: Runtime>(
    app: AppHandle<R>,
    args: PairingExportArgs,
) -> super::ProvisionReport {
    run_provision(
        app,
        "pairing_export",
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
            let request = crate::provision::PairingExportRequest {
                drive_dir: dir,
                credentials,
                out: std::path::PathBuf::from(args.out),
            };
            let cli = state.cli_bin();
            match cli {
                Ok(bin) => crate::provision::run_pairing_export(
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

/// Read this device's pairing material text for display or copy:
/// the same staging call the file export makes, through the
/// installed CLI in display mode (`device pairing-request` with no
/// `out` path). No file is written and no membership is authored.
/// A local query, not lifecycle: the answer is the public text
/// itself, shape-checked fail-closed by the runner. The blocking
/// CLI run stays off the async runtime behind a `spawn_blocking`
/// hop, like the local-query exchange does.
///
/// No per-drive flight: staging is idempotent (re-running returns
/// the same key) and race-safe, the secret never leaves the
/// keystore, and the call holds no lock — a concurrent Show and
/// Write stage the same material twice instead of contending.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingMaterialArgs {
    /// Shared credential reference: paths, never contents.
    #[serde(flatten)]
    pub credentials: SharingCredentials,
}

/// Read this device's pairing material text through the installed
/// CLI in display mode (`device pairing-request` with no `out`
/// path), then return the public text for display or copy.
#[tauri::command]
pub async fn pairing_material<R: Runtime>(
    app: AppHandle<R>,
    args: PairingMaterialArgs,
) -> Result<String, crate::BackendError> {
    use tauri::Manager;
    use wyrd_owner_client::{WireError, WireErrorCode};
    let bin = {
        let state = app.state::<crate::AppState>();
        match state.cli_bin() {
            Ok(bin) => bin,
            Err(reason) => {
                return Err(crate::BackendError::Incompatible { detail: reason });
            }
        }
    };
    let credentials = match credential_source(
        args.credentials.credential_backend.clone(),
        args.credentials.credential_account.clone(),
        args.credentials.identity_file.clone(),
        args.credentials.passphrase_file.clone(),
        false,
    ) {
        Ok(source) => source,
        Err(reason) => {
            return Err(crate::BackendError::Refused {
                error: WireError {
                    code: WireErrorCode::Malformed,
                    message: reason,
                },
            });
        }
    };
    let request = crate::provision::PairingMaterialRequest {
        drive_dir: std::path::PathBuf::from(args.credentials.drive_dir.clone()),
        credentials,
    };
    match tauri::async_runtime::spawn_blocking(move || {
        crate::provision::run_pairing_material(&bin, &request, crate::provision::PROVISION_TIMEOUT)
    })
    .await
    {
        Ok(result) => result,
        Err(join) => Err(crate::BackendError::Unconfirmed {
            op: "pairing_material".to_string(),
            detail: join.to_string(),
        }),
    }
}
