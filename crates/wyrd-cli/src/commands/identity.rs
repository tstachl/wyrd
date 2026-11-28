//! First-run identity onboarding: generate and verify the device's
//! credential files. The desktop calls in through its constrained CLI
//! adapter with paths only; secrets never travel as argv contents.
//!
//! - `generate` mints a fresh identity secret (CSPRNG, scalar-validated)
//!   plus a generated passphrase (120-bit, chunked unambiguous
//!   alphabet), writes both files (new parent dirs 0700, existing
//!   parents untouched, no user-planted symlink parent, 0600 files,
//!   O_NOFOLLOW,
//!   never overwrite), and prints the passphrase on stdout — the single
//!   line the desktop displays for write-down. Nothing else goes to
//!   stdout, so the adapter captures verbatim.
//! - `verify` runs the production hardened reader over both files
//!   (owner-only, no symlinks, bounded, identity format + UTF-8
//!   passphrase) and exits 0/2. Stderr is opaque display detail;
//!   only the exit code decides.
//!
//! Fail-closed on non-Unix: the credential reader the verification
//! reuses is Unix-only, so generation refuses there too — Windows is
//! out of v0.4 entirely.

use std::path::{Path, PathBuf};

use wyrd_sync::keys::DeviceIdentitySecret;
use zeroize::Zeroizing;

use crate::credentials::{read_identity, read_secret_file};
#[cfg(unix)]
use crate::credentials::{REASON_PARENT_NOT_DIR, REASON_PARENT_SYMLINK};
use crate::CliError;

/// Unambiguous alphabet: lowercase Crockford without I/L/O/U — 32
/// chars, 5 bits each, no look-alikes (no 0/O, 1/I/L). Display and
/// file share the chunked form, so a transcribed backup matches.
const PASSPHRASE_ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// Generated passphrase body: 24 chars = 120 bits, chunked 6-6-6-6.
const PASSPHRASE_CHARS: usize = 24;
const PASSPHRASE_GROUP: usize = 6;

/// Mint one generated passphrase: 120-bit CSPRNG through the audited
/// `getrandom` substrate (via `DeviceIdentitySecret::generate`'s
/// retry discipline — scalar validity is irrelevant here, but the
/// randomness source is the same audited one). Modulo bias is
/// negligible at 32-way division of a uniform byte (256 = 8 × 32),
/// so `% 32` is exact. Held in `Zeroizing`: the text scrubs on drop.
fn mint_passphrase() -> Result<Zeroizing<String>, CliError> {
    let mut body = Zeroizing::new(String::with_capacity(PASSPHRASE_CHARS + 3));
    let mut buf = Zeroizing::new([0u8; 32]);
    let mut produced = 0usize;
    while produced < PASSPHRASE_CHARS {
        getrandom::getrandom(&mut *buf).map_err(|_| {
            CliError::Usage(
                "secure randomness unavailable: cannot generate a passphrase".to_string(),
            )
        })?;
        for byte in buf.iter().copied() {
            if produced >= PASSPHRASE_CHARS {
                break;
            }
            let idx = (byte % 32) as usize;
            if produced > 0 && produced.is_multiple_of(PASSPHRASE_GROUP) {
                body.push('-');
            }
            body.push(PASSPHRASE_ALPHABET[idx] as char);
            produced += 1;
        }
    }
    Ok(body)
}

