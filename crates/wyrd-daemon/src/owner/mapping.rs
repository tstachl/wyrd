//! Domain-to-wire conversions for the drive-owner interface: every
//! mapping between the core/sync/format domain types and the owned
//! protocol types in `wyrd_owner_client`. The conversions live here —
//! in the daemon that owns the server — never in the client crate, so
//! the client crate's dependency closure stays domain-free.
//!
//! The disclosure-map habit from the old inline impls is preserved:
//! each conversion destructures its source exhaustively, so adding a
//! field to a domain type fails the build here until the mapping
//! decides what the wire says about it.

use std::collections::BTreeMap;

use wyrd_core::live::{
    MemberRole, OwnerObservation, PendingObligations, PoisonCounts, RosterSnapshot, SyncReport,
};
use wyrd_core::mutation::{
    FileIdentity, FoldDisposition, FoldForcerOutcome, MutationError, MutationKind, MutationOutcome,
    ParentToken,
};
use wyrd_core::policy::{FileResidency, LocalPresence, PolicyError, RetentionPolicy};
use wyrd_core::projection::{FreshnessState, ProjectionFreshness};
use wyrd_core::quarantine::QuarantineReport;
use wyrd_core::scrub::ScrubReport;
use wyrd_core::status::{
    ConvergenceState, HeadClasses, HeadSummary, MailboxView, PeerHandle, QueueDepth, RetentionView,
    SoleOwnerState, SyncStatus,
};
use wyrd_core::view::{Attr, ConflictVersion, DirEntry, Kind, Node};
use wyrd_format::{ContentId, EntryIdentity, SnapshotId};
use wyrd_settings::DiagnosticLevel;
use wyrd_sync::membership::KnownState;
use wyrd_sync::runtime::{
    DrainReport, DurabilityLevel, ExecuteReport, MaterializationSummary, OutboxTotals,
    ReconciliationCounters,
};
use wyrd_sync::transport::mailbox::MailboxSnapshot;

use wyrd_owner_client::wire::*;

use crate::owner::ledger::LedgerEntry;

/// Encode 32 raw identifier bytes as wire hex.
fn hex_id(bytes: &[u8; 32]) -> String {
    hex::encode(bytes)
}

/// Parse wire hex back into 32 raw identifier bytes.
pub(crate) fn parse_id(raw: &str) -> Result<[u8; 32], String> {
    let bytes = hex::decode(raw).map_err(|error| format!("invalid id hex: {error}"))?;
    bytes
        .try_into()
        .map_err(|bytes: Vec<u8>| format!("id hex decodes to {} bytes, want 32", bytes.len()))
}

/// Map `Kind` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_kind(kind: Kind) -> WireKind {
    match kind {
        Kind::File => WireKind::File,
        Kind::Dir => WireKind::Dir,
        Kind::Symlink => WireKind::Symlink,
        Kind::Conflict => WireKind::Conflict,
    }
}

/// Map the closed diagnostics level to its wire form. The enum is
/// closed on both sides, so this conversion is total: no level can
/// be silently coerced to another one.
pub fn wire_diagnostic_level(level: DiagnosticLevel) -> WireDiagnosticLevel {
    match level {
        DiagnosticLevel::Default => WireDiagnosticLevel::Default,
        DiagnosticLevel::Detailed => WireDiagnosticLevel::Detailed,
    }
}

/// Map the wire diagnostics level back to the settings type.
pub fn diagnostic_level_from_wire(level: WireDiagnosticLevel) -> DiagnosticLevel {
    match level {
        WireDiagnosticLevel::Default => DiagnosticLevel::Default,
        WireDiagnosticLevel::Detailed => DiagnosticLevel::Detailed,
    }
}

/// Map `WireKind` back to its domain form.
pub fn kind_from_wire(kind: WireKind) -> Kind {
    match kind {
        WireKind::File => Kind::File,
        WireKind::Dir => Kind::Dir,
        WireKind::Symlink => Kind::Symlink,
        WireKind::Conflict => Kind::Conflict,
    }
}
/// Map `Attr` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_attr(attr: &Attr) -> WireAttr {
    let Attr {
        kind,
        size,
        executable,
        identity,
    } = *attr;
    WireAttr {
        kind: wire_kind(kind),
        size,
        executable,
        identity: identity.map(|id| hex_id(id.as_bytes())),
    }
}

