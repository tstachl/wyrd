//! Bounded socket re-observation after a pending bootstrap.
//!
//! A managed bootstrap whose owner socket never appeared reports the
//! dedicated pending outcome (exit 79): the drive is registered but
//! unverified, and a macOS consent prompt may still be open. The
//! daemon already polls inside its own verify window, so a prompt
//! answered during that window verifies normally — but one answered
//! just after the CLI gives up leaves the drive unverified until the
//! operator acts again. This module keeps observing the socket for a
//! bounded window after the pending result, so an owner that answers
//! late is picked up without another operator step.
//!
//! Settled rules, unchanged: the pending result stays an operation
//! outcome, never a lifecycle claim — only the fresh observation
//! decides what the display says. Nothing here re-runs the CLI, so
//! no destructive operation is ever retried; the loop only reads
//! through the existing observation path. A genuine failure still
//! reports its definitive outcome: where the window expires with no
//! answer, the report carries the last observation, exactly as a
//! prompt pending outcome with nothing new to show.
//!
//! Bounds mirror the daemon's verify cadence: a 30 s window at the
//! same 200 ms poll interval (`verify_owner_socket`), so the wait
//! costs no more than one more verify window. The probe and the
//! sleep are injected so tests script answers and record waits
//! without touching a socket or a clock.

use std::time::Duration;

/// How long a pending outcome keeps observing the owner socket
/// before expiring with the last observation. Mirrors the daemon's
/// bounded verify window: one more verify-length wait, never open.
pub const PENDING_REOBSERVE_WINDOW: Duration = Duration::from_secs(30);

/// Poll interval inside the re-observe window. Matches the daemon's
/// verify poll so a late answer is picked up at the same cadence.
pub const PENDING_REOBSERVE_INTERVAL: Duration = Duration::from_millis(200);

/// Number of probe attempts in one window: the window divided by
/// the interval, so the loop is count-bounded and needs no clock.
pub const PENDING_REOBSERVE_ATTEMPTS: u32 =
    (PENDING_REOBSERVE_WINDOW.as_millis() / PENDING_REOBSERVE_INTERVAL.as_millis()) as u32;

/// Keep observing while a consent wait may be pending: probe first
/// (an already-granted prompt answers at once, with no sleep), then
/// poll until the window's attempts run out. Reports `true` where
/// the owner answered inside the window, `false` where it expired
/// silent — expiry is a definitive end of waiting, never success.
pub fn await_pending_owner(
    mut probe: impl FnMut() -> bool,
    mut sleep: impl FnMut(Duration),
) -> bool {
    for attempt in 0..PENDING_REOBSERVE_ATTEMPTS {
        if probe() {
            return true;
        }
        if attempt + 1 < PENDING_REOBSERVE_ATTEMPTS {
            sleep(PENDING_REOBSERVE_INTERVAL);
        }
    }
    false
}

/// Whether an operation outcome earns the re-observe wait: only the
/// pending bootstrap (socket absent while a consent wait may be
/// pending) can transition on a late answer. Every other outcome —
/// success, expected failure, held drive, version mismatch, busy,
/// unknown, restart failure — already carries its definitive
/// observation, so the wait would only delay the report.
pub fn should_reobserve(result: &super::ProvisionResult) -> bool {
    matches!(result, super::ProvisionResult::PermissionPending { .. })
}