/// Parent directory: missing components are created 0700, existing
/// components are left untouched, and no component may be a
/// user-planted symlink. Component-wise creation is needed because
/// `create_dir_all` and `set_permissions` both follow a symlink at an
/// ancestor: one planted before provisioning would otherwise redirect
/// both the chmod and the credential write into another directory.
/// Root-owned symlinks are the OS layout (macOS `/var` points at
/// `/private/var`) and are followed without being chmodded. Fails
/// closed on non-Unix like the reader.
#[cfg(unix)]
pub(crate) fn ensure_parent(dir: &Path) -> Result<(), CliError> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) else {
        return Ok(());
    };
    let mut current = PathBuf::new();
    for component in parent.components() {
        current.push(component.as_os_str());
        match std::fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                if metadata.uid() != 0 {
                    return Err(CliError::Credential {
                        path: current,
                        reason: REASON_PARENT_SYMLINK,
                    });
                }
                // A system-owned link is part of the OS path layout:
                // follow it for the next component, but never chmod
                // or create through it as a parent of this run.
                let is_dir = std::fs::metadata(&current)
                    .map(|target| target.is_dir())
                    .unwrap_or(false);
                if !is_dir {
                    return Err(CliError::Credential {
                        path: current,
                        reason: REASON_PARENT_NOT_DIR,
                    });
                }
            }
            Ok(metadata) if !metadata.is_dir() => {
                return Err(CliError::Credential {
                    path: current,
                    reason: REASON_PARENT_NOT_DIR,
                });
            }
            Ok(_) => {} // An existing directory keeps its own mode.
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                let mut builder = std::fs::DirBuilder::new();
                builder.mode(0o700);
                builder.create(&current).map_err(|source| CliError::Io {
                    path: current.clone(),
                    source,
                })?;
                // A symlink planted in the create window must not
                // become the parent we then chmod and write into.
                let metadata =
                    std::fs::symlink_metadata(&current).map_err(|source| CliError::Io {
                        path: current.clone(),
                        source,
                    })?;
                if metadata.file_type().is_symlink() {
                    return Err(CliError::Credential {
                        path: current,
                        reason: REASON_PARENT_SYMLINK,
                    });
                }
                std::fs::set_permissions(&current, std::fs::Permissions::from_mode(0o700))
                    .map_err(|source| CliError::Io {
                        path: current.clone(),
                        source,
                    })?;
            }
            Err(source) => {
                return Err(CliError::Io {
                    path: current,
                    source,
                });
            }
        }
    }
    Ok(())
}

/// fsync the parent directory so a fresh directory entry is durable
/// before the caller reports success. The file fsync in `write_new`
/// orders the bytes; this orders the name. Best-effort where there
/// is nothing to report (rollback), hard-error on the commit path.
#[cfg(unix)]
pub(crate) fn fsync_parent(path: &Path) -> Result<(), CliError> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
    let Some(dir) = parent else {
        return Ok(());
    };
    let handle = std::fs::File::open(dir).map_err(|source| CliError::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    handle.sync_all().map_err(|source| CliError::Io {
        path: dir.to_path_buf(),
        source,
    })
}

/// A unique scratch sibling per attempt, so a torn run cannot leave a
/// name that blocks the next provisioning attempt.
#[cfg(unix)]
static NEXT_CREDENTIAL_TEMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Write one credential file through a 0600 temp sibling and commit it
/// with a **no-replace** link. The final path appears only when every
/// write, fsync and chmod has succeeded, so a failure at any earlier
/// step leaves no truncated credential behind and a retry starts clean.
/// Presence of the target is a usage error (the desktop's Repair state),
/// never a silent replace — `hard_link` is the atomic no-replace gate,
/// not `rename`, which would overwrite an existing credential.
/// The commit is injectable so failure-injection tests can exercise the
/// boundary without a real ENOSPC.
#[cfg(unix)]
fn write_new_with(
    path: &Path,
    bytes: &[u8],
    commit: impl FnOnce(&Path, &Path) -> Result<(), CliError>,
    sync_final: impl FnOnce(&Path) -> Result<(), CliError>,
) -> Result<(), CliError> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let already_exists = || {
        CliError::Usage(format!(
            "credential file {} already exists: refusing to overwrite (choose Repair to inspect it)",
            path.display()
        ))
    };
    if std::fs::symlink_metadata(path).is_ok() {
        return Err(already_exists());
    }
    let nonce = NEXT_CREDENTIAL_TEMP.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let temp = path.with_extension(format!("new-tmp-{}-{}", std::process::id(), nonce));
    // A stale sibling from a killed run must not collide with the
    // create_new below; a fresh nonce normally makes this a no-op.
    match std::fs::remove_file(&temp) {
        Ok(()) => {}
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(CliError::Io {
                path: temp.clone(),
                source,
            });
        }
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW | libc::O_CLOEXEC);
    options.mode(0o600);
    let mut published = false;
    let outcome = (|| {
        let mut file = options.open(&temp).map_err(|source| CliError::Io {
            path: temp.clone(),
            source,
        })?;
        use std::io::Write;
        file.write_all(bytes).map_err(|source| CliError::Io {
            path: temp.clone(),
            source,
        })?;
        file.sync_all().map_err(|source| CliError::Io {
            path: temp.clone(),
            source,
        })?;
        drop(file);
        std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600)).map_err(
            |source| CliError::Io {
                path: temp.clone(),
                source,
            },
        )?;
        // Order the temp's directory entry before it becomes the
        // credential name; the commit then orders the final name.
        fsync_parent(&temp)?;
        commit(&temp, path)?;
        published = true;
        sync_final(path)
    })();
    // The final name is a hard link, so dropping the scratch name
    // cannot remove the credential. Do it on both paths: a failure
    // must not strand a temp, and a success must not leave litter.
    let _ = std::fs::remove_file(&temp);
    if outcome.is_err() && published {
        // The link we just made is the only thing at the final name.
        // A failure after publication must not leave a half-committed
        // credential for the caller to roll back only half of.
        let _ = std::fs::remove_file(path);
        let _ = fsync_parent(path);
    }
    outcome
}

