//! The reconciliation response (21c): answer received reconciliation
//! statements by retransmitting what is missing and retiring what is
//! subsumed.
//!
//! The loop, with no new wire message (0x05 stays unallocated):
//!
//! ```text
//! recipient → ReconciliationRequest (0x04, intake commits 0x19)
//! sender    → compare evidence against outstanding obligations
//!           → retransmit missing envelopes, capped per statement
//!           → commit *Reconciled for covered obligations
//! recipient → commits what arrived, states again on the view change
//! sender    → observes subsumption in the new statement, retires
//! ```
//!
//! A retransmission is an attempt to change the recipient's durable
//! state, never a retirement event: nothing retires because it was
//! selected or sent, only because a later authenticated statement
//! proves subsumption against durable evidence. The four stages stay
//! distinguishable so the observe → decide → commit ordering is
//! difficult to violate:
//!
//! * **eligible-to-retransmit**: outstanding obligations the
//!   statement does not cover (pure function of durable state);
//! * **covered-by-evidence**: outstanding obligations the statement
//!   proves subsumed (pure function of durable state);
//! * **Reconciled pending commit**: the fact batch staged from the
//!   covered set, not yet durable;
//! * **Reconciled durable**: committed, replayable, auditable.
//!
//! A crash between observing a statement and committing its
//! retirements resurrects the obligations (harmless retransmission);
//! the reverse ordering would lose them, so retirement commits
//! before any send for the same statement. Covered-but-unretired
//! after a crash is re-derived from the next statement for the same
//! recipient — recomputed from fresh durable evidence, never carried
//! forward.
//!
//! The per-statement send cap bounds statement-attributable bursts
//! (a flood of distinct statements each triggers at most N sends),
//! not the pre-existing blind retry path: `deliver_pending` still
//! sends every pending obligation on its own schedule, unchanged.
//! Paging across a large missing set falls out of the loop — the
//! recipient's next statement, emitted on the view change the chunk
//! caused, carries the remainder — with no sender-side cursor. The
//! durable recipient state is the cursor.
//!
//! Scope: transitions, capabilities, and announcements retire
//! here. Announcement obligations join on the same durable-evidence
//! rule — direct statement evidence of the snapshot — with their own
//! retirement kind (`AnnouncementReconciled`); a test pins that a
//! statement evidencing a queued snapshot retires it. The
//! late-joiner half: a statement from a recipient that never
//! received an announcement queues the sender's missing set for
//! that recipient (synthesized obligations — no prior queue fact
//! needs to exist), and the barrier-gated publish pass discharges
//! the queue — under the live route for first-party snapshots, and
//! through the resume path for third-party ones — so a newcomer
//! learns superseded-epoch snapshots through the one
//! reconciliation mechanism instead of a second one.
//!
//! The answer pass itself sends no announcements, deliberately:
//! announcement discharge stays behind the serving-readiness
//! barrier, and the answer pass runs before it. Queueing is the
//! answer's whole announcement half; the sends follow on the
//! publish pass like every other queued obligation.
//!
//! A frozen drive answers nothing: unresolved membership leaves both
//! the recipient set and the obligations ambiguous, and the
//! conflicted-drive inertness contract forbids new facts — let alone
//! new traffic — until resolution. Statements committed while frozen
//! stay unanswered and are picked up after unfreezing (the answered
//! set is volatile and never marks them).

use std::collections::{BTreeMap, BTreeSet};

use wyrd_format::{DeviceId, SnapshotId, TransitionId};

use super::author::{announcement_obligation, capability_obligation, transition_obligation};
use super::engine::{Engine, EngineError, PublishBudget};
use super::state::RuntimeState;
use crate::durable::{reconciliation_statement_digest, Fact, Rebuilt, ReconciliationEvidence};
use crate::membership::MembershipLog;
use crate::transport::mailbox::Mailbox;

/// At most this many send attempts per answered statement. An order
/// below the per-sender intake quota (`resource-limits.md`), so a
/// statement flood cannot burst the send path per statement beyond a
/// small constant. Skips (no sealable bytes, unknown epoch) consume
/// nothing — they are not sends; refusals (offline) consume, the
/// attempt happened. The remainder of a large missing set rides the
/// normal deliver pass and the recipient's next statement.
pub(crate) const MAX_RESPONSE_SENDS_PER_STATEMENT: usize = 32;

