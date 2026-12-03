//! Announcement authoring: builds signed snapshot announcements
//! for the outbox. Read-only against durable state; sending stays
//! in delivery so retries never re-author.
use std::collections::BTreeMap;

use super::delivery::{
    announcement_obligation, control_key_for, open_reused_sealed, seal_fresh_for, send_sealed_to,
    verify_reused_sealed,
};
use crate::control::{seal as seal_control, Message, SnapshotAnnouncement};
use crate::durable::{
    reconciliation_statement_digest, AuthorizeSnapshot, AuthorizedSnapshot, Fact, Rebuilt,
    ReconciliationEvidence,
};
use crate::keys::capability::DriveKeyring;
use crate::runtime::engine::{Engine, EngineError, PublishBudget};
use crate::transport::endpoint_id;
use crate::transport::mailbox::Mailbox;
use wyrd_format::{DeviceId, SnapshotId};

/// Announce an authored snapshot to every other admitted device of the
/// snapshot's bound transition — members and readers alike — over the
/// control plane, returning the number of relay-accepted sends this call (the
/// author is skipped: it already holds the body). The epoch must be one
/// this engine holds a control key for, and the snapshot's root manifest
/// must be recorded — the announcement carries the transport identities the
/// peers will fetch by (object-model.md decision 26): the body's Bao
/// root, the root manifest's ContentId, and the transport root of the
/// author's own sealed representation. The author signs the payload
/// before sealing, so peers can verify authorship and the identities at
/// intake.
///
/// Delivery is durable and retryable, not best-effort. The obligation
/// was queued atomically at authoring; this call tops it up for
/// pre-outbox snapshots (idempotent), seals the announcement once (the
/// sealed bytes persist, so every retry resends byte-identical bytes
/// and the receiver's message-id dedupe collapses the retry to a
/// no-op), and records one delivered marker per relay-accepted send. A
/// mid-loop send failure returns the error with the remaining
/// recipients still pending — resume with [`announce_pending`], which
/// resends only the undischarged obligations. The first seal wins, so
/// the route rides the first send's `node_addr`.
pub(crate) fn announce(
    engine: &mut Engine,
    snapshot: &AuthorizedSnapshot,
    mailbox: &mut impl Mailbox,
    node_addr: Option<&[u8]>,
    scope: &std::collections::BTreeSet<wyrd_format::SnapshotId>,
    budget: &mut PublishBudget,
) -> Result<usize, EngineError> {
    let body = snapshot.snapshot();
    // The announcement is signed by this engine's identity, so it may
    // only carry a snapshot this engine authored: anything else produces
    // authorship every recipient rejects, before any mailbox traffic or
    // any outbox fact.
    if body.author != engine.device {
        return Err(EngineError::NotAnnounceAuthor(body.snapshot_id()));
    }
    let key = engine
        .epoch_keys
        .get(&body.epoch)
        .ok_or(EngineError::MissingEpochKey(body.epoch))?;

    let rebuilt = engine.cached_rebuilt()?;
    let root_record = rebuilt
        .runtime
        .root_manifest_record(&body.snapshot_id())
        .ok_or_else(|| EngineError::RootManifestUnavailable(body.snapshot_id()))?;

    let members = rebuilt
        .log
        .members_of(&body.membership)
        .ok_or(EngineError::NoCanonicalMembership)?;
    let readers = rebuilt
        .log
        .readers_of(&body.membership)
        .ok_or(EngineError::NoCanonicalMembership)?;

    // Top up the author-time obligation for pre-outbox snapshots
    // (authored before the outbox existed, so no queue facts). The
    // membership of a fixed transition is immutable, so for current
    // snapshots this always matches what authoring queued — the branch
    // exists for legacy stores, not for recipient-set growth.
    // Already-covered pairs are skipped, so a re-announce commits
    // nothing new here. Recipients are members and readers alike, so
    // admitted readers keep materializing past admission.
    let mut obligation = Vec::new();
    for recipient in members.iter().chain(readers.iter()) {
        if *recipient != engine.device
            && !rebuilt
                .runtime
                .announcement_covered(body.snapshot_id(), *recipient)
        {
            obligation.push(Fact::AnnouncementQueued(body.snapshot_id(), *recipient));
        }
    }

    // Seal once: reuse the persisted bytes when a previous attempt
    // sealed them, so retries are byte-identical.
    let sealed_bytes = match rebuilt
        .runtime
        .announcement_sealed_bytes(&body.snapshot_id())
    {
        Some(bytes) => bytes.to_vec(),
        None => {
            let mut announcement = SnapshotAnnouncement {
                snapshot: body.snapshot_id(),
                author: body.author,
                epoch: body.epoch,
                membership: body.membership,
                // The body's transport root: raw BLAKE3 over the canonical
                // bytes, the verified-fetch address for the bulk body.
                body_root: crate::seal::blob_root(&body.encode()),
                root_manifest: root_record.manifest_id,
                root_manifest_transport: root_record.transport,
                // The composer's current retrieval route, sealed with the rest
                // (T17): authenticated routing metadata, opaque to control.
                node_addr: node_addr.map(<[u8]>::to_vec),
                signature: [0; 64],
            };
            crate::control::sign_announcement(
                &mut announcement,
                &engine.identity_secret,
                &engine.drive,
            );
            let sealed = seal_control(
                key,
                &engine.drive,
                body.epoch,
                &Message::SnapshotAnnouncement(announcement),
            )?;
            let bytes = sealed.encode();
            // Validate before committing: persisting oversize bytes
            // would poison the obligation — first-seal-wins means the
            // retry could never replace them, failing every resend
            // even with a valid route. The queue facts stay
            // uncommitted too; the author-time obligation (already
            // durable) still covers the retry.
            crate::transport::mailbox::check_outbound_size(&bytes)?;
            obligation.push(Fact::AnnouncementSealed(body.snapshot_id(), bytes.clone()));
            bytes
        }
    };
    if !obligation.is_empty() {
        engine.commit_facts(&obligation)?;
    }

    send_pending_for(
        engine,
        body.snapshot_id(),
        &sealed_bytes,
        mailbox,
        route_id_of(node_addr),
        relays_of(node_addr).as_deref(),
        scope,
        budget,
    )
}

