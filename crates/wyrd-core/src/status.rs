//! Headless sync observations: structured sync status built from
//! durable state only. No mailbox, no bulk, no network — the read
//! half of the headless consumer contract (`sync status` today, GUI
//! or API surfaces later). Renderers consume these structs; they
//! never parse rendered output.
//!
//! The observation is side-effect free by construction: every durable
//! source (`runtime_state`, the membership log, head classification)
//! reads committed facts. Status never connects a mailbox, never
//! drains, never sends, and never touches the seen log. The one
//! non-fact row is [`RetentionView`]: a live read of the byte
//! accountant and the configured ceiling, folded in at observation
//! so the shell can state how much drive data is kept here. It moves
//! only as local bytes are retained or removed; it is never a sync
//! time, a peer delivery, or a liveness signal.

use std::collections::BTreeSet;

use wyrd_format::{
    DeviceId, EntryContent, ObjectStore, Snapshot, SnapshotId, Tree, MAX_PATH_DEPTH,
};
use wyrd_sync::disclosure::DisclosureRow;
use wyrd_sync::{
    authorization::Classification,
    membership::KnownState,
    runtime::{
        DurabilityLevel, Engine, EngineError, MaterializationSummary, OutboxTotals,
        ReconciliationCounters,
    },
};

use crate::live::PendingObligations;

/// One live head: the merge identity, its epoch, and its author.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadSummary {
    /// Merge identity of the live head.
    pub id: SnapshotId,
    /// Epoch the head was authored in.
    pub epoch: u64,
    /// Device that authored the head.
    pub author: DeviceId,
}

impl HeadSummary {
    /// Disclosure inventory (matrix conformance): the id is a
    /// content identifier (H6); epoch and author are snapshot
    /// authorship (H5). See [`wyrd_sync::disclosure`] for the rules.
    ///
    /// The destructure is exhaustive on purpose: adding a field
    /// without extending both the pattern and the map fails the
    /// build (OD-18-4 default-deny in compile-error form).
    pub fn disclosure_map(&self) -> &'static [(&'static str, DisclosureRow)] {
        let Self {
            id: _,
            epoch: _,
            author: _,
        } = self;
        &[
            ("id", DisclosureRow::H6),
            ("epoch", DisclosureRow::H5),
            ("author", DisclosureRow::H5),
        ]
    }
}

/// Authorization classification counts over every DAG head (not just
/// the live ones): eligible heads advance the view, every other
/// class is retained history with its reason attached. Named
/// counters rather than a map so a new classification variant fails
/// compilation here instead of silently disappearing from status.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HeadClasses {
    /// Heads advancing the view.
    pub eligible: usize,
    /// Retained canonical history.
    pub canonical_history: usize,
    /// Heads superseded by newer snapshots.
    pub superseded: usize,
    /// Heads stranded with no live route.
    pub stranded: usize,
    /// Heads voided by authorization.
    pub voided: usize,
    /// Heads awaiting closure.
    pub pending: usize,
    /// Heads rejected by authorization.
    pub rejected: usize,
}

impl HeadClasses {
    /// Disclosure inventory (matrix conformance): authorization-class
    /// counts at H5. Derived-classification rule: the counts disclose
    /// snapshot-authorship activity at counts grain — no ids, no
    /// authors — which the member verdict allows and no vault
    /// projection reads.
    pub fn disclosure_map(&self) -> &'static [(&'static str, DisclosureRow)] {
        let Self {
            eligible: _,
            canonical_history: _,
            superseded: _,
            stranded: _,
            voided: _,
            pending: _,
            rejected: _,
        } = self;
        use DisclosureRow::H5;
        &[
            ("eligible", H5),
            ("canonical_history", H5),
            ("superseded", H5),
            ("stranded", H5),
            ("voided", H5),
            ("pending", H5),
            ("rejected", H5),
        ]
    }
}

/// Mailbox posture as observed without connecting: configured relay
/// count only. Liveness (connected relays, stream state) requires a
/// live mailbox, which status deliberately never constructs — the
/// seen store opens read-write on connect, so even a health probe
/// would be a durable side effect. Liveness belongs to run reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MailboxView {
    /// Relays configured on the command line. Zero means fully
    /// offline: intake stays idle by construction.
    pub configured_relays: usize,
}

impl MailboxView {
    /// Disclosure inventory (matrix conformance): relay
    /// configuration is control-plane state (H9).
    ///
    /// The destructure is exhaustive on purpose (see
    /// [`HeadSummary::disclosure_map`]).
    pub fn disclosure_map(&self) -> &'static [(&'static str, DisclosureRow)] {
        let Self {
            configured_relays: _,
        } = self;
        &[("configured_relays", DisclosureRow::H9)]
    }
}

/// One peer as the durable surface sees it (OD-17-4 option A): an
/// opaque handle over a peer identity the status legitimately knows
/// — an obligation recipient or a live-head author from committed
/// facts. Handles are assigned in deterministic (byte) order at
/// observation, stable for the rendering and identical across
/// restarts over the same state. A handle is not a peer identity
/// namespace: nothing persists the numbering, and the same peer may
/// hold a different handle after the state changes. The run surface
/// names senders by `DeviceId` — a different set answering a
/// different question (who mailed us); this surface never prints
/// identities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerHandle {
    /// 1-based position in the observation's deterministic peer
    /// order: the rendered `peer-N`. Assigned once in [`observe`],
    /// so the struct and every renderer agree by construction.
    pub handle: usize,
    /// The peer this handle stands for. In-process only: renderers
    /// map it to `peer-N` and never print it.
    pub peer: DeviceId,
    /// Still-undischarged outbox pairs naming this peer. Zero for a
    /// head author nobody owes anything to. Covers the three
    /// itemized obligation classes only — staged carries are local
    /// re-authoring work owed to nobody, so they count in
    /// [`QueueDepth::outbox`] but on no peer line.
    pub pending: usize,
}