/// Retire commits land in batches of at most this many facts. The
/// covered set of one statement is bounded by the statement's own
/// record ceiling, but a single commit batch near
/// `MAX_RECORDS_PER_COMMIT` is needless pressure — chunk the loop
/// instead. A crash between chunks leaves partial durable
/// retirements; the rest stays pending for the next statement, never
/// both retired and pending and never neither.
pub(crate) const RETIRE_COMMIT_BATCH: usize = 1024;

/// What one answer pass did. Dropped by the live loop (21d surfaces
/// it); tests match on it to pin the policy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnswerReport {
    /// Statements evaluated this pass: the unanswered suffix, each
    /// counted once even when the answered set skips it as a
    /// within-suffix duplicate.
    pub statements: usize,
    /// Relay-accepted sends this pass.
    pub sent: usize,
    /// Obligations retired this pass.
    pub retired: usize,
}

impl Engine {
    /// Answer every unanswered received statement: retire what the
    /// evidence covers, retransmit (capped) what it does not.
    /// Event-driven on the durable received-request bucket — a
    /// statement is evaluated once per process lifetime — and
    /// idempotent by construction, so a restart re-answers from
    /// fresh durable state with no double retirements (the covered
    /// check) and byte-identical retransmits (the sealed outbox).
    /// Mailbox failures propagate like the deliver path's: the live
    /// loop absorbs them, the statement stays unanswered, and the
    /// next pass retries.
    pub fn answer_reconciliation(
        &mut self,
        mailbox: &mut impl Mailbox,
        budget: &mut PublishBudget,
    ) -> Result<AnswerReport, EngineError> {
        if self.log.frozen_at().is_some() {
            return Ok(AnswerReport::default());
        }
        // O(1) entry guard: `commit_facts` extends the received set
        // for every committed statement (and resync rebuilds it),
        // so an answered suffix at least as long means no statement
        // is unanswered — without touching the store. The premise
        // this leans on: the bucket ordinal and the dedupe-set
        // cardinality agree only while every committed statement
        // was deduped by (requester, digest) before commit — today
        // guaranteed solely by the intake arm, the only production
        // writer of the fact (see `answered_upto`'s doc for the
        // failure mode a second writer would introduce). After a
        // restart the counter resets while the set rebuilds, so the
        // first pass correctly rescans.
        if self.answered_upto >= self.received_requests.len() {
            return Ok(AnswerReport::default());
        }
        let rebuilt = self.cached_rebuilt()?;
        // Built lazily on the first statement that actually reaches a
        // send, then refreshed beside `rebuilt` below. A post-restart
        // rescan with no state-moving statements pays no scan at all,
        // as it did before the hoist.
        let mut newest_held: Option<std::collections::BTreeMap<DeviceId, u64>> = None;
        let mut report = AnswerReport::default();
        // Suffix scan: the received-request bucket is append-only in
        // commit order and rebuilds deterministically, so entries
        // before `answered_upto` were answered in an earlier pass of
        // this lifetime. Only the suffix is (re)derived — a large
        // history never re-hashes per pass. The answered set stays as
        // the backstop (and as 21d's answered query): duplicates
        // within the suffix evaluate idempotently and mark once.
        let request_count = rebuilt.reconciliation_requests.len();
        let start = self.answered_upto.min(request_count);
        let mut todo = Vec::new();
        for (requester, evidence) in &rebuilt.reconciliation_requests[start..] {
            let digest = reconciliation_statement_digest(requester, evidence);
            report.statements += 1;
            if !self.answered_statements.contains(&(*requester, digest)) {
                todo.push((*requester, digest, evidence.clone()));
            }
        }
        let mut rebuilt = rebuilt;
        let mut dirty = false;
        let mut todo_index = 0usize;
        let mut clipped = false;
        while todo_index < todo.len() {
            let (requester, digest, evidence) = &todo[todo_index];
            todo_index += 1;
            if !budget.check() {
                // Publish budget tripped: the remaining statements
                // stay unanswered this pass and the next pass
                // re-derives them from the same suffix, exactly like
                // a transport failure (which returns without
                // marking). Only statements fully evaluated below
                // are marked answered; the current and later ones
                // are not.
                budget.defer(todo.len() - todo_index + 1);
                clipped = true;
                break;
            }
            // Fresh rebuild per statement — but only once something
            // earlier in this pass committed: the comparison below
            // reads the pass snapshot until a retire lands, and a
            // statement with no outstanding obligations for its
            // requester skips the rebuild, the retire, and the send
            // alike. That collapses the post-restart rescan (every
            // old statement finds nothing outstanding) to pure
            // comparisons, and bounds per-statement I/O to
            // statements that actually move state. The rebuild is
            // what keeps one pass from committing the same pair
            // twice: without the refresh, a second statement
            // covering an already-this-pass-retired obligation
            // would still look outstanding in the stale snapshot
            // and commit a duplicate fact under its own digest.
            // The pair-keyed guard in `record_*_reconciled` is the
            // second layer — it keeps the projection correct even
            // if a duplicate fact ever lands, and makes replay
            // robust to them. Statements are rare (one per view
            // change), so a replay per state-moving statement is
            // the honest cost of an exact comparison.
            //
            // Marking happens only after every statement processed
            // cleanly: a transport failure aborts the pass with
            // nothing marked, so the next pass re-answers from the
            // same suffix — idempotently, since retire commits and
            // sealed sends from the partial pass are already durable.
            if dirty {
                rebuilt = self.cached_rebuilt()?;
                // Same snapshot as the comparison above: a statement
                // that moved state may have admitted a new
                // requester or a newer self-install, so an already
                // built lookup must move with it.
                if newest_held.is_some() {
                    newest_held = Some(newest_held_epochs(&rebuilt));
                }
                dirty = false;
            }
            let outstanding_t = outstanding_transitions(&rebuilt.runtime, requester);
            let outstanding_c = outstanding_capabilities(&rebuilt.runtime, requester);
            let outstanding_a = outstanding_announcements(&rebuilt.runtime, requester);
            let missing_a = missing_announcements(&rebuilt.runtime, evidence, requester);
            if outstanding_t.is_empty()
                && outstanding_c.is_empty()
                && outstanding_a.is_empty()
                && missing_a.is_empty()
            {
                continue;
            }
            let covered_t = covered_transitions(&outstanding_t, evidence, &rebuilt.log);
            let covered_c = covered_capabilities(&outstanding_c, requester, evidence);
            let covered_a = covered_announcements(&outstanding_a, evidence);
            let retired =
                self.retire_covered(requester, digest, covered_t, covered_c, covered_a)?;
            report.retired += retired;
            if retired > 0 {
                dirty = true;
            }
            // Queue the statement's missing set before sending: the
            // obligation must exist durably before bytes move, so a
            // crash between queue and send leaves a discoverable
            // obligation, never a sent-but-unrecorded announcement.
            // Chunked like retirements — same crash-granularity
            // rationale — and marked dirty like them, so the next
            // statement compares against state that includes these
            // queues instead of re-queueing duplicates.
            let queued = self.queue_missing_announcements(requester, &missing_a)?;
            if queued > 0 {
                dirty = true;
            }
            let newest = match &newest_held {
                Some(map) => map.get(requester).copied().unwrap_or(0),
                None => {
                    let map = newest_held_epochs(&rebuilt);
                    let newest = map.get(requester).copied().unwrap_or(0);
                    newest_held = Some(map);
                    newest
                }
            };
            let sent = super::author::deliver_scoped(
                self,
                mailbox,
                requester,
                MAX_RESPONSE_SENDS_PER_STATEMENT,
                newest,
                budget,
            )?;
            report.sent += sent;
            // "Asked, nothing delivered": obligations were
            // outstanding for this requester, yet the evaluation
            // moved none — the sender-side UnknownEpoch skip is the
            // standing shape. Covered-empty statements never reach
            // here (the `continue` above), so reaching this arm with
            // zero progress means stuck, not closed. Queueing counts
            // as progress: the obligation is durably recorded and the
            // sends follow on the publish pass. Recorded for 21d's
            // stall gauge; liveness is decided at read time, so no
            // clearing belongs here.
            if retired == 0 && sent == 0 && queued == 0 {
                self.stalled_statements.insert((*requester, *digest));
            }
        }
        // Mark only fully evaluated statements answered. On a clip
        // the suffix is left unmarked and `answered_upto` stays put,
        // so the next pass re-derives the same suffix — the same
        // retry contract as a mailbox failure, which returns without
        // marking. On a clean pass the whole suffix is marked and
        // the cursor advances past it.
        let processed = if clipped { todo_index - 1 } else { todo.len() };
        for (requester, digest, _) in &todo[..processed] {
            self.answered_statements.insert((*requester, *digest));
        }
        if !clipped {
            self.answered_upto = request_count;
        }
        Ok(report)
    }

