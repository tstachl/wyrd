//! Commit-boundary tests for store-backed bootstrap. The service-
//! context proof cannot be faked by a GUI-side readback, so these
//! pin which provisioning outcomes may record the `os-store` backend.

use super::tests_harness::TempDir;
use super::*;
use crate::commands::bootstrap::{commit_os_store_backend, may_record_os_store};
use wyrd_daemon::bootstrap::{ProvisionFailureKind, ProvisionState, RegistryEntry, ServiceMode};

fn entry() -> RegistryEntry {
    RegistryEntry {
        name: "alpha".to_string(),
        drive_dir: PathBuf::from("/drives/alpha"),
        relays: vec!["relay://test".to_string()],
        service: "drive-alpha".to_string(),
        mode: ServiceMode::Vault,
        mountpoint: None,
    }
}

fn verified() -> ProvisionState {
    ProvisionState::VerifiedAvailable {
        entry: entry(),
        skipped: vec![],
    }
}

fn unavailable() -> ProvisionState {
    ProvisionState::RegisteredButUnavailable {
        entry: entry(),
        kind: ProvisionFailureKind::VerifySocket,
        reason: "verify-socket: owner.sock never appeared".to_string(),
        skipped: vec![],
    }
}

fn incomplete() -> ProvisionState {
    ProvisionState::ProvisioningIncomplete {
        stage: "initialize",
        kind: ProvisionFailureKind::Initialize,
        reason: "engine failed".to_string(),
    }
}

fn config_path(temp: &TempDir) -> PathBuf {
    temp.0.join("default.toml")
}

fn relays() -> Vec<String> {
    vec!["relay://test".to_string()]
}

#[test]
fn managed_recording_needs_a_service_context_verification() {
    assert!(may_record_os_store(true, &verified()));
    assert!(!may_record_os_store(true, &unavailable()));
    assert!(!may_record_os_store(true, &incomplete()));
    // No manager means no service context to probe: the
    // operator-supervised behavior is unchanged.
    assert!(may_record_os_store(false, &verified()));
    assert!(may_record_os_store(false, &unavailable()));
    assert!(!may_record_os_store(false, &incomplete()));
}

#[test]
fn an_unverified_managed_create_refuses_and_records_nothing() {
    let temp = TempDir::new();
    let path = config_path(&temp);
    let error = commit_os_store_backend(unavailable(), &path, &relays(), "wyrd-drive-alpha", true)
        .expect_err("an unverified owner cannot adopt the store backend");
    match error {
        CliError::Usage(reason) => {
            assert!(reason.contains("wyrd-drive-alpha"), "{reason}");
            assert!(reason.contains("service context"), "{reason}");
            assert!(reason.contains("nothing was written"), "{reason}");
            assert!(reason.contains("Re-run bootstrap"), "{reason}");
        }
        other => panic!("a store-context failure must be a usage error: {other:?}"),
    }
    assert!(
        !path.exists(),
        "no configuration may claim os-store without service-context proof"
    );
}

#[test]
fn a_verified_managed_create_records_the_store_backend() {
    let temp = TempDir::new();
    let path = config_path(&temp);
    commit_os_store_backend(verified(), &path, &relays(), "wyrd-drive-alpha", true)
        .expect("a verified owner adopts the store backend");
    let text = fs::read_to_string(&path).expect("bootstrap records a config");
    assert!(
        text.contains("credential_backend = \"os-store\""),
        "the config names the backend: {text}"
    );
    assert!(text.contains("wyrd-drive-alpha"), "{text}");
    assert!(
        !text.contains("identity_file") && !text.contains("passphrase_file"),
        "no file path survives beside the store backend: {text}"
    );
}

#[test]
fn an_unmanaged_unavailable_create_keeps_its_legacy_config() {
    let temp = TempDir::new();
    let path = config_path(&temp);
    let error = commit_os_store_backend(unavailable(), &path, &relays(), "wyrd-drive-alpha", false)
        .expect_err("the unavailable report still surfaces");
    match error {
        CliError::Usage(reason) => {
            assert!(reason.contains("registered but unavailable"), "{reason}")
        }
        other => panic!("the legacy report must survive: {other:?}"),
    }
    let text = fs::read_to_string(&path).expect("the operator-supervised config is recorded");
    assert!(
        text.contains("credential_backend = \"os-store\""),
        "later runs resolve the backend they adopted: {text}"
    );
}

#[test]
fn an_incomplete_create_never_records_a_backend() {
    for manage_service in [true, false] {
        let temp = TempDir::new();
        let path = config_path(&temp);
        commit_os_store_backend(
            incomplete(),
            &path,
            &relays(),
            "wyrd-drive-alpha",
            manage_service,
        )
        .expect_err("an incomplete run is not a success");
        assert!(
            !path.exists(),
            "an incomplete run never writes a half-adopted config"
        );
    }
}

#[test]
fn socket_absence_maps_to_the_pending_exit_only_where_consent_can_wait() {
    use crate::commands::bootstrap::provision_permission_pending;

    assert!(provision_permission_pending(
        ProvisionFailureKind::VerifySocketAbsent,
        true,
        true
    ));
    // No manager means no owner was launched: an absent socket is
    // an operator-supervised outcome, never a pending consent wait.
    assert!(!provision_permission_pending(
        ProvisionFailureKind::VerifySocketAbsent,
        true,
        false
    ));
    assert!(!provision_permission_pending(
        ProvisionFailureKind::VerifySocketAbsent,
        false,
        true
    ));
    // A socket that answered but did not verify is a definite
    // failure, never a pending prompt — on any platform.
    assert!(!provision_permission_pending(
        ProvisionFailureKind::VerifySocket,
        true,
        true
    ));
    assert!(!provision_permission_pending(
        ProvisionFailureKind::Initialize,
        true,
        true
    ));
}

#[test]
fn a_bootstrap_socket_wait_reports_an_actionable_pending_exit() {
    use crate::commands::bootstrap::report_bootstrap;

    let mut report = unavailable();
    if let ProvisionState::RegisteredButUnavailable { kind, .. } = &mut report {
        *kind = ProvisionFailureKind::VerifySocketAbsent;
    }
    let error = report_bootstrap(report, true).expect_err("an unobserved socket never verifies");
    let expected = if cfg!(target_os = "macos") {
        crate::EXIT_PROVISION_PERMISSION_PENDING
    } else {
        2
    };
    assert_eq!(error.exit_code(), expected);
    if cfg!(target_os = "macos") {
        assert!(error.to_string().contains("accept the request"), "{error}");
    }

    // A definite socket answer stays a plain failure everywhere.
    assert_eq!(
        report_bootstrap(unavailable(), true)
            .unwrap_err()
            .exit_code(),
        2
    );

    // `--no-service` never launches an owner, so the same absent
    // socket is the documented usage failure on every platform.
    let mut unmanaged = unavailable();
    if let ProvisionState::RegisteredButUnavailable { kind, .. } = &mut unmanaged {
        *kind = ProvisionFailureKind::VerifySocketAbsent;
    }
    let error = report_bootstrap(unmanaged, false).expect_err("no owner verifies");
    assert_eq!(error.exit_code(), 2);
    assert!(matches!(error, crate::CliError::Usage(_)), "{error}");
}
