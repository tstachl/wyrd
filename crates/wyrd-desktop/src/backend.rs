//! The backend IPC surface: one method per interface operation the
//! shipped UI needs, forwarding through the shared client.
//!
//! Discipline, inherited from the interface contract:
//!
//! - Forward, never interpret. Refusals travel through as data with
//!   their codes intact; two refusals are never collapsed into one.
//! - The four-way answer taxonomy is preserved end to end:
//!   [`BackendError::Unavailable`] (no transport), [`BackendError::Unconfirmed`]
//!   (no terminal answer), [`BackendError::Refused`] (terminal owner
//!   refusal), [`BackendError::Incompatible`] (protocol mismatch).
//! - Poison on [`BackendError::Unconfirmed`]. The shared client
//!   already poisons the broken connection; the backend drops it and
//!   reconnects. Recovery is a new connection, never a resumed stream.
//! - Reconcile before retry. After `Unconfirmed`, re-read the touched
//!   paths through the owner ([`DesktopBackend::reconcile_lookup`])
//!   and decide from the re-read.
//! - No store opens. The backend never opens a drive directory, never
//!   links the durable side, never serves presentation. If a future
//!   contributor reaches for `wyrd-core`, `wyrd-sync`, `wyrd-view`, or
//!   `wyrd-format` from this crate, the gate refuses.
//! - `submit` is the only mutation path: the single mutation queue,
//!   never a second route. `pause` and `resume` are configuration,
//!   not mutations: they flip the pass-loop switch and answer with
//!   the switch as it reads back, like [`DesktopBackend::diagnostics_set`].
//!   The S5 desktop surface names the UI requirement, so the switch
//!   is forwarded; no other synchronization control exists here.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use wyrd_owner_client::wire::WireRoster;
use wyrd_owner_client::{
    ClientError, OwnerClient, WireAttr, WireDiagnosticLevel, WireDirEntry, WireError,
    WireFreshness, WireLiveness, WireMutationKind, WireMutationOutcome, WireNode, WireParentToken,
    WirePolicyStatus, WireSyncStatus,
};

/// The backend-side answer to one IPC request. The client's four-way
/// taxonomy, preserved exactly: a retry decision depends on which one
/// came back, so the mapping never collapses two outcomes into one.
/// [`BackendError::Refused`] carries the owner's [`WireError`]
/// through untouched — code and message, never re-meaned.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum BackendError {
    /// No transport: the owner is down, which says nothing about any
    /// drive. Never an empty drive, never evidence about any request.
    Unavailable {
        /// Transport detail: why no socket answered, never drive contents.
        detail: String,
    },
    /// No terminal answer: the outcome is unknown. Reconnect — the
    /// broken connection poisons itself — then reconcile (re-read
    /// through the owner) before deciding whether retry is safe. A
    /// transport break alone never authorizes retry and never
    /// establishes failure.
    Unconfirmed {
        /// Operation name at dispatch, for the reconnect-then-reconcile decision.
        op: String,
        /// Why no terminal answer arrived; outcome unknown by definition.
        detail: String,
    },
    /// The owner answered with a defined refusal. Terminal: the
    /// request did not commit and will not commit on retry unless the
    /// caller changes what it asked for.
    Refused {
        /// Owner refusal code and message, carried through untouched.
        #[serde(flatten)]
        error: WireError,
    },
    /// The peer does not speak this wire version or answered an
    /// operation with a result shape that operation never produces.
    Incompatible {
        /// Protocol mismatch detail: version skew or unexpected result shape.
        detail: String,
    },
}

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BackendError::Unavailable { detail } => write!(f, "owner unavailable: {detail}"),
            BackendError::Unconfirmed { op, detail } => write!(f, "unconfirmed {op}: {detail}"),
            BackendError::Refused { error } => {
                write!(f, "owner refused ({:?}): {}", error.code, error.message)
            }
            BackendError::Incompatible { detail } => write!(f, "incompatible owner: {detail}"),
        }
    }
}

impl std::error::Error for BackendError {}