/// Map `WireAttr` back to its domain form.
pub fn attr_from_wire(attr: WireAttr) -> Result<Attr, String> {
    Ok(Attr {
        kind: kind_from_wire(attr.kind),
        size: attr.size,
        executable: attr.executable,
        identity: attr
            .identity
            .map(|hex| {
                parse_id(&hex)
                    .map(EntryIdentity::from_bytes)
                    .map_err(|error| format!("invalid entry identity {hex:?}: {error}"))
            })
            .transpose()?,
    })
}
/// Map `Node` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_node(node: &Node) -> WireNode {
    match node {
        Node::File {
            size,
            executable,
            chunks,
            identity,
        } => WireNode::File {
            size: *size,
            executable: *executable,
            chunks: chunks.iter().map(|id| hex_id(id.as_bytes())).collect(),
            identity: identity.map(|id| hex_id(id.as_bytes())),
        },
        Node::Dir { subtree, identity } => WireNode::Dir {
            subtree: hex_id(subtree.as_bytes()),
            identity: identity.map(|id| hex_id(id.as_bytes())),
        },
        Node::Symlink { target, identity } => WireNode::Symlink {
            target: target.clone(),
            identity: identity.map(|id| hex_id(id.as_bytes())),
        },
        Node::MergedDir { subtrees, identity } => WireNode::MergedDir {
            subtrees: subtrees
                .iter()
                .map(|(snapshot, content)| {
                    (hex_id(snapshot.as_bytes()), hex_id(content.as_bytes()))
                })
                .collect(),
            identity: identity.map(|id| hex_id(id.as_bytes())),
        },
        Node::Conflict { versions } => WireNode::Conflict {
            versions: versions.iter().map(wire_conflict_version).collect(),
        },
    }
}

/// Map `ConflictVersion` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_conflict_version(version: &ConflictVersion) -> WireConflictVersion {
    let ConflictVersion {
        snapshot,
        timestamp,
        node,
    } = version;
    WireConflictVersion {
        snapshot: hex_id(snapshot.as_bytes()),
        timestamp: *timestamp,
        node: Box::new(wire_node(node)),
    }
}

/// Map `WireNode` back to its domain form.
pub fn node_from_wire(node: &WireNode) -> Result<Node, String> {
    match node {
        WireNode::File {
            size,
            executable,
            chunks,
            identity,
        } => {
            let mut ids = Vec::with_capacity(chunks.len());
            for raw in chunks {
                ids.push(ContentId::from_bytes(parse_id(raw)?));
            }
            Ok(Node::File {
                size: *size,
                executable: *executable,
                chunks: ids,
                identity: wire_identity(identity)?,
            })
        }
        WireNode::Dir { subtree, identity } => Ok(Node::Dir {
            subtree: ContentId::from_bytes(parse_id(subtree)?),
            identity: wire_identity(identity)?,
        }),
        WireNode::Symlink { target, identity } => Ok(Node::Symlink {
            target: target.clone(),
            identity: wire_identity(identity)?,
        }),
        WireNode::MergedDir { subtrees, identity } => {
            let mut pairs = Vec::with_capacity(subtrees.len());
            for (snapshot, content) in subtrees {
                pairs.push((
                    SnapshotId::from_bytes(parse_id(snapshot)?),
                    ContentId::from_bytes(parse_id(content)?),
                ));
            }
            Ok(Node::MergedDir {
                subtrees: pairs,
                identity: wire_identity(identity)?,
            })
        }
        WireNode::Conflict { versions } => {
            let mut out = Vec::with_capacity(versions.len());
            for version in versions {
                out.push(ConflictVersion {
                    snapshot: SnapshotId::from_bytes(parse_id(&version.snapshot)?),
                    timestamp: version.timestamp,
                    node: node_from_wire(&version.node)?,
                });
            }
            Ok(Node::Conflict { versions: out })
        }
    }
}
/// The entry token a node resolves under, if it carries one.
/// File, dir, symlink, and agreed merged-dir nodes carry the
/// entry's stable token; pre-identity entries carry none. Conflict
/// is a synthetic view with no token of its own, so it never
/// matches a presented identity — a path that conflicted behind a
/// verified token refuses instead of serving.
pub fn node_token(node: &Node) -> Option<EntryIdentity> {
    match node {
        Node::File { identity, .. }
        | Node::Dir { identity, .. }
        | Node::Symlink { identity, .. }
        | Node::MergedDir { identity, .. } => *identity,
        Node::Conflict { .. } => None,
    }
}

/// Parse a required wire identity: the mutation precondition must
/// name 32 hex bytes — absent or malformed is `Malformed`, never a
/// silent path-only mutation. The identity-bound read reuses the
/// same rule: present must parse, never silently dropped.
pub fn wire_expected_identity(hex: &str) -> Result<EntryIdentity, String> {
    parse_id(hex)
        .map(EntryIdentity::from_bytes)
        .map_err(|error| format!("invalid expected identity {hex:?}: {error}"))
}

