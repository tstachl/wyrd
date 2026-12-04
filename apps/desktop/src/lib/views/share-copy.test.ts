// Membership lives on the Devices tab (`DevicesView.svelte`):
// no share forms render on Settings — no invite, no reissue, no
// pairing-material export. The IPC arg builders stay (the Devices
// track reuses them); only the surface moved. The app forwards
// share operations to DevicesView, never from Settings.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const view = await Bun.file(`${import.meta.dir}/SettingsView.svelte`).text();
const args = await Bun.file(`${import.meta.dir}/../ipc/provisioning-args.ts`).text();
const app = await Bun.file(`${import.meta.dir}/../../App.svelte`).text();

test("no share surface renders on Settings", () => {
  for (const line of [
    "Share this drive",
    "Invite a device",
    "Reissue an invitation",
    "This device's pairing material",
    "64 hex characters",
    "ToggleGroup",
    "onInvite(",
    "onReissue(",
    "onPairingExport(",
    "isPairingHex",
  ]) {
    expect(view).not.toContain(line);
  }
});

test("the app forwards share operations to Devices, never from Settings", () => {
  for (const line of [
    "Invite device",
    "Reissue invitation",
    "Write pairing material",
    "provisionInvite",
    "provisionReissue",
    "pairingExport",
  ]) {
    expect(app).toContain(line);
  }
  expect(app).toContain("DevicesView");
});

test("the arg builders stay for the Devices track", () => {
  expect(args).toContain("buildInviteArgs");
  expect(args).toContain("buildReissueArgs");
  expect(args).toContain("buildPairingExportArgs");
  expect(args).toContain("isPairingHex");
});
