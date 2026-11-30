//! In-process stand-in for the OS credential store, used only in
//! test builds (`cfg(test)` here, or the `test-store` feature for
//! downstream crates' tests).
//!
//! It serves the same [`CredentialLoader`] commit boundary as the
//! platform backend: existence guard on provisioning, canonical
//! encoding, and a read-back through the production decoder before
//! any write reports success. Items live in a process-global map of
//! zeroized blobs; nothing touches Keychain, Secret Service, or
//! the operator's keychain. Each nextest case runs in its own
//! process, so the map is private to one test.
//!
//! Production builds have neither `cfg(test)` nor the feature, so
//! this module is absent and [`super::OsStoreBackend`] always
//! reaches the real store. Tests that deliberately exercise the
//! real store opt out through `WYRD_TEST_REAL_OS_STORE=1`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use zeroize::Zeroizing;

use super::{
    decode_stored_value, encode_stored_value, CredentialError, CredentialSubject, LoadedCredential,
};

type ItemMap = Mutex<HashMap<String, Zeroizing<String>>>;

static ITEMS: OnceLock<ItemMap> = OnceLock::new();

fn items() -> &'static ItemMap {
    ITEMS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock() -> std::sync::MutexGuard<'static, HashMap<String, Zeroizing<String>>> {
    // A poisoned lock means a previous test panicked while holding
    // the map. Recovering the data keeps one failed case from
    // wedging every later case in the same process.
    items()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn subject(account: &str) -> CredentialSubject {
    CredentialSubject::Account {
        account: account.to_owned(),
    }
}

fn missing(account: &str) -> CredentialError {
    CredentialError::Missing {
        subject: subject(account),
        detail: format!("OS credential-store test item for account {account} is absent"),
    }
}

fn invalid(account: &str, detail: impl Into<String>) -> CredentialError {
    CredentialError::Invalid {
        subject: subject(account),
        detail: detail.into(),
    }
}

/// Read one item through the production decoder, so a corrupt blob
/// is refused with the same taxonomy as the platform backend.
pub(super) fn load(account: &str) -> Result<LoadedCredential, CredentialError> {
    let blob = lock()
        .get(account)
        .map(|stored| Zeroizing::new(stored.as_str().to_owned()))
        .ok_or_else(|| missing(account))?;
    decode_stored_value(account, &blob)
}

/// Compare a freshly written item through the production reader
/// before reporting success — the same commit boundary the platform
/// backend uses, never a write-only success.
fn verify(account: &str, material: &LoadedCredential) -> Result<(), CredentialError> {
    let loaded = load(account)?;
    if loaded.identity.device_id() != material.identity.device_id()
        || loaded.passphrase.as_deref() != material.passphrase.as_deref()
    {
        return Err(invalid(
            account,
            format!(
                "test-store item for account {account} did not read back: refusing unverified success"
            ),
        ));
    }
    Ok(())
}

/// Provision a fresh item: refuse where one already exists, write,
/// then read back through the production decoder.
pub(super) fn store(account: &str, material: &LoadedCredential) -> Result<(), CredentialError> {
    let blob = encode_stored_value(account, &material.identity, material.passphrase.as_ref())?;
    let mut map = lock();
    if map.contains_key(account) {
        return Err(invalid(
            account,
            format!(
                "test-store item for account {account} already exists: replace, never re-provision"
            ),
        ));
    }
    map.insert(account.to_owned(), blob);
    drop(map);
    verify(account, material)
}

/// Replace (or create) one item under the same read-back boundary.
pub(super) fn replace(account: &str, material: &LoadedCredential) -> Result<(), CredentialError> {
    let blob = encode_stored_value(account, &material.identity, material.passphrase.as_ref())?;
    lock().insert(account.to_owned(), blob);
    verify(account, material)
}

/// Delete one item, then prove the removal with a read-back.
pub(super) fn delete(account: &str) -> Result<(), CredentialError> {
    let removed = lock().remove(account);
    if removed.is_none() {
        return Err(missing(account));
    }
    match load(account) {
        Err(CredentialError::Missing { .. }) => Ok(()),
        Err(error) => Err(invalid(
            account,
            format!("test-store item for account {account} is removed but unverifiable: {error}"),
        )),
        Ok(_) => Err(invalid(
            account,
            format!("test-store item for account {account} is still present after deletion"),
        )),
    }
}