    /// Stage 3 (stages 1–2 are the pure comparison above): commit
    /// `*Reconciled` for the covered set, chunked. Retire-before-send
    /// per statement: a crash after these commits but before the
    /// sends leaves retired obligations that need no send and
    /// pending ones the next pass sends — no loss in either order,
    /// but never sending what the recipient already holds. Takes the
    /// covered sets the caller computed for the skip guard, so the
    /// comparison runs once per statement.
    fn retire_covered(
        &mut self,
        requester: &DeviceId,
        digest: &[u8; 32],
        covered_t: Vec<TransitionId>,
        covered_c: Vec<u64>,
        covered_a: Vec<SnapshotId>,
    ) -> Result<usize, EngineError> {
        let mut facts = Vec::with_capacity(covered_t.len() + covered_c.len() + covered_a.len());
        for id in covered_t {
            facts.push(Fact::TransitionReconciled(id, *requester, *digest));
            // Retirement discharges the obligation exactly like relay
            // acceptance, so the warn-once marker goes with it: a
            // refused-then-reconciled pair must not linger in the set
            // past the pending outbox it bounds.
            self.refusal_warned
                .remove(&("transition", transition_obligation(&id), *requester));
        }
        for epoch in covered_c {
            facts.push(Fact::CapabilityReconciled(epoch, *requester, *digest));
            self.refusal_warned.remove(&(
                "capability",
                capability_obligation(epoch, requester),
                *requester,
            ));
        }
        for snapshot in covered_a {
            facts.push(Fact::AnnouncementReconciled(snapshot, *requester, *digest));
            self.refusal_warned.remove(&(
                "announcement",
                announcement_obligation(&snapshot),
                *requester,
            ));
        }
        let mut retired = 0usize;
        for chunk in facts.chunks(RETIRE_COMMIT_BATCH) {
            self.commit_facts(chunk)?;
            retired += chunk.len();
        }
        Ok(retired)
    }

