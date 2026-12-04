// Behavioral pins for the export row (`SettingsView.svelte`):
// a refused export renders its outcome inline, and a running
// export shows its working label with the button disabled.
//
// One component per file: no other behavior file mounts
// SettingsView in the same process (see `devices-behavior.test.ts`
// for the discipline).
//
// Run: `bun run test` from `apps/desktop/`.

import { afterAll, afterEach, beforeAll, expect, test } from "bun:test";
import { GlobalRegistrator } from "@happy-dom/global-registrator";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import SettingsView from "./SettingsView.svelte";
import type { DriveExportArgs } from "$lib/ipc/operations.js";
import type { ProvisionReport, SettingsWriteReport } from "$lib/ipc/results.js";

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
  const never = () => Promise.resolve(null);
  return {
    driveDir: "/drives/alpha",
    driveName: "alpha",
    snapshot: null,
    credentialReference: { backend: "os-store", account: "wyrd-drive-alpha" } as const,
    pending: false,
    transportNotice: null,
    identityFile: null,
    passphraseFile: null,
    onRefresh: () => {},
    onLeave: () => never(),
    onDelete: () => never(),
    onDriveExport: (_args: DriveExportArgs) => never(),
    onApply: (): Promise<SettingsWriteReport> =>
      Promise.resolve({
        result: { result: "applied", detail: "saved" },
        observed: { state: "nofile", path: "/x/settings.json" },
      }),
    session: { state: "unlocked", detail: "open" } as const,
    onRestartService: () => Promise.resolve(null),
    onRefreshDrives: () => {},
    ...overrides,
  };
}

async function fill(id: string, value: string): Promise<void> {
  const field = document.getElementById(id);
  expect(field).not.toBeNull();
  await fireEvent.input(field!, { target: { value } });
  await tick();
}

test("a refused export renders its outcome, never a partial tree", async () => {
  const { getByRole } = render(SettingsView, {
    props: props({
      onDriveExport: () => Promise.reject(new Error("destination is populated")),
    }),
  });
  await tick();
  await fireEvent.click(getByRole("button", { name: "Export…" }));
  await tick();
  await fill("export-out", "/tmp/taken");
  await fireEvent.click(getByRole("button", { name: "Export drive" }));
  await tick();
  await tick();
  expect(document.body.textContent).toContain("destination is populated");
});

test("a running export shows its working label with the button disabled", async () => {
  let resolveExport: () => void = () => {};
  const gate = new Promise<ProvisionReport | null>((resolve) => {
    resolveExport = () => resolve(null);
  });
  const { getByRole } = render(SettingsView, {
    props: props({ onDriveExport: () => gate }),
  });
  await tick();
  await fireEvent.click(getByRole("button", { name: "Export…" }));
  await tick();
  await fill("export-out", "/tmp/plain-tree");
  await fireEvent.click(getByRole("button", { name: "Export drive" }));
  await tick();
  await tick();
  expect(document.body.textContent).toContain("Exporting…");
  const running = getByRole("button", { name: "Loading Exporting…" }) as HTMLButtonElement;
  expect(running.disabled).toBe(true);
  resolveExport();
  await tick();
});
