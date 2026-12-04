// Behavioral pins for the app-wide diagnostics card
// (`./DiagnosticsCard.svelte`). The card shows the persisted level
// from settings.json, not an optimistic answer: a refusal, an
// unconfirmed outcome, a transport throw, or a re-read that fails to
// show the new level never display as applied. Only a matching
// owner read-back plus a matching persisted re-read earns success.
// Mounts the real component under happy-dom through the test-setup
// Svelte loader.
//
// Run: `bun run test` from `apps/desktop/`.

import { afterAll, afterEach, beforeAll, expect, test } from "bun:test";
import { GlobalRegistrator } from "@happy-dom/global-registrator";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import DiagnosticsCard from "./DiagnosticsCard.svelte";
import type {
  Diagnostics,
  DiagnosticsExport,
  FinderIntegration,
  SocketResolution,
  WireDiagnosticLevel,
} from "$lib/ipc/results.js";
import type { IpcResult } from "$lib/ipc/types.js";
import type { Stamped } from "$lib/state/presentation.svelte.js";

beforeAll(async () => {
  await GlobalRegistrator.register();
});

afterAll(async () => {
  await GlobalRegistrator.unregister();
});

afterEach(async () => {
  cleanup();
});

function snapshot(level: WireDiagnosticLevel, explicit = false): Stamped<Diagnostics> {
  const data: Diagnostics = {
    state: "configured",
    level,
    explicit,
    path: "/x/settings.json",
  };
  return { data, observedAtMs: Date.now() };
}

function observed(level: WireDiagnosticLevel): Diagnostics {
  return { state: "configured", level, explicit: true, path: "/x/settings.json" };
}

function props(overrides: Record<string, unknown> = {}) {
  return {
    snapshot: snapshot("default"),
    finderIntegration: "provisioned" as FinderIntegration,
    socketResolution: null,
    driveDir: "/drives/alpha",
    pending: false,
    onRefresh: async () => observed("detailed"),
    onSet: async (_level: WireDiagnosticLevel): Promise<IpcResult<WireDiagnosticLevel>> => ({
      ok: true,
      value: "detailed",
    }),
    onExport: async (): Promise<DiagnosticsExport> => ({
      state: "written",
      path: "/tmp/wyrd-diagnostics-ab.json",
      records: 3,
      generated_at: 1_700_000_000,
    }),
    ...overrides,
  };
}

const LABEL = "Detailed diagnostics for this app";

test("the checkbox shows the persisted level, not an in-memory override", () => {
  const rendered = render(DiagnosticsCard, {
    props: props({ snapshot: snapshot("detailed", true) }),
  });
  // bits-ui renders a button with `role="checkbox"`, not a native
  // input: the checked state rides `aria-checked`.
  expect(
    (rendered.getByLabelText(LABEL) as HTMLElement).getAttribute("aria-checked"),
  ).toBe("true");
});

test("a refused set keeps the old level and never re-reads as applied", async () => {
  let refreshes = 0;
  const rendered = render(DiagnosticsCard, {
    props: props({
      onRefresh: async () => {
        refreshes += 1;
        return observed("detailed");
      },
      onSet: async () => ({
        ok: false,
        error: {
          kind: "refused",
          code: "DiagnosticsMirror",
          message: "no app-group container",
        },
      }),
    }),
  });
  const checkbox = rendered.getByLabelText(LABEL) as HTMLElement;
  expect(checkbox.getAttribute("aria-checked")).toBe("false");
  await fireEvent.click(checkbox);
  await tick();
  expect(refreshes).toBe(0);
  expect(checkbox.getAttribute("aria-checked")).toBe("false");
  expect(rendered.getByText("Owner refused (DiagnosticsMirror): no app-group container")).toBeTruthy();
});

