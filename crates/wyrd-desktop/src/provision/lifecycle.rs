//! Version-first lifecycle runners. Every path returns an outcome
//! the caller pairs with observation; none reports lifecycle state
//! or retries a process. The parent module owns the authority
//! contract.

use std::path::Path;
use std::time::Duration;

use super::argv::{
    bootstrap_argv, delete_argv, drive_export_argv, invite_argv, leave_argv, member_read_argv,
    pairing_export_argv, pairing_material_argv, reconfigure_argv, reissue_argv, remove_argv,
    rotate_argv, service_disable_argv, service_enable_argv, service_start_argv, set_owner_argv,
};
use super::process::{check_cli_version, map_exit_output, run_cli};
use super::{
    DeleteRequest, DriveExportRequest, InviteRequest, LeaveRequest, MemberReadRequest,
    PairingExportRequest, PairingMaterialRequest, ProvisionOutcome, ProvisionRequest,
    ProvisionResult, ReconfigureRequest, ReissueRequest, RemoveRequest, RotateRequest,
    ServiceDisableRequest, ServiceEnableRequest, ServiceStartRequest, SetOwnerRequest,
};
use crate::BackendError;
use wyrd_owner_client::{WireError, WireErrorCode};

/// Run one `bootstrap` provisioning through the version-matched CLI:
/// version check first (hard failure on mismatch), then the structured
/// argv run, then the exit-code map. Every path — including timeouts
/// (killed and reaped) and spawn failures — returns an outcome the
/// caller pairs with a registry re-read, socket probes, and a
/// membership re-observation; no path reports lifecycle state.
pub fn run_bootstrap(
    cli_bin: &Path,
    request: &ProvisionRequest,
    timeout: Duration,
) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = match bootstrap_argv(request) {
        Ok(argv) => argv,
        Err(reason) => {
            return ProvisionOutcome {
                result: ProvisionResult::ExpectedFailure { detail: reason },
                stderr: String::new(),
                code: None,
            };
        }
    };
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `member leave` through the version-matched CLI, with the
/// same version-first, observation-after contract as
/// [`run_bootstrap`].
pub fn run_leave(cli_bin: &Path, request: &LeaveRequest, timeout: Duration) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = match leave_argv(request) {
        Ok(argv) => argv,
        Err(reason) => {
            return ProvisionOutcome {
                result: ProvisionResult::ExpectedFailure { detail: reason },
                stderr: String::new(),
                code: None,
            };
        }
    };
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `drive delete` through the version-matched CLI, with the
/// same version-first, observation-after contract as
/// [`run_bootstrap`]. No implicit retry: the CLI may have committed
/// before a timeout, so only the paired observation decides the
/// display.
pub fn run_delete(cli_bin: &Path, request: &DeleteRequest, timeout: Duration) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = match delete_argv(request) {
        Ok(argv) => argv,
        Err(reason) => {
            return ProvisionOutcome {
                result: ProvisionResult::ExpectedFailure { detail: reason },
                stderr: String::new(),
                code: None,
            };
        }
    };
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `drive reconfigure` through the version-matched CLI,
/// with the same version-first, observation-after contract as
/// [`run_bootstrap`]. The caller pairs every path with a registry
/// re-read, socket probes, and a membership re-observation; no path
/// reports lifecycle state.
pub fn run_reconfigure(
    cli_bin: &Path,
    request: &ReconfigureRequest,
    timeout: Duration,
) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = match reconfigure_argv(request) {
        Ok(argv) => argv,
        Err(reason) => {
            return ProvisionOutcome {
                result: ProvisionResult::ExpectedFailure { detail: reason },
                stderr: String::new(),
                code: None,
            };
        }
    };
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `drive service-start` through the version-matched CLI,
/// with the same version-first, observation-after contract as
/// [`run_bootstrap`]. The caller pairs every path with a registry
/// re-read, socket probes, and a membership re-observation; no path
/// reports lifecycle state. No credentials travel: the CLI opens no
/// keystore for a start.
pub fn run_service_start(
    cli_bin: &Path,
    request: &ServiceStartRequest,
    timeout: Duration,
) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = service_start_argv(request);
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `drive service-enable` through the version-matched CLI,
/// with the same version-first, observation-after contract as
/// [`run_bootstrap`]. The caller pairs every path with a registry
/// re-read and a fresh enablement probe; no path reports
/// enablement state. No credentials travel: the CLI opens no
/// keystore for an enable.
pub fn run_service_enable(
    cli_bin: &Path,
    request: &ServiceEnableRequest,
    timeout: Duration,
) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = service_enable_argv(request);
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `drive service-disable` through the version-matched CLI,
/// with the same version-first, observation-after contract as
/// [`run_bootstrap`]. The caller pairs every path with a registry
/// re-read and a fresh enablement probe; no path reports
/// enablement state. No credentials travel: the CLI opens no
/// keystore for a disable.
pub fn run_service_disable(
    cli_bin: &Path,
    request: &ServiceDisableRequest,
    timeout: Duration,
) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = service_disable_argv(request);
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `member invite` through the version-matched CLI, with
/// the same version-first, observation-after contract as
/// [`run_bootstrap`]. The caller pairs every path with a registry
/// re-read, socket probes, and a membership re-observation — the
/// admission (or its resume) shows in the re-observed member count.
pub fn run_invite(cli_bin: &Path, request: &InviteRequest, timeout: Duration) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = match invite_argv(request) {
        Ok(argv) => argv,
        Err(reason) => {
            return ProvisionOutcome {
                result: ProvisionResult::ExpectedFailure { detail: reason },
                stderr: String::new(),
                code: None,
            };
        }
    };
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `member reissue` through the version-matched CLI, with
/// the same version-first, observation-after contract as
/// [`run_bootstrap`]. Authors nothing new; the paired membership
/// re-observation proves it.
pub fn run_reissue(
    cli_bin: &Path,
    request: &ReissueRequest,
    timeout: Duration,
) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = match reissue_argv(request) {
        Ok(argv) => argv,
        Err(reason) => {
            return ProvisionOutcome {
                result: ProvisionResult::ExpectedFailure { detail: reason },
                stderr: String::new(),
                code: None,
            };
        }
    };
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `member remove` through the version-matched CLI, with
/// the same version-first, observation-after contract as
/// [`run_bootstrap`]. The caller pairs every path with a registry
/// re-read, socket probes, and a membership re-observation — the
/// removal (or its refusal) shows in the re-observed member count.
pub fn run_remove(cli_bin: &Path, request: &RemoveRequest, timeout: Duration) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = match remove_argv(request) {
        Ok(argv) => argv,
        Err(reason) => {
            return ProvisionOutcome {
                result: ProvisionResult::ExpectedFailure { detail: reason },
                stderr: String::new(),
                code: None,
            };
        }
    };
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `member rotate` through the version-matched CLI, with
/// the same version-first, observation-after contract as
/// [`run_bootstrap`]. Membership unchanged; the paired membership
/// re-observation proves the roster is untouched.
pub fn run_rotate(cli_bin: &Path, request: &RotateRequest, timeout: Duration) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = match rotate_argv(request) {
        Ok(argv) => argv,
        Err(reason) => {
            return ProvisionOutcome {
                result: ProvisionResult::ExpectedFailure { detail: reason },
                stderr: String::new(),
                code: None,
            };
        }
    };
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `member set-owner` through the version-matched CLI, with
/// the same version-first, observation-after contract as
/// [`run_bootstrap`]. The caller pairs every path with a membership
/// re-observation — the handover shows in the re-observed tip.
pub fn run_set_owner(
    cli_bin: &Path,
    request: &SetOwnerRequest,
    timeout: Duration,
) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = match set_owner_argv(request) {
        Ok(argv) => argv,
        Err(reason) => {
            return ProvisionOutcome {
                result: ProvisionResult::ExpectedFailure { detail: reason },
                stderr: String::new(),
                code: None,
            };
        }
    };
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `member list|log|status` read through the version-matched
/// CLI, with the same version-first, observation-after contract as
/// [`run_bootstrap`]. Authors nothing; the report travels as opaque
/// display detail, never parsed — the paired membership
/// re-observation decides what the display says about membership.
pub fn run_member_read(
    cli_bin: &Path,
    request: &MemberReadRequest,
    timeout: Duration,
) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = match member_read_argv(request) {
        Ok(argv) => argv,
        Err(reason) => {
            return ProvisionOutcome {
                result: ProvisionResult::ExpectedFailure { detail: reason },
                stderr: String::new(),
                code: None,
            };
        }
    };
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `export` through the version-matched CLI, with the
/// same version-first, observation-after contract as
/// [`run_bootstrap`]. Offline by construction: no relays, no
/// serving, no FUSE. The caller pairs every path with a registry
/// re-read and a membership re-observation; no path reports drive
/// state. Like the member reads, export opens the keystore
/// directly, so the caller takes the session first — a live owner
/// otherwise refuses with the held-drive exit.
pub fn run_drive_export(
    cli_bin: &Path,
    request: &DriveExportRequest,
    timeout: Duration,
) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = match drive_export_argv(request) {
        Ok(argv) => argv,
        Err(reason) => {
            return ProvisionOutcome {
                result: ProvisionResult::ExpectedFailure { detail: reason },
                stderr: String::new(),
                code: None,
            };
        }
    };
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// Run one `device pairing-request` through the version-matched
/// CLI, with the same version-first, observation-after contract as
/// [`run_bootstrap`]. Stages (or reuses) the pairing secret and
/// writes the public material file; the paired membership
/// re-observation is unchanged by design — no membership is
/// authored here.
pub fn run_pairing_export(
    cli_bin: &Path,
    request: &PairingExportRequest,
    timeout: Duration,
) -> ProvisionOutcome {
    if let Err(mismatch) = check_cli_version(cli_bin, timeout) {
        return ProvisionOutcome {
            result: mismatch,
            stderr: String::new(),
            code: None,
        };
    }
    let argv = match pairing_export_argv(request) {
        Ok(argv) => argv,
        Err(reason) => {
            return ProvisionOutcome {
                result: ProvisionResult::ExpectedFailure { detail: reason },
                stderr: String::new(),
                code: None,
            };
        }
    };
    let output = run_cli(cli_bin, &argv, None, timeout);
    map_exit_output(&output)
}