/// Retry pacing for delivered-but-unevidenced announcements, in
/// publish drains: the first retry waits 12 drains (~a minute at the
/// default idle cadence), doubling to a 180-drain cap. The
/// bounded-exponential shape is normative; the constants are tuning,
/// not protocol.
const ANNOUNCE_RETRY_BASE_DRAINS: u64 = 12;
const ANNOUNCE_RETRY_CAP_DRAINS: u64 = 180;

impl Engine {
    /// One publish-drain opportunity consumed: advances the clock the
    /// announcement-retry backoff ticks against.
    pub(super) fn advance_announce_run(&mut self) {
        self.announce_run = self.announce_run.saturating_add(1);
    }

    /// Whether one delivered pair may resend on this drain: due when
    /// no backoff is recorded, or the recorded eligibility drain has
    /// passed. Restart clears the map, so every pair is due on the
    /// first drain after a restart.
    fn announce_retry_due(&self, pair: &(SnapshotId, DeviceId)) -> bool {
        match self.announce_backoff.get(pair) {
            None => true,
            Some((_, eligible)) => self.announce_run >= *eligible,
        }
    }

    /// Shed pacing for a pair whose obligation is fresh or whose route
    /// changed: both resend immediately, and the next accepted send
    /// seeds pacing anew.
    fn clear_announce_backoff(&mut self, pair: &(SnapshotId, DeviceId)) {
        self.announce_backoff.remove(pair);
    }

    /// Record one relay-accepted send of an already-delivered pair:
    /// attempts climb, and the next retry waits twice as long up to
    /// the cap. A first delivery seeds pacing the same way, so the
    /// first retry of a silently-dropped announcement waits the base
    /// delay instead of hammering the next pass.
    fn note_announce_resend(&mut self, pair: (SnapshotId, DeviceId)) {
        let attempts = self
            .announce_backoff
            .get(&pair)
            .map(|(n, _)| n.saturating_add(1))
            .unwrap_or(0);
        let shift = attempts.min(4);
        let delay = ANNOUNCE_RETRY_BASE_DRAINS
            .saturating_mul(1 << shift)
            .min(ANNOUNCE_RETRY_CAP_DRAINS);
        self.announce_backoff
            .insert(pair, (attempts, self.announce_run.saturating_add(delay)));
    }

    /// Delivered-but-unevidenced pairs in the redelivery scope
    /// whose retry backoff is due: the provisional revisit set.
    /// Retired pairs never revisit; pending pairs are listed
    /// elsewhere. One predicate for the selecting pass (which
    /// snapshots to visit) and the send path (which recipients of
    /// one snapshot to include), so the two can never disagree
    /// about who is due.
    fn backoff_due_pairs(
        &self,
        rebuilt: &Rebuilt,
        scope: &std::collections::BTreeSet<SnapshotId>,
    ) -> Vec<(SnapshotId, DeviceId)> {
        rebuilt
            .runtime
            .announcement_delivered
            .iter()
            .filter(|pair| {
                let snapshot = pair.0;
                let recipient = pair.1;
                scope.contains(&snapshot)
                    && !rebuilt
                        .runtime
                        .announcement_reconciled_pairs
                        .contains(&(snapshot, recipient))
                    && self.announce_retry_due(&(snapshot, recipient))
            })
            .map(|pair| (pair.0, pair.1))
            .collect()
    }
}

