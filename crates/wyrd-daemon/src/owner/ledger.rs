//! The invitation ledger: invitations this app created on this
//! device. One owner-only JSON file in the drive directory, read by
//! the roster op and written by the record/dismiss ops — never by
//! membership, authorization, or durable sync state. CLI invites
//! never appear here: only the app's record path writes, so a
//! missing chip means nothing about whether the device joined.
//!
//! The file holds at most a few hundred entries (MAX_LEDGER_ENTRIES
//! below); a fuller ledger evicts the oldest write first. Entries for departed
//! devices linger on disk (removal needs no write) and are filtered
//! at read time by the still-a-member condition, so the file can
//! never disagree with the log. Every write is atomic
//! (temp plus fsync plus rename at owner-only mode), so a crash
//! between record and roster leaves the previous ledger, never a
//! torn one. A corrupt file refuses the read closed instead of
//! serving a partial roster.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// The ledger file name in the drive directory.
pub const INVITATIONS_FILE: &str = "invitations.json";

/// Ledger format version, stored beside the entries so a future
/// shape can refuse or migrate instead of misreading.
const LEDGER_VERSION: u32 = 1;

/// Most entries one ledger holds. Invitations are human-paced, so
/// this is headroom, not a budget: eviction drops the oldest write
/// first, and departed devices are filtered at read time anyway.
const MAX_LEDGER_ENTRIES: usize = 256;

/// Serializes ledger mutations process-wide: reads see the old or
/// the new file whole (atomic replace), but two concurrent
/// read-modify-write cycles could otherwise lose one entry. Record
/// and dismiss hold this across their cycle; reads never take it.
/// Human-paced in practice, but the roster path already shares
/// slots via locks — best-effort must not mean racy.
static LEDGER_LOCK: Mutex<()> = Mutex::new(());

/// One recorded invitation: when this app wrote it, where the
/// invitation file went, and the display label the pairing
/// material carried, if any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerEntry {
    /// Server-stamped write time, unix seconds.
    pub written_at: u64,
    /// Where the invitation file was written.
    pub out_path: String,
    /// The self-chosen device name, if one was carried.
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct LedgerFile {
    version: u32,
    entries: BTreeMap<String, LedgerEntry>,
}

/// Read the ledger: device hex to entry, in id order. A missing
/// file is an empty ledger, never an error — a drive that never
/// invited through the app has nothing recorded.
pub fn read_ledger(drive_dir: &Path) -> std::io::Result<BTreeMap<String, LedgerEntry>> {
    let path = drive_dir.join(INVITATIONS_FILE);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => return Err(error),
    };
    let file: LedgerFile = serde_json::from_slice(&bytes).map_err(std::io::Error::other)?;
    if file.version != LEDGER_VERSION {
        return Err(std::io::Error::other(format!(
            "unsupported invitation ledger version {}",
            file.version
        )));
    }
    Ok(file.entries)
}

/// Record an invitation, stamping the server's clock. Overwrites
/// any entry for the device (a re-invite refreshes the time, path,
/// and label instead of duplicating). Returns the stamped time.
pub fn record_invitation(
    drive_dir: &Path,
    device_hex: &str,
    out_path: &str,
    label: Option<String>,
    now_secs: u64,
) -> std::io::Result<u64> {
    let _guard = LEDGER_LOCK
        .lock()
        .map_err(|_| std::io::Error::other("invitation ledger lock poisoned"))?;
    let mut entries = read_ledger(drive_dir)?;
    entries.insert(
        device_hex.to_string(),
        LedgerEntry {
            written_at: now_secs,
            out_path: out_path.to_string(),
            label,
        },
    );
    while entries.len() > MAX_LEDGER_ENTRIES {
        let oldest = entries
            .iter()
            .min_by_key(|(_, entry)| entry.written_at)
            .map(|(device, _)| device.clone());
        match oldest {
            Some(device) => {
                entries.remove(&device);
            }
            None => break,
        }
    }
    write_ledger(drive_dir, &entries)?;
    Ok(now_secs)
}

/// Forget one invitation. Returns whether an entry named the
/// device; absence is still a success, never a refusal. Skips the
/// write when nothing changed, so a dismiss for a never-recorded
/// device leaves no file behind.
pub fn dismiss_invitation(drive_dir: &Path, device_hex: &str) -> std::io::Result<bool> {
    let _guard = LEDGER_LOCK
        .lock()
        .map_err(|_| std::io::Error::other("invitation ledger lock poisoned"))?;
    let mut entries = read_ledger(drive_dir)?;
    if entries.remove(device_hex).is_none() {
        return Ok(false);
    }
    write_ledger(drive_dir, &entries)?;
    Ok(true)
}

fn write_ledger(drive_dir: &Path, entries: &BTreeMap<String, LedgerEntry>) -> std::io::Result<()> {
    let file = LedgerFile {
        version: LEDGER_VERSION,
        entries: entries.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&file).map_err(std::io::Error::other)?;
    wyrd_sync::durable::atomic_write_mode(drive_dir, INVITATIONS_FILE, &bytes, 0o600)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> std::path::PathBuf {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("wyrd-ledger-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_ledger_reads_empty() {
        let dir = scratch();
        assert!(read_ledger(&dir).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn record_round_trips_and_reinvite_refreshes() {
        let dir = scratch();
        let first = record_invitation(&dir, "aa", "/tmp/a", Some("pad".into()), 100).unwrap();
        assert_eq!(first, 100);
        let second = record_invitation(&dir, "aa", "/tmp/b", None, 200).unwrap();
        assert_eq!(second, 200);
        let entries = read_ledger(&dir).unwrap();
        assert_eq!(entries.len(), 1, "a re-invite refreshes, never duplicates");
        assert_eq!(entries["aa"].out_path, "/tmp/b");
        assert_eq!(entries["aa"].label, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dismiss_forgets_and_absence_stays_silent() {
        let dir = scratch();
        assert!(!dismiss_invitation(&dir, "aa").unwrap());
        assert!(
            !dir.join(INVITATIONS_FILE).exists(),
            "dismissing nothing writes nothing"
        );
        record_invitation(&dir, "aa", "/tmp/a", None, 100).unwrap();
        assert!(dismiss_invitation(&dir, "aa").unwrap());
        assert!(read_ledger(&dir).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_ledger_fails_closed() {
        let dir = scratch();
        std::fs::write(dir.join(INVITATIONS_FILE), b"{not json").unwrap();
        assert!(read_ledger(&dir).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
