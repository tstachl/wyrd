// Wording pins for the frozen status terminology
// (`docs/design/product-terminology.md`, R-D2 and R-D6) and for the
// redesigned three-layer Status screen. Plain fact labels live in the
// view; the summary, attention and first-run sentences are pure
// helpers in `format.ts`, so both sources pin here. Retired names and
// the UTC clock wording pin absent.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const view = await Bun.file(`${import.meta.dir}/StatusView.svelte`).text();
const formatSrc = await Bun.file(`${import.meta.dir}/format.ts`).text();
const observed = await Bun.file(`${import.meta.dir}/ObservedNote.svelte`).text();
// Whitespace-normalized once for the retired-string pins, so a
// reintroduction with different line breaks cannot evade them.
const flat = view.replace(/\s+/g, " ");

test("status cards carry the frozen dimension names", () => {
  for (const title of ["Sync activity", "Drive activity", "Drive data"]) {
    expect(view).toContain(title);
  }
  expect(view).not.toContain("Durable observation");
  expect(flat).not.toMatch(/>\s*Liveness\s*</);
  expect(flat).not.toMatch(/>\s*Freshness\s*</);
});

test("status rows carry the frozen row names", () => {
  for (const label of [
    'label="Pending work"',
    'label="Local files"',
    'label="Published on last pass"',
  ]) {
    expect(view).toContain(label);
  }
  expect(flat).not.toMatch(/label\s*=\s*"Queue"/);
  expect(flat).not.toMatch(/label\s*=\s*"Materialized"/);
  expect(flat).not.toMatch(/label\s*=\s*"Last publish"/);
});

test("paused names the state without the quiet/down gloss", () => {
  expect(formatSrc).toContain("Synchronization is paused.");
  expect(formatSrc).toContain("The drive is still running and can answer requests.");
  expect(view + formatSrc).not.toContain("reachable and quiet");
  expect(view + formatSrc).not.toContain("quiet, not down");
});

test("load-bearing clauses pin verbatim, not just labels", () => {
  // The no-recency definition, the no-convergence note and the
  // no-fetchability caveat are the clauses a regression would drop
  // while keeping every label green.
  expect(view).toContain('Never "recent activity"');
  expect(view).toContain("does not mean converged with peers");
  expect(view).toContain("never read as available elsewhere");
  expect(view).toContain("not files or items");
});

test("technical detail lives behind a disclosure", () => {
  expect(view).toContain("Show technical detail");
  expect(view).toContain("Hide technical detail");
  // The mechanism counters moved out of the primary cards.
  for (const label of [
    'label="Durability"',
    'label="Converged"',
    'label="Passes"',
    'label="Revision / generation"',
    'label="Relay stream"',
  ]) {
    const at = view.indexOf(label);
    expect(at).toBeGreaterThan(view.indexOf("<Collapsible.Content>"));
  }
});

test("the summary is a sentence of separate facts", () => {
  expect(view).toContain("{summary}");
  expect(formatSrc).toContain("not shared with another device yet");
  expect(formatSrc).toContain("relays connected");
  // No verdict badge in the glance layer.
  expect(view).not.toContain("Converged</span>");
  expect(view).not.toContain("AvailabilityBadge");
});

test("attention renders only for observed problems", () => {
  expect(view).toContain("{#if attention.length > 0}");
  expect(view).toContain("{#each attention as item (item)}");
  expect(formatSrc).toContain("No relays connected at the last pass.");
  expect(formatSrc).toContain("The served data is stale:");
});

test("a new drive gets a first-run state, not a grid of zeros", () => {
  expect(view).toContain("{#if firstRun}");
  expect(view).toContain("This is a new drive");
  expect(formatSrc).toContain("facts.knownMembers === 1 && facts.peers === 0 && facts.freshEmpty");
});

test("observation ages are local, relative and auto-refreshing", () => {
  expect(observed).toContain("formatObservedAge");
  expect(observed).toContain("setInterval");
  expect(observed).toContain("clearInterval");
  expect(view + observed).not.toContain("UTC");
  expect(formatSrc).not.toContain("toISOString");
});

test("the Drive data publication row is local, relative and unknown at zero", () => {
  expect(view).toContain('label="Drive data last updated on this device"');
  expect(view).toContain("formatPublicationAge(status.freshness.published_unix_secs, nowMs)");
  expect(view).toContain("setInterval");
  expect(view).toContain("clearInterval");
  expect(view).not.toContain("Last synced");
  expect(view).not.toContain("UTC");
  expect(formatSrc).toContain("not yet updated on this device");
  expect(formatSrc).not.toContain("toISOString");
});

