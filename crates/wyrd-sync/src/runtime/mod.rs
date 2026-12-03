//! Runtime: the sync engine and its durable bookkeeping.
//! `plan/` orchestrates passes; `plan/mod.rs::execute_inner` runs the
//! reconcile/fetch/commit loop. `engine/plan.rs` forwards the two
//! `execute_plan*` entry points and holds the fetch-backoff ledgers.
//! `state/` is the durable ledger of seen messages and fetch backlog.
//! `author/` is the write half (merges, recovery, admission).
//! `intake/` classifies arrivals before they touch state.
//! `ingest.rs` enforces decoder ceilings on untrusted bytes.
//! `reconcile`/`respond` are the trigger/response pair (OD-21-4).
//! `fetch/` drives bulk transfer; `bootstrap/` admits the first member.
//! `retention/` gates local residency; `engine/` owns the loop-facing API.

use std::collections::BTreeMap;

use wyrd_format::{BaoRoot, ContentId, Manifest, StorageId};

mod author;
mod bootstrap;
pub mod engine;
mod fetch;
mod intake;
mod plan;
pub(crate) mod reconcile;
pub(crate) mod respond;
pub mod retention;
#[cfg(test)]
pub(crate) mod test_util;

pub use engine::{
    sanitize_device_label, AdmitOutcome, DrainReport, DurabilityLevel, Engine, EngineError,
    ExecuteReport, JoinExpectation, MergePath, MergePlan, MergeSelection, PairingRequest,
    PublishBudget, RecoveryPath, RecoveryPlan, RecoveryPreview, RecoveryStatus, ResumeOutcome,
    SnapshotHead, TerminalState, UnqueuedClosure, MAX_DEVICE_LABEL_CHARS, MAX_PENDING_MESSAGES,
};
pub use retention::{RefusalLedger, RetentionGate, RetentionRefusal};
/// What one route-publication pass did. `published` counts the address
/// maps filled; `undecodable` counts announcements whose opaque
/// `node_addr` bytes the route codec refused — operability signal for a
/// snapshot that will report absent until a decodable route arrives.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RouteReport {
    /// Address maps filled by the route-publication pass.
    pub published: usize,
    /// Announcements whose opaque route bytes the codec refused.
    pub undecodable: usize,
}

/// Sources the engine's recorded routes feed before a fetch pass: the
/// interpretation of the announcement's opaque `node_addr` bytes into a
/// concrete source's address maps. The state is the engine's plain-data
/// projection ([`RuntimeState`]), so the engine itself never learns
/// which transport interprets it. No-op impls keep the in-memory fakes
/// honest about not carrying live routes.
pub trait RoutePublishing: crate::bulk::BulkSource {
    /// Push every route the durable state records. Returns what the
    /// pass published and what it refused to decode.
    fn publish_routes(&mut self, state: &RuntimeState) -> Result<RouteReport, EngineError>;

    /// Close the source's owned endpoint under `deadline`
    /// (graceful-or-abort: a wedged drain warns inside and reports
    /// success, so teardown proceeds). Defaults to a no-op — fakes
    /// own no endpoint — so every real source MUST override this:
    /// a silent default on a live endpoint would leak its runtime
    /// past teardown. Always reports success; the abort half is the
    /// caller dropping the source after this returns.
    fn shutdown(&mut self, _deadline: std::time::Duration) {}
}

/// Local residency policy for one content object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterializationState {
    /// Content is fetchable from peers but not wanted locally.
    RemoteOnly,
    /// Content is wanted locally and may be evicted.
    Cached,
    /// Content is wanted locally and must not be evicted.
    Pinned,
}

/// Transport/representation consistency: an empty map is a
/// representationless root (allowed); otherwise the eager root must be
/// one of the recorded values. Shared by [`RuntimeState::record_manifest`]
/// and the durable codec so the two gates cannot drift.
pub(crate) fn transport_is_represented(record: &ManifestRecord) -> bool {
    record.representations.is_empty()
        || record
            .representations
            .values()
            .any(|root| *root == record.transport)
}

/// A manifest record captured by the runtime state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestRecord {
    /// Whether this record is the snapshot's root manifest. Child subtree
    /// manifests share the same snapshot id, so callers must say which
    /// record establishes the snapshot head.
    pub is_root: bool,
    /// The manifest's logical content identity.
    pub manifest_id: ContentId,
    /// Sealed representations of this manifest envelope: each recorded
    /// `StorageId` maps to that representation's own transport root.
    /// Re-sealing uses a fresh nonce, so a re-sealed representation has
    /// a distinct `StorageId` and a distinct Bao root; keeping the pair
    /// lets the fetch plane address each representation independently
    /// rather than serving one representation's bytes under another's
    /// address (a shared manifest may be re-sealed by several holders).
    pub representations: BTreeMap<StorageId, BaoRoot>,
    /// The first representation this holder recorded (an entry of
    /// [`representations`](Self::representations)): the one the holder
    /// serves on the eager exchange route and, for an author, the one
    /// its announcement names. Deterministic under replay, which walks
    /// the same commit order.
    ///
    /// Invariant (enforced by [`RuntimeState::record_manifest`] and the
    /// durable codec): when `representations` is non-empty, `transport`
    /// is one of its values. An empty map is a representationless root:
    /// `transport` names the not-yet-recorded first representation and
    /// serves nothing until merges fill the map.
    pub transport: BaoRoot,
    /// The decoded manifest body.
    pub manifest: Manifest,
}

mod state;

pub use state::{
    MaterializationSummary, OutboxTotals, PendingObjectFetch, ReconciliationCounters, RuntimeError,
    RuntimeReconcile, RuntimeState,
};

#[cfg(test)]
mod tests_reconcile;
#[cfg(test)]
mod tests_records;
#[cfg(test)]
mod tests_support;
