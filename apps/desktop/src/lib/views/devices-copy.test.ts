// Copy pins for the Devices tab (`DevicesView.svelte`, `App.svelte`).
// The roster renders wire types only — no presence column, no
// "Pending" wording, no parsed CLI text. Destructive confirms show
// the device ID prominently with the label as secondary text.
// The app forwards roster/record/dismiss plus the member/share
// operations to DevicesView; Settings stays clean.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const view = await Bun.file(`${import.meta.dir}/DevicesView.svelte`).text();
const app = await Bun.file(`${import.meta.dir}/../../App.svelte`).text();
const presentation = await Bun.file(
  `${import.meta.dir}/../state/presentation.svelte.ts`,
).text();
const notifications = await Bun.file(
  `${import.meta.dir}/../state/notifications.svelte.ts`,
).text();
const operations = await Bun.file(`${import.meta.dir}/../ipc/operations.ts`).text();

test("the roster table has no presence column and no pending wording", () => {
  expect(view).not.toMatch(/presence/i);
  expect(view).not.toContain("Pending");
  expect(view).not.toContain("Waiting to join");
  expect(view).toContain("Invited");
  expect(view).toContain("Members (");
  // Long labels truncate with the full text on hover, never
  // stretch the table.
  expect(view).toContain("max-w-56 truncate font-medium");
  expect(view).toContain("title={entry.label ?? entry.device_id}");
  // Fixed Role and Invitation widths stop the columns reflowing
  // between states; the actions column sizes to its content.
  expect(view).toContain('<th scope="col" class="w-24 px-4 py-2 font-medium">Role</th>');
  expect(view).toContain('<th scope="col" class="w-56 px-4 py-2 font-medium">Invitation</th>');
});

test("invited rows carry a menu with reissue plus forget", () => {
  expect(view).toContain("Reissue invitation…");
  expect(view).toContain("Forget invitation…");
  expect(view).toContain("devices-reissue-out");
  // Forgetting reports its outcome per row, never silently.
  expect(view).toContain("Forgot the invitation entry");
  expect(view).toContain("forgetConfirmed");
});

test("row actions ride one menu per row, never three button styles", () => {
  expect(view).toContain("RowMenu");
  expect(view).toContain("Row actions for");
  expect(view).toContain("Remove…");
  expect(view).toContain("Make owner…");
  expect(view).not.toContain(">Remove…</Button>");
  // The self row has no menu — nothing destructive runs from it —
  // just the pointer to where leaving lives.
  expect(view).toContain("Leaving lives under Settings");
  expect(view).not.toContain("This device actions");
});

test("destructive confirms show the device ID prominently with the label secondary", () => {
  expect(view).toContain("Remove this device?");
  expect(view).toContain("Make this device the owner?");
  expect(view).toContain("Forget this invitation?");
  expect(view).toContain("Reissue this invitation?");
  expect(view).toContain("break-all font-mono");
  expect(view).toContain("display-only");
});

test("epoch and pairing live in the More menu, never as standing cards", () => {
  expect(view).toContain("More device actions");
  expect(view).toContain("Rotate epoch secret");
  expect(view).toContain("Write pairing material");
  expect(view).toContain("devices-pairing-out");
  expect(view).not.toContain("Epoch secret</p>");
  expect(view).not.toContain("This device's pairing material");
  // The credential row belongs to Settings → General only.
  expect(view).not.toContain('label="Credential backend"');
});

test("the pairing dialog shows before it writes, with copy and a code", () => {
  // Display-first: staging shows the public text without
  // requiring a file; the file stays the offline fallback.
  expect(view).toContain("Show pairing material");
  expect(view).toContain('label="pairing material"');
  expect(view).toContain("QR code for this device's pairing material");
  expect(view).toContain("Scan the code with the newcomer's camera, or copy the text");
  expect(view).toContain("onPairingMaterial");
  // The sealed invitation has no code: binary kilobytes do not
  // fit a scannable QR, so it travels by file transfer only.
  expect(view).toContain("too large for QR codes");
});

test("the add-device stepper names its three steps and gates on pairing hex", () => {
  expect(view).toContain("Add a device");
  expect(view).toContain("Paste pairing material");
  expect(view).toContain("parsePairingMaterial");
  expect(view).toContain("Admit and record invitation");
  expect(view).toContain("isPairingHex");
  expect(view).toContain("onRecord");
  expect(view).toContain("admitBlocker");
  // Member-only: no role choice rides the form.
  expect(view).not.toContain("Admit as a reader");
  expect(view).not.toContain("devices-invite-reader");
});

test("an unknown roster hides the form behind a gate with refresh", () => {
  // Unknown membership hides the admit form behind one gate
  // sentence plus Refresh — never a doubled message.
  expect(view).toContain("the form unlocks after the next successful read");
  expect(view).not.toContain("Admission unlocks once membership is observed.");
});

test("the view consumes wire roster types, never parsed CLI text", () => {
  expect(view).toContain("WireRoster");
  expect(view).not.toContain("member list");
  expect(view).not.toContain("member log");
});

test("the app tabs to Devices and forwards roster plus ledger ops", () => {
  expect(app).toContain('value="devices"');
  expect(app).toContain("DevicesView");
  expect(app).toContain("refreshRoster");
  for (const line of ["roster(", "recordInvitation", "dismissInvitation"]) {
    expect(app).toContain(line);
  }
  expect(operations).toContain("record_invitation");
  expect(operations).toContain("dismiss_invitation");
});

test("the shell state stores per-drive rosters beside status", () => {
  expect(presentation).toContain('"devices"');
  expect(presentation).toContain("rosterSnapshotFor");
  expect(presentation).toContain("storeRoster");
  expect(notifications).toContain('"devices"');
});
