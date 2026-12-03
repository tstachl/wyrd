//! Per-drive serving endpoint identity: the iroh transport key's
//! secret half, persisted in the drive directory so the endpoint id
//! survives owner restarts. Transport identity, not device identity:
//! it names a dialable endpoint, never a participant, and rotating it
//! touches no membership or device key.
//!
//! The owner holds the store lock through composition, so generation
//! runs single-writer in production; the claim loop below still adopts
//! a concurrent winner rather than forking a second identity, and
//! gives up loudly instead of diverging silently.
use std::path::Path;

use iroh::SecretKey;

/// Drive-directory file holding the 32-byte endpoint secret.
pub(crate) const ENDPOINT_SECRET_FILE: &str = "endpoint.secret";

/// Load the drive's endpoint secret, minting it on first serving bind.
/// Missing file generates once; a corrupt file is an identity
/// discontinuity (logged without key material, replaced once); a
/// read failure that is neither missing nor corrupt refuses startup
/// rather than silently rotating identity — a transient I/O error
/// must never invalidate every peer's recorded route.
pub(crate) fn load_or_generate(drive_dir: &Path) -> std::io::Result<SecretKey> {
    let path = drive_dir.join(ENDPOINT_SECRET_FILE);
    match std::fs::read(&path) {
        Ok(bytes) => match parse(&bytes) {
            Some(secret) => Ok(secret),
            None => {
                tracing::warn!(
                    file = ENDPOINT_SECRET_FILE,
                    len = bytes.len(),
                    "endpoint secret unreadable; treating as an identity discontinuity"
                );
                replace_once(drive_dir)
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => claim(drive_dir),
        Err(error) => Err(error),
    }
}

/// Parse persisted bytes into a secret. Length plus key construction:
/// anything else is damage, not an identity.
fn parse(bytes: &[u8]) -> Option<SecretKey> {
    if bytes.len() != 32 {
        return None;
    }
    let raw: [u8; 32] = bytes.try_into().ok()?;
    Some(SecretKey::from_bytes(&raw))
}

/// Generate a fresh secret and replace the file atomically (temp +
/// fsync + rename at owner-only mode). Only the discontinuity path
/// calls this: first bind goes through [`claim`].
fn replace_once(drive_dir: &Path) -> std::io::Result<SecretKey> {
    let secret = SecretKey::generate();
    crate::durable::atomic_write_mode(
        drive_dir,
        ENDPOINT_SECRET_FILE,
        &secret.to_bytes(),
        crate::durable::SECRET_FILE_MODE,
    )?;
    Ok(secret)
}

/// First-bind claim: generate, publish atomically, then read back and
/// adopt a concurrent winner if one landed after our write. Bounded:
/// contention that never converges fails startup rather than forking
/// a second live identity.
fn claim(drive_dir: &Path) -> std::io::Result<SecretKey> {
    let ours = SecretKey::generate();
    crate::durable::atomic_write_mode(
        drive_dir,
        ENDPOINT_SECRET_FILE,
        &ours.to_bytes(),
        crate::durable::SECRET_FILE_MODE,
    )?;
    let ours_bytes = ours.to_bytes();
    for _ in 0..3 {
        match std::fs::read(drive_dir.join(ENDPOINT_SECRET_FILE)) {
            Ok(bytes) if bytes == ours_bytes => return Ok(ours),
            Ok(bytes) => match parse(&bytes) {
                Some(winner) => return Ok(winner),
                None => {
                    tracing::warn!(
                        file = ENDPOINT_SECRET_FILE,
                        "concurrent endpoint-secret claim left unreadable bytes; retrying"
                    );
                    continue;
                }
            },
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::other(
        "endpoint secret claim did not converge; refusing to fork transport identity",
    ))
}
