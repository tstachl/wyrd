// Copy and structure pins for the Settings Export row
// (`SettingsView.svelte`): export is one row with an Export… button;
// the hybrid picker-plus-entry form lives behind it. Drive export
// materializes the namespace to a plain tree through the installed
// CLI. The destination must not exist or must be empty — a populated
// tree refuses before any process spawns, so no run ever merges into
// another tree. The native directory picker claims an existing empty
// folder where the dialog capability answers; manual entry stays the
// fallback for a fresh path. References only, never secrets; the row
// states the pause consequence up front.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const view = await Bun.file(`${import.meta.dir}/SettingsView.svelte`).text();
const args = await Bun.file(`${import.meta.dir}/../ipc/provisioning-args.ts`).text();
const ops = await Bun.file(`${import.meta.dir}/../ipc/operations.ts`).text();
const app = await Bun.file(`${import.meta.dir}/../../App.svelte`).text();

test("the export row names the copy and keeps the hybrid form behind the button", () => {
  expect(view).toContain("Export a copy");
  expect(view).toContain(
    "Write a plain copy of this drive's files to a folder. Briefly pauses sync.",
  );
  expect(view).toContain("Export…");
  expect(view).toContain("showExportForm");
  expect(view).toContain("needs no wyrd software to read afterward");
  expect(view).toContain("Remote-only content fails the export closed instead of fetching");
  expect(view).not.toContain("Export this drive");
});

test("a populated destination refuses rather than merging", () => {
  expect(view).toContain("A new folder, or an existing empty one");
  expect(view).toContain("a populated destination refuses rather");
  expect(view).toContain("than merging");
  expect(args).toContain("must not exist or must be");
  expect(args).toContain("a populated tree refuses before any process spawns");
});

test("the destination is picked natively with manual entry as fallback", () => {
  expect(view).toContain("Browse…");
  expect(view).toContain("pickExistingDirectory");
  expect(view).toContain('placeholder="/path/to/plain-tree"');
});

test("export reports render the observation, never the exit code", () => {
  expect(view).toContain("{describeProvisionResult(exportReport)}");
  expect(view).toContain("{observedRegistrySummary(exportReport)}");
  expect(view).toContain("{membershipSummary(exportReport)}");
  expect(view).toContain("onDriveExport(");
  expect(ops).toContain("drive_export");
  expect(app).toContain("Export drive");
});
