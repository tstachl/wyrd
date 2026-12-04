// Behavioral pins for the drive status view (`StatusView.svelte`).
// The same `Empty`-nested `{#if}` structure as `UnavailableView`
// needs one document per file (see `unavailable-behavior.test.ts`);
// per-test `cleanup()` keeps each test's DOM isolated.
//
// States: no observation yet (nothing filled in from memory),
// first-run (single member, no peers, fresh-empty), diverged
// (two eligible heads with named author branches), incomplete
// (pending heads make no claim), and the steady single-head
// picture. Error and transport notices render above the cards;
// Refresh re-reads through the caller.
//
// Run: `bun run test` from `apps/desktop/`.

import { afterAll, afterEach, beforeAll, expect, test } from "bun:test";
import { GlobalRegistrator } from "@happy-dom/global-registrator";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import StatusView from "./StatusView.svelte";
import type {
  Served,
  WireFreshness,
  WireLiveness,
  WirePolicyStatus,
  WireSyncStatus,
} from "$lib/ipc/results.js";
import type { IpcResult } from "$lib/ipc/types.js";
import type { PolicyCounts } from "$lib/ipc/operations.js";
import type { StatusSnapshot } from "$lib/state/presentation.svelte.js";

beforeAll(async () => {
  await GlobalRegistrator.register();
});

afterAll(async () => {
  await GlobalRegistrator.unregister();
});

afterEach(async () => {
  cleanup();
});

const AUTHOR_A = "a".repeat(64);
const AUTHOR_B = "b".repeat(64);
const HEAD_A = "c".repeat(64);
const HEAD_B = "d".repeat(64);

function observe(overrides: Partial<WireSyncStatus> = {}): WireSyncStatus {
  return {
    tip: { epoch: 3, transition_id: "e".repeat(64), members_root: "f0".repeat(32), owners_root: "f1".repeat(32), readers_root: "f2".repeat(32) },
    held_epochs: [3],
    obligations: { announcements: [], transitions: [], capabilities: [] },
    totals: {
      announcements_queued: 0,
      announcements_delivered: 0,
      transitions_queued: 0,
      transitions_delivered: 0,
      capabilities_queued: 0,
      capabilities_delivered: 0,
    },
    live_heads: [{ id: HEAD_A, epoch: 3, author: AUTHOR_A }],
    head_classes: {
      eligible: 1,
      canonical_history: 0,
      superseded: 0,
      stranded: 0,
      voided: 0,
      pending: 0,
      rejected: 0,
    },
    mailbox: { configured_relays: 1 },
    known_members: 2,
    peers: [{ handle: 1, peer: AUTHOR_B, pending: 0 }],
    queue: { outbox: 0, carries: 0, fetch: 0 },
    reconciliation: {
      statements_received: 0,
      transitions_reconciled: 0,
      capabilities_reconciled: 0,
      announcements_reconciled: 0,
    },
    convergence: { converged: true, pending_heads: 0, unfetchable_heads: 0 },
    materialization: { pinned: 0, cached: 0, local_objects: 5 },
    durability: "Published",
    ...overrides,
  };
}

function liveness(): WireLiveness {
  return {
    health: {
      stream_alive: true,
      connected_relays: 1,
      total_relays: 1,
      saturation_recoveries: 0,
      supervisor_ticks: 10,
      relay_attached: true,
      stream_recovery_attempts: 0,
      relay_recovery_attempts: 0,
      closed_subscriptions: 0,
    },
    report: null,
    passes: 4,
    paused: false,
  };
}

function freshness(state: WireFreshness["state"] = "FreshNonEmpty"): WireFreshness {
  return { state, revision: 7, generation: 2 };
}

function snapshot(
  observeState: WireSyncStatus = observe(),
  freshnessState: WireFreshness["state"] = "FreshNonEmpty",
): StatusSnapshot {
  return { observe: observeState, liveness: liveness(), freshness: freshness(freshnessState) };
}