test("an unconfirmed answer rolls back and is never shown as applied", async () => {
  let refreshes = 0;
  const rendered = render(DiagnosticsCard, {
    props: props({
      onRefresh: async () => {
        refreshes += 1;
        return observed("detailed");
      },
      onSet: async () => ({
        ok: false,
        error: {
          kind: "unconfirmed",
          op: "diagnostics_set",
          detail: "torn frame",
        },
      }),
    }),
  });
  const checkbox = rendered.getByLabelText(LABEL) as HTMLElement;
  await fireEvent.click(checkbox);
  await tick();
  expect(refreshes).toBe(0);
  expect(checkbox.getAttribute("aria-checked")).toBe("false");
  expect(rendered.getByText("Unconfirmed diagnostics_set: torn frame")).toBeTruthy();
});

test("a transport throw rolls back without a re-read", async () => {
  let refreshes = 0;
  const rendered = render(DiagnosticsCard, {
    props: props({
      onRefresh: async () => {
        refreshes += 1;
        return observed("detailed");
      },
      onSet: async () => {
        throw new Error("backend unreachable");
      },
    }),
  });
  const checkbox = rendered.getByLabelText(LABEL) as HTMLElement;
  await fireEvent.click(checkbox);
  await tick();
  expect(refreshes).toBe(0);
  expect(checkbox.getAttribute("aria-checked")).toBe("false");
  expect(rendered.getByText("backend unreachable")).toBeTruthy();
});

