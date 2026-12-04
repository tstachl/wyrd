// Membership lives on the Devices tab (`DevicesView.svelte`):
// no member forms render on Settings — no roster readout, no
// remove/rotate/handover. The acknowledgement-gated arg builders
// stay (the Devices track reuses them); only the surface moved.
// The app forwards member operations to DevicesView, never from
// Settings.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const view = await Bun.file(`${import.meta.dir}/SettingsView.svelte`).text();
const args = await Bun.file(`${import.meta.dir}/../ipc/provisioning-args.ts`).text();
const app = await Bun.file(`${import.meta.dir}/../../App.svelte`).text();

test("no member surface renders on Settings", () => {
  for (const line of [
    "Membership roster",
    "Remove a device",
    "Turn over the epoch secret",
    "Hand ownership",
    "onRemove(",
    "onRotate(",
    "onSetOwner(",
    "onMemberRead(",
    "MemberReadView",
    "removeAck",
    "setOwnerAck",
  ]) {
    expect(view).not.toContain(line);
  }
});

test("the app forwards member operations to Devices, never from Settings", () => {
  for (const line of [
    "Remove device",
    "Rotate epoch secret",
    "Hand over ownership",
    "provisionRemove",
    "provisionRotate",
    "provisionSetOwner",
  ]) {
    expect(app).toContain(line);
  }
  expect(app).toContain("DevicesView");
  // The offline CLI projection read stays gone: the Devices tab
  // consumes wire roster types, never parsed CLI text.
  expect(app).not.toContain("provisionMemberRead");
});

test("the acknowledgement-gated builders stay for the Devices track", () => {
  expect(args).toContain("acknowledged: input.acknowledged");
  expect(args).toContain("buildRemoveArgs");
  expect(args).toContain("buildRotateArgs");
  expect(args).toContain("buildSetOwnerArgs");
  expect(args).toContain("buildMemberReadArgs");
});
