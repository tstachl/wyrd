// Wording pins for the frozen status terminology
// (`docs/design/product-terminology.md`, R-D2 and R-D6) and for the
// redesigned Status screen. The hero headline plus the three tiles
// sit above the cards; the summary, attention and first-run
// sentences are pure helpers in `format.ts`, so both sources pin
// here. Retired names and the UTC clock wording pin absent.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const view = await Bun.file(`${import.meta.dir}/StatusView.svelte`).text();
const formatSrc = await Bun.file(`${import.meta.dir}/format.ts`).text();
const observed = await Bun.file(`${import.meta.dir}/ObservedNote.svelte`).text();
// Whitespace-normalized once for the retired-string pins, so a
// reintroduction with different line breaks cannot evade them.
const flat = view.replace(/\s+/g, " ");

test("the hero names one per-state headline with age and refresh beside it", () => {
  for (const headline of [
    "Ready to share",
    "Up to date",
    "Paused",
    "Diverged",
    "Catching up",
    "Syncing",
    "Stale copy",
    "Needs attention",
  ]) {
    expect(formatSrc).toContain(headline);
  }
  expect(view).toContain("{hero.headline}");
  expect(view).toContain("{hero.body}");
  expect(view).toContain("Add device");
  expect(view).toContain("onAddDevice");
  // The hero shows the shell's observation age, never the UTC
  // publication clock; publication age lives only in the Drive data
  // rows below (pinned in the Drive-data test).
  expect(view).toContain("formatObservedAge(snapshot.observedAtMs, nowMs)");
  // The hero stacks on narrow windows instead of clipping.
  expect(view).toContain("min-[540px]:flex-row");
  expect(view).toContain("min-w-0");
});

test("the tiles state three separate facts, never one verdict", () => {
  for (const label of ["Devices", "Connection", "Sync"]) {
    expect(view).toContain(`{tile.label}`);
    expect(formatSrc).toContain(`label: "${label}"`);
  }
  expect(formatSrc).toContain("This device only");
  expect(formatSrc).toContain("relays connected");
  expect(formatSrc).toContain("Nothing waiting");
  // Tiles stack on narrow windows instead of clipping.
  expect(view).toContain("min-[560px]:grid-cols-3");
  expect(view).not.toContain("Converged</span>");
  expect(view).not.toContain("AvailabilityBadge");
});

test("status cards carry the frozen dimension names", () => {
  for (const title of ["Drive activity", "Drive data", "Divergence", "Kept on this device"]) {
    expect(view).toContain(title);
  }
  expect(view).not.toContain("Sync activity");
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
  expect(view).toContain("Technical detail");
  expect(view).toContain("12 values for support and debugging");
  expect(view).toContain('"Show"');
  expect(view).toContain('"Hide"');
  // The mechanism counters moved out of the primary cards into
  // Sync, History and Local groups with no slash-tuples left.
  for (const label of [
    'label="Durability"',
    'label="Converged"',
    'label="Passes"',
    'label="Revision"',
    'label="Generation"',
    'label="Relay stream"',
  ]) {
    const at = view.indexOf(label);
    expect(at).toBeGreaterThan(view.indexOf("<Collapsible.Content>"));
  }
  expect(view).not.toContain("Revision / generation");
  expect(view).not.toContain("{status.freshness.revision} / {status.freshness.generation}");
  expect(view).not.toContain("{status.observe.queue.outbox} / {status.observe.queue.carries}");
  expect(view).not.toContain("{status.observe.materialization.pinned} / {status.observe.materialization.cached}");
});

test("narrow windows reflow: every multi-column grid names its base track", () => {
  // Regression pin for the ~740 px clip: a `grid` with only a
  // breakpoint track falls back to an implicit max-content column
  // below the breakpoint and props the page wider than the window.
  // No md:/lg: breakpoint grid remains; the tiles grid names its
  // base through the min-[560px] track.
  expect(view).not.toContain("md:grid-cols-2");
  expect(view).not.toContain("lg:grid-cols");
  expect(view).toContain("min-[540px]:flex-row");
  expect(view).toContain("min-[560px]:grid-cols-3");
});