/// The serving endpoint identity behind route bytes, for
/// route-scoped redelivery eligibility and per-send route records.
/// `None` for missing or malformed routes: unknown routes always
/// count as changed at eligibility time, so redelivery fails toward
/// resending, never toward stranding a peer on a dead route.
fn route_id_of(node_addr: Option<&[u8]>) -> Option<[u8; 32]> {
    node_addr.and_then(endpoint_id)
}

/// The relay set behind route bytes, for relay-scoped redelivery
/// eligibility and per-send relay records. Canonical comparison
/// bytes (`transport::relay_set_bytes`); `None` for missing or
/// malformed routes, where only the endpoint-id comparison above
/// applies and unknown relay sets count as changed.
fn relays_of(node_addr: Option<&[u8]>) -> Option<Vec<u8>> {
    node_addr.and_then(crate::transport::relay_set_bytes)
}

/// The redelivery scope gating reopen: the live heads plus their
/// reachable closure through recorded bodies. Derived from the
/// freshly rebuilt membership/DAG state, exactly as
/// `stage_carry_heads` derives its staging set — and the ancestry
/// walk mirrors admission's catch-up closure, so a restart
/// re-addresses the retained history a late peer needs, and nothing
/// it doesn't. Snapshots without recorded bodies are unservable here
/// and stay out: a route change never resurrects what this engine
/// cannot serve. The work is bounded by the closure, once per route:
/// every reopened pair re-records the live route on send, so the
/// repair quenches instead of replaying every restart.
///
/// `pub(crate)` for the single-announce API below, which owns no
/// selecting pass to inherit a scope from.
pub(crate) fn redelivery_scope_set(
    engine: &Engine,
    rebuilt: &Rebuilt,
) -> std::collections::BTreeSet<wyrd_format::SnapshotId> {
    let mut dag = crate::authorization::SnapshotDag::new(engine.drive);
    for body in rebuilt.runtime.snapshot_bodies.values() {
        dag.observe(body.clone());
    }
    let mut scope: std::collections::BTreeSet<wyrd_format::SnapshotId> =
        dag.eligible_heads(&rebuilt.log).into_iter().collect();
    let mut stack: Vec<wyrd_format::SnapshotId> = scope.iter().copied().collect();
    while let Some(id) = stack.pop() {
        let Some(body) = rebuilt.runtime.snapshot_body(&id) else {
            continue;
        };
        for parent in &body.parents {
            if scope.insert(*parent) {
                stack.push(*parent);
            }
        }
    }
    scope
}

/// Each requester's unioned gap evidence, in commit order: the
/// durable evidence the publish pass derives evidence-triggered
/// retransmits from. The union spans every received page for the
/// requester — installs and held snapshots are monotone facts (never
/// un-proven), so the union stays conservative with no format
/// change — while the digest stays the latest statement's, so the
/// one-shot marker still names the statement just compared and a
/// newer gap re-arms exactly one more resend. Computed from the
/// same fresh rebuild the send below reads. Statements are rare
/// (pages per view change), so one bucket scan per snapshot visit
/// is the honest cost of an exact comparison.
fn requester_gap_evidence(
    rebuilt: &Rebuilt,
) -> BTreeMap<DeviceId, ([u8; 32], ReconciliationEvidence)> {
    let mut union: BTreeMap<DeviceId, ReconciliationEvidence> = BTreeMap::new();
    let mut latest_digest: BTreeMap<DeviceId, [u8; 32]> = BTreeMap::new();
    for (requester, evidence) in &rebuilt.reconciliation_requests {
        let digest = reconciliation_statement_digest(requester, evidence);
        let entry = union.entry(*requester).or_default();
        entry
            .transitions
            .extend(evidence.transitions.iter().copied());
        entry.snapshots.extend(evidence.snapshots.iter().copied());
        entry
            .capabilities
            .extend(evidence.capabilities.iter().copied());
        latest_digest.insert(*requester, digest);
    }
    latest_digest
        .into_iter()
        .map(|(requester, digest)| {
            let evidence = union
                .remove(&requester)
                .expect("every digested requester unioned its pages");
            (requester, (digest, evidence))
        })
        .collect()
}