/// Parse an optional wire identity: absent stays absent (pre-identity
/// data), present must be 32 hex bytes — never silently dropped.
pub fn wire_identity(hex: &Option<String>) -> Result<Option<EntryIdentity>, String> {
    hex.as_deref()
        .map(|raw| {
            parse_id(raw)
                .map(EntryIdentity::from_bytes)
                .map_err(|error| format!("invalid entry identity {raw:?}: {error}"))
        })
        .transpose()
}

/// Map `DirEntry` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_dir_entry(entry: &DirEntry) -> WireDirEntry {
    let DirEntry { name, node } = entry;
    WireDirEntry {
        name: name.clone(),
        node: wire_node(node),
    }
}

/// Map `HeadSummary` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_head_summary(head: &HeadSummary) -> WireHeadSummary {
    let HeadSummary { id, epoch, author } = head;
    WireHeadSummary {
        id: hex_id(id.as_bytes()),
        epoch: *epoch,
        author: hex_id(author.as_bytes()),
    }
}

/// Map `HeadClasses` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_head_classes(classes: &HeadClasses) -> WireHeadClasses {
    let HeadClasses {
        eligible,
        canonical_history,
        superseded,
        stranded,
        voided,
        pending,
        rejected,
    } = classes;
    WireHeadClasses {
        eligible: *eligible,
        canonical_history: *canonical_history,
        superseded: *superseded,
        stranded: *stranded,
        voided: *voided,
        pending: *pending,
        rejected: *rejected,
    }
}

/// Map `MailboxView` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_mailbox_view(view: &MailboxView) -> WireMailboxView {
    let MailboxView { configured_relays } = *view;
    WireMailboxView { configured_relays }
}

/// Map `PeerHandle` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_peer_handle(handle: &PeerHandle) -> WirePeerHandle {
    // Handles are opaque, not secret, but the identity behind
    // them stays server-side: the wire carries the handle's own
    // number and pending count, and the peer column renders the
    // same `peer-N` form the CLI prints. The destructure is
    // exhaustive so a new peer field fails here, not on the wire.
    let PeerHandle {
        handle,
        peer: _,
        pending,
    } = handle;
    WirePeerHandle {
        handle: *handle,
        peer: format!("peer-{handle}"),
        pending: *pending,
    }
}

/// Map `QueueDepth` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_queue_depth(queue: &QueueDepth) -> WireQueueDepth {
    let QueueDepth {
        outbox,
        carries,
        fetch,
    } = *queue;
    WireQueueDepth {
        outbox,
        carries,
        fetch,
    }
}

/// Map `PendingObligations` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_pending_obligations(obligations: &PendingObligations) -> WirePendingObligations {
    let PendingObligations {
        announcements,
        transitions,
        capabilities,
    } = obligations;
    WirePendingObligations {
        announcements: announcements
            .iter()
            .map(|(snapshot, recipient)| {
                (hex_id(snapshot.as_bytes()), hex_id(recipient.as_bytes()))
            })
            .collect(),
        transitions: transitions
            .iter()
            .map(|(transition, recipient)| {
                (hex_id(transition.as_bytes()), hex_id(recipient.as_bytes()))
            })
            .collect(),
        capabilities: capabilities
            .iter()
            .map(|(epoch, recipient)| (*epoch, hex_id(recipient.as_bytes())))
            .collect(),
    }
}

/// Map `OutboxTotals` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_outbox_totals(totals: &OutboxTotals) -> WireOutboxTotals {
    let OutboxTotals {
        announcements_queued,
        announcements_delivered,
        transitions_queued,
        transitions_delivered,
        capabilities_queued,
        capabilities_delivered,
    } = *totals;
    WireOutboxTotals {
        announcements_queued,
        announcements_delivered,
        transitions_queued,
        transitions_delivered,
        capabilities_queued,
        capabilities_delivered,
    }
}

/// Map `ConvergenceState` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_convergence_state(state: &ConvergenceState) -> WireConvergenceState {
    let ConvergenceState {
        converged,
        pending_heads,
        unfetchable_heads,
    } = *state;
    WireConvergenceState {
        converged,
        pending_heads,
        unfetchable_heads,
    }
}

/// Map `ReconciliationCounters` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_reconciliation_counters(
    counters: &ReconciliationCounters,
) -> WireReconciliationCounters {
    let ReconciliationCounters {
        statements_received,
        transitions_reconciled,
        capabilities_reconciled,
        announcements_reconciled,
    } = *counters;
    WireReconciliationCounters {
        statements_received,
        transitions_reconciled,
        capabilities_reconciled,
        announcements_reconciled,
    }
}