/// Write one credential file: the no-replace commit is a hard link
/// from the temp sibling, which fails with `AlreadyExists` if the
/// target appeared after the presence check.
#[cfg(unix)]
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> Result<(), CliError> {
    write_new_with(
        path,
        bytes,
        |temp, path| {
            std::fs::hard_link(temp, path).map_err(|source| {
            if source.kind() == std::io::ErrorKind::AlreadyExists {
                CliError::Usage(format!(
                    "credential file {} already exists: refusing to overwrite (choose Repair to inspect it)",
                    path.display()
                ))
            } else {
                CliError::Io {
                    path: path.to_path_buf(),
                    source,
                }
            }
        })
        },
        fsync_parent,
    )
}

/// Overwrite one credential file atomically: write the bytes to a
/// fresh temporary sibling (never overwrite, never follow a
/// symlink, owner-only like [`write_new`]), fsync it, then rename
/// over the target and fsync the parent. A crash leaves the old
/// item or the new one, never a torn file — the same atomicity the
/// loader's commit boundary rests on. Creates the item where none
/// exists, so replacement upserts. The temporary name carries the
/// process id; a stale sibling from a killed run is cleaned up
/// before writing.
#[cfg(unix)]
pub(crate) fn overwrite_file(path: &Path, bytes: &[u8]) -> Result<(), CliError> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let temp = path.with_extension(format!("replace-tmp-{}", std::process::id()));
    // A stale sibling from a killed run must not collide: remove it
    // first (missing is fine — nothing to clean), then create_new.
    match std::fs::remove_file(&temp) {
        Ok(()) => {}
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(CliError::Io {
                path: temp.clone(),
                source,
            });
        }
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW | libc::O_CLOEXEC);
    options.mode(0o600);
    let outcome = (|| {
        let mut file = options.open(&temp).map_err(|source| CliError::Io {
            path: temp.clone(),
            source,
        })?;
        use std::io::Write;
        file.write_all(bytes).map_err(|source| CliError::Io {
            path: temp.clone(),
            source,
        })?;
        file.sync_all().map_err(|source| CliError::Io {
            path: temp.clone(),
            source,
        })?;
        drop(file);
        std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600)).map_err(
            |source| CliError::Io {
                path: temp.clone(),
                source,
            },
        )?;
        std::fs::rename(&temp, path).map_err(|source| CliError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        fsync_parent(path)
    })();
    if outcome.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    outcome
}

/// Generate both credential files and print the passphrase on stdout.
pub(crate) fn generate(identity_file: PathBuf, passphrase_file: PathBuf) -> Result<(), CliError> {
    #[cfg(not(unix))]
    {
        let _ = (&identity_file, &passphrase_file);
        return Err(CliError::Usage(
            "identity generation is only implemented on Unix".to_string(),
        ));
    }
    #[cfg(unix)]
    {
        ensure_parent(&identity_file)?;
        ensure_parent(&passphrase_file)?;
        let (raw, _secret) = generate_scalar()?;
        // Raw 32 bytes: the production reader accepts raw or hex, and
        // raw keeps the file exactly the keystore expects. Both the
        // bytes and the wrapper scrub on drop at scope end.
        let passphrase = mint_passphrase()?;
        // Identity first, then passphrase: the file fsync plus the
        // parent-directory fsync in `write_new` make the order
        // durable — a crash between the two leaves the Repair state
        // (identity without passphrase), never a passphrase pointing
        // at nothing.
        write_new(&identity_file, &raw[..])?;
        let outcome = write_new(&passphrase_file, passphrase.as_bytes());
        if outcome.is_err() {
            let _ = std::fs::remove_file(&identity_file);
            let _ = fsync_parent(&identity_file);
            return outcome;
        }
        // The single stdout line: the desktop captures verbatim for
        // write-down. Nothing else may go to stdout on this path.
        print!("{}", passphrase.as_str());
        Ok(())
    }
}