/// Resume every send-eligible announcement obligation across snapshots,
/// returning the number of relay-accepted sends this call. This is the
/// restart path: after a crash or a partial send, the durable outbox
/// still holds the send-eligible pairs, and this sends them
/// without re-authoring anything. Snapshots with no persisted sealed
/// bytes are sealed now (the epoch key must be held; the root manifest
/// must be recorded) under the given `node_addr`; already-sealed
/// snapshots resend their exact bytes when the persisted route is
/// live, else the persisted route-specific reseal for the live route
/// (sealed and committed on first use). Snapshots this device did not
/// author — queued as newcomer catch-up at admit time — go through
/// [`reannounce_one`], which re-sends the known signed announcement
/// instead of authoring.
pub(crate) fn announce_pending(
    engine: &mut Engine,
    mailbox: &mut impl Mailbox,
    node_addr: Option<&[u8]>,
    budget: &mut PublishBudget,
) -> Result<usize, EngineError> {
    // One drain opportunity consumed: the announcement-retry backoff
    // ticks against this counter, so pacing survives pass boundaries
    // and resets on restart with the volatile map.
    engine.advance_announce_run();
    let rebuilt = engine.cached_rebuilt()?;
    // The live route's endpoint identity, for route-scoped
    // redelivery below. `None` (no serving route) degrades the
    // eligibility to plain pending: repair toward no route is
    // meaningless.
    let route_id = route_id_of(node_addr);
    let live_relays = relays_of(node_addr);
    // Distinct snapshots with send-eligible obligations, in
    // snapshot-id order (`announce_eligible_for` yields sorted
    // pairs): still-pending pairs plus pairs in the redelivery scope
    // (live heads and their reachable closure) discharged against an
    // older route, so a restart under a new endpoint re-addresses
    // the retained history a late peer needs. Unreachable history
    // stays discharged: without the scope gate one restart resends
    // the whole outbox past and stalls live work behind it.
    let scope = redelivery_scope_set(engine, &rebuilt);
    let unioned = requester_gap_evidence(&rebuilt);
    let mut snapshots: Vec<wyrd_format::SnapshotId> = rebuilt
        .runtime
        .announce_eligible_for(route_id, live_relays.as_deref(), &scope)
        .into_iter()
        .map(|(snapshot, _)| snapshot)
        .collect();
    // Evidence-triggered re-advertise joins the visit list:
    // delivered-but-unevidenced heads have no pending pair, so
    // without this union the pass below would never visit them.
    // Sorted like the eligible list, so the drain stays
    // deterministic.
    let mut retransmit: Vec<wyrd_format::SnapshotId> = rebuilt
        .runtime
        .announce_retransmit_for(&unioned)
        .into_iter()
        .map(|(snapshot, _, _)| snapshot)
        .collect();
    snapshots.append(&mut retransmit);
    // Provisional acceptance revisits: delivered-but-unevidenced
    // pairs in the redelivery scope whose backoff is due join the
    // visit list even with no route change and no evidencing
    // statement — otherwise a relay-accepted-but-undelivered
    // envelope the peer never evidences stays discharged forever.
    // Retired pairs never revisit; pending pairs are already listed.
    // The send path includes the same pairs per snapshot through
    // `backoff_due_pairs`, so selection and sending agree on who is
    // due.
    let mut backoff_due: Vec<wyrd_format::SnapshotId> = engine
        .backoff_due_pairs(&rebuilt, &scope)
        .into_iter()
        .map(|(snapshot, _)| snapshot)
        .collect();
    snapshots.append(&mut backoff_due);
    snapshots.sort();
    snapshots.dedup();
    let mut sent = 0usize;
    let mut index = 0usize;
    while index < snapshots.len() {
        if !budget.check() {
            // Publish budget tripped: the rest of this pass's
            // snapshot list stays pending and the next pass resumes
            // it. Never retired by a clip.
            budget.defer(snapshots.len() - index);
            break;
        }
        let snapshot_id = snapshots[index];
        index += 1;
        let Some(body) = rebuilt.runtime.snapshot_body(&snapshot_id) else {
            sent += reannounce_one(engine, &rebuilt, snapshot_id, mailbox, &scope, budget)?;
            continue;
        };
        if body.author != engine.device {
            sent += reannounce_one(engine, &rebuilt, snapshot_id, mailbox, &scope, budget)?;
            continue;
        }
        let authorized = AuthorizedSnapshot::authorize(body.clone(), &engine.drive)
            .map_err(EngineError::InvalidHead)?;
        // The per-snapshot path tops up nothing (the obligation is
        // already queued) but seals when unsealed and sends exactly
        // this snapshot's current pending set, which it re-reads
        // fresh — nothing else can write (this engine holds the
        // store lock), so the set cannot drift mid-resume.
        match rebuilt.runtime.announcement_sealed_bytes(&snapshot_id) {
            Some(bytes) => {
                // Reused sealed bytes are verified against the
                // obligation before use; a stale route reuses or
                // persists the route-specific reseal — see
                // `send_with_live_route`.
                let obligation = format!("announcement {snapshot_id:?}");
                match send_with_live_route(
                    engine,
                    &rebuilt,
                    &rebuilt.keyring,
                    snapshot_id,
                    bytes,
                    node_addr,
                    body.epoch,
                    &obligation,
                    mailbox,
                    &scope,
                    budget,
                )? {
                    Some(sent_now) => sent += sent_now,
                    // No sealing key: retain the obligation for a later
                    // pass instead of failing the whole pass on every
                    // drain.
                    None => continue,
                }
            }
            None => {
                match announce(engine, &authorized, mailbox, node_addr, &scope, budget) {
                    Ok(sent_now) => sent += sent_now,
                    // No sealing key: the obligation stays pending and
                    // observable via the pending projection instead of
                    // failing the whole pass on every drain.
                    // `announce` fetches the key before any commit or
                    // traffic, so skipping here loses nothing.
                    Err(EngineError::MissingEpochKey(_)) => continue,
                    Err(other) => return Err(other),
                }
            }
        }
    }
    Ok(sent)
}