test("the Drive data retention row names drive data, never a disk figure", () => {
  expect(view).toContain('label="Drive data kept on this device"');
  expect(view).toContain("formatRetentionLine(status.observe.retention)");
  expect(view).toContain("Finder may show");
  expect(formatSrc).toContain("Using ${used} · no limit set");
  expect(formatSrc).toContain("Using ${used} of ${formatByteSize(retention.ceiling)}");
  expect(formatSrc).toContain('return "Not yet observed"');
  expect(view + formatSrc).not.toContain("disk usage");
  expect(view + formatSrc).not.toContain("disk space");
  expect(view).not.toContain("Last synced");
});

test("the empty state keeps the original visual rhythm", () => {
  expect(view).toContain("<Empty.Root");
  expect(view).toContain("bg-card/50 px-6 py-14");
  expect(view).toContain('<Empty.Media variant="icon" class="size-10">');
});

test("divergence renders as observed state, never a health verdict", () => {
  // The card exists with its dimension name and the three states.
  expect(view).toContain("Divergence");
  expect(view).toContain("No divergence observed");
  expect(view).toContain("Incomplete — no claim");
  expect(view).toContain("Diverged</Badge>");
  // No convergence claim: the glance layer already refuses a green
  // verdict, and the divergence card must not smuggle one back.
  expect(flat).not.toMatch(/>\s*Converged\s*</);
  // Branch rows name facts in the core's shape, never @N numbering.
  expect(view).toContain("{branch.label}");
  expect(view).not.toContain("@N");
  // What-differs is explicitly not compared here; the incomplete
  // picture makes no claim.
  expect(view).toContain("not compared in this view");
  expect(view).toContain("No divergence claim is made");
  // A diverged count without rows names the gap instead of an
  // empty list.
  expect(view).toContain("Branches not observed");
  // The card reads from the terminal observe answer only.
  expect(view).toContain("observe.head_classes.eligible");
  expect(view).toContain("observe.live_heads");
  expect(view).toContain("observe.convergence.pending_heads");
});

test("device storage is one bounded path, never a policy manager", () => {
  expect(view).toContain("Kept on this device");
  expect(view).toContain("One path at a time.");
  expect(view).toContain("terminal answer, never a");
  // The three operations keep, release, and release-remote-only —
  // never delete, never remote removal.
  expect(view).toContain("Keep here");
  expect(view).toContain("Stop keeping");
  expect(view).toContain("Release copy…");
  expect(view).toContain("Release this device's copy");
  expect(view).toContain("never deletes drive data");
  // Eviction is a deliberate two-step with its meaning attached.
  expect(view).toContain("evictArmed");
  expect(view).toContain("Releasing frees this device's bytes only.");
  // Incomplete walks read as partial, with the narrowing pointer.
  expect(view).toContain("Prefix, not the whole");
  expect(view).toContain("narrow the path");
  // Rows cap at eight with an overflow line, never an unbounded list.
  expect(view).toContain("read.files.slice(0, 8)");
  expect(view).toContain("narrow the path to see them");
  // Outcomes render terminal answers: counts plus the fresh re-read.
  expect(view).toContain("policyOutcome = describePolicyCounts(op, result.value)");
  expect(view).toContain("{policyOutcome}");
  expect(view).toContain("{policyError}");
});

test("the pass-loop switch is one control, never a sync manager", () => {
  // The control names match the paused state; the success re-reads
  // the whole status instead of rendering the returned boolean.
  expect(view).toContain("Pause sync");
  expect(view).toContain("Resume sync");
  expect(view).toContain("runSwitchOp");
  expect(view).toContain("onRefresh();");
  // Pausing defers work only — never deletion, never remote removal.
  expect(view).toContain("defers network work and obligation discharge");
  expect(view).toContain("never removes anything remotely");
  // Outcomes name the read-back switch; errors keep the taxonomy.
  expect(view).toContain("Synchronization is now paused");
  expect(view).toContain("Synchronization is now running");
  expect(view).toContain("The switch is unchanged.");
  expect(view).toContain("{switchOutcome}");
  expect(view).toContain("{switchError}");
});
