// The removal and export reports never outlive their drive
// (`SettingsView.svelte`): share and member forms left this page for
// the Devices tab, so the drive-switch reset covers the two pairs
// that remain. A refusal stays visible until the next attempt,
// navigation, or drive switch — but a new attempt starts clean and a
// drive switch discards the two pairs the previous drive left behind.
// Save/restart/toggle reports and form drafts are intentionally out
// of scope.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const source = await Bun.file(`${import.meta.dir}/SettingsView.svelte`).text();

test("remove() starts clean", () => {
  const body = source.slice(
    source.indexOf("async function remove(keepLocalData: boolean)"),
    source.indexOf("function shareCredentialInput"),
  );
  expect(body).toContain("removalWorking = true;");
  expect(body).toContain("removalError = null;");
  expect(body).toContain("removalReport = null;");
});

test("a driveDir change discards the removal and export report/error pairs", () => {
  const anchor = source.indexOf("let lastDriveDir: string | null = $state(null);");
  expect(anchor).toBeGreaterThan(-1);
  const body = source.slice(anchor, source.indexOf("const busy = $derived"));
  for (const line of [
    "removalReport = null;",
    "removalError = null;",
    "exportReport = null;",
    "exportError = null;",
  ]) {
    expect(body).toContain(line);
  }
  expect(body).not.toContain("shareReport");
  expect(body).not.toContain("memberReport");
});

test("header Refresh never clears a report", () => {
  const start = source.indexOf("{#snippet actions()}");
  expect(start).toBeGreaterThan(-1);
  const actions = source.slice(start, source.indexOf("{/snippet}", start));
  expect(actions).toContain("onRefresh");
  expect(actions).not.toContain("Report = null");
  expect(actions).not.toContain("Error = null");
});
