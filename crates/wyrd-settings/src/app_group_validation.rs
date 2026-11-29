//! Deployment validation for the effective App Group id.
//!
//! The group id is a local deployment input, not a protocol constant.
//! Every consumer resolves the same effective value (see
//! [`super::app_group_identifier`]), and the build renders that value
//! into the appex `Info.plist`, the entitlements and the registrar
//! argv. Two deployment faults still turn into an opaque File
//! Provider socket error, so this module refuses them early with an
//! actionable message that names both sides:
//!
//! - **Agreement.** The running CLI and the installed appex must
//!   resolve the same group. A mismatch means two artifacts were
//!   built or installed with different inputs.
//! - **Budget.** On macOS the owner binds
//!   `~/Library/Group Containers/<group>/Sockets/<fingerprint>.sock`
//!   (the `by-drive/<drive>.sock` entry is an unbound symlink).
//!   `AF_UNIX` `sun_path` is 104 bytes; a long group plus a long
//!   home cannot be bound and the extension reports `socket
//!   unresolvable`.
//!
//! Pure data and path math only: no process inspection, no
//! filesystem reads outside the caller's supplied bytes. The CLI's
//! preflight owns those side effects.

use std::fmt;
use std::path::{Path, PathBuf};

/// macOS `AF_UNIX` `sun_path` byte budget, including the trailing
/// NUL. A path of exactly this many bytes does not fit: the kernel
/// needs one byte for the terminator.
pub const SUN_PATH_LIMIT: usize = 104;

/// Length of the drive fingerprint in its socket filename (8 bytes,
/// 16 lowercase hex characters). This is the path the owner binds;
/// the `Sockets/by-drive/<drive-hex>.sock` alias is a symlink and is
/// never bound, so it is not the path the kernel length limit
/// applies to. Fixed length, so a representative fingerprint gives
/// the exact budget for every drive.
pub const FINGERPRINT_HEX_LEN: usize = 16;

/// The relative part of a bound group socket path, after the
/// container. Mirrors the owner's `group_socket_path`.
pub const GROUP_SOCKET_RELATIVE: &str = "Sockets";

/// The plist key the build renders the effective group into.
pub const APPEX_GROUP_KEY: &str = "NSExtensionFileProviderDocumentGroup";

/// Byte ceiling for the plist scan. A rendered `Info.plist` is a few
/// kilobytes; a larger file is malformed for our purpose and fails
/// closed rather than being parsed without bound.
const PLIST_SCAN_LIMIT: usize = 64 * 1024;

/// The CLI and the installed appex resolve different groups. Both
/// values are carried verbatim so the refusal names them instead of
/// degrading into a socket error later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupMismatch {
    /// The effective group of the running CLI.
    pub cli: String,
    /// The group rendered into the appex entitlements / Info.plist.
    pub appex: String,
    /// Where the appex value was read from, for operator action.
    pub appex_source: String,
}

impl fmt::Display for GroupMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "App Group mismatch: this CLI uses {cli:?} but the File Provider extension uses {appex:?} (from {source}). Rebuild and reinstall both from one WYRD_APP_GROUP or APPLE_TEAM_ID before starting the owner.",
            cli = self.cli,
            appex = self.appex,
            source = self.appex_source,
        )
    }
}

/// The group socket path does not fit `sun_path`. The offending
/// path and its measured length are carried verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocketBudgetError {
    /// The path that would be bound.
    pub path: String,
    /// Byte length of `path`, excluding any implicit NUL.
    pub len: usize,
    /// Platform ceiling; a path of this length or more cannot bind.
    pub limit: usize,
}

impl fmt::Display for SocketBudgetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "App Group socket path is {len} bytes (limit {limit}): {path}. Shorten WYRD_APP_GROUP or use a shorter account name before starting the owner.",
            len = self.len,
            limit = self.limit,
            path = self.path,
        )
    }
}

/// Why a deployment validation refused the run. All variants are
/// terminal: none is a silent fallback to a different group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppGroupValidationError {
    /// The CLI and the appex disagree.
    Mismatch(GroupMismatch),
    /// The group socket path would exceed the platform budget.
    Budget(SocketBudgetError),
    /// The appex group could not be read from a present plist. This
    /// is a refusal, not a skip: an installed extension whose group
    /// is unknown must never be assumed to agree.
    Unreadable(String),
}