impl From<ClientError> for BackendError {
    fn from(error: ClientError) -> Self {
        match error {
            ClientError::Unavailable(detail) => BackendError::Unavailable { detail },
            ClientError::Unconfirmed { op, detail } => BackendError::Unconfirmed { op, detail },
            ClientError::Refused(error) => BackendError::Refused { error },
            ClientError::Incompatible(detail) => BackendError::Incompatible { detail },
        }
    }
}

/// One drive connection: the backend's single client instance, held
/// under exclusive access. Concurrent Tauri commands serialize on
/// the mutex; when one request poisons the connection, every
/// operation after it resolves `Unconfirmed` without touching the
/// socket, and recovery mints a new instance. Outstanding
/// operations at reconnect time resolve `Unconfirmed` —
/// reconnection never replays a mutation and never converts an
/// unconfirmed outcome into success. Production recovery goes
/// through the connection map ([`crate::AppState::reconnect_drive`]);
/// the method below is the single-instance primitive it rests on.
#[derive(Debug)]
pub struct DesktopBackend {
    drive_dir: PathBuf,
    client: Mutex<OwnerClient>,
}

impl DesktopBackend {
    /// Connect to the interface socket derived from the drive
    /// directory — the same derivation the owner binds. A refused or
    /// absent socket is [`BackendError::Unavailable`]: the owner is
    /// unreachable, which says nothing about any drive's contents.
    pub fn connect(drive_dir: &Path) -> Result<Self, BackendError> {
        let client = OwnerClient::connect_drive(drive_dir)?;
        Ok(DesktopBackend {
            drive_dir: drive_dir.to_owned(),
            client: Mutex::new(client),
        })
    }

    /// Drop the current connection and mint a new instance against
    /// the same drive. The single-instance primitive under the
    /// connection map's per-drive recovery: the map resolves its
    /// drive and replaces the whole backend instead of calling
    /// this, so one drive's recovery never touches another drive's
    /// connection. Recovery is a new connection, never a resumed
    /// stream: outstanding operations resolve `Unconfirmed`, and the
    /// new instance replays nothing. A failed reconnect keeps the old
    /// (poisoned) instance in place and reports `Unavailable` — the
    /// backend never invents a connection it does not hold. A
    /// poisoned mutex recovers here too: the guard is reclaimed
    /// rather than brick the backend as `Incompatible`, because a
    /// panic while held must not defeat the new-connection recovery
    /// this method exists to provide.
    pub fn reconnect(&self) -> Result<(), BackendError> {
        let fresh = OwnerClient::connect_drive(&self.drive_dir)?;
        let mut held = self
            .client
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *held = fresh;
        Ok(())
    }

    /// The drive this backend connects to.
    pub fn drive_dir(&self) -> &Path {
        &self.drive_dir
    }

    fn with_client<T>(
        &self,
        call: impl FnOnce(&mut OwnerClient) -> Result<T, ClientError>,
    ) -> Result<T, BackendError> {
        // A poisoned mutex reclaims its guard instead of bricking
        // the backend: the call path holds no panic sites (socket IO
        // reports errors, never panics), so poisoning means a bug
        // elsewhere, and every later call degrading to
        // `Incompatible` would defeat `reconnect`'s recovery. The
        // poisoned instance itself is untouched — still poisoned if
        // the client broke — only the lock recovers.
        let mut held = self
            .client
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        call(&mut held).map_err(BackendError::from)
    }

    /// Look up one path: the node plus the serving generation and
    /// durable revision it was served from.
    pub fn lookup(&self, path: &str) -> Result<(WireNode, u64, u64), BackendError> {
        self.with_client(|client| client.lookup(path))
    }

    /// Stat one path: attributes plus serving generation and durable
    /// revision.
    pub fn stat(&self, path: &str) -> Result<(WireAttr, u64, u64), BackendError> {
        self.with_client(|client| client.stat(path))
    }

    /// List one directory: entries plus serving generation and
    /// durable revision.
    pub fn readdir(&self, path: &str) -> Result<(Vec<WireDirEntry>, u64, u64), BackendError> {
        self.with_client(|client| client.readdir(path))
    }

