//! Endpoint-secret lifecycle: generate-once per drive, stable across
//! opens, discontinuity on damage, refusal on I/O failure. Transport
//! identity, not device identity: these tests pin the file behavior,
//! never key material.
use std::path::PathBuf;

use super::endpoint::ServingEndpoint;
use super::identity::{load_or_generate, ENDPOINT_SECRET_FILE};
use super::vault::Vault;

fn secret_dir() -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("wyrd-endpoint-secret-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// First bind mints the secret; a second load reuses it. The file
/// holds exactly the 32 secret bytes.
#[test]
fn first_bind_generates_and_second_load_reuses() {
    let dir = secret_dir();
    let first = load_or_generate(&dir).unwrap();
    let bytes = std::fs::read(dir.join(ENDPOINT_SECRET_FILE)).unwrap();
    assert_eq!(bytes.len(), 32, "the file holds exactly the secret bytes");
    assert_eq!(bytes, first.to_bytes(), "the file holds this secret");
    let second = load_or_generate(&dir).unwrap();
    assert_eq!(
        first.public(),
        second.public(),
        "a second load reuses the minted identity"
    );
}

/// Two sequential opens of the same drive bind the same endpoint id:
/// the restart path keeps the announced transport identity.
#[test]
fn reopened_serving_endpoint_keeps_its_identity() {
    let dir = secret_dir();
    let vault = Vault::open(&dir).unwrap();
    let first = ServingEndpoint::open_loopback(&vault, &dir).unwrap();
    let first_id = first.addr().id;
    first.shutdown(std::time::Duration::from_secs(10)).unwrap();
    let reopened = ServingEndpoint::open_loopback(&vault, &dir).unwrap();
    assert_eq!(
        reopened.addr().id,
        first_id,
        "a reopened endpoint keeps the persisted transport identity"
    );
    reopened
        .shutdown(std::time::Duration::from_secs(10))
        .unwrap();
}

/// A truncated secret is an identity discontinuity: logged, replaced
/// once, and the replacement is stable from then on.
#[test]
fn corrupt_secret_is_a_logged_discontinuity_not_a_reuse() {
    let dir = secret_dir();
    std::fs::write(dir.join(ENDPOINT_SECRET_FILE), b"too short").unwrap();
    let secret = load_or_generate(&dir).unwrap();
    let bytes = std::fs::read(dir.join(ENDPOINT_SECRET_FILE)).unwrap();
    assert_eq!(bytes.len(), 32, "the discontinuity replaces the damage");
    assert_eq!(bytes, secret.to_bytes());
    let again = load_or_generate(&dir).unwrap();
    assert_eq!(
        secret.public(),
        again.public(),
        "the replacement identity is stable from then on"
    );
}

/// A path the read cannot open fails startup instead of silently
/// rotating identity: a secret-shaped directory is an I/O error, not
/// a missing file.
#[test]
fn unreadable_secret_path_fails_instead_of_rotating() {
    let dir = secret_dir();
    std::fs::create_dir_all(dir.join(ENDPOINT_SECRET_FILE)).unwrap();
    let error = load_or_generate(&dir).unwrap_err();
    assert!(
        error.kind() != std::io::ErrorKind::NotFound,
        "a blocked secret path must error, never generate: {error:?}"
    );
    assert!(
        !dir.join(ENDPOINT_SECRET_FILE).is_file(),
        "a refused startup must not leave a rotated secret behind"
    );
}

/// Owner-only file mode on creation, independent of a loose umask.
#[cfg(unix)]
#[test]
fn secret_file_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = secret_dir();
    load_or_generate(&dir).unwrap();
    let mode = std::fs::metadata(dir.join(ENDPOINT_SECRET_FILE))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(
        mode, 0o600,
        "the secret file is owner-only, not umask-shaped"
    );
}