    /// Stage 3b: queue the statement's missing announcement set for
    /// this recipient, chunked like retirements. These are
    /// synthesized obligations — no prior queue fact needs to exist:
    /// the recipient evidenced a gap against snapshots this sender
    /// knows, so the sender owes them now. Covered-gated upstream
    /// (the `missing_announcements` derivation excludes covered
    /// pairs), so a re-answer commits no duplicates; the
    /// `announcement_covered` check inside the derivation is the
    /// second layer, keeping the projection correct even if a
    /// duplicate queue fact ever lands.
    ///
    /// The send cap does not bound this queue: one statement can
    /// queue more than one pass sends. Each pair is deduped (queued
    /// once however often it is missing), the remainder discharges
    /// on the publish pass and the recipient's next statement, and
    /// the per-pair cost is one small fact — the same shape as the
    /// admission closure's one-obligation-per-member commit.
    fn queue_missing_announcements(
        &mut self,
        requester: &DeviceId,
        missing: &[SnapshotId],
    ) -> Result<usize, EngineError> {
        let mut queued = 0usize;
        for chunk in missing.chunks(RETIRE_COMMIT_BATCH) {
            let facts: Vec<Fact> = chunk
                .iter()
                .map(|snapshot| Fact::AnnouncementQueued(*snapshot, *requester))
                .collect();
            if facts.is_empty() {
                continue;
            }
            self.commit_facts(&facts)?;
            queued += facts.len();
        }
        Ok(queued)
    }
}