    /// Read one whole file, plus serving generation and durable
    /// revision. Files past the interface read bound refuse with
    /// `TooLarge` — never truncated, never streamed. Path-only: this
    /// is a one-shot read, never the verify-then-read of the File
    /// Provider hydration path, so no token binds it.
    pub fn read(&self, path: &str) -> Result<(Vec<u8>, u64, u64), BackendError> {
        self.with_client(|client| client.read(path, None))
    }

    /// The owner's durable observation: what a member may observe,
    /// never liveness.
    pub fn observe(&self) -> Result<WireSyncStatus, BackendError> {
        self.with_client(|client| client.observe())
    }

    /// Transport health plus the last pass report, pinned to the pass
    /// count. A separate object from the durable observation: a live
    /// socket is not a durable fact.
    pub fn liveness(&self) -> Result<WireLiveness, BackendError> {
        self.with_client(|client| client.liveness())
    }

    /// The membership projection with the invitation ledger joined
    /// in: the viewing device, its explicit permissions, and one row
    /// per tip member. Read-only; the ledger writes ride their own
    /// ops. `Unobserved` (no pass completed yet) arrives as
    /// `Refused`, explicitly, never as a known-but-empty roster.
    pub fn roster(&self) -> Result<WireRoster, BackendError> {
        self.with_client(|client| client.roster())
    }

    /// Record an invitation in this app's local ledger: the invited
    /// device, where the invitation file went, and the optional
    /// display label from the pairing material. Answers with the
    /// server-stamped write time. CLI invites never call this, so
    /// they never appear on the roster.
    pub fn record_invitation(
        &self,
        device: &str,
        out_path: &str,
        label: Option<String>,
    ) -> Result<(String, u64), BackendError> {
        self.with_client(|client| client.record_invitation(device, out_path, label))
    }

    /// Forget one invitation: delete its ledger entry. Absence is
    /// still a success (`false`), never a refusal.
    pub fn dismiss_invitation(&self, device: &str) -> Result<bool, BackendError> {
        self.with_client(|client| client.dismiss_invitation(device))
    }

    /// The projection freshness judgment: fresh empty, fresh
    /// non-empty, retained last-good with its refresh failure, or no
    /// trustworthy projection.
    pub fn freshness(&self) -> Result<WireFreshness, BackendError> {
        self.with_client(|client| client.freshness())
    }

    /// Capture the parent-directory incarnation a create must send
    /// against. `path` is the parent directory that will contain the
    /// create — `""` for the drive root — not the file path itself.
    pub fn capture_parent(&self, path: &str) -> Result<WireParentToken, BackendError> {
        self.with_client(|client| client.capture_parent(path))
    }

    /// Forward one mutation to the owner's single queue and block for
    /// its terminal answer. The only mutation path: there is no
    /// second route through this backend. A sent request is not a
    /// committed write — only the terminal answer says what happened.
    pub fn submit(&self, kind: WireMutationKind) -> Result<WireMutationOutcome, BackendError> {
        self.with_client(|client| client.submit(kind))
    }

    /// Defer network work and obligation discharge from the next pass.
    /// Idempotent; answers with the switch as it reads back.
    /// Configuration, never a mutation: it enters neither the
    /// mutation queue nor the policy executor.
    pub fn pause(&self) -> Result<bool, BackendError> {
        self.with_client(|client| client.pause())
    }

    /// Return to an ordinary pass. Idempotent; answers with the
    /// switch as it reads back. Configuration, like
    /// [`DesktopBackend::pause`].
    pub fn resume(&self) -> Result<bool, BackendError> {
        self.with_client(|client| client.resume())
    }

    /// Set the application-wide diagnostics level on this owner and
    /// read it back over the same connection. The owner persists the
    /// setting, publishes the File Provider mirror, and reloads its
    /// process-wide log filter; the read-back confirms the
    /// value the owner actually applied before the shell reports
    /// success. This is configuration, not a mutation — it enters
    /// neither the mutation queue nor the policy executor.
    pub fn diagnostics_set(
        &self,
        level: WireDiagnosticLevel,
    ) -> Result<WireDiagnosticLevel, BackendError> {
        self.with_client(|client| {
            client.diagnostics_set(level)?;
            client.diagnostics_status()
        })
    }

