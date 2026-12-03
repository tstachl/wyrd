// Copy and structure pins for the notification center
// (`NotificationsSheet.svelte`, wired in `App.svelte`): the sheet
// carries terminal verdicts and live states; inline cards stay the
// record. Unread is a dot plus weight plus the word "Unread" —
// never color alone. Read and clear state resets on reload; nothing
// is saved or deleted. The list scrolls inside a bounded sheet, so
// the footer is always reachable (the remove-dialog overflow
// lesson, applied here preemptively).
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const sheet = await Bun.file(`${import.meta.dir}/NotificationsSheet.svelte`).text();
const app = await Bun.file(`${import.meta.dir}/../../App.svelte`).text();
const args = await Bun.file(`${import.meta.dir}/../ipc/provisioning-args.ts`).text();

test("the center names itself and states the record rule", () => {
  expect(sheet).toContain("<Sheet.Title>Notifications</Sheet.Title>");
  expect(sheet).toContain("Inline cards stay the");
  expect(sheet).toContain("record");
  expect(sheet).toContain("nothing here is saved or deleted");
});

test("tabs filter all, results, and attention with counts", () => {
  expect(sheet).toContain('value="all"');
  expect(sheet).toContain('value="results"');
  expect(sheet).toContain('value="attention"');
  expect(sheet).toContain("All ({entries.length + attentionCount})");
  expect(sheet).toContain("Results ({results.length})");
  expect(sheet).toContain("Attention ({attentionCount})");
  expect(sheet).toContain("<Tabs.Trigger");
  expect(sheet).toContain("<Tabs.List");
});

test("unread is never color alone", () => {
  expect(sheet).toContain('<span class="sr-only">Unread</span>');
  expect(sheet).toContain('aria-hidden="true"');
  expect(sheet).toContain("font-semibold");
  expect(sheet).not.toContain("text-bad");
  expect(sheet).not.toContain("text-ok");
});

test("empty states name each tab's nothing", () => {
  expect(sheet).toContain("You are all caught up");
  expect(sheet).toContain("No verdicts yet");
  expect(sheet).toContain("No live states");
});

test("clear all receipts and undoes in place", () => {
  expect(sheet).toContain("Clear all");
  expect(sheet).toContain("Cleared {clearedCount}.");
  expect(sheet).toContain("Undo");
  expect(sheet).toContain("Nothing to clear.");
  expect(sheet).toContain("Marked all read.");
});

test("the sheet is bounded and the list scrolls", () => {
  expect(sheet).toContain("overflow-y-auto");
  expect(sheet).toContain("min-h-0");
  expect(sheet).toContain('side="right"');
  expect(sheet).toContain('id="notification-center"');
});

test("the bell names its count and controls the panel", () => {
  expect(app).toContain("Notifications, ${notifications.unreadCount} unread");
  expect(app).toContain('aria-expanded={notificationsOpen}');
  expect(app).toContain('aria-controls="notification-center"');
  expect(app).toContain("bellButton?.focus()");
});

test("toasts carry the same strings as the center entries", () => {
  expect(app).toContain('from "svelte-sonner"');
  expect(app).toContain("<Toaster");
  expect(app).toContain("toast[channel](title, { description: shortDetail })");
  expect(app).toContain("announceProvision");
  expect(sheet).toContain("{entry.detail}");
  expect(args).not.toContain("toast");
});

test("entries navigate to the owning surface", () => {
  expect(sheet).toContain("View in Status");
  expect(sheet).toContain("onNavigate(entry.view, entry.driveDir)");
  expect(sheet).toContain("const wasRead = entry.read");
  expect(sheet).toContain("ages render at open");
  expect(app).toContain("navigateNotification");
});