test("a confirmed set re-reads the persisted level before reporting success", async () => {
  const order: string[] = [];
  const rendered = render(DiagnosticsCard, {
    props: props({
      onSet: async () => {
        order.push("set");
        return { ok: true, value: "detailed" };
      },
      onRefresh: async () => {
        order.push("refresh");
        return observed("detailed");
      },
    }),
  });
  const checkbox = rendered.getByLabelText(LABEL) as HTMLElement;
  await fireEvent.click(checkbox);
  await tick();
  await tick();
  expect(order).toEqual(["set", "refresh"]);
  expect(checkbox.getAttribute("aria-checked")).toBe("true");
  expect(rendered.getByText(/Saved\. This drive's owner uses the new level/)).toBeTruthy();
});

test("a re-read that does not show the level is not success", async () => {
  for (const reRead of [() => Promise.resolve(null), () => Promise.resolve(observed("default"))]) {
    const rendered = render(DiagnosticsCard, {
      props: props({ onRefresh: reRead }),
    });
    const checkbox = rendered.getByLabelText(LABEL) as HTMLElement;
    await fireEvent.click(checkbox);
    await tick();
    await tick();
    expect(checkbox.getAttribute("aria-checked")).toBe("false");
    expect(rendered.queryByText(/Saved\. This drive's owner uses the new level/)).toBeNull();
    cleanup();
  }
});

test("a read-back that disagrees with the request is not success", async () => {
  const rendered = render(DiagnosticsCard, {
    props: props({
      onSet: async () => ({ ok: true, value: "default" }),
    }),
  });
  const checkbox = rendered.getByLabelText(LABEL) as HTMLElement;
  await fireEvent.click(checkbox);
  await tick();
  expect(checkbox.getAttribute("aria-checked")).toBe("false");
  expect(rendered.getByText(/read back "default"/)).toBeTruthy();
});

test("export is explicit and reports the temporary file without sharing it", async () => {
  let calls = 0;
  const rendered = render(DiagnosticsCard, {
    props: props({
      onExport: async () => {
        calls += 1;
        return {
          state: "written",
          path: "/tmp/wyrd-diagnostics-ab.json",
          records: 3,
          generated_at: 1_700_000_000,
        };
      },
    }),
  });
  expect(calls).toBe(0);
  await fireEvent.click(rendered.getByRole("button", { name: "Export bundle" }));
  await tick();
  expect(calls).toBe(1);
  expect(rendered.getByText(/Temporary bundle written with 3 records/)).toBeTruthy();
  expect(rendered.getByText("/tmp/wyrd-diagnostics-ab.json")).toBeTruthy();
});

test("an unprovisioned build states the signing cause and the recovery", async () => {
  const rendered = render(DiagnosticsCard, {
    props: props({ finderIntegration: "unprovisioned" as FinderIntegration }),
  });
  expect(rendered.getByText("Finder integration needs an App Group container")).toBeTruthy();
  expect(rendered.getByText(/An ad-hoc extension cannot resolve the/)).toBeTruthy();
  expect(rendered.getByText(/The packaging README lists the signed-build/)).toBeTruthy();
});

test("a team-signed appex is not labelled ad-hoc", async () => {
  const rendered = render(DiagnosticsCard, {
    props: props({ finderIntegration: "team-signed" as FinderIntegration }),
  });
  expect(rendered.queryByText("Finder integration needs an App Group container")).toBeNull();
  expect(rendered.getByText(/team-signed without a provisioning profile/)).toBeTruthy();
});

test("a provisioned build shows no signing warning", async () => {
  const rendered = render(DiagnosticsCard, {
    props: props({ finderIntegration: "provisioned" as FinderIntegration }),
  });
  expect(rendered.queryByText("Finder integration needs an App Group container")).toBeNull();
});

// One test drives all four states: this file's happy-dom loader
// cannot reliably re-register a fresh DOM between tests whose first
// render carried structured resolution facts. Explicit `cleanup()`
// between mounts inside one test is stable.
test("socket resolution shows deployment facts, health and absence", () => {
  const unresolvable: SocketResolution = {
    state: "unresolvable",
    group: "team.group.md.enesis.wyrd",
    container: "/Users/me/Library/Group Containers/team.group.md.enesis.wyrd",
    socket_path:
      "/Users/me/Library/Group Containers/team.group.md.enesis.wyrd/Sockets/by-drive/aaaa.sock",
    drive_id: "b".repeat(64),
    failure_class: "aliasMissing",
  };
  const failed = render(DiagnosticsCard, {
    props: props({ socketResolution: unresolvable }),
  });
  expect(failed.getByText("File Provider socket resolution")).toBeTruthy();
  expect(failed.getByText(/Socket resolution failed: aliasMissing/)).toBeTruthy();
  expect(failed.getByText("team.group.md.enesis.wyrd")).toBeTruthy();
  expect(
    failed.getByText("/Users/me/Library/Group Containers/team.group.md.enesis.wyrd"),
  ).toBeTruthy();
  expect(failed.getByText(/Sockets\/by-drive\/aaaa\.sock/)).toBeTruthy();
  expect(failed.getByText("b".repeat(64))).toBeTruthy();
  expect(failed.getByText("Expected socket")).toBeTruthy();
  cleanup();

  const resolved: SocketResolution = {
    state: "resolved",
    group: "g",
    container: null,
    socket_path: "/tmp/Sockets/399a8bbca022f440.sock",
    drive_id: "c".repeat(64),
  };
  const healthy = render(DiagnosticsCard, { props: props({ socketResolution: resolved }) });
  expect(healthy.getByText(/The socket resolved and the probe connected/)).toBeTruthy();
  expect(healthy.queryByText(/Socket resolution failed/)).toBeNull();
  expect(healthy.getByText("/tmp/Sockets/399a8bbca022f440.sock")).toBeTruthy();
  expect(healthy.getByText("Socket")).toBeTruthy();
  expect(healthy.queryByText("Container")).toBeNull();
  cleanup();

  const absent = render(DiagnosticsCard, {
    props: props({ socketResolution: { state: "absent" } }),
  });
  expect(absent.getByText(/No structured resolution recorded/)).toBeTruthy();
  expect(absent.queryByText(/Socket resolution failed/)).toBeNull();
  cleanup();

  const unread = render(DiagnosticsCard, { props: props({ socketResolution: null }) });
  expect(unread.getByText(/No resolution observed yet/)).toBeTruthy();
});

test("no drive selected disables the toggle with an explicit hint", async () => {
  const rendered = render(DiagnosticsCard, {
    props: props({ driveDir: null }),
  });
  const checkbox = rendered.getByLabelText(LABEL) as HTMLButtonElement;
  expect(checkbox.disabled).toBe(true);
  expect(
    rendered.getByText("Select a drive whose owner is answering to change this setting."),
  ).toBeTruthy();
});