/// Send one snapshot's pending announcement obligations, reusing the
/// persisted seal when its route is live and reusing or persisting a
/// route-specific reseal otherwise. Returns the relay-accepted sends, or
/// `None` when the sealing key is not held (the obligation stays
/// pending for a later pass).
///
/// Seals are first-wins: a snapshot sealed by an earlier mount keeps
/// that mount's serving address in its bytes, but every mount binds a
/// fresh iroh endpoint — the old address is undialable once that mount
/// stops, and resending it wedges the peer's fetch behind dial
/// timeouts. The obligation's identity fields are immutable, but the
/// route is mutable metadata by design (a reannouncement that differs
/// only in `node_addr` is a route update, last route wins), so a seal
/// whose route differs from this mount's is replaced by the persisted
/// reseal for the live route — same statement, live route — or sealed
/// afresh and persisted when no reseal for that route exists yet. A
/// matching route resends the exact persisted bytes. Either way every
/// retry under one route resends one exact durable envelope, and the
/// receiver's intake classifies the resend as a route update whose own
/// retries dedupe collapses. The first seal stays canonical throughout.
#[allow(clippy::too_many_arguments)]
fn send_with_live_route(
    engine: &mut Engine,
    rebuilt: &Rebuilt,
    keyring: &DriveKeyring,
    snapshot: wyrd_format::SnapshotId,
    sealed_bytes: &[u8],
    node_addr: Option<&[u8]>,
    epoch: u64,
    obligation: &str,
    mailbox: &mut impl Mailbox,
    scope: &std::collections::BTreeSet<wyrd_format::SnapshotId>,
    budget: &mut PublishBudget,
) -> Result<Option<usize>, EngineError> {
    let Some((sealed_epoch, message)) =
        open_reused_sealed(engine, keyring, sealed_bytes, obligation)?
    else {
        return Ok(None);
    };
    let Message::SnapshotAnnouncement(announcement) = message else {
        return Err(EngineError::SealedOutboxMismatch(format!(
            "{obligation}: sealed bytes carry a non-announcement, not the obligated snapshot"
        )));
    };
    if announcement.snapshot != snapshot {
        return Err(EngineError::SealedOutboxMismatch(format!(
            "{obligation}: sealed bytes announce {:?}, not the obligated snapshot",
            announcement.snapshot
        )));
    }
    // The envelope epoch must be the body's own epoch, as for
    // transitions: a correct announcement under a foreign epoch key
    // would send to recipients that cannot open it and discharge the
    // obligation anyway.
    if sealed_epoch != epoch {
        return Err(EngineError::SealedOutboxMismatch(format!(
            "{obligation}: sealed under epoch {sealed_epoch}, not the body's epoch {epoch}"
        )));
    }
    let bytes = if announcement.node_addr.as_deref() == node_addr {
        sealed_bytes.to_vec()
    } else {
        let Some(bytes) = reuse_or_seal_route(
            engine,
            rebuilt,
            keyring,
            snapshot,
            epoch,
            node_addr,
            obligation,
            announcement,
        )?
        else {
            return Ok(None);
        };
        bytes
    };
    Ok(Some(send_pending_for(
        engine,
        snapshot,
        &bytes,
        mailbox,
        route_id_of(node_addr),
        relays_of(node_addr).as_deref(),
        scope,
        budget,
    )?))
}