/// Outstanding transition obligations for one recipient, in pending
/// order. Stage-1 input: what the sender still owes R.
fn outstanding_transitions(runtime: &RuntimeState, recipient: &DeviceId) -> Vec<TransitionId> {
    runtime
        .pending_transitions()
        .into_iter()
        .filter(|(_, r)| r == recipient)
        .map(|(id, _)| id)
        .collect()
}

/// Outstanding capability obligations for one recipient, in pending
/// order. Same stage-1 role as above.
fn outstanding_capabilities(runtime: &RuntimeState, recipient: &DeviceId) -> Vec<u64> {
    runtime
        .pending_capabilities()
        .into_iter()
        .filter(|(_, r)| r == recipient)
        .map(|(epoch, _)| epoch)
        .collect()
}

/// Stage 2 for transitions: which outstanding transitions R's
/// evidence covers (DG-3). Direct hold, or a successor the sender
/// knows whose validated prev-chain passes through T — validating
/// the chain through T requires T, so the successor case cannot
/// false-positive. A successor the sender never observed proves
/// nothing: divergent histories are the case being reconciled, and
/// an unknown id is retransmitted, never retired. Only valid
/// history (Canonical, Contested, Voided) evidences or carries
/// ancestry: a pending, invalid, orphaned, or unobserved successor
/// contributes nothing, and the walk stops at the first such link.
/// The conservative direction throughout: omission costs
/// retransmission, assertion would cost the obligation.
///
/// One ancestry pass per statement, not one walk per pair: every
/// evidenced transition's prev-chain is walked once and its
/// ancestors marked, then outstanding filters against the marked
/// set. Predicate bit-identical to the pairwise form — a statement
/// covers T iff T is held or some valid evidenced successor's
/// validated chain passes through T, with unknown or unvalidated
/// links (unobserved successors, gaps mid-chain, pending, invalid,
/// orphaned) contributing nothing either way — without the
/// multiplicative re-walk.
fn covered_transitions(
    outstanding: &[TransitionId],
    evidence: &ReconciliationEvidence,
    log: &MembershipLog,
) -> Vec<TransitionId> {
    if outstanding.is_empty() {
        return Vec::new();
    }
    let mut ancestral = BTreeSet::new();
    for successor in &evidence.transitions {
        if !is_valid_history(log, successor) {
            continue;
        }
        let mut cursor = *successor;
        loop {
            let Some(t) = log.transition(&cursor) else {
                break;
            };
            match t.prev {
                Some(prev) => {
                    if !is_valid_history(log, &prev) {
                        break;
                    }
                    ancestral.insert(prev);
                    cursor = prev;
                }
                None => break,
            }
        }
    }
    outstanding
        .iter()
        .copied()
        .filter(|id| evidence.transitions.contains(id) || ancestral.contains(id))
        .collect()
}

/// Valid history for reconciliation ancestry: Canonical, Contested,
/// and Voided alike are valid (all carry derived state). Pending,
/// Invalid, Orphaned, and unobserved ids never evidence ancestry —
/// a chain through them is unvalidated, so it retires nothing.
fn is_valid_history(log: &MembershipLog, id: &TransitionId) -> bool {
    matches!(
        log.status(id),
        Some(
            crate::membership::TransitionStatus::Canonical
                | crate::membership::TransitionStatus::Contested
                | crate::membership::TransitionStatus::Voided
        )
    )
}

/// Stage 2 for capabilities: which outstanding epochs R's evidence
/// covers (DG-3). Exact install match — `(recipient, epoch)` present
/// in the stated capability set. Knowledge alone never suffices: a
/// known epoch without its secret authorizes nothing, so only the
/// committed install (what the evidence projects) retires.
fn covered_capabilities(
    outstanding: &[u64],
    recipient: &DeviceId,
    evidence: &ReconciliationEvidence,
) -> Vec<u64> {
    outstanding
        .iter()
        .copied()
        .filter(|epoch| evidence.capabilities.contains(&(*recipient, *epoch)))
        .collect()
}

/// Outstanding announcement obligations for one recipient, in
/// pending order. Stage-1 input alongside transitions and
/// capabilities above: what the sender still owes R.
fn outstanding_announcements(runtime: &RuntimeState, recipient: &DeviceId) -> Vec<SnapshotId> {
    runtime
        .pending_announcements()
        .into_iter()
        .filter(|(_, r)| r == recipient)
        .map(|(snapshot, _)| snapshot)
        .collect()
}