/// Map `MaterializationSummary` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_materialization_summary(
    summary: &MaterializationSummary,
) -> WireMaterializationSummary {
    let MaterializationSummary {
        pinned,
        cached,
        local_objects,
    } = *summary;
    WireMaterializationSummary {
        pinned,
        cached,
        local_objects,
    }
}

/// Map `DurabilityLevel` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_durability_level(level: &DurabilityLevel) -> WireDurabilityLevel {
    match level {
        DurabilityLevel::Working => WireDurabilityLevel::Working,
        DurabilityLevel::Committed => WireDurabilityLevel::Committed,
        DurabilityLevel::Published => WireDurabilityLevel::Published,
    }
}

/// Map `KnownState` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_known_state(known: &KnownState) -> WireKnownState {
    let KnownState {
        epoch,
        transition_id,
        members_root,
        owners_root,
        readers_root,
    } = known;
    WireKnownState {
        epoch: *epoch,
        transition_id: hex_id(transition_id.as_bytes()),
        members_root: hex::encode(members_root),
        owners_root: hex::encode(owners_root),
        readers_root: hex::encode(readers_root),
    }
}

/// Map `SoleOwnerState` to its wire form. The fact stays advisory:
/// the mapping carries it verbatim and adds no judgment.
pub fn wire_sole_owner_state(state: &SoleOwnerState) -> WireSoleOwnerState {
    match state {
        SoleOwnerState::Unknown => WireSoleOwnerState::Unknown,
        SoleOwnerState::Sole => WireSoleOwnerState::Sole,
        SoleOwnerState::NotSole => WireSoleOwnerState::NotSole,
    }
}

/// Map `SyncStatus` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_sync_status(status: &SyncStatus) -> WireSyncStatus {
    // Exhaustive destructure: a new status row fails the build
    // here until the mapping decides where it belongs on the
    // wire. No row is silently dropped.
    let SyncStatus {
        tip,
        held_epochs,
        obligations,
        totals,
        live_heads,
        head_classes,
        mailbox,
        known_members,
        sole_owner,
        peers,
        queue,
        reconciliation,
        convergence,
        materialization,
        durability,
        retention,
    } = status;
    WireSyncStatus {
        tip: tip.as_ref().map(wire_known_state),
        held_epochs: held_epochs.clone(),
        obligations: wire_pending_obligations(obligations),
        totals: wire_outbox_totals(totals),
        live_heads: live_heads.iter().map(wire_head_summary).collect(),
        head_classes: wire_head_classes(head_classes),
        mailbox: wire_mailbox_view(mailbox),
        known_members: *known_members,
        sole_owner: wire_sole_owner_state(sole_owner),
        peers: peers.iter().map(wire_peer_handle).collect(),
        queue: wire_queue_depth(queue),
        reconciliation: wire_reconciliation_counters(reconciliation),
        convergence: wire_convergence_state(convergence),
        materialization: wire_materialization_summary(materialization),
        durability: wire_durability_level(durability),
        retention: retention.as_ref().map(wire_retention),
    }
}

/// Map the optional retention figures to their wire form. `None`
/// stays absent — an unheld read or older writer must not become a
/// zero-byte claim on the wire. Exhaustive on the inner fields.
pub fn wire_retention(retention: &RetentionView) -> WireRetention {
    let RetentionView {
        retained_bytes,
        ceiling,
    } = retention;
    WireRetention {
        retained_bytes: *retained_bytes,
        ceiling: *ceiling,
    }
}

/// Map `MailboxSnapshot` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_mailbox_health(health: &MailboxSnapshot) -> WireMailboxHealth {
    let MailboxSnapshot {
        stream_alive,
        connected_relays,
        total_relays,
        saturation_recoveries,
        supervisor_ticks,
        relay_attached,
        stream_recovery_attempts,
        relay_recovery_attempts,
        closed_subscriptions,
    } = *health;
    WireMailboxHealth {
        stream_alive,
        connected_relays,
        total_relays,
        saturation_recoveries,
        supervisor_ticks,
        relay_attached,
        stream_recovery_attempts,
        relay_recovery_attempts,
        closed_subscriptions,
    }
}

/// Map `FreshnessState` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_freshness_state(state: &FreshnessState) -> WireFreshnessState {
    match state {
        FreshnessState::FreshEmpty => WireFreshnessState::FreshEmpty,
        FreshnessState::FreshNonEmpty => WireFreshnessState::FreshNonEmpty,
        FreshnessState::RetainedLastGood { detail } => WireFreshnessState::RetainedLastGood {
            detail: detail.clone(),
        },
    }
}