/// The pairing material text is public (device plus encryption
/// key, no secrets), so over-long stdout is refused rather than
/// truncated: a cut-off display would not match the file.
const MAX_PAIRING_MATERIAL_BYTES: usize = 512;

/// Read this device's pairing material text through the
/// version-matched CLI in display mode (no `out` path): stages (or
/// reuses) the pairing secret and returns the public text for
/// display or copy. No file is written and no membership is
/// authored. Stdout is shape-checked fail-closed — an unexpected
/// shape refuses as incompatible instead of displaying text the
/// owner cannot admit with.
pub fn run_pairing_material(
    cli_bin: &Path,
    request: &PairingMaterialRequest,
    timeout: Duration,
) -> Result<String, BackendError> {
    let bin = match check_cli_version(cli_bin, timeout) {
        Ok(bin) => bin,
        Err(ProvisionResult::VersionMismatch { reason }) => {
            return Err(BackendError::Incompatible { detail: reason });
        }
        Err(other) => {
            return Err(BackendError::Unconfirmed {
                op: "pairing_material".to_string(),
                detail: format!("version check gave no terminal answer: {other:?}"),
            });
        }
    };
    let argv = match pairing_material_argv(request) {
        Ok(argv) => argv,
        Err(reason) => {
            return Err(BackendError::Refused {
                error: WireError {
                    code: WireErrorCode::Malformed,
                    message: reason,
                },
            });
        }
    };
    let output = run_cli(&bin, &argv, None, timeout);
    if output.timed_out || output.code.is_none() {
        return Err(BackendError::Unconfirmed {
            op: "pairing_material".to_string(),
            detail: output.stderr.clone(),
        });
    }
    if !output.status_success {
        return Err(BackendError::Refused {
            error: WireError {
                code: WireErrorCode::Malformed,
                message: format!("pairing material refused: {}", output.stderr.trim()),
            },
        });
    }
    let text = output.stdout.clone();
    if !pairing_material_text_valid(&text) {
        return Err(BackendError::Incompatible {
            detail: "pairing material had an unexpected shape".to_string(),
        });
    }
    Ok(text)
}

