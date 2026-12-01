// Copy and structure pins for the Settings Share card
// (`SettingsView.svelte`): invite admits and seals, reissue reseals
// an existing admission, pairing export writes public material. No
// form carries secrets — device and key are the pairing material's
// public lines — and no destination is ever silently overwritten.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const view = await Bun.file(`${import.meta.dir}/SettingsView.svelte`).text();
const args = await Bun.file(`${import.meta.dir}/../ipc/provisioning-args.ts`).text();

test("the share card names its three operations", () => {
  expect(view).toContain("Share this drive");
  expect(view).toContain("Invite a device");
  expect(view).toContain("Reissue an invitation");
  expect(view).toContain("This device's pairing material");
});

test("pairing material is public, never secret", () => {
  expect(view).toContain("two public lines, never secrets");
  expect(view).toContain("no secrets");
  expect(view).toContain("Safe to repeat: writing\n        again returns the same key.");
});

test("no destination is silently overwritten", () => {
  expect(view).toContain("A new file — an existing path refuses rather than overwriting.");
  const matches = view.match(/A new file — an existing path refuses rather than overwriting\./g);
  expect(matches?.length).toBe(3);
});

test("the reader toggle admits less, not more", () => {
  expect(view).toContain("Admit as a reader instead of a full member");
  expect(view).toContain("checked={inviteReader}");
});

test("sharing reports render the observation, never the exit code", () => {
  expect(view).toContain("{describeProvisionResult(shareReport)}");
  expect(view).toContain("{membershipSummary(shareReport)}");
  expect(view).toContain("onInvite(");
  expect(view).toContain("onReissue(");
  expect(view).toContain("onPairingExport(");
});

test("invite fields validate as pairing hex before any spawn", () => {
  expect(view).toContain("isPairingHex(inviteDevice");
  expect(view).toContain("isPairingHex(inviteKey");
  expect(args).toContain("isPairingHex");
  expect(view).toContain('placeholder="64 hex characters"');
});