/// Map `ProjectionFreshness` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_freshness(freshness: &ProjectionFreshness) -> WireFreshness {
    let ProjectionFreshness {
        state,
        revision,
        generation,
        published_unix_secs,
    } = freshness;
    WireFreshness {
        state: wire_freshness_state(state),
        revision: *revision,
        generation: *generation,
        published_unix_secs: *published_unix_secs,
    }
}

/// Map `DrainReport` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_drain_report(report: &DrainReport) -> WireDrainReport {
    let DrainReport {
        accepted,
        duplicates,
        deferred,
        deferred_unseen,
        deferred_status_blocked,
        deferred_shed,
        deferred_shed_unseen,
        deferred_shed_status_blocked,
        skipped,
        discarded,
        peers_observed,
    } = report;
    WireDrainReport {
        accepted: *accepted,
        duplicates: *duplicates,
        deferred: *deferred,
        deferred_unseen: *deferred_unseen,
        deferred_status_blocked: *deferred_status_blocked,
        deferred_shed: *deferred_shed,
        deferred_shed_unseen: *deferred_shed_unseen,
        deferred_shed_status_blocked: *deferred_shed_status_blocked,
        skipped: *skipped,
        discarded: *discarded,
        // Identities stay opaque: the count preserves the load
        // signal, the devices behind it never cross the wire.
        peers_observed: peers_observed.len(),
    }
}

/// Map `ExecuteReport` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_execute_report(report: &ExecuteReport) -> WireExecuteReport {
    let ExecuteReport {
        manifests,
        snapshot_bodies,
        objects,
        unfulfilled,
        transport_errors,
        deadlines,
        missing,
        invalid,
        unavailable_keys,
        local_failures,
        refused,
    } = *report;
    WireExecuteReport {
        manifests,
        snapshot_bodies,
        objects,
        unfulfilled,
        transport_errors,
        deadlines,
        missing,
        invalid,
        unavailable_keys,
        local_failures,
        refused,
    }
}

/// Map `QuarantineReport` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_quarantine_report(report: &QuarantineReport) -> WireQuarantineReport {
    let QuarantineReport {
        observed,
        claims_cleared,
        bytes_discarded,
        failures,
    } = *report;
    WireQuarantineReport {
        observed,
        claims_cleared,
        bytes_discarded,
        failures,
    }
}

/// Map `ScrubReport` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_scrub_report(report: &ScrubReport) -> WireScrubReport {
    let ScrubReport {
        observed,
        claims_cleared,
        bytes_subtracted,
        failures,
    } = *report;
    WireScrubReport {
        observed,
        claims_cleared,
        bytes_subtracted,
        failures,
    }
}

/// Map `PoisonCounts` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_poison_counts(poison: &PoisonCounts) -> WirePoisonCounts {
    let PoisonCounts {
        wants,
        quarantine,
        scrub,
        parents,
    } = poison;
    WirePoisonCounts {
        wants: *wants,
        quarantine: *quarantine,
        scrub: *scrub,
        parents: *parents,
    }
}

/// Map `SyncReport` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_sync_report(report: &SyncReport) -> WireSyncReport {
    let SyncReport {
        drained,
        fetched,
        quarantined,
        scrubbed,
        published,
        sent,
        publish_clipped,
        publish_deferred,
        publish_elapsed_ms,
        generation,
        pending_heads,
        poison,
    } = report;
    WireSyncReport {
        drained: wire_drain_report(drained),
        fetched: wire_execute_report(fetched),
        quarantined: wire_quarantine_report(quarantined),
        scrubbed: wire_scrub_report(scrubbed),
        published: *published,
        sent: *sent,
        publish_clipped: *publish_clipped,
        publish_deferred: *publish_deferred,
        publish_elapsed_ms: *publish_elapsed_ms,
        generation: *generation,
        pending_heads: *pending_heads,
        poison: wire_poison_counts(poison),
    }
}

/// Map `OwnerObservation` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire. The
/// roster snapshot rides its own op, so this mapping names it only
/// to keep the exhaustiveness check honest.
pub fn wire_observation(observation: &OwnerObservation) -> WireObservation {
    let OwnerObservation {
        status,
        roster: _,
        report,
        health,
        passes,
    } = observation;
    WireObservation {
        status: wire_sync_status(status),
        report: wire_sync_report(report),
        health: wire_mailbox_health(health),
        passes: *passes,
    }
}

/// Map a member role to its wire form. Exhaustive match: a new
/// role fails the build here, never as a silent downgrade.
pub fn wire_role(role: MemberRole) -> WireRosterRole {
    match role {
        MemberRole::Owner => WireRosterRole::Owner,
        MemberRole::Member => WireRosterRole::Member,
        MemberRole::Reader => WireRosterRole::Reader,
    }
}