/// The statement's missing announcement set: snapshots this sender
/// has a recorded (author-signed) announcement for, minus snapshots
/// the recipient's evidence already holds. Stage-1 input for the
/// synthesized queue — the late-joiner derivation.
///
/// Three gates, all conservative:
/// - **Recorded announcements only.** A snapshot with a body but no
///   signed announcement cannot be forwarded: only the author
///   authors, everyone else re-sends the author's statement.
/// - **Installed epochs only.** The seal goes under the
///   announcement's own epoch, so an epoch the recipient evidences
///   no install for is skipped, never queued — the transition
///   UnknownEpoch skip in announcement form. A later statement
///   evidencing the install re-derives and queues then.
/// - **Uncovered only.** Queued, delivered, or reconciled pairs
///   never re-queue: re-answers are idempotent by construction.
///   Sorted by snapshot id (the recorded map's order), so the queue
///   commits deterministically.
fn missing_announcements(
    runtime: &RuntimeState,
    evidence: &ReconciliationEvidence,
    requester: &DeviceId,
) -> Vec<SnapshotId> {
    let installs: BTreeSet<u64> = evidence
        .capabilities
        .iter()
        .filter(|(device, _)| device == requester)
        .map(|(_, epoch)| *epoch)
        .collect();
    runtime
        .recorded_announcement_epochs()
        .filter(|(snapshot, epoch)| {
            !evidence.snapshots.contains(snapshot)
                && installs.contains(epoch)
                && !runtime.announcement_covered(*snapshot, *requester)
        })
        .map(|(snapshot, _)| snapshot)
        .collect()
}

/// Stage 2 for announcements: which outstanding snapshots R's
/// evidence covers. Direct evidence only — S retires iff the
/// statement evidences S itself. No ancestry widening: the sender
/// cannot validate snapshot ancestry it never held, so a
/// successor's presence proves nothing here. The conservative
/// direction throughout: omission costs retransmission, assertion
/// would cost the obligation.
fn covered_announcements(
    outstanding: &[SnapshotId],
    evidence: &ReconciliationEvidence,
) -> Vec<SnapshotId> {
    outstanding
        .iter()
        .copied()
        .filter(|snapshot| evidence.snapshots.contains(snapshot))
        .collect()
}

