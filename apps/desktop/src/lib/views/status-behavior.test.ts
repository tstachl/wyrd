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
import {
  AUTHOR_A,
  AUTHOR_B,
  freshness,
  HEAD_A,
  HEAD_B,
  liveness,
  observe,
  rosterOwner,
  statusPaused,
  statusSnapshot,
  statusSyncing,
} from "../../shots/fixtures.js";
import type { Served, WirePolicyStatus } from "$lib/ipc/results.js";
import type { IpcResult } from "$lib/ipc/types.js";

beforeAll(async () => {
  await GlobalRegistrator.register();
});

afterAll(async () => {
  await GlobalRegistrator.unregister();
});

afterEach(async () => {
  cleanup();
});

function props(overrides: Record<string, unknown> = {}) {
  const ok = <T>(value: T): Promise<IpcResult<T>> => Promise.resolve({ ok: true, value });
  return {
    snapshot: { data: statusSnapshot(), observedAtMs: Date.now() },
    roster: null,
    availability: "available" as const,
    pending: false,
    error: null,
    transportNotice: null,
    onRefresh: () => {},
    onAddDevice: () => {},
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
  expect(queryByText("Devices")).toBeNull();
});

test("the first-run hero invites sharing, never a verdict", async () => {
  const first = observe({ known_members: 1, peers: [], live_heads: [] });
  const { queryByText, getByRole } = render(StatusView, {
    props: props({ snapshot: { data: statusSnapshot(first, "FreshEmpty"), observedAtMs: 1 } }),
  });
  await tick();
  expect(queryByText("Ready to share")).not.toBeNull();
  expect(queryByText("Divergence")).toBeNull();
  expect(document.body.textContent).toContain("Only this device is a member");
  expect(getByRole("button", { name: "Add device" })).toBeTruthy();
});

test("a paused loop reads Paused in the hero and the tile, never Up to date", async () => {
  const { getByRole } = render(StatusView, {
    props: props({ snapshot: { data: statusPaused, observedAtMs: 1 } }),
  });
  await tick();
  expect(document.body.textContent).toContain("Paused");
  expect(document.body.textContent).not.toContain("Up to date");
  // The primary action lives in the hero, not the card below it.
  expect(getByRole("button", { name: "Resume sync" })).toBeTruthy();
  // The hero names the state once — no attention echo.
  expect(document.body.textContent).not.toContain("Synchronization is paused.");
});

test("waiting work reads Syncing in the hero and the tile", async () => {
  render(StatusView, {
    props: props({ snapshot: { data: statusSyncing, observedAtMs: 1 } }),
  });
  await tick();
  expect(document.body.textContent).toContain("Syncing");
  expect(document.body.textContent).not.toContain("Waiting");
  expect(document.body.textContent).not.toContain("Up to date");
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
    props: props({
      snapshot: { data: statusSnapshot(diverged), observedAtMs: 1 },
      roster: { data: rosterOwner(), observedAtMs: 1 },
    }),
  });
  await tick();
  expect(document.body.textContent).toContain("Diverged");
  // Each branch names the device that authored it (labels from the roster),
  // marking this device's own branch.
  expect(document.body.textContent).toContain("Field laptop");
  expect(document.body.textContent).toContain("Device bbbbbbbb");
  expect(document.body.textContent).toContain("epoch 3");
  expect(document.body.textContent).toContain("— this device");
  expect(document.body.textContent).toContain("This drive has more than one branch");
});

test("pending heads make no claim either way", async () => {
  const incomplete = observe({
    convergence: { converged: false, pending_heads: 1, unfetchable_heads: 0 },
  });
  render(StatusView, {
    props: props({ snapshot: { data: statusSnapshot(incomplete), observedAtMs: 1 } }),
  });
  await tick();
  expect(document.body.textContent).toContain("Incomplete");
  expect(document.body.textContent).not.toContain("No divergence observed");
});

test("a complete single-head picture shows no divergence card, never convergence", async () => {
  const { queryByText } = render(StatusView, { props: props() });
  await tick();
  // No divergence card at all where there is nothing to decide —
  // and never a "converged" verdict (the convergence counter lives
  // in the technical disclosure as a count, not a verdict).
  expect(queryByText("Divergence")).toBeNull();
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