/// Map a membership snapshot plus the invitation ledger to its
/// wire roster. Rows sort by device id bytes here, at the wire
/// boundary, so reruns over the same membership render identically
/// no matter which order the snapshot carried. Ledger entries for
/// departed devices never surface, because a row's invitation
/// state requires current membership.
pub fn wire_roster(
    snapshot: &RosterSnapshot,
    ledger: &BTreeMap<String, LedgerEntry>,
    observed_at: u64,
) -> WireRoster {
    let is_owner = snapshot
        .roles
        .iter()
        .any(|(device, role)| *device == snapshot.viewer && *role == MemberRole::Owner);
    // Rows iterate the snapshot's roles, which name tip members
    // only — ledger entries for departed devices never surface,
    // because the row's invitation state requires current
    // membership by construction. Sorted here, at the wire
    // boundary, so the render order never depends on the
    // snapshot's carry order.
    let mut entries: Vec<WireRosterEntry> = snapshot
        .roles
        .iter()
        .map(|(device, role)| {
            let hex = hex_id(device.as_bytes());
            let invited = ledger.get(&hex);
            WireRosterEntry {
                device_id: hex,
                role: wire_role(*role),
                invited_from_here: invited.is_some(),
                invited_at: invited.map(|entry| entry.written_at),
                label: invited.and_then(|entry| entry.label.clone()),
            }
        })
        .collect();
    entries.sort_by(|left, right| left.device_id.cmp(&right.device_id));
    WireRoster {
        observed_at,
        status: if snapshot.known {
            WireRosterStatus::Known
        } else {
            WireRosterStatus::Unknown
        },
        viewer: WireRosterViewer {
            device_id: hex_id(snapshot.viewer.as_bytes()),
            can_invite: is_owner,
            can_remove: is_owner,
            can_transfer: is_owner,
            can_delete: is_owner,
        },
        entries,
    }
}

/// Sanitize an inbound display label to safe roster text:
/// control and bidirectional characters stripped, truncated to the
/// 64-char cap. An input that sanitizes to nothing is a `Malformed`
/// refusal, never a stored blank name. Lives here (not at the call
/// site) because the interface closure bars `wyrd_sync::runtime`
/// names from the operation surface — the mapping module is the
/// exempt conversion layer.
pub fn wire_label(raw: Option<String>) -> Result<Option<String>, String> {
    match raw {
        None => Ok(None),
        Some(text) => {
            let clean = wyrd_sync::runtime::sanitize_device_label(&text);
            if clean.is_empty() {
                return Err("label sanitizes to empty".to_string());
            }
            Ok(Some(clean))
        }
    }
}

/// Map `FileIdentity` to its wire form. Exhaustive destructure:/// a new source field fails the build here, not on the wire.
pub fn wire_file_identity(identity: &FileIdentity) -> WireFileIdentity {
    WireFileIdentity {
        size: identity.size(),
        executable: identity.executable(),
        chunks: identity
            .chunks()
            .iter()
            .map(|id| hex_id(id.as_bytes()))
            .collect(),
    }
}