/// Reuse the persisted route-specific reseal for one snapshot under
/// the live route, or seal one afresh and persist it. Returns the
/// bytes to send, or `None` when the sealing key is not held (the
/// obligation stays pending for a later pass).
///
/// The canonical seal above already opened under a held key by the
/// time this runs, so a missing key here is unreachable in practice —
/// `open_reused_sealed` still reports it as `None` rather than
/// assuming, and the fresh-seal commit validates size before
/// committing, exactly as the first seal does: persisting oversize
/// bytes would poison the route past retry.
#[allow(clippy::too_many_arguments)]
fn reuse_or_seal_route(
    engine: &mut Engine,
    rebuilt: &Rebuilt,
    keyring: &DriveKeyring,
    snapshot: wyrd_format::SnapshotId,
    epoch: u64,
    node_addr: Option<&[u8]>,
    obligation: &str,
    announcement: SnapshotAnnouncement,
) -> Result<Option<Vec<u8>>, EngineError> {
    let route = node_addr.unwrap_or_default();
    if let Some(persisted) = rebuilt
        .runtime
        .announcement_route_sealed_bytes(&snapshot, route)
    {
        let persisted = persisted.to_vec();
        let Some((sealed_epoch, message)) =
            open_reused_sealed(engine, keyring, &persisted, obligation)?
        else {
            return Ok(None);
        };
        let Message::SnapshotAnnouncement(resealed) = message else {
            return Err(EngineError::SealedOutboxMismatch(format!(
                "{obligation}: route seal carries a non-announcement, not the obligated snapshot"
            )));
        };
        if resealed.snapshot != snapshot {
            return Err(EngineError::SealedOutboxMismatch(format!(
                "{obligation}: route seal announces {:?}, not the obligated snapshot",
                resealed.snapshot
            )));
        }
        if sealed_epoch != epoch {
            return Err(EngineError::SealedOutboxMismatch(format!(
                "{obligation}: route seal sealed under epoch {sealed_epoch}, not the body's epoch {epoch}"
            )));
        }
        if resealed.node_addr.as_deref() != node_addr {
            return Err(EngineError::SealedOutboxMismatch(format!(
                "{obligation}: route seal carries a different route, not the obligated one"
            )));
        }
        return Ok(Some(persisted));
    }
    let mut announcement = announcement;
    announcement.node_addr = node_addr.map(<[u8]>::to_vec);
    crate::control::sign_announcement(&mut announcement, &engine.identity_secret, &engine.drive);
    let key = control_key_for(engine, keyring, epoch)?;
    let bytes = seal_control(
        &key,
        &engine.drive,
        epoch,
        &Message::SnapshotAnnouncement(announcement),
    )?
    .encode();
    // Validate before committing: oversize bytes would discharge the
    // obligation while delivering nothing, exactly as for the
    // first seal.
    crate::transport::mailbox::check_outbound_size(&bytes)?;
    engine.commit_facts(&[Fact::AnnouncementRouteSealed(
        snapshot,
        route.to_vec(),
        bytes.clone(),
    )])?;
    Ok(Some(bytes))
}

/// Re-send a snapshot this engine did not author to its pending
/// recipients: the known signed announcement goes out byte-identical
/// to the author's statement (same routes included), sealed under its
/// epoch key. Unknown snapshots are skipped orphan-tolerant — the
/// obligation stays pending for a later pass.
///
/// Pending plus evidence-triggered retransmits, deliberately not
/// route-scoped redelivery: the resent bytes carry the author's
/// route, not this engine's, so route-scoped redelivery by this
/// engine would resend a route it cannot heal. The author's own
/// engine owns that repair (its redelivery reseals under its live
/// route); this path records no route and resends nothing already
/// discharged — except a delivered-but-unevidenced pair the
/// unioned gap evidence re-opens, which resends byte-identical (no
/// route change, so nothing to heal) through the union in
/// `send_pending_for`. The author's redelivery arrives as a route
/// update the receiver dedupes.
fn reannounce_one(
    engine: &mut Engine,
    rebuilt: &Rebuilt,
    snapshot: SnapshotId,
    mailbox: &mut impl Mailbox,
    scope: &std::collections::BTreeSet<SnapshotId>,
    budget: &mut PublishBudget,
) -> Result<usize, EngineError> {
    let Some(known) = rebuilt.runtime.announcement(&snapshot).cloned() else {
        return Ok(0);
    };
    let Some(sealed_bytes) = reannounce_sealed_bytes(engine, rebuilt, snapshot, &known)? else {
        // No sealing key: retain the obligation for a later pass.
        return Ok(0);
    };
    send_pending_for(
        engine,
        snapshot,
        &sealed_bytes,
        mailbox,
        None,
        None,
        scope,
        budget,
    )
}

