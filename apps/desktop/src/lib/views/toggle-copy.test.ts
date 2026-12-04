// Wording pins for the per-drive auto-start toggle
// (`./SettingsView.svelte`). The toggle records a login-start
// preference and never implies the owner answered. Terminology is
// frozen: "Start drive service at login" for a managed drive
// (desktop-lifecycle.md, R-D1). The recovery card
// (`./UnavailableView.svelte`) carries no toggle — starting a
// stopped drive is a deliberate act there, and the preference lives
// in exactly one place.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const unavailable = await Bun.file(`${import.meta.dir}/UnavailableView.svelte`).text();
const settings = await Bun.file(`${import.meta.dir}/SettingsView.svelte`).text();

test("only Settings carries the toggle, under the frozen label", () => {
  expect(settings).toContain("Start drive service at login");
  expect(unavailable).not.toContain("Start drive service at login");
  expect(unavailable).not.toContain("onToggleEnablement");
});

test("the Settings card describes the outcome, not the mechanism", () => {
  // The issue asked to rewrite the description carrying bare
  // owner/manager and the login-start record detail. The label above
  // stays frozen; only the prose beneath it changes.
  expect(settings).toContain(
    "Start this drive automatically when you log in. Turning this off doesn't delete anything.",
  );
  expect(settings).not.toContain("The per-drive owner service the manager starts at login");
  expect(settings).not.toContain("login-start record for this drive reads");
});

test("the toggle never claims to start anything", () => {
  expect(settings).not.toContain("will start the service");
  expect(settings).not.toContain("starts now");
});

test("the settings toggle renders only for managed drives", () => {
  expect(settings).toContain("session === null && onToggleEnablement !== undefined");
});