/// Map `WireFileIdentity` back to its domain form.
pub fn file_identity_from_wire(identity: &WireFileIdentity) -> Result<FileIdentity, String> {
    let mut chunks = Vec::with_capacity(identity.chunks.len());
    for raw in &identity.chunks {
        chunks.push(ContentId::from_bytes(parse_id(raw)?));
    }
    Ok(FileIdentity::new(
        identity.size,
        identity.executable,
        chunks,
    ))
}
/// Map `WireParentToken` back to its domain form, rejecting stale owner instances.
pub fn parent_token_from_wire(
    token: &WireParentToken,
    owner_instance: u64,
) -> Result<ParentToken, (WireErrorCode, String)> {
    if token.instance != owner_instance {
        return Err((
            WireErrorCode::StaleParent,
            "parent token from a previous owner instance: capture again".to_string(),
        ));
    }
    Ok(wyrd_core::mutation::ParentToken::from_wire_value(
        token.counter,
    ))
}
/// Map `WireMutationKind` back to its domain form.
pub fn mutation_kind_from_wire(
    kind: &WireMutationKind,
    owner_instance: u64,
) -> Result<MutationKind, (WireErrorCode, String)> {
    use wyrd_core::mutation::{FoldMember, MutationKind};
    let malformed = |message: String| (WireErrorCode::Malformed, message);
    match kind {
        WireMutationKind::Mkdir { path } => Ok(MutationKind::Mkdir { path: path.clone() }),
        WireMutationKind::CreateFile { path, parent } => Ok(MutationKind::CreateFile {
            path: path.clone(),
            parent: parent_token_from_wire(parent, owner_instance)?,
        }),
        WireMutationKind::CommitFile {
            path,
            base,
            executable,
            content_hex,
            expected_identity,
        } => Ok(MutationKind::CommitFile {
            path: path.clone(),
            base: file_identity_from_wire(base)
                .map_err(|message| (WireErrorCode::Malformed, message))?,
            executable: *executable,
            content: hex::decode(content_hex)
                .map_err(|error| malformed(format!("commit content is not hex: {error}")))?,
            expected: Some(wire_expected_identity(expected_identity).map_err(malformed)?),
        }),
        WireMutationKind::AppendFile {
            path,
            content_hex,
            expected_identity,
        } => Ok(MutationKind::AppendFile {
            path: path.clone(),
            content: hex::decode(content_hex)
                .map_err(|error| malformed(format!("append content is not hex: {error}")))?,
            expected: Some(wire_expected_identity(expected_identity).map_err(malformed)?),
        }),
        WireMutationKind::Unlink {
            path,
            expected_identity,
        } => Ok(MutationKind::Unlink {
            path: path.clone(),
            expected: Some(wire_expected_identity(expected_identity).map_err(malformed)?),
        }),
        WireMutationKind::Rmdir {
            path,
            expected_identity,
        } => Ok(MutationKind::Rmdir {
            path: path.clone(),
            expected: Some(wire_expected_identity(expected_identity).map_err(malformed)?),
        }),
        WireMutationKind::Rename {
            from,
            to,
            no_replace,
            expected_identity,
        } => Ok(MutationKind::Rename {
            from: from.clone(),
            to: to.clone(),
            no_replace: *no_replace,
            expected: Some(wire_expected_identity(expected_identity).map_err(malformed)?),
        }),
        WireMutationKind::SetAttrs {
            path,
            size,
            executable,
            base,
            expected_identity,
        } => Ok(MutationKind::SetAttrs {
            path: path.clone(),
            size: *size,
            executable: *executable,
            base: base
                .as_ref()
                .map(file_identity_from_wire)
                .transpose()
                .map_err(|message| (WireErrorCode::Malformed, message))?,
            expected: Some(wire_expected_identity(expected_identity).map_err(malformed)?),
        }),
        WireMutationKind::Fold { members } => {
            let mut kinds = Vec::with_capacity(members.len());
            for member in members {
                if matches!(*member.kind, WireMutationKind::Fold { .. }) {
                    return Err(malformed("a fold never nests: a member whose kind is itself a fold fails the whole submission".to_string()));
                }
                kinds.push(FoldMember {
                    kind: mutation_kind_from_wire(&member.kind, owner_instance)?,
                    forcer: member.forcer,
                });
            }
            Ok(MutationKind::Fold { members: kinds })
        }
    }
}
/// Map `MutationError` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_mutation_error(error: &MutationError) -> WireMutationError {
    use MutationError;
    let code = match error {
        MutationError::Saturated => WireErrorCode::Saturated,
        MutationError::Lock => WireErrorCode::Poisoned,
        MutationError::Conflicted { .. } => WireErrorCode::Conflicted,
        MutationError::Invalid(_) => WireErrorCode::Malformed,
        MutationError::NotFound(_) => WireErrorCode::NotFound,
        MutationError::NotADirectory(_) => WireErrorCode::NotADirectory,
        MutationError::IsDirectory(_) => WireErrorCode::IsDirectory,
        MutationError::AlreadyExists(_) => WireErrorCode::AlreadyExists,
        MutationError::DirectoryNotEmpty(_) => WireErrorCode::DirectoryNotEmpty,
        MutationError::InvalidRename(_) => WireErrorCode::InvalidRename,
        MutationError::Stale(_) => WireErrorCode::Stale,
        MutationError::StaleEntry { .. } => WireErrorCode::StaleEntry,
        MutationError::StaleParent(_) => WireErrorCode::StaleParent,
        MutationError::TooLarge(_) => WireErrorCode::TooLarge,
        MutationError::TooMany { .. } => WireErrorCode::TooMany,
        MutationError::Store(_) => WireErrorCode::Store,
        MutationError::Engine => WireErrorCode::Engine,
        MutationError::NeedContent { .. } => WireErrorCode::NeedContent,
        MutationError::TimedOut => WireErrorCode::Timeout,
        MutationError::Shutdown => WireErrorCode::Shutdown,
    };
    WireMutationError {
        code,
        message: error.to_string(),
    }
}