/// Seal the known signed announcement for one snapshot: reuse the
/// persisted bytes when a previous attempt sealed them (verified
/// against the obligation, exactly as the resume path does), else
/// seal the author's statement fresh under its own epoch. Returns
/// the bytes to send, or `None` when the sealing key is not held
/// (the obligation stays pending for a later pass).
fn reannounce_sealed_bytes(
    engine: &mut Engine,
    rebuilt: &Rebuilt,
    snapshot: SnapshotId,
    known: &SnapshotAnnouncement,
) -> Result<Option<Vec<u8>>, EngineError> {
    let epoch = known.epoch;
    match rebuilt.runtime.announcement_sealed_bytes(&snapshot) {
        Some(bytes) => {
            // Verify reused bytes against the obligation, as in
            // `announce_pending`: a mismatched sealed fact must fail
            // closed, never re-send foreign bytes under this snapshot.
            let obligation = format!("announcement {snapshot:?}");
            let Some(bytes) = verify_reused_sealed(
                engine,
                &rebuilt.keyring,
                bytes.to_vec(),
                &obligation,
                |sealed_epoch, message| {
                    let Message::SnapshotAnnouncement(announcement) = message else {
                        return Err(EngineError::SealedOutboxMismatch(format!(
                            "{obligation}: sealed bytes carry {:?}, not an announcement",
                            message.kind()
                        )));
                    };
                    if announcement.snapshot != snapshot {
                        return Err(EngineError::SealedOutboxMismatch(format!(
                            "{obligation}: sealed bytes announce {:?}, not the obligated snapshot",
                            announcement.snapshot
                        )));
                    }
                    // The envelope epoch must be the announcement's own
                    // epoch, matching what a fresh seal would use below.
                    if sealed_epoch != epoch {
                        return Err(EngineError::SealedOutboxMismatch(format!(
                            "{obligation}: sealed under epoch {sealed_epoch}, not the announcement's epoch {epoch}"
                        )));
                    }
                    Ok(())
                },
            )?
            else {
                // No sealing key: retain the obligation for a later pass.
                return Ok(None);
            };
            Ok(Some(bytes))
        }
        None => {
            let message = Message::SnapshotAnnouncement(known.clone());
            let Some(bytes) =
                seal_fresh_for(engine, &rebuilt.keyring, epoch, &message, |sealed| {
                    Fact::AnnouncementSealed(snapshot, sealed)
                })?
            else {
                // No sealing key: the obligation stays pending and
                // observable via the pending projection instead of
                // failing the whole pass on every drain.
                return Ok(None);
            };
            Ok(Some(bytes))
        }
    }
}