    /// Backend-owned recovery, not an ordinary frontend command: the
    /// frontend asks the backend to reconcile a path and receives
    /// the verdict; it never reconciles itself. A missing path is
    /// `Ok(None)` — absence as data, not as refusal — any other
    /// refusal propagates, and a transport break stays `Unconfirmed`.
    /// A failed re-read never resolves the original request: it stays
    /// unconfirmed.
    pub fn reconcile_lookup(
        &self,
        path: &str,
    ) -> Result<Option<(WireNode, u64, u64)>, BackendError> {
        self.with_client(|client| client.reconcile_lookup(path))
    }

    /// Promise retention for every chunk under a path: `(pinned,
    /// already_pinned, files, dirs)`. A policy-executor operation,
    /// not the mutation queue — it never authors drive content, only
    /// what this device keeps. Refusals travel with their codes.
    pub fn policy_pin(&self, path: &str) -> Result<(u64, u64, u64, u64), BackendError> {
        self.with_client(|client| client.policy_pin(path))
    }

    /// Release the retention promise for every pinned chunk under a
    /// path: `(released, already_unpinned, files, dirs)`. Same
    /// policy-executor path as [`DesktopBackend::policy_pin`].
    pub fn policy_unpin(&self, path: &str) -> Result<(u64, u64, u64, u64), BackendError> {
        self.with_client(|client| client.policy_unpin(path))
    }

    /// Return unpinned content under a path to `REMOTE_ONLY` policy:
    /// `(released, already_remote, files, dirs)`. Local availability
    /// only — never deletion, never remote removal. A pinned subtree
    /// refuses with `PinnedPresent` before committing anything, and
    /// that refusal travels verbatim, never collapsed.
    pub fn policy_evict(&self, path: &str) -> Result<(u64, u64, u64, u64), BackendError> {
        self.with_client(|client| client.policy_evict(path))
    }

    /// One on-demand status read: the reachable rows plus the walk
    /// coverage, with the serving generation and durable revision
    /// the loop actually walked. `complete: false` is a prefix,
    /// never the whole — the consumer narrows the path or accepts
    /// the aggregate as partial.
    pub fn policy_status(&self, path: &str) -> Result<(WirePolicyStatus, u64, u64), BackendError> {
        self.with_client(|client| client.policy_status(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wyrd_owner_client::{WireErrorCode, WIRE_VERSION};

    /// The IPC error taxonomy serializes typed: the frontend can
    /// tell `Unavailable` from `Unconfirmed` from the JSON alone,
    /// and a refusal keeps its code — mapping never collapses two
    /// outcomes in transit.
    #[test]
    fn error_taxonomy_serializes_typed() {
        let unavailable = serde_json::to_value(BackendError::Unavailable {
            detail: "no owner".to_string(),
        })
        .unwrap();
        let unconfirmed = serde_json::to_value(BackendError::Unconfirmed {
            op: "lookup".to_string(),
            detail: "torn frame".to_string(),
        })
        .unwrap();
        let refused = serde_json::to_value(BackendError::Refused {
            error: WireError {
                code: WireErrorCode::NotFound,
                message: "no such path".to_string(),
            },
        })
        .unwrap();
        assert_eq!(unavailable["kind"], "unavailable");
        assert_eq!(unconfirmed["kind"], "unconfirmed");
        assert_eq!(unconfirmed["op"], "lookup");
        assert_eq!(refused["kind"], "refused");
        assert_eq!(refused["code"], "NotFound");
        assert_ne!(
            unavailable["kind"], unconfirmed["kind"],
            "the frontend tells them apart from the JSON alone"
        );
        // The wire version the refusal decodes under is the pinned
        // one on both sides of the interface: the taxonomy never
        // drifts off the interface version, and client and server
        // agree on it by construction (a bump touches both crates,
        // and this assert names the pair).
        assert_eq!(WIRE_VERSION, wyrd_daemon::owner::WIRE_VERSION);
    }
}