impl PeerHandle {
    /// Disclosure inventory (matrix conformance): the handle is an
    /// opaque visible-only identifier (O1 — an ordinal, not a
    /// count); the peer is a device identity (H8); the pending
    /// count is O4.
    ///
    /// The destructure is exhaustive on purpose (see
    /// [`HeadSummary::disclosure_map`]).
    pub fn disclosure_map(&self) -> &'static [(&'static str, DisclosureRow)] {
        let Self {
            handle: _,
            peer: _,
            pending: _,
        } = self;
        &[
            ("handle", DisclosureRow::O1),
            ("peer", DisclosureRow::H8),
            ("pending", DisclosureRow::O4),
        ]
    }
}

/// Backlog as a durable projection (OD-17-3 option C): the number of
/// currently outstanding durable work items, not the number of
/// entries resident in the process's mutation or want queue. Both
/// inputs are committed facts, so the projection is identical before
/// and after a restart over the same state — exactly what the
/// restart-equivalence predicate requires. A live gauge would answer
/// a different question ("what is queued in memory right now") and
/// cannot serve here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QueueDepth {
    /// Still-undischarged outbox pairs: announcements, transitions,
    /// capabilities, and carries. Who we owe, counted. Always the
    /// sum of the itemized obligations and `carries` below, so the
    /// renderer projects rather than infers.
    pub outbox: usize,
    /// Staged namespace carries inside the outbox total: local
    /// re-authoring work owed to nobody, hence on no peer line.
    pub carries: usize,
    /// Reconciliation gaps: announced snapshots without a root
    /// manifest, bodies, or child manifests, plus distinct wanted-
    /// but-not-local contents. What we still need, counted per
    /// missing artifact (a snapshot missing both its body and its
    /// root manifest needs two fetches, so it counts twice).
    pub fetch: usize,
}

impl QueueDepth {
    /// Disclosure inventory (matrix conformance): every field is a
    /// backlog count at O4.
    ///
    /// The destructure is exhaustive on purpose (see
    /// [`HeadSummary::disclosure_map`]).
    pub fn disclosure_map(&self) -> &'static [(&'static str, DisclosureRow)] {
        let Self {
            outbox: _,
            carries: _,
            fetch: _,
        } = self;
        use DisclosureRow::O4;
        &[("outbox", O4), ("carries", O4), ("fetch", O4)]
    }

    /// Total outstanding durable work items across both halves.
    pub fn total(&self) -> usize {
        self.outbox + self.fetch
    }

    /// True when nothing is owed and nothing is missing: the
    /// backlog half of convergence.
    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }
}

/// Advisory fact about this device's standing in the owner set at the
/// membership tip. Derived from the owner set alone — never from the
/// member count, which is a different set. `Unknown` means the tip or
/// its derived owner set is not available. This fact is reported "as
/// last reported": it never gates retention, eviction or removal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoleOwnerState {
    /// No tip, no derived owner set, or an empty owner set: there is
    /// no owner standing to report. An empty set is the terminal
    /// state after the last owner removes itself.
    Unknown,
    /// This device is the only owner at the tip.
    Sole,
    /// At least one other owner is present at the tip.
    NotSole,
}

/// Convergence from durable facts: whether the node has anything
/// left it could do, plus the heads that keep it from saying so.
/// Pending heads may still resolve (bytes, routes, or capabilities
/// outstanding); unfetchable heads are authorization-rejected —
/// terminal damage, not pending work — and are reported, never spun
/// on. Distinct from terminal fetch state (a separate issue's
/// state): rejection here is an authorization verdict, not a fetch
/// outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConvergenceState {
    /// True when the outbox is empty, the fetch projection is empty,
    /// no head awaits closure, and none is rejected. A node with
    /// rejected heads is diverged: something is wrong, even though
    /// no local action remains.
    pub converged: bool,
    /// Heads classified pending: closure outstanding.
    pub pending_heads: usize,
    /// Heads classified rejected: terminally unauthorizable.
    pub unfetchable_heads: usize,
}

impl ConvergenceState {
    /// Disclosure inventory (matrix conformance): the verdict plus
    /// head-class counts at H5 — the same authorization-class
    /// information [`HeadClasses::disclosure_map`] classifies, read
    /// straight from those counters. Derived-classification rule:
    /// the booleans summarize backlog and authorization-class state
    /// at counts grain — no ids, no authors — which the member
    /// verdict allows and no vault projection reads.
    ///
    /// The destructure is exhaustive on purpose (see
    /// [`HeadSummary::disclosure_map`]).
    pub fn disclosure_map(&self) -> &'static [(&'static str, DisclosureRow)] {
        let Self {
            converged: _,
            pending_heads: _,
            unfetchable_heads: _,
        } = self;
        use DisclosureRow::H5;
        &[
            ("converged", H5),
            ("pending_heads", H5),
            ("unfetchable_heads", H5),
        ]
    }
}

/// Drive-data retention at observation time: a live read of the byte
/// accountant and the configured ceiling, not a committed fact.
/// `None` on the status field means the observer held no accountant
/// (an unheld read or an older writer), never "zero bytes kept".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionView {
    /// Bytes of drive data currently kept on this device. Read off
    /// the accountant the store maintains; the same figure the
    /// receive and commit gates compare against a ceiling.
    pub retained_bytes: u64,
    /// The effective ceiling in bytes, if one is configured. `None`
    /// means no limit is set (unlimited), not an unknown value.
    pub ceiling: Option<u64>,
}