/// The newest evidenced capability install per requester: the max
/// epoch in the union of that requester's received statements, or
/// absent when none shows anything held. Bounds the scoped send —
/// transitions sealed past this epoch are skipped, never retired —
/// so the sender never spends a send the recipient could not open.
/// Read a missing entry as "no evidenced install, nothing scoped":
/// zero holds back every transition until a capability install
/// arrives, and a recipient that never evidences an install
/// (invitation-held keys, unauthorized rotation deliveries) gets its
/// transitions from the blind pass instead, indistinguishably for
/// correctness. Union, not the page being answered: pages carry
/// disjoint class subsets, so a transition-only page evidences no
/// install while a sibling capability page does — the per-page read
/// would hold back every non-tail page and fabricate a stall.
/// Installs are monotone (never un-proven), so the union stays
/// conservative. The "scoped nothing" (covered-empty: no outstanding
/// obligations, the statement closes) and "nothing to send"
/// (outstanding, zero progress: the UnknownEpoch skip) cases are
/// told apart by 21d's stall record — the former never stalls, the
/// latter does.
///
/// One pass over the statement list builds every entry, instead of
/// rescanning the whole list once per answered statement. Only a
/// device's own statements can prove its own installs: a statement
/// from R about another device's epoch contributes nothing, exactly
/// as in the per-statement form. Max wins across statements; a
/// lower (stale) epoch never displaces a higher one.
/// Test-only visit count for one pass over the statement list.
#[cfg(test)]
static EPOCH_SCAN_VISITS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn newest_held_epochs(rebuilt: &Rebuilt) -> BTreeMap<DeviceId, u64> {
    #[cfg(test)]
    EPOCH_SCAN_VISITS.fetch_add(
        rebuilt.reconciliation_requests.len(),
        std::sync::atomic::Ordering::SeqCst,
    );
    let mut epochs = BTreeMap::new();
    for (requester, evidence) in &rebuilt.reconciliation_requests {
        for (device, epoch) in &evidence.capabilities {
            if device == requester {
                let held = epochs.entry(*requester).or_insert(0);
                if *epoch > *held {
                    *held = *epoch;
                }
            }
        }
    }
    epochs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::durable::Fact;
    use crate::runtime::test_util::{fixture, identity};

    /// The old per-statement lookup, kept as a test-only reference:
    /// the hoisted map must agree with it for every requester,
    /// including requesters whose statements never evidence a
    /// self-install.
    fn newest_held_epoch_reference(rebuilt: &Rebuilt, recipient: &DeviceId) -> u64 {
        rebuilt
            .reconciliation_requests
            .iter()
            .filter(|(requester, _)| *requester == *recipient)
            .flat_map(|(_, evidence)| evidence.capabilities.iter())
            .filter(|(device, _)| *device == *recipient)
            .map(|(_, epoch)| *epoch)
            .max()
            .unwrap_or(0)
    }

    /// Many statements from several peers: repeated peers with
    /// ascending and stale self-installs (max wins), statements with
    /// no self-install at all, and other devices' installs embedded
    /// in a peer's statement (which must not count for anyone).
    #[test]
    fn hoisted_newest_epochs_match_the_per_statement_lookup() {
        let mut fx = fixture();
        let peers: Vec<DeviceId> = (0..4).map(|i| identity(0x11 + i).1).collect();
        let silent = identity(0x2A).1;
        let mut facts = Vec::new();
        let mut expected: BTreeMap<DeviceId, u64> = BTreeMap::new();
        for (i, peer) in peers.iter().enumerate() {
            for n in 0..12u64 {
                let mut capabilities = BTreeSet::new();
                if n % 3 == 0 {
                    let epoch = (i as u64 + 1) * 10 + n;
                    capabilities.insert((*peer, epoch));
                    expected
                        .entry(*peer)
                        .and_modify(|held: &mut u64| *held = (*held).max(epoch))
                        .or_insert(epoch);
                } else if n % 3 == 1 {
                    // A stale self-install must never lower the max.
                    capabilities.insert((*peer, 1));
                    expected.entry(*peer).or_insert(1);
                }
                if n % 2 == 0 {
                    // Another device's install, stated by this peer:
                    // it proves nothing about this peer's scoped send.
                    capabilities.insert((peers[(i + 1) % peers.len()], 900 + n));
                }
                facts.push(Fact::ReconciliationRequestReceived(
                    *peer,
                    ReconciliationEvidence {
                        transitions: BTreeSet::new(),
                        snapshots: BTreeSet::new(),
                        capabilities,
                    },
                ));
            }
        }
        fx.engine.commit_facts(&facts).unwrap();
        let rebuilt = fx.engine.cached_rebuilt().unwrap();
        assert_eq!(
            rebuilt.reconciliation_requests.len(),
            48,
            "every statement committed"
        );

        EPOCH_SCAN_VISITS.store(0, std::sync::atomic::Ordering::SeqCst);
        let hoisted = newest_held_epochs(&rebuilt);
        assert_eq!(
            EPOCH_SCAN_VISITS.load(std::sync::atomic::Ordering::SeqCst),
            48,
            "one pass over the statement list, not one per statement"
        );
        let mut seen = BTreeSet::new();
        for (requester, _) in &rebuilt.reconciliation_requests {
            seen.insert(*requester);
            assert_eq!(
                hoisted.get(requester).copied().unwrap_or(0),
                newest_held_epoch_reference(&rebuilt, requester),
                "hoisted map disagrees with the per-statement lookup for {requester}"
            );
            assert_eq!(
                hoisted.get(requester).copied().unwrap_or(0),
                expected.get(requester).copied().unwrap_or(0),
                "max self-install expectation failed for {requester}"
            );
        }
        assert_eq!(
            seen,
            peers.iter().copied().collect(),
            "all peers stated their views"
        );
        assert_eq!(
            hoisted.get(&silent).copied().unwrap_or(0),
            newest_held_epoch_reference(&rebuilt, &silent),
            "a device that never stated reads zero via both paths"
        );
        assert_eq!(hoisted.get(&silent).copied().unwrap_or(0), 0);
    }
}
