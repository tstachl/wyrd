// Copy and structure pins for the Settings Members card
// (`SettingsView.svelte`): the roster reads list/log/status
// verbatim and is never parsed; remove, rotate, and handover
// confirm through dialogs before anything runs; the last-owner
// acknowledgement gates the remove. No form carries secrets —
// device identities are public lines — and no report decides
// membership without the paired observation.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const view = await Bun.file(`${import.meta.dir}/SettingsView.svelte`).text();
const args = await Bun.file(`${import.meta.dir}/../ipc/provisioning-args.ts`).text();

test("the members card names its four operations", () => {
  expect(view).toContain("Members");
  expect(view).toContain("Membership roster");
  expect(view).toContain("Remove a device");
  expect(view).toContain("Turn over the epoch secret");
  expect(view).toContain("Hand ownership to a member");
});

test("the roster reads verbatim and is never parsed", () => {
  expect(view).toContain("Read the roster, the transition log, or the tip and freeze status");
  expect(view).toContain("offline projections of the drive's store");
  expect(view).toContain("{describeProvisionResult(memberReport)}");
  expect(view).toContain("{membershipSummary(memberReport)}");
  expect(view).toContain("never parsed");
});

test("the view selector is a toggle group, not buttons with manual state", () => {
  expect(view).toContain("ToggleGroup.Root");
  expect(view).toContain('value="list"');
  expect(view).toContain('value="log"');
  expect(view).toContain('value="status"');
  expect(view).toContain("onMemberViewChange");
});

test("remove confirms the terminal consequence with an acknowledgement", () => {
  expect(view).toContain("Remove this device from the drive?");
  expect(view).toContain("owner set becomes empty");
  expect(view).toContain("I understand this ends the device's membership and cannot be undone here");
  expect(view).toContain("checked={removeAck}");
  expect(view).toContain("disabled={busy || !removeValid || !removeAck}");
  expect(args).toContain("acknowledged: input.acknowledged");
});

test("rotate confirms without an acknowledgement", () => {
  expect(view).toContain("Turn over the epoch secret?");
  expect(view).toContain("Members keep their membership; only the epoch secret turns over");
  expect(view).not.toContain("rotateAck");
});

test("handover states the outgoing-owner consequence with an acknowledgement", () => {
  expect(view).toContain("Hand ownership to this device?");
  expect(view).toContain("this device signs the handover");
  expect(view).toContain("I understand ownership moves to the named device");
  expect(view).toContain("checked={setOwnerAck}");
  expect(view).toContain("disabled={busy || !setOwnerValid || !setOwnerAck}");
});

test("dialogs carry titles and close before the report lands", () => {
  expect(view).toContain("confirmRemoveMember = false;");
  expect(view).toContain("confirmRotate = false;");
  expect(view).toContain("confirmSetOwner = false;");
  expect(view).toContain("void removeMember();");
  expect(view).toContain("void rotateEpoch();");
  expect(view).toContain("void handOver();");
});