/// Structured sync status: outbox obligations with their
/// queued/delivered/pending split, the membership tip against held
/// secrets, live heads with classification, and mailbox posture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncStatus {
    /// Known canonical tip, if the log has one. `None` only on a
    /// drive with no observed membership at all.
    pub tip: Option<KnownState>,
    /// Epochs this device holds secrets for. Knowledge is not
    /// possession: a known epoch without its secret authorizes
    /// nothing until the capability arrives.
    pub held_epochs: Vec<u64>,
    /// Still-undischarged obligations, itemized per class.
    pub obligations: PendingObligations,
    /// Queued vs delivered counts the pending lists subtract.
    pub totals: OutboxTotals,
    /// Currently live heads.
    pub live_heads: Vec<HeadSummary>,
    /// Classification counts over every DAG head.
    pub head_classes: HeadClasses,
    /// Mailbox posture (configuration only, never liveness).
    pub mailbox: MailboxView,
    /// Known members at the tip, by count only: the denominator the
    /// peer handles divide. Zero when there is no tip.
    pub known_members: usize,
    /// This device's standing in the owner set, read from the owner
    /// set itself and never inferred from `known_members`. Advisory:
    /// consumers render it "as last reported" and never use it to
    /// refuse, evict or remove anything.
    pub sole_owner: SoleOwnerState,
    /// Opaque per-peer handles over obligation recipients and head
    /// authors, in deterministic order. Each entry's stored `handle`
    /// is the rendered `peer-N`.
    pub peers: Vec<PeerHandle>,
    /// Outstanding durable work: owed obligations plus missing
    /// fetches, from committed facts only.
    pub queue: QueueDepth,
    /// Reconciliation progress, from committed facts only: received
    /// peer statements plus obligations retired through
    /// reconciliation rather than relay acceptance. Counts only —
    /// classes, never identities — so the renderer cannot leak a
    /// TransitionId or DeviceId through this row. The outstanding
    /// gap is deliberately absent: answering is a live, volatile
    /// evaluation, so unanswered and stalled statements are a run
    /// observation (`sync now`), not a status input.
    pub reconciliation: ReconciliationCounters,
    /// Whether the node has converged, from durable facts.
    pub convergence: ConvergenceState,
    /// Materialization as counts: explicit residency policies plus
    /// locally held objects.
    pub materialization: MaterializationSummary,
    /// The durability level the drive reached (DG-2, normative in
    /// `docs/contracts/write-path.md`): Working with no recorded snapshot
    /// body, Committed while the drive announcement outbox is
    /// non-empty, Published once it is quiet (drive-global, not
    /// per-snapshot). Committed facts only, like every other row —
    /// and read off the already-rebuilt state, so status adds no
    /// store rebuild for it.
    pub durability: DurabilityLevel,
    /// Drive data kept on this device and its ceiling, if one is set.
    /// The only row not derived from committed facts: a live read of
    /// the accountant at observation, present only where the observer
    /// holds one. Never a disk figure, sync time, or liveness signal.
    pub retention: Option<RetentionView>,
}

impl SyncStatus {
    /// Disclosure inventory (matrix conformance): the complete
    /// field-to-row map the conformance tests pin. Identity- and
    /// membership-bearing fields map to their hidden rows
    /// (H5/H6/H8/H9); counts map to O4. The `durability` level and
    /// the `convergence` verdict map to H5: coarse snapshot-activity
    /// state, which the member verdict allows and no vault
    /// projection reads. See [`wyrd_sync::disclosure`] for the
    /// rules.
    ///
    /// The destructure is exhaustive on purpose: adding a field
    /// without extending both the pattern and the map fails the
    /// build (OD-18-4 default-deny in compile-error form).
    pub fn disclosure_map(&self) -> &'static [(&'static str, DisclosureRow)] {
        let Self {
            tip: _,
            held_epochs: _,
            obligations: _,
            totals: _,
            live_heads: _,
            head_classes: _,
            mailbox: _,
            known_members: _,
            sole_owner: _,
            peers: _,
            queue: _,
            reconciliation: _,
            convergence: _,
            materialization: _,
            durability: _,
            retention: _,
        } = self;
        use DisclosureRow::{H5, H8, H9, O4};
        &[
            ("tip", H8),
            ("held_epochs", H8),
            ("obligations", H9),
            ("totals", O4),
            ("live_heads", H5),
            ("head_classes", H5),
            ("mailbox", H9),
            ("known_members", H8),
            ("sole_owner", H8),
            ("peers", H8),
            ("queue", O4),
            ("reconciliation", O4),
            ("convergence", H5),
            ("materialization", O4),
            ("durability", H5),
            ("retention", O4),
        ]
    }

    /// Opaque handle for a peer identity, or 0 when the identity is
    /// absent. Zero is unreachable by construction — [`observe`]
    /// derives peers from every identity the status carries — so it
    /// stays opaque rather than leaking the id it failed to map.
    pub fn peer_handle(&self, peer: &DeviceId) -> usize {
        self.peers
            .iter()
            .find(|entry| entry.peer == *peer)
            .map(|entry| entry.handle)
            .unwrap_or(0)
    }
}