/// Fail-closed shape check for display-mode stdout: exactly the
/// two public lines the desktop file flow writes (the desktop
/// never passes a label, so a third line is unexpected here),
/// with the same 64-hex payload check the invite path applies —
/// a non-hex display would fail later at admit instead of
/// refusing here. Bounded so an over-long display refuses whole
/// instead of cutting off mid-line.
fn pairing_material_text_valid(text: &str) -> bool {
    if text.len() > MAX_PAIRING_MATERIAL_BYTES {
        return false;
    }
    let mut lines = text.lines();
    match (lines.next(), lines.next(), lines.next()) {
        (Some(device), Some(key), None) => {
            let device = device.strip_prefix("device ").unwrap_or("");
            let key = key.strip_prefix("encryption-key ").unwrap_or("");
            super::argv::validate_public_hex("device", device).is_ok()
                && super::argv::validate_public_hex("encryption-key", key).is_ok()
        }
        _ => false,
    }
}

#[cfg(test)]
mod display_shape_tests {
    use super::pairing_material_text_valid;

    /// Display accepts exactly the two public lines the desktop
    /// file flow writes: a missing line, a third line, swapped
    /// prefixes, and over-long stdout all refuse whole instead of
    /// showing a cut-off or forged display.
    #[test]
    fn display_mode_accepts_only_the_two_line_material() {
        let device = "device ".to_string() + &"b".repeat(64);
        let key = "encryption-key ".to_string() + &"c".repeat(64);
        assert!(pairing_material_text_valid(&format!("{device}\n{key}\n")));
        assert!(pairing_material_text_valid(&format!("{device}\n{key}")));
        assert!(!pairing_material_text_valid(&format!("{device}\n")));
        assert!(!pairing_material_text_valid(""));
        assert!(!pairing_material_text_valid(&format!(
            "{device}\n{key}\nlabel Field laptop\n"
        )));
        assert!(!pairing_material_text_valid(&format!("{key}\n{device}\n")));
        assert!(!pairing_material_text_valid(
            "not material at all\nnor this\n"
        ));
        // Prefixes alone do not admit: payloads stay 64 hex chars.
        assert!(!pairing_material_text_valid(
            "device zzz\nencryption-key yyy\n"
        ));
        assert!(!pairing_material_text_valid(&format!(
            "device {}\nencryption-key {}\n",
            "b".repeat(63),
            "c".repeat(64)
        )));
        assert!(!pairing_material_text_valid(&"x".repeat(513)));
    }
}
