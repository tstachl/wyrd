//! File Provider domain readiness observed by the registrar.
//!
//! The registrar is the only process that can ask File Provider
//! whether a domain's user-visible URL has materialised. It publishes
//! one small state file per drive in the App Group container. This
//! module reads that observation for the desktop's readiness display.
//!
//! Observation only. A domain stays add-only, and nothing here adds,
//! removes or enables one. A missing or unreadable observation is
//! `Unknown`, never `Ready` and never `Pending`: the shell must not
//! claim a Finder domain it has not seen served.

use std::fs;
use std::path::{Path, PathBuf};

/// Where the registrar publishes per-drive domain observations inside
/// the App Group container.
pub const STATE_DIR: &str = "WyrdDomainState";

/// The File Provider domain's observed state for one drive. The
/// registrar owns the verdict; this shell only displays it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum FinderDomainState {
    /// The domain resolves and serves a materialised CloudStorage URL.
    Ready {
        /// Verbatim detail from the registrar.
        detail: String,
        /// User-visible CloudStorage path, where the registrar gave one.
        url: Option<String>,
        /// Registry name of the drive, for matching without a path.
        name: String,
    },
    /// Registered but not yet enabled or materialised. The human must
    /// click Enable in Finder; the shell must not report Available.
    Pending {
        /// Verbatim instruction from the registrar.
        detail: String,
        /// The placeholder URL, where the registrar gave one.
        url: Option<String>,
        /// Registry name of the drive.
        name: String,
    },
    /// No usable observation. Terminal and inert: never a verdict
    /// about the domain, so readiness presentation stays unchanged.
    Unknown {
        /// Why no verdict was available.
        detail: String,
        /// Never present for an unknown observation.
        url: Option<String>,
        /// Registry name of the drive.
        name: String,
    },
}

impl FinderDomainState {
    /// The inert default for a drive with no observation yet.
    pub fn unobserved(name: &str) -> Self {
        Self::Unknown {
            detail: "File Provider domain not observed yet".to_string(),
            url: None,
            name: name.to_string(),
        }
    }

    /// Whether Finder must be enabled by the operator before the
    /// drive can be presented as ready on the human path.
    pub fn needs_enable(&self) -> bool {
        matches!(self, Self::Pending { .. })
    }
}

/// The production App Group container, where the registrar writes
/// domain state. `None` off macOS or without a home directory means
/// there is no observation input — not a pending domain.
pub fn production_container() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let home = std::env::var_os("HOME").filter(|home| !home.is_empty())?;
    crate::external_drives::group_container_with_home(
        &wyrd_settings::app_group_identifier(),
        &PathBuf::from(home),
    )
}

