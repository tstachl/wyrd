//! Service-manager supervision: run one drive process and map its
//! wait status onto the exit code the manager's restart policy
//! understands. This is the former `nix/drive/supervise.py` wrapper
//! moved into the CLI, so a managed service needs no Python on the
//! target machine (OD-34-C).
//!
//! Managers cannot tell the cases apart on their own: every CLI
//! failure exits 2 and a signal death is not an exit at all. The
//! wait status is the only place the cases are distinguishable, so
//! this command maps it once:
//!
//! - exit 78 ([`EXIT_DRIVE_LOCKED`]) stays 78 — terminal, never
//!   restarted (systemd `RestartPreventExitStatus`, launchd
//!   `SuccessfulExit` sees non-zero and stands down);
//! - a signal death or any other exit becomes the supplied restart
//!   status: 1 for systemd (`Restart=on-failure` restarts non-zero),
//!   0 for launchd (`KeepAlive` with `SuccessfulExit` restarts zero).
//!
//! Readiness is a log line, never an exit code: the command watches
//! the posture sidecar the child publishes and logs when it turns
//! fresh. A missing sidecar warns after the bound and keeps
//! supervising — it never kills a live child over a missing
//! readiness signal. The notice wording is unchanged from the
//! Python wrapper because log capture and the harness pin it.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant, SystemTime};

use wyrd_daemon::posture::POSTURE_FRESHNESS;

use crate::{CliError, EXIT_DRIVE_LOCKED};

/// How long to wait for the first fresh sidecar before warning and
/// supervising without a readiness line. A test knob in practice;
/// production waits out a slow first pass rather than warning early.
pub(crate) const DEFAULT_READINESS_TIMEOUT_SECS: u64 = 240;

/// The wait-status mapping, pure so both supervisor policies are
/// pinned without spawning a child. `None` is a signal death on
/// Unix: restart-worthy, never 128+N masquerading as a code.
fn mapped_status(status: ExitStatus, restart_status: u8) -> i32 {
    match status.code() {
        Some(code) if code == EXIT_DRIVE_LOCKED => EXIT_DRIVE_LOCKED,
        Some(_) | None => i32::from(restart_status),
    }
}

/// A posture sidecar older than the daemon's freshness bound is
/// stale. The comparison is mtime-only: the atomic rename that
/// publishes a generation sets mtime to publish time, so freshness
/// implies a live writer without parsing the JSON body. A clock
/// ahead of the writer makes `duration_since` fail; that is negative
/// age, so still fresh — the same rule the Python comparison used.
fn fresh_sidecar(path: &Path, now: SystemTime) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = metadata.modified() else {
        return false;
    };
    now.duration_since(modified).unwrap_or(Duration::ZERO) <= POSTURE_FRESHNESS
}

/// The ready line for a fresh sidecar. Keep the historical
/// `wyrd-supervise:` prefix: captured service logs and the harness
/// match it.
fn ready_notice(path: &Path) -> String {
    format!(
        "wyrd-supervise: ready (posture fresh at {})",
        path.display()
    )
}

/// The supervising-without-readiness line, on stderr as before.
fn stale_notice(path: &Path, readiness_timeout: u64) -> String {
    format!(
        "wyrd-supervise: no fresh posture at {} after {readiness_timeout}s; supervising without a readiness line",
        path.display()
    )
}

/// Spawn and supervise one command until it ends, then exit with the
/// mapped status. Spawn failure prints the same message as the
/// Python wrapper and exits the restart status: a command that
/// could not start is a restart-worthy runtime failure, never a
/// lock proof. Like `update --restart`, the mapped status leaves
/// through `process::exit` — the process is the supervisor, so its
/// exit status is the contract; tests exercise the pure mapping and
/// the process-level shape through the built binary.
pub(crate) fn supervise(
    restart_status: u8,
    posture_path: PathBuf,
    readiness_timeout: u64,
    command: &[String],
) -> Result<(), CliError> {
    let Some((program, args)) = command.split_first() else {
        return Err(CliError::Usage(
            "supervise needs a COMMAND after --".to_string(),
        ));
    };
    let mut child = match Command::new(program).args(args).spawn() {
        Ok(child) => child,
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("wyrd-supervise: cannot start {program}: not on PATH");
            std::process::exit(i32::from(restart_status));
        }
        Err(source) => {
            eprintln!("wyrd-supervise: cannot start {program}: {source}");
            std::process::exit(i32::from(restart_status));
        }
    };

    let started = Instant::now();
    let bound = Duration::from_secs(readiness_timeout);
    let mut ready_logged = false;
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|source| CliError::Usage(format!("supervise wait failed ({source})")))?
        {
            std::process::exit(mapped_status(status, restart_status));
        }
        if !ready_logged {
            if fresh_sidecar(&posture_path, SystemTime::now()) {
                println!("{}", ready_notice(&posture_path));
                ready_logged = true;
            } else if started.elapsed() > bound {
                eprintln!("{}", stale_notice(&posture_path, readiness_timeout));
                ready_logged = true;
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Freshness uses the daemon's own bound, not a second literal.
    #[test]
    fn freshness_bound_is_the_daemons_posture_freshness() {
        assert_eq!(POSTURE_FRESHNESS, Duration::from_secs(180));
        assert!(POSTURE_FRESHNESS > Duration::ZERO);
    }

    /// Missing, stale, and future-dated sidecars: only a missing or
    /// old file is stale. A file exactly at the bound is fresh,
    /// matching the Python `age <= bound` comparison.
    #[test]
    fn sidecar_freshness_reads_mtime_only() {
        let dir = std::env::temp_dir().join(format!("wyrd-supervise-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir");
        let path = dir.join("vault.posture");
        let now = SystemTime::now();
        assert!(!fresh_sidecar(&path, now), "a missing sidecar is stale");
        std::fs::write(&path, b"not json").expect("mtime is all that is read");
        assert!(fresh_sidecar(&path, now), "a just-written sidecar is fresh");
        let file_time = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .expect("mtime");
        assert!(fresh_sidecar(
            &path,
            file_time + POSTURE_FRESHNESS - Duration::from_secs(1)
        ));
        assert!(fresh_sidecar(&path, file_time + POSTURE_FRESHNESS));
        assert!(!fresh_sidecar(
            &path,
            file_time + POSTURE_FRESHNESS + Duration::from_secs(1)
        ));
        assert!(
            fresh_sidecar(&path, file_time - Duration::from_secs(1)),
            "a clock behind the writer is fresh"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Notice wording stays byte-identical to the Python wrapper.
    #[test]
    fn notices_keep_the_wrapper_wording() {
        let path = Path::new("/var/lib/wyrd/demo/vault.posture");
        assert_eq!(
            ready_notice(path),
            "wyrd-supervise: ready (posture fresh at /var/lib/wyrd/demo/vault.posture)"
        );
        assert_eq!(
            stale_notice(path, 240),
            "wyrd-supervise: no fresh posture at /var/lib/wyrd/demo/vault.posture after 240s; supervising without a readiness line"
        );
    }

    /// An empty command refuses before any process spawns.
    #[test]
    fn empty_command_refuses() {
        assert!(supervise(1, PathBuf::from("/tmp/no-posture"), 0, &[])
            .unwrap_err()
            .to_string()
            .contains("COMMAND"));
    }
}