impl fmt::Display for AppGroupValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mismatch(mismatch) => mismatch.fmt(f),
            Self::Budget(budget) => budget.fmt(f),
            Self::Unreadable(reason) => write!(f, "App Group validation failed: {reason}"),
        }
    }
}

impl std::error::Error for AppGroupValidationError {}

/// Extract the rendered group value from a `Info.plist` byte slice.
///
/// A bounded scan for the key followed by its `<string>` value. The
/// build renders a plain group id (no entities or markup), so a
/// literal scan is sufficient and keeps this crate free of a plist
/// dependency. An unrendered `@…@` token and an empty value both
/// fail closed: neither is a usable group.
pub fn rendered_group_from_plist(bytes: &[u8]) -> Option<String> {
    let scan = bytes.get(..PLIST_SCAN_LIMIT.min(bytes.len()))?;
    let key = APPEX_GROUP_KEY.as_bytes();
    let at = scan.windows(key.len()).position(|window| window == key)?;
    let rest = &scan[at + key.len()..];
    let open = rest.windows(8).position(|window| window == b"<string>")?;
    let after_open = &rest[open + 8..];
    let close = after_open
        .windows(9)
        .position(|window| window == b"</string>")?;
    let value = std::str::from_utf8(&after_open[..close]).ok()?.trim();
    if value.is_empty() || value.starts_with('@') {
        return None;
    }
    Some(value.to_string())
}

/// The bound group socket path for one group, home and drive
/// fingerprint. Pure path math, mirroring the owner's
/// `group_socket_path` derivation; the group is a single directory
/// component here, as it is in the owner. `fingerprint_hex` is the
/// 16-character socket filename stem.
pub fn socket_path_for(group: &str, home: &Path, fingerprint_hex: &str) -> PathBuf {
    home.join("Library/Group Containers")
        .join(group)
        .join(GROUP_SOCKET_RELATIVE)
        .join(format!("{fingerprint_hex}.sock"))
}

/// A representative drive fingerprint for budget checks that run
/// before a drive is opened. Its length is the same as every real
/// fingerprint.
pub fn representative_fingerprint() -> String {
    "a".repeat(FINGERPRINT_HEX_LEN)
}

/// Check that a bound group socket path fits `sun_path`. `home`
/// absent means there is no macOS container path to check, which is
/// not a budget failure — the caller decides whether that is a
/// deployment it wants to refuse for other reasons.
pub fn validate_socket_budget(
    group: &str,
    home: Option<&Path>,
    fingerprint_hex: &str,
) -> Result<PathBuf, SocketBudgetError> {
    let path = socket_path_for(group, home.unwrap_or(Path::new("")), fingerprint_hex);
    let len = path.as_os_str().as_encoded_bytes().len();
    if len >= SUN_PATH_LIMIT {
        return Err(SocketBudgetError {
            path: path.display().to_string(),
            len,
            limit: SUN_PATH_LIMIT,
        });
    }
    Ok(path)
}