/// Mint one generated passphrase for display: writes nothing.
pub(crate) fn new_passphrase() -> Result<(), CliError> {
    let passphrase = mint_passphrase()?;
    print!("{}", passphrase.as_str());
    Ok(())
}

/// Commit both credential files: the passphrase arrives on stdin (one
/// line — the onboarding pipe, never argv), the identity secret is
/// generated in-process and never leaves it. Writes owner-only, never
/// overwrite; identity first, passphrase second, with rollback of the
/// identity when the passphrase write fails.
pub(crate) fn commit(identity_file: PathBuf, passphrase_file: PathBuf) -> Result<(), CliError> {
    #[cfg(not(unix))]
    {
        let _ = (&identity_file, &passphrase_file);
        return Err(CliError::Usage(
            "identity commit is only implemented on Unix".to_string(),
        ));
    }
    #[cfg(unix)]
    {
        let passphrase = read_stdin_bounded(std::io::stdin().lock())?;
        validate_passphrase(&passphrase)?;
        ensure_parent(&identity_file)?;
        ensure_parent(&passphrase_file)?;
        let (raw, _secret) = generate_scalar()?;
        write_new(&identity_file, &raw[..])?;
        let outcome = write_new(&passphrase_file, passphrase.as_bytes());
        if outcome.is_err() {
            let _ = std::fs::remove_file(&identity_file);
            let _ = fsync_parent(&identity_file);
            return outcome;
        }
        Ok(())
    }
}

/// Read the commit passphrase from a reader, bounded like the
/// credential reader (4096 bytes): a hostile or corrupt pipe cannot
/// exhaust memory before validation refuses it. One trailing newline
/// is the line discipline, not part of the passphrase. Over-long
/// input refuses here, before validation and before anything is
/// written.
fn read_stdin_bounded(reader: impl std::io::Read) -> Result<Zeroizing<String>, CliError> {
    use std::io::Read;
    let mut text = Zeroizing::new(String::new());
    reader
        .take((MAX_PASSPHRASE_BYTES + 1) as u64)
        .read_to_string(&mut text)
        .map_err(|source| CliError::Io {
            path: PathBuf::from("<stdin>"),
            source,
        })?;
    if text.len() > MAX_PASSPHRASE_BYTES {
        return Err(CliError::Usage(
            "passphrase exceeds the 4096-byte size limit".to_string(),
        ));
    }
    let stripped = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(&text);
    Ok(Zeroizing::new(stripped.to_owned()))
}

/// Passphrase bounds, mirrored by the desktop pre-check: 12 chars
/// minimum (the UI states the same floor), 4096 bytes maximum like
/// the credential reader, no line breaks (one trailing newline is
/// stripped on input, never stored). Empty, short, overlong, and
/// multi-line inputs refuse before anything is written.
const MAX_PASSPHRASE_BYTES: usize = 4096;

fn validate_passphrase(passphrase: &str) -> Result<(), CliError> {
    if passphrase.chars().count() < 12 {
        return Err(CliError::Usage(
            "passphrase must be at least 12 characters".to_string(),
        ));
    }
    if passphrase.len() > MAX_PASSPHRASE_BYTES {
        return Err(CliError::Usage(
            "passphrase exceeds the 4096-byte size limit".to_string(),
        ));
    }
    if passphrase.contains('\n') || passphrase.contains('\r') {
        return Err(CliError::Usage(
            "passphrase must not contain line breaks".to_string(),
        ));
    }
    Ok(())
}
/// Verify both files through the production hardened reader.
pub(crate) fn verify(identity_file: PathBuf, passphrase_file: PathBuf) -> Result<(), CliError> {
    let _identity = read_identity(&identity_file)?;
    let passphrase_bytes = read_secret_file(&passphrase_file)?;
    if std::str::from_utf8(&passphrase_bytes).is_err() {
        return Err(CliError::Usage(
            "passphrase file must contain UTF-8 text".to_string(),
        ));
    }
    Ok(())
}