/// Map `FoldForcerOutcome` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_fold_forcer_outcome(outcome: &FoldForcerOutcome) -> WireFoldForcerOutcome {
    use FoldForcerOutcome;
    match outcome {
        FoldForcerOutcome::Applied(inner) => {
            WireFoldForcerOutcome::Applied(Box::new(wire_mutation_outcome(inner)))
        }
        FoldForcerOutcome::Failed(error) => {
            WireFoldForcerOutcome::Failed(wire_mutation_error(error))
        }
    }
}

/// Map `FoldDisposition` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_fold_disposition(disposition: &FoldDisposition) -> WireFoldDisposition {
    use FoldDisposition;
    match disposition {
        FoldDisposition::Committed(identity) => {
            WireFoldDisposition::Committed(wire_file_identity(identity))
        }
        FoldDisposition::Done => WireFoldDisposition::Done,
        FoldDisposition::Created(identity) => {
            WireFoldDisposition::Created(wire_file_identity(identity))
        }
        FoldDisposition::Failed(error) => WireFoldDisposition::Failed(wire_mutation_error(error)),
        FoldDisposition::Restored => WireFoldDisposition::Restored,
    }
}

/// Map `MutationOutcome` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_mutation_outcome(outcome: &MutationOutcome) -> WireMutationOutcome {
    use MutationOutcome;
    match outcome {
        MutationOutcome::Done => WireMutationOutcome::Done,
        MutationOutcome::Created(identity) => {
            WireMutationOutcome::Created(wire_file_identity(identity))
        }
        MutationOutcome::Committed(identity) => {
            WireMutationOutcome::Committed(wire_file_identity(identity))
        }
        MutationOutcome::Fold { forcer, members } => WireMutationOutcome::Fold {
            forcer: wire_fold_forcer_outcome(forcer),
            members: members.iter().map(wire_fold_disposition).collect(),
        },
    }
}

/// Map `RetentionPolicy` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_retention_policy(policy: &RetentionPolicy) -> WireRetentionPolicy {
    match policy {
        RetentionPolicy::Pinned => WireRetentionPolicy::Pinned,
        RetentionPolicy::RemoteOnly => WireRetentionPolicy::RemoteOnly,
    }
}

/// Map `LocalPresence` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_presence(presence: &LocalPresence) -> WirePresence {
    match presence {
        LocalPresence::Present => WirePresence::Present,
        LocalPresence::Absent => WirePresence::Absent,
    }
}

/// Map `FileResidency` to its wire form. Exhaustive destructure:
/// a new source field fails the build here, not on the wire.
pub fn wire_policy_row(file: &FileResidency) -> WirePolicyRow {
    // Exhaustive destructure: a new source field fails here, and
    // the explicit omission below names the wire-size choice —
    // per-chunk vectors stay out of the answer, so a future
    // field cannot be silently ignored (nor silently added to
    // the wire). The same disclosure-map habit as every `From`
    // above.
    let FileResidency {
        path,
        chunks: _,
        pinned_chunks: _,
        policy,
        local,
    } = file;
    WirePolicyRow {
        path: path.clone(),
        policy: wire_retention_policy(policy),
        presence: wire_presence(local),
    }
}

/// Map a policy failure to a wire refusal. Every variant names its
/// own code — never collapse two refusals into one.
pub fn map_policy_error(error: PolicyError) -> (WireErrorCode, String) {
    use wyrd_core::view::ViewError;
    use PolicyError;
    let message = error.to_string();
    let code = match &error {
        PolicyError::View { source, .. } => match source {
            ViewError::NotFound => WireErrorCode::NotFound,
            ViewError::InvalidPath => WireErrorCode::Malformed,
            ViewError::NotADirectory => WireErrorCode::NotADirectory,
            ViewError::NotAFile => WireErrorCode::NotAFile,
            ViewError::Conflict => WireErrorCode::Conflicted,
            ViewError::NotMaterialized { .. } => WireErrorCode::NotMaterialized,
            ViewError::Unavailable { .. } => WireErrorCode::Unavailable,
            ViewError::Corrupt => WireErrorCode::Corrupt,
            ViewError::RejectedRepresentation { .. } => WireErrorCode::RejectedRepresentation,
            ViewError::LostRepresentation { .. } => WireErrorCode::LostRepresentation,
            ViewError::Store(..) => WireErrorCode::Store,
        },
        PolicyError::Conflict { .. } => WireErrorCode::Conflicted,
        PolicyError::PinnedPresent { .. } => WireErrorCode::PinnedPresent,
        PolicyError::RoleForbidsEviction { .. } => WireErrorCode::RoleForbidsEviction,
        PolicyError::RoleUnreadable { .. } => WireErrorCode::RoleUnreadable,
        PolicyError::TooDeep(_) => WireErrorCode::TooDeep,
        PolicyError::Engine(_) => WireErrorCode::Engine,
    };
    (code, message)
}