/// Validate a deployment from pure inputs.
///
/// `appex_plist` is `Some(bytes)` only when an installed appex
/// `Info.plist` was found; `None` means there is no bundle to compare
/// against (a headless launchd owner), which is not a mismatch. A
/// present but unrendered or unreadable plist refuses.
pub fn validate_deployment(
    cli_group: &str,
    appex_plist: Option<(&[u8], &str)>,
    home: Option<&Path>,
    fingerprint_hex: &str,
) -> Result<PathBuf, AppGroupValidationError> {
    if let Some((bytes, source)) = appex_plist {
        let rendered = rendered_group_from_plist(bytes).ok_or_else(|| {
            AppGroupValidationError::Unreadable(format!(
                "cannot read {APPEX_GROUP_KEY} from {source}"
            ))
        })?;
        if rendered != cli_group {
            return Err(AppGroupValidationError::Mismatch(GroupMismatch {
                cli: cli_group.to_string(),
                appex: rendered,
                appex_source: source.to_string(),
            }));
        }
    }
    validate_socket_budget(cli_group, home, fingerprint_hex)
        .map_err(AppGroupValidationError::Budget)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plist(group: &str) -> Vec<u8> {
        format!(
            r#"<?xml version="1.0"?><plist><dict><key>{APPEX_GROUP_KEY}</key><string>{group}</string></dict></plist>"#
        )
        .into_bytes()
    }

    #[test]
    fn a_rendered_group_is_extracted() {
        assert_eq!(
            rendered_group_from_plist(&plist("AAAAAAAAAA.group.md.enesis.wyrd")).as_deref(),
            Some("AAAAAAAAAA.group.md.enesis.wyrd")
        );
        // Whitespace and a neighbouring key do not confuse the scan.
        let bytes = plist("  short.group  ");
        assert_eq!(
            rendered_group_from_plist(&bytes).as_deref(),
            Some("short.group")
        );
    }

    #[test]
    fn unrendered_or_missing_group_fails_closed() {
        assert_eq!(rendered_group_from_plist(&plist("@WYRD_APP_GROUP@")), None);
        assert_eq!(rendered_group_from_plist(&plist("   ")), None);
        assert_eq!(rendered_group_from_plist(b"<plist/>"), None);
        // A key whose value is absent never borrows a later string.
        assert_eq!(
            rendered_group_from_plist(format!("<key>{APPEX_GROUP_KEY}</key>").as_bytes()),
            None
        );
    }

    #[test]
    fn agreement_names_both_values() {
        let bytes = plist("OTHERTEAM1.group.md.enesis.wyrd");
        let error = validate_deployment(
            "dev.group.md.enesis.wyrd",
            Some((
                &bytes,
                "/App/PlugIns/WyrdFileProvider.appex/Contents/Info.plist",
            )),
            Some(Path::new("/Users/short")),
            &representative_fingerprint(),
        )
        .unwrap_err();
        match error {
            AppGroupValidationError::Mismatch(mismatch) => {
                assert_eq!(mismatch.cli, "dev.group.md.enesis.wyrd");
                assert_eq!(mismatch.appex, "OTHERTEAM1.group.md.enesis.wyrd");
                let text = mismatch.to_string();
                assert!(text.contains("dev.group.md.enesis.wyrd"), "{text}");
                assert!(text.contains("OTHERTEAM1.group.md.enesis.wyrd"), "{text}");
                assert!(text.contains("Rebuild and reinstall"), "{text}");
            }
            other => panic!("expected mismatch, got {other}"),
        }
    }

    #[test]
    fn an_unrendered_appex_refuses_instead_of_assuming_agreement() {
        let bytes = plist("@WYRD_APP_GROUP@");
        let error = validate_deployment(
            "dev.group.md.enesis.wyrd",
            Some((&bytes, "/App/Info.plist")),
            Some(Path::new("/Users/short")),
            &representative_fingerprint(),
        )
        .unwrap_err();
        assert!(matches!(error, AppGroupValidationError::Unreadable(_)));
    }

    #[test]
    fn no_bundle_skips_agreement_but_keeps_the_budget_check() {
        let path = validate_deployment(
            "g",
            None,
            Some(Path::new("/Users/short")),
            &representative_fingerprint(),
        )
        .unwrap();
        assert!(path.ends_with(format!(
            "g/{GROUP_SOCKET_RELATIVE}/{}.sock",
            representative_fingerprint()
        )));
    }

    #[test]
    fn a_long_path_reports_the_path_and_its_length() {
        let home = Path::new("/Users/a-very-long-account-name-that-will-not-fit");
        let group = "AAAAAAAAAA.group.md.enesis.wyrd";
        let error =
            validate_socket_budget(group, Some(home), &representative_fingerprint()).unwrap_err();
        assert_eq!(error.limit, SUN_PATH_LIMIT);
        assert!(error.len >= SUN_PATH_LIMIT);
        let text = error.to_string();
        assert!(text.contains(&error.path), "{text}");
        assert!(text.contains(&error.len.to_string()), "{text}");
        assert!(text.contains("Shorten WYRD_APP_GROUP"), "{text}");
    }

    #[test]
    fn a_short_group_fits_the_budget() {
        // The known-good short group and the golden guest home.
        let path = validate_socket_budget(
            "AAAAAAAAAA.g.wyrd",
            Some(Path::new("/Users/thomas.guest")),
            &representative_fingerprint(),
        )
        .unwrap();
        let len = path.as_os_str().as_encoded_bytes().len();
        assert!(len < SUN_PATH_LIMIT, "len={len}, path={}", path.display());
    }
}