/// Generate one identity scalar with its raw bytes: random
/// CSPRNG bytes validated through `from_bytes` (same gate as
/// `DeviceIdentitySecret::generate`), retrying the negligible
/// non-scalar fraction. The bytes ride in `Zeroizing` beside the
/// wrapper; both scrub on drop.
fn generate_scalar() -> Result<(Zeroizing<[u8; 32]>, DeviceIdentitySecret), CliError> {
    loop {
        let mut raw = Zeroizing::new([0u8; 32]);
        getrandom::getrandom(&mut *raw)
            .map_err(|_| CliError::Usage("secure randomness unavailable".to_string()))?;
        if let Ok(secret) = DeviceIdentitySecret::from_bytes(*raw) {
            return Ok((raw, secret));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Alphabet pins: 32 unambiguous chars, no look-alikes.
    #[test]
    fn alphabet_is_32_unambiguous_chars() {
        assert_eq!(PASSPHRASE_ALPHABET.len(), 32);
        // Ambiguous pairs are split: 0 stays because O is gone, 1
        // stays because I/L are gone. Ban the letter halves (both
        // cases) plus U (excluded to hold 32 chars).
        for banned in ['o', 'i', 'l', 'u', 'O', 'I', 'L', 'U'] {
            assert!(
                !PASSPHRASE_ALPHABET.contains(&(banned as u8)),
                "alphabet must not contain {banned:?}"
            );
        }
    }

    /// Format pins: 24 chars + 3 dashes, grouped 6-6-6-6, 120 bits.
    #[test]
    fn passphrase_format_is_chunked_120_bits() {
        let phrase = mint_passphrase().unwrap();
        let text = phrase.as_str();
        let parts: Vec<&str> = text.split('-').collect();
        assert_eq!(parts.len(), 4, "four groups: {text}");
        for part in &parts {
            assert_eq!(part.len(), 6, "six chars per group: {text}");
            for ch in part.chars() {
                assert!(
                    PASSPHRASE_ALPHABET.contains(&(ch as u8)),
                    "charset violation {ch:?} in {text}"
                );
            }
        }
        assert_eq!(text.len(), PASSPHRASE_CHARS + 3);
    }

    /// Uniqueness smoke: two mints differ (CSPRNG, not a counter).
    #[test]
    fn passphrases_differ() {
        assert_ne!(mint_passphrase().unwrap(), mint_passphrase().unwrap());
    }

    /// Round-trip through temp files: generate writes 0600 files the
    /// production reader accepts, and refuses to overwrite.
    #[test]
    fn generate_verify_round_trip() {
        let dir = std::env::temp_dir().join(format!("wyrd-identity-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let identity = dir.join("identity");
        let passphrase = dir.join("passphrase");
        generate(identity.clone(), passphrase.clone()).unwrap();
        verify(identity.clone(), passphrase.clone()).unwrap();
        // Never overwrite: second generate refuses.
        assert!(generate(identity.clone(), passphrase.clone()).is_err());
        // Permissions: owner-only.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&identity).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "identity file mode");
            let mode = std::fs::metadata(&passphrase).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "passphrase file mode");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Floor pins: 11 chars refuse, 12 pass, overlong and
    /// line-break inputs refuse — all before anything is written.
    #[test]
    fn passphrase_floor_is_12_chars() {
        assert!(validate_passphrase("short-11-ch").is_err());
        assert!(validate_passphrase("exactly-12ch").is_ok());
        assert!(validate_passphrase(&"x".repeat(4097)).is_err());
        assert!(validate_passphrase("twelve-chars\n").is_err());
        assert!(validate_passphrase("twelve-chars\r\n").is_err());
    }

    /// Parent handling: symlinks are refused at any depth, existing
    /// directories keep their mode, and only created ones are 0700.
    #[cfg(unix)]
    #[test]
    fn ensure_parent_never_follows_a_symlink_or_chmods_an_existing_dir() {
        use crate::tests_harness::TempDir;
        use std::os::unix::fs::{symlink, PermissionsExt};
        let temp = TempDir::new();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        // Pre-existing parent: mode is left exactly as it was.
        let existing = temp.0.join("existing");
        std::fs::create_dir_all(&existing).unwrap();
        std::fs::set_permissions(&existing, std::fs::Permissions::from_mode(0o755)).unwrap();
        ensure_parent(&existing.join("id")).unwrap();
        assert_eq!(mode(&existing), 0o755, "an existing parent keeps its mode");
        // Missing parents are created 0700.
        let created = temp.0.join("a/b");
        ensure_parent(&created.join("id")).unwrap();
        assert_eq!(mode(&temp.0.join("a")), 0o700, "created parent mode");
        assert_eq!(mode(&created), 0o700, "created leaf parent mode");
        // Direct symlink parent: refused, target untouched.
        let link = temp.0.join("link");
        symlink(&existing, &link).unwrap();
        let error = ensure_parent(&link.join("id")).expect_err("symlink parent must refuse");
        assert!(
            error.to_string().contains(REASON_PARENT_SYMLINK),
            "names the symlink refusal: {error}"
        );
        assert_eq!(mode(&existing), 0o755, "symlink target mode unchanged");
        // Intermediate symlink: refused before creating anything
        // inside the target directory.
        let nested = link.join("sub").join("id");
        let error = ensure_parent(&nested).expect_err("intermediate symlink must refuse");
        assert!(
            error.to_string().contains(REASON_PARENT_SYMLINK),
            "names the intermediate symlink: {error}"
        );
        assert!(
            !existing.join("sub").exists(),
            "nothing created behind the intermediate symlink"
        );
    }

    /// Stdin bound pins: over-limit refuses, one trailing newline is
    /// stripped, CRLF likewise, short input passes through.
    #[test]
    fn stdin_bound_refuses_over_limit() {
        let over = "x".repeat(MAX_PASSPHRASE_BYTES + 1);
        assert!(read_stdin_bounded(over.as_bytes()).is_err());
        let at = "y".repeat(MAX_PASSPHRASE_BYTES);
        assert_eq!(read_stdin_bounded(at.as_bytes()).unwrap().as_str(), at);
        assert_eq!(
            read_stdin_bounded("exactly-12ch\n".as_bytes())
                .unwrap()
                .as_str(),
            "exactly-12ch"
        );
        assert_eq!(
            read_stdin_bounded("exactly-12ch\r\n".as_bytes())
                .unwrap()
                .as_str(),
            "exactly-12ch"
        );
    }
}

#[cfg(test)]
#[cfg(unix)]
mod credential_commit_tests {
    use super::*;
    use crate::tests_harness::TempDir;
    use std::os::unix::fs::symlink;

    /// A failure after the temp write is durable must leave neither
    /// the final credential nor a temp sibling, so the next attempt
    /// needs no manual cleanup and still refuses to overwrite.
    #[test]
    fn write_new_failure_leaves_no_credential_and_retry_succeeds() {
        let dir = TempDir::new();
        let path = dir.0.join("identity");
        let injected = || CliError::Io {
            path: path.clone(),
            source: std::io::Error::other("injected commit failure"),
        };
        let failure = write_new_with(&path, b"secret", |_, _| Err(injected()), fsync_parent);
        assert!(failure.is_err(), "the injected commit failure propagates");
        assert!(
            std::fs::symlink_metadata(&path).is_err(),
            "no final credential survives a pre-commit failure"
        );
        let leftovers: Vec<_> = std::fs::read_dir(&dir.0)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .collect();
        assert!(
            leftovers.is_empty(),
            "no scratch sibling survives: {leftovers:?}"
        );

        write_new(&path, b"secret").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"secret");
        assert_eq!(
            std::fs::read_dir(&dir.0).unwrap().count(),
            1,
            "the committed write leaves only the credential name"
        );
        // The no-replace commit must not become an overwrite.
        assert!(write_new(&path, b"other").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"secret");
    }

    /// A failure after publication (the final-name fsync) must also
    /// remove the final name, so the caller cannot roll back only the
    /// identity and strand a passphrase pointing at nothing.
    #[test]
    fn write_new_post_commit_failure_removes_the_final_name() {
        let dir = TempDir::new();
        let path = dir.0.join("identity");
        let failure = write_new_with(
            &path,
            b"secret",
            |temp, target| {
                std::fs::hard_link(temp, target).map_err(|source| CliError::Io {
                    path: target.to_path_buf(),
                    source,
                })
            },
            |target| {
                Err(CliError::Io {
                    path: target.to_path_buf(),
                    source: std::io::Error::other("injected parent fsync failure"),
                })
            },
        );
        assert!(failure.is_err(), "the post-commit fsync failure propagates");
        assert!(
            std::fs::symlink_metadata(&path).is_err(),
            "no final credential survives a post-commit failure"
        );
        assert_eq!(
            std::fs::read_dir(&dir.0).unwrap().count(),
            0,
            "no scratch sibling"
        );
        write_new(&path, b"secret").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"secret");
    }

    /// A symlink planted at the final name cannot be followed or
    /// replaced, even if it appears after the presence check: the
    /// hard-link commit refuses a link that already exists.
    #[test]
    fn write_new_refuses_a_planted_symlink_and_keeps_its_target() {
        let dir = TempDir::new();
        let target = dir.0.join("target");
        std::fs::write(&target, b"untouched").unwrap();
        let path = dir.0.join("identity");
        symlink(&target, &path).unwrap();
        assert!(write_new(&path, b"secret").is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"untouched");
        assert!(std::fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink());
    }
}