function props(overrides: Record<string, unknown> = {}) {
  const ok = <T>(value: T): Promise<IpcResult<T>> => Promise.resolve({ ok: true, value });
  return {
    snapshot: { data: snapshot(), observedAtMs: Date.now() },
    availability: "available" as const,
    pending: false,
    error: null,
    transportNotice: null,
    onRefresh: () => {},
    onPolicyPin: () => ok<PolicyCounts>([1, 0, 1, 0]),
    onPolicyUnpin: () => ok<PolicyCounts>([1, 1, 1, 0]),
    onPolicyEvict: () => ok<PolicyCounts>([1, 1, 1, 0]),
    onPolicyStatus: () =>
      ok<Served<WirePolicyStatus>>([
        { files: [], conflicts: [], dirs: 0, symlinks_skipped: 0, complete: true },
        3,
        7,
      ]),
    onPause: () => ok(true),
    onResume: () => ok(true),
    ...overrides,
  };
}

test("no observation renders nothing from memory", async () => {
  const { queryByText } = render(StatusView, {
    props: props({ snapshot: null }),
  });
  await tick();
  expect(queryByText("No observation yet")).not.toBeNull();
  expect(document.body.textContent).toContain("Nothing is filled in from memory.");
  expect(queryByText("Sync activity")).toBeNull();
});

test("the first-run card points at the share form, never a verdict", async () => {
  const first = observe({ known_members: 1, peers: [], live_heads: [] });
  const { queryByText } = render(StatusView, {
    props: props({ snapshot: { data: snapshot(first, "FreshEmpty"), observedAtMs: 1 } }),
  });
  await tick();
  expect(queryByText("This is a new drive")).not.toBeNull();
  expect(queryByText("Divergence")).toBeNull();
  expect(document.body.textContent).toContain("Share this drive");
});

test("two eligible heads name each authoring branch", async () => {
  const diverged = observe({
    head_classes: {
      eligible: 2,
      canonical_history: 0,
      superseded: 0,
      stranded: 0,
      voided: 0,
      pending: 0,
      rejected: 0,
    },
    live_heads: [
      { id: HEAD_A, epoch: 3, author: AUTHOR_A },
      { id: HEAD_B, epoch: 4, author: AUTHOR_B },
    ],
  });
  render(StatusView, {
    props: props({ snapshot: { data: snapshot(diverged), observedAtMs: 1 } }),
  });
  await tick();
  expect(document.body.textContent).toContain("Diverged");
  // Each branch names the device that authored it (first 8 hex of the snapshot id).
  expect(document.body.textContent).toContain("cccccccc");
  expect(document.body.textContent).toContain("dddddddd");
  expect(document.body.textContent).toContain("This drive has diverged: more than one eligible head.");
});

test("pending heads make no claim either way", async () => {
  const incomplete = observe({
    convergence: { converged: false, pending_heads: 1, unfetchable_heads: 0 },
  });
  render(StatusView, {
    props: props({ snapshot: { data: snapshot(incomplete), observedAtMs: 1 } }),
  });
  await tick();
  expect(document.body.textContent).toContain("Incomplete — no claim");
  expect(document.body.textContent).not.toContain("No divergence observed");
});

test("a complete single-head picture claims no divergence, never convergence", async () => {
  const { queryByText } = render(StatusView, { props: props() });
  await tick();
  // The divergence badge is the verdict: it names what was observed,
  // never "converged" (the convergence counter lives in the
  // technical disclosure as a count, not a verdict).
  expect(queryByText("No divergence observed")).not.toBeNull();
  expect(queryByText("Diverged")).toBeNull();
  expect(queryByText("Incomplete — no claim")).toBeNull();
});

test("error and transport notices render above the cards", async () => {
  render(StatusView, {
    props: props({ error: "owner refused the read", transportNotice: "backend did not answer" }),
  });
  await tick();
  expect(document.body.textContent).toContain("owner refused the read");
  expect(document.body.textContent).toContain("backend did not answer");
});

test("refresh re-reads through the caller", async () => {
  let refreshed = 0;
  const { getByRole } = render(StatusView, {
    props: props({ onRefresh: () => void (refreshed += 1) }),
  });
  await tick();
  await fireEvent.click(getByRole("button", { name: "Refresh" }));
  expect(refreshed).toBe(1);
});

test("pending disables the refresh with a working label", async () => {
  render(StatusView, { props: props({ pending: true }) });
  await tick();
  // The working label keeps the spinner's accessible name alongside
  // the text, so read the header button's state directly.
  const buttons = Array.from(document.querySelectorAll("button")).filter((button) =>
    button.textContent?.includes("Reading"),
  );
  expect(buttons.length).toBe(1);
  expect((buttons[0] as HTMLButtonElement).disabled).toBe(true);
});
