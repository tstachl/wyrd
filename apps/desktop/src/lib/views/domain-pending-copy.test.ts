// Presentation pins for a File Provider domain that is registered but
// not yet enabled in Finder. The owner can answer while Finder still
// shows a placeholder, so the shell must show pending and must not
// render the Available/Unlocked claims for that drive.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const app = await Bun.file(`${import.meta.dir}/../../App.svelte`).text();

test("pending domain is derived from the registrar observation", () => {
  expect(app).toContain("selectedDrive?.finder_domain ?? null");
  expect(app).toContain('selectedFinderDomain?.state === "pending"');
  // Unknown is inert: it must not be treated as a pending verdict.
  expect(app).not.toContain('selectedFinderDomain?.state !== "ready"');
});

test("the header replaces Available and Unlocked while pending", () => {
  const start = app.indexOf("{#if finderReadyToPresent}");
  const end = app.indexOf('<Tabs.List>');
  expect(start).toBeGreaterThan(-1);
  expect(end).toBeGreaterThan(start);
  const header = app.slice(start, end);
  expect(header).toContain("Pending — enable in Finder");
  expect(header).toContain("{:else}");
  expect(header).toContain("<AvailabilityBadge state={selectedAvailability} />");
  expect(header).toContain("Unlocked for this session");
});

test("a pending domain is re-observed until Finder enables it", () => {
  expect(app).toContain("setInterval(() => void refreshLifecycle(), 5000)");
  expect(app).toContain("return () => clearInterval(timer)");
  expect(app).toContain('if (!finderPending) return;');
  // The pending badge needs a live availability verdict: a stale
  // pending record must not hide Unavailable or Locked.
  expect(app).toContain(
    'const finderReadyToPresent = $derived(finderPending && selectedAvailability === "available");',
  );
});

test("the status view explains Enable and withholds the answering claim", () => {
  const start = app.indexOf("Finder has not enabled this drive yet");
  const end = app.indexOf("{:else if selectedSession", start);
  expect(start).toBeGreaterThan(-1);
  expect(end).toBeGreaterThan(start);
  const alert = app.slice(start, end);
  expect(alert).toContain("selectedFinderDomain?.detail");
  expect(alert).toContain("Click Enable in Finder");
  // The unlocked banner sits behind the pending branch, not above it.
  expect(app).toContain(
    "{:else if selectedSession !== null && selectedSession.state === \"unlocked\"}",
  );
});