/// Send the sealed bytes to every send-eligible recipient of one
/// snapshot — still-pending pairs, pairs in the redelivery scope
/// discharged against an older route or an older relay set, and
/// delivered-but-unevidenced pairs the unioned gap evidence re-opens
/// — recording one delivered marker plus its serving-route and
/// relay-set records per relay-accepted send. A send of an
/// already-delivered pair additionally commits the per-latest-digest
/// retransmit marker, so each newer statement re-arms its gap
/// exactly once. A send failure returns immediately with the rest
/// still pending.
#[allow(clippy::too_many_arguments)]
fn send_pending_for(
    engine: &mut Engine,
    snapshot: wyrd_format::SnapshotId,
    sealed_bytes: &[u8],
    mailbox: &mut impl Mailbox,
    route_id: Option<[u8; 32]>,
    live_relays: Option<&[u8]>,
    scope: &std::collections::BTreeSet<wyrd_format::SnapshotId>,
    budget: &mut PublishBudget,
) -> Result<usize, EngineError> {
    // Re-read fresh: `announce` commits new queue facts before this
    // send, so the delivery snapshot above may predate the obligation.
    // The resume paths (`announce_pending`, `reannounce_one`) commit
    // no queue facts mid-pass, so their frozen lists stay exact — but
    // the fresh read is exact in both cases. The scope arrives as a
    // parameter instead of recomputed here: queue and route-seal
    // commits mid-pass never touch the DAG, the bodies, or the
    // membership log the scope derives from, so the selecting pass's
    // set stays exact for the whole drain. The gap statements are
    // re-derived here for the same reason: the marker commits below
    // never touch the received-request bucket, so the selecting
    // pass's map stays exact.
    let rebuilt = engine.cached_rebuilt()?;
    let unioned = requester_gap_evidence(&rebuilt);
    let mut recipients: Vec<wyrd_format::DeviceId> = rebuilt
        .runtime
        .announce_eligible_for(route_id, live_relays, scope)
        .into_iter()
        .filter(|(id, _)| *id == snapshot)
        .map(|(_, recipient)| recipient)
        .collect();
    // Evidence-triggered re-advertise joins the fan-out: the pair
    // has no pending obligation, so eligibility alone never visits
    // it. Keyed by pair for the marker closure below.
    let retransmit: BTreeMap<wyrd_format::DeviceId, [u8; 32]> = rebuilt
        .runtime
        .announce_retransmit_for(&unioned)
        .into_iter()
        .filter(|(id, _, _)| *id == snapshot)
        .map(|(_, recipient, digest)| (recipient, digest))
        .collect();
    for recipient in retransmit.keys() {
        if !recipients.contains(recipient) {
            recipients.push(*recipient);
        }
    }
    // Provisional revisits join the fan-out: the selecting pass
    // visits this snapshot for its backoff-due pairs, so they join
    // here even though eligibility alone never lists a delivered
    // same-route pair without an evidencing statement.
    for (due_snapshot, recipient) in engine.backoff_due_pairs(&rebuilt, scope) {
        if due_snapshot == snapshot && !recipients.contains(&recipient) {
            recipients.push(recipient);
        }
    }
    // Provisional acceptance: relay-accepted pairs are retryable,
    // not retired. Fresh obligations always send; route-changed
    // pairs repair immediately (shedding stale pacing); delivered
    // pairs under the live route resend only when the backoff is
    // due. A backed-off pair stays eligible — no marker commits, so
    // the next drain retries it.
    let mut paced = Vec::with_capacity(recipients.len());
    for recipient in recipients {
        let pair = (snapshot, recipient);
        if !rebuilt.runtime.announcement_delivered.contains(&pair) {
            engine.clear_announce_backoff(&pair);
            paced.push(recipient);
        } else if route_id.is_none()
            || rebuilt
                .runtime
                .route_changed_for(&pair, route_id, live_relays)
        {
            // Route repair sends immediately: a changed route
            // re-addresses, and a withdrawn route must reach the peer
            // once through the route-update channel. Pacing restarts
            // after the repair send.
            engine.clear_announce_backoff(&pair);
            paced.push(recipient);
        } else if engine.announce_retry_due(&pair) {
            paced.push(recipient);
        } else {
            tracing::debug!(
                snapshot = ?snapshot,
                recipient = ?recipient,
                "announcement retry backed off; the pair stays eligible"
            );
        }
    }
    let recipients = paced;
    // Names the send's warn-once marker: one snapshot's fan-out, so
    // the marker still tracks each recipient pair independently.
    let obligation = announcement_obligation(&snapshot);
    let sent = send_sealed_to(
        engine,
        mailbox,
        "announcement",
        &obligation,
        sealed_bytes,
        &recipients,
        |recipient| {
            let mut facts = vec![Fact::AnnouncementDelivered(snapshot, recipient)];
            // The route record commits atomically with its marker, so
            // a crash can never leave a delivered pair route-unknown
            // mid-repair: unknown routes count as changed and resend.
            // A route-less send records the withdrawal sentinel, never
            // nothing — withdrawing to no route must quench exactly
            // like redelivery under a new route, or the narrowing
            // device resends its withdrawal every pass. A later send
            // under a real route overwrites it (re-widening
            // re-addresses like any route change).
            facts.push(Fact::AnnouncementDeliveredRoute(
                snapshot,
                recipient,
                route_id.unwrap_or(crate::runtime::state::WITHDRAWN_ROUTE),
            ));
            // The relay-set record commits atomically with its
            // endpoint record, so the two can never diverge across a
            // crash. Route-less sends record no relay set — absent
            // counts as changed, so the next routed send re-addresses
            // like any relay change.
            if let Some(relays) = live_relays {
                facts.push(Fact::AnnouncementDeliveredRelays(
                    snapshot,
                    recipient,
                    relays.to_vec(),
                ));
            }
            // The one-shot marker commits atomically with the resend
            // it quenches, so a crash between send and marker is
            // impossible: a resend with no marker repeats (harmless —
            // the receiver dedupes), never a marker with no resend
            // (which would strand the gap). Only already-delivered
            // pairs mark — a first delivery leaves no marker, so its
            // own loss still re-opens on the next pass — and only
            // under the digest just compared, so a newer gap
            // statement re-arms exactly one more resend. Logged per
            // recipient like the send path's own forensics below, so
            // a stuck peer's resends read apart from first sends.
            if let Some(digest) = retransmit.get(&recipient) {
                tracing::debug!(
                    snapshot = ?snapshot,
                    recipient = ?recipient,
                    "announcement retransmit answers an evidenced gap"
                );
                facts.push(Fact::AnnouncementRetransmitted(
                    snapshot, recipient, *digest,
                ));
            }
            facts
        },
        budget,
    )?;
    // Provisional-acceptance bookkeeping: every relay-accepted send
    // of this snapshot paces the pair's next retry. Newly delivered
    // pairs seed the backoff (their first retry waits the base
    // delay); resent delivered pairs climb it. Refused sends commit
    // nothing, so their pacing is untouched and the next drain
    // retries them immediately.
    let after = engine.cached_rebuilt()?;
    for recipient in &recipients {
        let pair = (snapshot, *recipient);
        if after.runtime.announcement_delivered.contains(&pair) {
            engine.note_announce_resend(pair);
        }
    }
    Ok(sent)
}