/// Remote-only heads: live eligible heads whose bodies are not all
/// locally present — the offline-export failure as a count. A head
/// counts when any reachable tree is absent from the object store or
/// any reachable file chunk lacks a durable possession claim; the
/// walk short-circuits per head on the first absence. Policy plays
/// no role on purpose: an evicted head is still not available
/// offline, and never-demanded bodies are exactly the case that
/// reads quiet everywhere else, so the gauge predicts the export
/// instead of repeating the fetch plan's demand-gated view.
///
/// Complementary gauges, never overlapping: closure-incomplete
/// heads (body, manifest, or tree records missing) stay under
/// `pending_heads`; authorization-rejected heads stay under
/// `unfetchable_heads`; in-flight work stays under `queue.fetch`.
/// Undecodable local tree bytes do not count — verification damage
/// is the quarantine/scrub domain — and content lost out of band
/// reads present until a scrub observes it (the scrub reconciles
/// the claims this walk trusts). Trees read store bytes (they
/// carry no possession claims and decode needs the bytes anyway);
/// chunks read the durable possession record, so no chunk byte
/// ever loads for this gauge. Head-bounded and counts-only: no
/// identities, no authors. A pure query — reads committed facts
/// and the store, commits nothing, connects to nothing — so it
/// runs anywhere `observe` runs, including offline.
pub fn remote_only_heads<S>(engine: &Engine, store: &S) -> Result<usize, EngineError>
where
    S: ObjectStore,
    S::Error: std::fmt::Debug,
{
    let state = engine.runtime_state()?;
    let mut count = 0;
    for head in engine.live_heads()? {
        match head_bodies_present(&state, store, head.snapshot()) {
            Ok(true) => {}
            Ok(false) => count += 1,
            Err(WalkError::Damaged) => {}
            Err(WalkError::Store(error)) => return Err(EngineError::ObjectStore(error)),
        }
    }
    Ok(count)
}

/// The walk's two failures: verification damage (owned elsewhere)
/// versus a store I/O failure (fails the observation, like the
/// export it predicts).
enum WalkError {
    Damaged,
    Store(String),
}

/// Whether one head's bodies are all locally present: every
/// reachable tree decodes from the object store and every reachable
/// file chunk holds a durable possession claim. Trees recurse with
/// a visited set (shared subtrees cost one lookup) and a depth cap
/// at the format maximum; symlinks carry no content. Short-circuits
/// on the first absence: a missing tree or chunk answers the only
/// question the gauge asks.
fn head_bodies_present<S>(
    state: &wyrd_sync::runtime::RuntimeState,
    store: &S,
    snapshot: &Snapshot,
) -> Result<bool, WalkError>
where
    S: ObjectStore,
    S::Error: std::fmt::Debug,
{
    let mut visited = BTreeSet::new();
    let mut stack = vec![(snapshot.tree, 0usize)];
    while let Some((tree_id, depth)) = stack.pop() {
        if !visited.insert(tree_id) {
            continue;
        }
        if depth > MAX_PATH_DEPTH {
            return Err(WalkError::Damaged);
        }
        let bytes = store
            .get(&tree_id)
            .map_err(|error| WalkError::Store(format!("{error:?}")))?;
        let Some(bytes) = bytes else {
            return Ok(false);
        };
        let tree = Tree::decode(&bytes).map_err(|_| WalkError::Damaged)?;
        for entry in tree.entries() {
            match &entry.content {
                EntryContent::File { chunks, .. } => {
                    for chunk in chunks {
                        if !state.is_local(chunk) {
                            return Ok(false);
                        }
                    }
                }
                EntryContent::Dir { subtree } => stack.push((*subtree, depth + 1)),
                EntryContent::Symlink { .. } => {}
            }
        }
    }
    Ok(true)
}

/// Observe sync status from durable state. Reads committed facts
/// only; commits nothing, connects to nothing. The retention row is
/// absent here: callers that hold the byte accountant use
/// [`observe_with_retention`] so the figure is real, never a
/// fabricated zero.
pub fn observe(engine: &Engine, configured_relays: usize) -> Result<SyncStatus, EngineError> {
    observe_with_retention(engine, configured_relays, None)
}

