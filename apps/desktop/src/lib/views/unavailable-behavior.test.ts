// Behavioral pins for the unavailable state (`UnavailableView.svelte`).
// Recovery offers only the matching move: Start (primary) for
// installed-but-stopped (or wedged) services, Reinstall for missing
// definitions, Retry always. Raw cause strings sit under Details;
// a refused recovery reports its outcome on the screen instead of
// failing silently. The login-start toggle lives in Settings, never
// on this recovery card.
//
// One document per file: the view nests false `{#if}` branches and
// nested-`{#if}` buttons inside `Empty` slots, and Svelte's cached
// templates do not survive the per-test happy-dom document swap —
// the second mount crashes traversing the first mount's detached
// nodes. A single registration with per-test `cleanup()` keeps each
// test's DOM isolated while the template cache stays valid. The
// `console.error` guard in `test-setup.ts` still fails the run on
// escaped effect faults.
//
// Run: `bun run test` from `apps/desktop/`.

import { afterAll, afterEach, beforeAll, expect, test } from "bun:test";
import { GlobalRegistrator } from "@happy-dom/global-registrator";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import UnavailableView from "./UnavailableView.svelte";
import type { ServiceState } from "$lib/ipc/results.js";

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
  return {
    driveLabel: "/drives/alpha",
    detail: "no owner serves and no service definition exists",
    pending: false,
    onRetry: () => {},
    ...overrides,
  };
}

const stopped: ServiceState = { state: "stopped", detail: "the service is installed but stopped" };
const wedged: ServiceState = { state: "wedged", detail: "the service is wedged" };
const notinstalled: ServiceState = { state: "notinstalled", detail: "no service definition installed" };
const running: ServiceState = { state: "running", detail: "the service manager reports the owner running" };

test("retry reconnects", async () => {
  let retried = 0;
  const { getByRole } = render(UnavailableView, {
    props: props({ onRetry: () => void (retried += 1) }),
  });
  await fireEvent.click(getByRole("button", { name: "Retry connection" }));
  expect(retried).toBe(1);
});

test("pending disables retry with a working label", async () => {
  // The working label keeps the spinner's accessible name alongside
  // the text, so read the single button's state directly.
  render(UnavailableView, { props: props({ pending: true }) });
  await tick();
  const buttons = document.querySelectorAll("button");
  expect(buttons.length).toBe(1);
  expect((buttons[0] as HTMLButtonElement).disabled).toBe(true);
  expect(buttons[0]?.textContent).toContain("Retrying…");
});

test("the stopped service offers Start and nothing else", async () => {
  let started = 0;
  const { getByRole, queryByRole } = render(UnavailableView, {
    props: props({ serviceState: stopped, onStart: () => void (started += 1) }),
  });
  await fireEvent.click(getByRole("button", { name: "Start service" }));
  expect(started).toBe(1);
  expect(queryByRole("button", { name: "Reinstall service" })).toBeNull();
});

test("start stays hidden where the caller offers no starter", async () => {
  const { queryByRole } = render(UnavailableView, {
    props: props({ serviceState: wedged }),
  });
  expect(queryByRole("button", { name: "Retry connection" })).not.toBeNull();
  expect(queryByRole("button", { name: "Start service" })).toBeNull();
});

test("a missing definition offers an unlock path where reinstall is gated", async () => {
  const unlocked: number[] = [];
  const { getByRole, queryByRole } = render(UnavailableView, {
    props: props({
      serviceState: notinstalled,
      canReinstall: false,
      onReinstall: () => {},
      onUnlock: () => void unlocked.push(1),
    }),
  });
  // No dead-end disabled button: the unlock path replaces it.
  expect(queryByRole("button", { name: "Reinstall service" })).toBeNull();
  expect(document.body.textContent).toContain("unlock first");
  await fireEvent.click(getByRole("button", { name: "Unlock to reinstall" }));
  expect(unlocked).toEqual([1]);
});

test("reinstall runs against the store item by default", async () => {
  const seen: boolean[] = [];
  const { getByRole } = render(UnavailableView, {
    props: props({
      serviceState: notinstalled,
      canReinstall: true,
      onReinstall: (useStore: boolean) => void seen.push(useStore),
    }),
  });
  await fireEvent.click(getByRole("button", { name: "Reinstall service" }));
  expect(seen).toEqual([true]);
});

test("a running service shows Retry only", async () => {
  const { queryByRole } = render(UnavailableView, {
    props: props({ serviceState: running }),
  });
  expect(queryByRole("button", { name: "Retry connection" })).not.toBeNull();
  expect(queryByRole("button", { name: "Start service" })).toBeNull();
  expect(queryByRole("button", { name: "Reinstall service" })).toBeNull();
});

test("an unanswered probe shows Retry only", async () => {
  const { queryByRole } = render(UnavailableView, {
    props: props({ serviceState: null }),
  });
  expect(queryByRole("button", { name: "Retry connection" })).not.toBeNull();
  expect(queryByRole("button", { name: "Start service" })).toBeNull();
  expect(queryByRole("button", { name: "Reinstall service" })).toBeNull();
});

test("refused recovery and owner detail render on the screen", async () => {
  render(UnavailableView, {
    props: props({
      serviceState: stopped,
      recoveryDetail: "exit 2: service start refused",
    }),
  });
  expect(document.body.textContent).toContain("exit 2: service start refused");
  expect(document.body.textContent).toContain("no owner serves and no service definition exists");
  expect(document.body.textContent).toContain("the service is installed but stopped");
});

test("no login-start toggle rides this card; it lives in Settings", async () => {
  const { queryByRole } = render(UnavailableView, {
    props: props({ serviceState: stopped }),
  });
  expect(queryByRole("checkbox", { name: "Start drive service at login" })).toBeNull();
  expect(document.body.textContent).not.toContain("Start drive service at login");
});