/// Find the registrar's observation for one registry name. A missing
/// file, a malformed file, or a state for another drive stays
/// `Unknown`; a name never becomes part of a path.
pub fn read_for_name(container: Option<&Path>, name: &str) -> FinderDomainState {
    let fallback = FinderDomainState::unobserved(name);
    let Some(container) = container else {
        return FinderDomainState::Unknown {
            detail: "no App Group container on this platform".to_string(),
            url: None,
            name: name.to_string(),
        };
    };
    let dir = container.join(STATE_DIR);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return fallback,
        Err(error) => {
            return FinderDomainState::Unknown {
                detail: format!("cannot read domain observations: {error}"),
                url: None,
                name: name.to_string(),
            }
        }
    };
    let mut observation = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        // One stray or future-version file must not poison other
        // drives: skip unreadable or malformed files and keep looking
        // for this drive's record. `Unknown` is returned only when no
        // valid observation for this name exists.
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        // Require all four fields explicitly. Serde would otherwise
        // fill a missing `url` with None and turn a truncated record
        // into a seemingly authoritative verdict.
        let value: serde_json::Value = match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let fields = match value.as_object() {
            Some(fields)
                if ["state", "detail", "url", "name"]
                    .iter()
                    .all(|key| fields.contains_key(*key)) =>
            {
                fields
            }
            _ => continue,
        };
        let state: FinderDomainState =
            match serde_json::from_value(serde_json::Value::Object(fields.clone())) {
                Ok(state) => state,
                Err(_) => continue,
            };
        let observed_name = match &state {
            FinderDomainState::Ready { name, .. }
            | FinderDomainState::Pending { name, .. }
            | FinderDomainState::Unknown { name, .. } => name.as_str(),
        };
        if observed_name == name {
            observation = Some(state);
            break;
        }
    }
    observation.unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    /// A per-test directory. A counter, not wall-clock nanos, so
    /// parallel tests cannot collide.
    fn temp_dir() -> PathBuf {
        let n = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("wyrd-finder-domain-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_state(dir: &Path, file: &str, body: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(file), body).unwrap();
    }

    #[test]
    fn pending_observation_is_found_by_drive_name() {
        let container = temp_dir().join("container");
        write_state(
            &container.join(STATE_DIR),
            "deadbeef.json",
            r#"{"state":"pending","detail":"Click Enable in Finder for \"Wyrd - alpha\".","url":null,"name":"alpha"}"#,
        );
        let state = read_for_name(Some(&container), "alpha");
        assert!(state.needs_enable());
        assert_eq!(
            state,
            FinderDomainState::Pending {
                detail: "Click Enable in Finder for \"Wyrd - alpha\".".to_string(),
                url: None,
                name: "alpha".to_string(),
            }
        );
        // Another drive's observation never leaks onto this one.
        assert_eq!(
            read_for_name(Some(&container), "beta"),
            FinderDomainState::unobserved("beta")
        );
    }

    #[test]
    fn ready_observation_reports_the_url_without_pending() {
        let container = temp_dir().join("container");
        write_state(
            &container.join(STATE_DIR),
            "a.json",
            r#"{"state":"ready","detail":"the domain serves","url":"/CloudStorage/Wyrd-alpha","name":"alpha"}"#,
        );
        let state = read_for_name(Some(&container), "alpha");
        assert!(!state.needs_enable());
        assert_eq!(
            state,
            FinderDomainState::Ready {
                detail: "the domain serves".to_string(),
                url: Some("/CloudStorage/Wyrd-alpha".to_string()),
                name: "alpha".to_string(),
            }
        );
    }

    #[test]
    fn unreadable_or_malformed_observation_stays_unknown() {
        let container = temp_dir().join("container");
        assert_eq!(
            read_for_name(Some(&container), "alpha"),
            FinderDomainState::unobserved("alpha")
        );
        write_state(
            &container.join(STATE_DIR),
            "a.json",
            r#"{"state":"ready","detail":"x","name":"alpha"}"#,
        );
        let state = read_for_name(Some(&container), "alpha");
        assert!(matches!(state, FinderDomainState::Unknown { .. }));
        assert!(!state.needs_enable());
    }

    #[test]
    fn a_stray_bad_file_does_not_poison_other_drives() {
        let container = temp_dir().join("container");
        let dir = container.join(STATE_DIR);
        write_state(&dir, "0.json", r#"{"state":"ready","name":"alpha"}"#);
        write_state(
            &dir,
            "a.json",
            r#"{"state":"pending","detail":"enable","url":null,"name":"alpha"}"#,
        );
        assert!(read_for_name(Some(&container), "alpha").needs_enable());
    }

    #[test]
    fn unknown_observation_is_terminal_and_inert() {
        let container = temp_dir().join("container");
        write_state(
            &container.join(STATE_DIR),
            "a.json",
            r#"{"state":"unknown","detail":"domain read failed","url":null,"name":"alpha"}"#,
        );
        let state = read_for_name(Some(&container), "alpha");
        assert!(matches!(state, FinderDomainState::Unknown { .. }));
        assert!(!state.needs_enable());
    }
}