/// Observe sync status with the local retention figures folded in.
/// The accountant and ceiling come from the composition that opened
/// the store: the same tally the commit and receive gates compare
/// against, and the ceiling those gates enforce. Nothing here infers
/// residency, sync progress or liveness from the byte count.
pub fn observe_with_retention(
    engine: &Engine,
    configured_relays: usize,
    retention: Option<RetentionView>,
) -> Result<SyncStatus, EngineError> {
    let tip = engine.membership_log().known_state();
    let held_epochs = match &tip {
        Some(_) => engine.held_epochs()?,
        None => Vec::new(),
    };
    let state = engine.runtime_state()?;
    let obligations = PendingObligations {
        announcements: state.pending_announcements(),
        transitions: state.pending_transitions(),
        capabilities: state.pending_capabilities(),
    };
    let totals = state.outbox_totals();
    let live_heads = engine
        .live_heads()?
        .iter()
        .map(|head| {
            let snapshot = head.snapshot();
            HeadSummary {
                id: snapshot.snapshot_id(),
                epoch: snapshot.epoch,
                author: snapshot.author,
            }
        })
        .collect::<Vec<_>>();
    let mut head_classes = HeadClasses::default();
    for head in engine.snapshot_heads()? {
        match head.classification {
            Classification::Eligible => head_classes.eligible += 1,
            Classification::CanonicalHistory => head_classes.canonical_history += 1,
            Classification::Superseded => head_classes.superseded += 1,
            Classification::Stranded => head_classes.stranded += 1,
            Classification::Voided => head_classes.voided += 1,
            Classification::Pending(_) => head_classes.pending += 1,
            Classification::Rejected(_) => head_classes.rejected += 1,
        }
    }
    // Opaque handles over every identity the status carries:
    // obligation recipients plus head authors, deduplicated and
    // ordered by bytes so the numbering is deterministic — the same
    // state always renders the same handles, across restarts too.
    let mut peer_set = BTreeSet::new();
    let recipients = obligations
        .announcements
        .iter()
        .map(|(_, recipient)| recipient)
        .chain(
            obligations
                .transitions
                .iter()
                .map(|(_, recipient)| recipient),
        )
        .chain(
            obligations
                .capabilities
                .iter()
                .map(|(_, recipient)| recipient),
        );
    for recipient in recipients {
        peer_set.insert(*recipient);
    }
    for head in &live_heads {
        peer_set.insert(head.author);
    }
    let peers = peer_set
        .into_iter()
        .enumerate()
        .map(|(index, peer)| {
            let pending = obligations
                .announcements
                .iter()
                .map(|(_, recipient)| recipient)
                .chain(
                    obligations
                        .transitions
                        .iter()
                        .map(|(_, recipient)| recipient),
                )
                .chain(
                    obligations
                        .capabilities
                        .iter()
                        .map(|(_, recipient)| recipient),
                )
                .filter(|recipient| **recipient == peer)
                .count();
            PeerHandle {
                handle: index + 1,
                peer,
                pending,
            }
        })
        .collect::<Vec<_>>();
    let known_members = match &tip {
        Some(known) => engine
            .membership_log()
            .members_of(&known.transition_id)
            .map(|members| members.len())
            .unwrap_or(0),
        None => 0,
    };
    // Same predicate the CLI's sole-owner confirmation uses, but as an
    // advisory observation: no tip, no derived owner set and an empty
    // owner set all read as unknown. An empty set is terminal — saying
    // "another owner is present" there would invent a fact. The owner
    // set is queried directly; the member count cannot answer this.
    let sole_owner = match &tip {
        Some(known) => match engine.membership_log().owners_of(&known.transition_id) {
            Some(owners) if owners.is_empty() => SoleOwnerState::Unknown,
            Some(owners) if owners.len() == 1 && owners.contains(&engine.device()) => {
                SoleOwnerState::Sole
            }
            Some(_) => SoleOwnerState::NotSole,
            None => SoleOwnerState::Unknown,
        },
        None => SoleOwnerState::Unknown,
    };
    // The durable backlog (OD-17-3 option C): owed obligations
    // including the carry queue the itemized lists do not cover,
    // plus the reconciliation gaps. Committed facts on both sides.
    let reconcile = state.reconcile();
    let carries = state.pending_carries().len();
    let queue = QueueDepth {
        outbox: obligations.len() + carries,
        carries,
        fetch: reconcile.pending_snapshots.len()
            + reconcile.pending_snapshot_bodies.len()
            + reconcile.pending_manifests.len()
            + reconcile.pending_objects.len(),
    };
    let convergence = ConvergenceState {
        converged: queue.is_empty() && head_classes.pending == 0 && head_classes.rejected == 0,
        pending_heads: head_classes.pending,
        unfetchable_heads: head_classes.rejected,
    };
    let materialization = state.materialization_summary();
    let reconciliation = engine.reconciliation_counters()?;
    // The level reads off the already-rebuilt state: no third store
    // rebuild for the status path.
    let durability = state.durability_level();
    Ok(SyncStatus {
        tip,
        held_epochs,
        obligations,
        totals,
        live_heads,
        head_classes,
        mailbox: MailboxView { configured_relays },
        known_members,
        sole_owner,
        peers,
        queue,
        reconciliation,
        convergence,
        materialization,
        durability,
        retention,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wyrd_format::{ContentId, Entry, MemoryObjectStore, ObjectKind, ObjectStore, Tree};
    use wyrd_sync::keys::DeviceIdentitySecret;
    use wyrd_sync::runtime::DurabilityLevel;

    /// Scratch-drive uniquifier: wall-clock nanos collide across
    /// parallel tests on coarse clocks, so every scratch dir takes
    /// the next sequence number instead.
    static SCRATCH_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    fn scratch_dir(prefix: &str) -> std::path::PathBuf {
        let seq = SCRATCH_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "wyrd-core-status-{prefix}-{}-{}",
            std::process::id(),
            seq
        ))
    }

    /// A scratch two-member engine with one file authored: admitting
    /// the second device queues transition, capability, and
    /// announcement obligations to it.
    fn scratch_authored() -> (Engine, std::path::PathBuf) {
        let identity = DeviceIdentitySecret::generate().unwrap();
        scratch_authored_with(identity)
    }

    /// The same scratch state under a caller-chosen identity, so a
    /// test can reopen the drive with the identical secret.
    fn scratch_authored_with(identity: DeviceIdentitySecret) -> (Engine, std::path::PathBuf) {
        let dir = scratch_dir("authored");
        std::fs::create_dir_all(&dir).unwrap();
        let mut engine = Engine::create(dir.clone(), "core-test-pass", identity).unwrap();
        // Bytes live in the drive's own store: the admission carry
        // re-authors the head at the new epoch from these objects, so
        // a memory-only store would leave the carried epoch headless.
        let mut store = wyrd_format::FsObjectStore::open(dir.clone()).unwrap();
        let chunk = store.insert(ObjectKind::Chunk, b"status-bytes").unwrap();
        let root = Tree::from_entries(vec![Entry::file("f", 12, false, vec![chunk]).unwrap()])
            .unwrap()
            .insert_into(&mut store)
            .unwrap();
        engine.author_snapshot(&store, root).unwrap();
        let peer = DeviceIdentitySecret::generate().unwrap();
        let encryption = wyrd_sync::keys::DeviceEncryptionSecret::generate().unwrap();
        // The product path carries live heads across the transition
        // (see `transition_with_carry` in the CLI): stage before the
        // admission, then author the carried snapshots at the new
        // epoch so the drive keeps serving its files.
        engine.stage_carry_heads().unwrap();
        engine
            .admit_device(peer.device_id(), encryption.encryption_key())
            .unwrap();
        let store = wyrd_format::FsObjectStore::open(dir.clone()).unwrap();
        engine.carry_pending(&store).unwrap();
        (engine, dir)
    }

    /// A fresh drive observes genesis: tip at epoch one, its secret
    /// held, nothing owed, no heads until the first snapshot.
    #[test]
    fn fresh_drive_status_is_genesis_with_empty_outbox() {
        let dir = scratch_dir("fresh");
        std::fs::create_dir_all(&dir).unwrap();
        let identity = DeviceIdentitySecret::generate().unwrap();
        let engine = Engine::create(dir.clone(), "core-test-pass", identity).unwrap();
        let status = observe(&engine, 0).unwrap();
        let tip = status.tip.expect("genesis tip");
        assert_eq!(tip.epoch, 1);
        assert_eq!(status.held_epochs, vec![1]);
        assert!(status.obligations.is_empty());
        assert_eq!(status.totals, OutboxTotals::default());
        assert!(status.live_heads.is_empty());
        assert_eq!(status.mailbox.configured_relays, 0);
        // No obligations and no heads, so no handles — while the
        // genesis tip still names its sole member. Handles and
        // members are different denominators by design.
        assert!(status.peers.is_empty());
        assert_eq!(status.known_members, 1);
        assert!(status.queue.is_empty());
        assert!(status.convergence.converged);
        // An unheld read has no accountant: absent, never a fabricated
        // zero-byte claim or a synthesized ceiling.
        assert_eq!(status.retention, None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The retention row carries the accountant's count and the
    /// configured ceiling verbatim. A `None` ceiling means no limit
    /// was set, not an unknown value, and the count reaches zero
    /// honestly on a fresh store — it is not synthesized by observe.
    #[test]
    fn observe_with_retention_carries_count_and_ceiling() {
        let dir = scratch_dir("retention");
        std::fs::create_dir_all(&dir).unwrap();
        let identity = DeviceIdentitySecret::generate().unwrap();
        let engine = Engine::create(dir.clone(), "core-test-pass", identity).unwrap();

        let with_limit = observe_with_retention(
            &engine,
            0,
            Some(RetentionView {
                retained_bytes: 4096,
                ceiling: Some(8192),
            }),
        )
        .unwrap();
        assert_eq!(
            with_limit.retention,
            Some(RetentionView {
                retained_bytes: 4096,
                ceiling: Some(8192),
            })
        );

        let unlimited = observe_with_retention(
            &engine,
            0,
            Some(RetentionView {
                retained_bytes: 0,
                ceiling: None,
            }),
        )
        .unwrap();
        assert_eq!(
            unlimited.retention,
            Some(RetentionView {
                retained_bytes: 0,
                ceiling: None,
            })
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The owner fact comes from the owner set, not the member count.
    /// Admitting a member doubles the count but leaves this device the
    /// sole owner; handing ownership over flips the fact to `NotSole`
    /// with the same count.
    #[test]
    fn sole_owner_comes_from_the_owner_set_not_the_member_count() {
        let dir = scratch_dir("owner");
        std::fs::create_dir_all(&dir).unwrap();
        let identity = DeviceIdentitySecret::generate().unwrap();
        let mut engine = Engine::create(dir.clone(), "core-test-pass", identity).unwrap();
        assert_eq!(
            observe(&engine, 0).unwrap().sole_owner,
            SoleOwnerState::Sole
        );

        let peer = DeviceIdentitySecret::generate().unwrap();
        let encryption = wyrd_sync::keys::DeviceEncryptionSecret::generate().unwrap();
        engine
            .admit_device(peer.device_id(), encryption.encryption_key())
            .unwrap();
        let with_member = observe(&engine, 0).unwrap();
        assert_eq!(with_member.known_members, 2);
        assert_eq!(
            with_member.sole_owner,
            SoleOwnerState::Sole,
            "a member is not an owner"
        );

        engine.set_owners(peer.device_id()).unwrap();
        let handed_over = observe(&engine, 0).unwrap();
        assert_eq!(handed_over.known_members, 2);
        assert_eq!(
            handed_over.sole_owner,
            SoleOwnerState::NotSole,
            "the owner set moved even though the member count did not"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The terminal state after the last owner removes itself has an
    /// empty owner set. Reporting "other owners present" there would
    /// invent a fact, so it reads as unknown and falls back to the
    /// conditional removal explanation.
    #[test]
    fn terminal_empty_owner_set_reports_unknown() {
        let dir = scratch_dir("terminal-owner");
        std::fs::create_dir_all(&dir).unwrap();
        let identity = DeviceIdentitySecret::generate().unwrap();
        let mut engine = Engine::create(dir.clone(), "core-test-pass", identity).unwrap();
        engine.remove_device(engine.device()).unwrap();
        let status = observe(&engine, 0).unwrap();
        let tip = status.tip.as_ref().expect("tip survives the removal");
        let owners = engine
            .membership_log()
            .owners_of(&tip.transition_id)
            .expect("owners");
        assert!(owners.is_empty(), "the terminal state is reachable");
        assert_eq!(
            status.sole_owner,
            SoleOwnerState::Unknown,
            "no owners is not 'another owner present'"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Admitting a peer queues the catch-up chain: one transition
    /// and one capability to it, plus one announcement per lineage
    /// member (the carried head plus its ancestry, each exactly
    /// once). Queued is four, delivered is zero, and the carried
    /// head stays live and eligible.
    #[test]
    fn admission_queues_all_three_obligation_classes() {
        let (engine, dir) = scratch_authored();
        let status = observe(&engine, 2).unwrap();
        assert_eq!(status.obligations.announcements.len(), 2);
        assert_eq!(status.obligations.transitions.len(), 1);
        assert_eq!(status.obligations.capabilities.len(), 1);
        assert_eq!(status.obligations.len(), 4);
        assert_eq!(status.totals.announcements_queued, 2);
        assert_eq!(status.totals.transitions_queued, 1);
        assert_eq!(status.totals.capabilities_queued, 1);
        assert_eq!(status.totals.announcements_delivered, 0);
        assert_eq!(status.totals.transitions_delivered, 0);
        assert_eq!(status.totals.capabilities_delivered, 0);
        assert_eq!(status.live_heads.len(), 1);
        assert_eq!(status.head_classes.eligible, 1);
        assert_eq!(status.mailbox.configured_relays, 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Observation commits nothing: two reads agree exactly.
    #[test]
    fn observation_is_repeatable() {
        let (engine, dir) = scratch_authored();
        assert_eq!(observe(&engine, 0).unwrap(), observe(&engine, 0).unwrap());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// DG-2 (OD-03-C): the status carries the drive's durability
    /// level from committed facts — Working on a fresh drive,
    /// Published for a lone participant's author, Committed while
    /// the admission fixture's obligations are queued.
    #[test]
    fn durability_level_is_observed_from_durable_state() {
        let dir = scratch_dir("level");
        std::fs::create_dir_all(&dir).unwrap();
        let identity = DeviceIdentitySecret::from_bytes([0xD3; 32]).unwrap();
        let mut engine = Engine::create(dir.clone(), "core-test-pass", identity).unwrap();
        assert_eq!(
            observe(&engine, 0).unwrap().durability,
            DurabilityLevel::Working
        );
        // A lone participant's author announces to nobody.
        let mut store = wyrd_format::FsObjectStore::open(dir.clone()).unwrap();
        let chunk = store.insert(ObjectKind::Chunk, b"level-bytes").unwrap();
        let root = Tree::from_entries(vec![Entry::file("f", 11, false, vec![chunk]).unwrap()])
            .unwrap()
            .insert_into(&mut store)
            .unwrap();
        engine.author_snapshot(&store, root).unwrap();
        drop(store);
        assert_eq!(
            observe(&engine, 0).unwrap().durability,
            DurabilityLevel::Published
        );
        drop(engine);
        let reopened = Engine::open_keystore(
            dir.clone(),
            "core-test-pass",
            DeviceIdentitySecret::from_bytes([0xD3; 32]).unwrap(),
        )
        .unwrap();
        assert_eq!(
            observe(&reopened, 0).unwrap().durability,
            DurabilityLevel::Published,
            "the level derives from committed facts, never memory"
        );
        drop(reopened);
        std::fs::remove_dir_all(dir).unwrap();

        // The admission fixture owes obligations, so its writes sit
        // at Committed until the sends discharge them.
        let (engine, dir) = scratch_authored();
        assert_eq!(
            observe(&engine, 0).unwrap().durability,
            DurabilityLevel::Committed
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Pending obligations survive the reopen as obligations: the
    /// admission fixture owes two announcements, one transition, and
    /// one capability, and the reopened engine owes the same pairs to
    /// the same recipients with the same queued/delivered split —
    /// the obligation invariant's replay half at the status row. The
    /// whole-status equality is the tripwire
    /// (`queue_depth_is_a_durable_projection`); this test names the
    /// row the tripwire covers.
    #[test]
    fn restart_equivalence_pending_obligations_match() {
        let identity = DeviceIdentitySecret::from_bytes([0xC1; 32]).unwrap();
        let (engine, dir) = scratch_authored_with(identity);
        let before = observe(&engine, 0).unwrap();
        assert_eq!(before.obligations.announcements.len(), 2);
        assert_eq!(before.obligations.transitions.len(), 1);
        assert_eq!(before.obligations.capabilities.len(), 1);
        assert_eq!(before.obligations.len(), 4, "the fixture owes a backlog");
        drop(engine);
        let reopened = Engine::open_keystore(
            dir.clone(),
            "core-test-pass",
            DeviceIdentitySecret::from_bytes([0xC1; 32]).unwrap(),
        )
        .unwrap();
        let after = observe(&reopened, 0).unwrap();
        assert_eq!(after.obligations, before.obligations);
        assert_eq!(after.totals, before.totals);
        drop(reopened);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Peer handles are opaque and deterministic: the admission
    /// fixture names two identities (the admitted peer, owed four
    /// pairs, and our own device, authoring the live head), so the
    /// status carries exactly two handles in byte order, the pending
    /// counts sum to the owed pairs, and no handle leaks an identity
    /// — the stored handle is the rendered one, never a printed id.
    #[test]
    fn peer_handles_are_opaque_and_deterministic() {
        let (engine, dir) = scratch_authored();
        let status = observe(&engine, 0).unwrap();
        assert_eq!(status.peers.len(), 2, "recipient plus author");
        assert_eq!(status.known_members, 2, "owner plus admitted peer");
        let pending: usize = status.peers.iter().map(|entry| entry.pending).sum();
        assert_eq!(pending, status.obligations.len());
        assert_eq!(pending, 4);
        // Byte order, 1-based handles, every carried identity mapped.
        // Handles are assigned once in observe(); the loop below
        // proves the struct and the renderer agree by construction.
        let mut ordered: Vec<DeviceId> = status.peers.iter().map(|entry| entry.peer).collect();
        ordered.sort();
        let peers: Vec<DeviceId> = status.peers.iter().map(|entry| entry.peer).collect();
        assert_eq!(peers, ordered);
        for (index, entry) in status.peers.iter().enumerate() {
            assert_eq!(entry.handle, index + 1);
            assert_eq!(status.peer_handle(&entry.peer), index + 1);
        }
        assert_eq!(
            status.peer_handle(&DeviceId::from_bytes([0xFF; 32])),
            0,
            "unknown identities map to the opaque zero, never printed"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The whole projection is restart-equivalent (OD-17-3 option
    /// C's gate): reopening over the same committed facts observes
    /// the identical status — same queue depth, same handles, same
    /// convergence. The admission fixture owes a nonzero backlog, so
    /// the equality is not a vacuous all-empty comparison.
    #[test]
    fn queue_depth_is_a_durable_projection() {
        let identity = DeviceIdentitySecret::from_bytes([0xC0; 32]).unwrap();
        let (engine, dir) = scratch_authored_with(identity);
        let before = observe(&engine, 0).unwrap();
        assert_eq!(before.queue.outbox, 4, "the fixture owes a backlog");
        assert!(
            !before.convergence.converged,
            "owed obligations diverge: {before:?}"
        );
        drop(engine);
        let reopened = Engine::open_keystore(
            dir.clone(),
            "core-test-pass",
            DeviceIdentitySecret::from_bytes([0xC0; 32]).unwrap(),
        )
        .unwrap();
        let after = observe(&reopened, 0).unwrap();
        assert_eq!(before, after);
        drop(reopened);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The reconciliation row reads the durable counters: no
    /// statement received and nothing retired on these fixtures, and
    /// the row survives the reopen like every other status input.
    /// Nonzero progress is pinned where the statements live
    /// (`reconciliation_counters_replay_from_durable_facts`); this
    /// test pins that `observe` surfaces those counters rather than
    /// a live guess.
    #[test]
    fn reconciliation_row_is_a_durable_projection() {
        let identity = DeviceIdentitySecret::from_bytes([0xC2; 32]).unwrap();
        let (engine, dir) = scratch_authored_with(identity);
        let before = observe(&engine, 0).unwrap();
        assert_eq!(
            before.reconciliation,
            ReconciliationCounters::default(),
            "no statements flow through these fixtures: {before:?}"
        );
        drop(engine);
        let reopened = Engine::open_keystore(
            dir.clone(),
            "core-test-pass",
            DeviceIdentitySecret::from_bytes([0xC2; 32]).unwrap(),
        )
        .unwrap();
        let after = observe(&reopened, 0).unwrap();
        assert_eq!(before.reconciliation, after.reconciliation);
        drop(reopened);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The remote-only gauge is quiet when every live head's bodies
    /// are local: an authored drive observed over its own store
    /// names zero remote-only heads.
    #[test]
    fn remote_only_heads_quiet_when_bodies_local() {
        let (engine, dir) = scratch_authored();
        let store = wyrd_format::FsObjectStore::open(dir.clone()).unwrap();
        assert_eq!(
            remote_only_heads(&engine, &store).unwrap(),
            0,
            "authored bodies over their own store are not remote-only"
        );
        drop(engine);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A head whose tree never landed counts: the member half of the
    /// join-write red — the announcement is known (the head is
    /// live) but the root tree is absent from the store.
    #[test]
    fn remote_only_heads_fires_on_missing_tree() {
        let (engine, dir) = scratch_authored();
        let empty = MemoryObjectStore::default();
        assert_eq!(
            remote_only_heads(&engine, &empty).unwrap(),
            1,
            "a live head with no tree in the store is remote-only"
        );
        drop(engine);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A head whose tree is present but whose chunk claim is gone
    /// counts: the owner half of the join-write red — structure
    /// resolved, one chunk never fetched (or evicted), export fails.
    /// The claim is cleared the same way eviction and scrub clear
    /// it, so the gauge reads the durable possession record, never
    /// a live guess.
    #[test]
    fn remote_only_heads_fires_on_cleared_chunk_claim() {
        let (mut engine, dir) = scratch_authored();
        let chunk = ContentId::derive(ObjectKind::Chunk, b"status-bytes");
        assert_eq!(engine.record_objects_removed(&[chunk]).unwrap(), 1);
        let store = wyrd_format::FsObjectStore::open(dir.clone()).unwrap();
        assert_eq!(
            remote_only_heads(&engine, &store).unwrap(),
            1,
            "a live head with a cleared chunk claim is remote-only"
        );
        drop(engine);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Undecodable local tree bytes do not count: verification
    /// damage is the quarantine/scrub domain, and counting damage
    /// here would misattribute it as absence.
    #[test]
    fn remote_only_heads_skips_undecodable_trees() {
        struct GarbageTrees(MemoryObjectStore);
        impl ObjectStore for GarbageTrees {
            type Error = wyrd_format::MemoryStoreError;
            fn insert(&mut self, kind: ObjectKind, data: &[u8]) -> Result<ContentId, Self::Error> {
                self.0.insert(kind, data)
            }
            fn insert_verified(
                &mut self,
                kind: ObjectKind,
                expected: &ContentId,
                data: &[u8],
            ) -> Result<(), Self::Error> {
                self.0.insert_verified(kind, expected, data)
            }
            fn get(&self, _id: &ContentId) -> Result<Option<Vec<u8>>, Self::Error> {
                Ok(Some(b"not a tree".to_vec()))
            }
            fn has(&self, id: &ContentId) -> Result<bool, Self::Error> {
                self.0.has(id)
            }
        }
        let (engine, dir) = scratch_authored();
        let store = GarbageTrees(MemoryObjectStore::default());
        assert_eq!(
            remote_only_heads(&engine, &store).unwrap(),
            0,
            "local damage is not remote-only absence"
        );
        drop(engine);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