test("the hero replaces the glance sentence; tiles replace the sync-activity card", () => {
  expect(view).not.toContain("{summary}");
  expect(formatSrc).toContain("not shared with another device yet");
  expect(formatSrc).toContain("relays connected");
  // No verdict badge anywhere.
  expect(view).not.toContain("Converged</span>");
  expect(view).not.toContain("AvailabilityBadge");
});

test("attention renders only for observed problems", () => {
  expect(view).toContain("{#if attention.length > 0}");
  expect(view).toContain("{#each attention as item (item)}");
  expect(formatSrc).toContain("No relays connected at the last pass.");
  expect(formatSrc).toContain("The served data is stale:");
});

test("a new drive gets the Ready-to-share hero, not a grid of zeros", () => {
  expect(view).toContain("{#if !firstRun}");
  expect(formatSrc).toContain("Ready to share");
  expect(formatSrc).toContain("Only this device is a member, so there is nothing to sync yet.");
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
  // The card exists with its dimension name and renders only where
  // there is something to decide — never an empty verdict.
  expect(view).toContain("Divergence");
  expect(view).toContain('divergence.kind !== "none-observed"');
  expect(view).not.toContain("No divergence observed");
  expect(view).not.toContain("One branch at most");
  expect(view).toContain("Incomplete</Badge>");
  expect(view).toContain("Diverged</Badge>");
  // No convergence claim anywhere on the page.
  expect(flat).not.toMatch(/>\s*Converged\s*</);
  // Branch rows name the roster label and epoch, never raw hashes.
  expect(view).toContain("rosterLabelFor(branch.author");
  expect(view).toContain("epoch ${branch.epoch}");
  // What-differs is explicitly not compared here; the incomplete
  // picture makes no claim.
  expect(view).toContain("comparing them is not part of this view");
  expect(view).toContain("the rest is still unknown");
  // A diverged count without rows names the gap instead of an
  // empty list.
  expect(view).toContain("Branches not observed");
  // The card reads from the terminal observe answer only.
  expect(view).toContain("observe.head_classes.eligible");
  expect(view).toContain("observe.live_heads");
  expect(view).toContain("observe.convergence.pending_heads");
});

test("device storage is a read-only list, never a policy manager", () => {
  expect(view).toContain("Kept on this device");
  expect(view).toContain("One path at a time.");
  expect(view).toContain("Read-only");
  // No mutation buttons anywhere: keeping and releasing live in
  // the file manager, not on this page.
  expect(view).not.toContain("Keep here");
  expect(view).not.toContain("Stop keeping");
  expect(view).not.toContain("Release copy");
  expect(view).not.toContain("runPolicyOp");
  expect(view).not.toContain("evictArmed");
  expect(view).not.toContain("policyOutcome");
  // The read-only check path stays: path input plus Check.
  expect(view).toContain('id="storage-path"');
  expect(view).toContain("Check");
  // Incomplete walks read as partial, with the narrowing pointer.
  expect(view).toContain("Prefix, not the whole");
  expect(view).toContain("narrow the path");
  // Rows cap at eight with an overflow line, never an unbounded list.
  expect(view).toContain("read.files.slice(0, 8)");
  expect(view).toContain("narrow the path to see them");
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
  expect(view).toContain("defers network work from the next pass");
  expect(view).toContain("never removes anything remotely");
  // Outcomes name the read-back switch; errors keep the taxonomy.
  expect(view).toContain("Synchronization is now paused");
  expect(view).toContain("Synchronization is now running");
  expect(view).toContain("The switch is unchanged.");
  expect(view).toContain("{switchOutcome}");
  expect(view).toContain("{switchError}");
});
