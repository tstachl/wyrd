// Copy and contract pins for the app-wide diagnostics control
// (`./DiagnosticsCard.svelte`, `./UnavailableView.svelte`). T20 in
// `docs/contracts/trust.md` fixes the wording obligations: opt-in,
// local-only, never transmitted, detailed records may be sensitive,
// process-wide filter semantics and default as the genuine absence
// state. The card must show the persisted level, never an optimistic
// override. The card left the drive Settings page for the
// Unavailable overlay's contextual Troubleshoot disclosure.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const card = await Bun.file(`${import.meta.dir}/DiagnosticsCard.svelte`).text();
const settings = await Bun.file(`${import.meta.dir}/SettingsView.svelte`).text();
const unavailable = await Bun.file(`${import.meta.dir}/UnavailableView.svelte`).text();
const errors = await Bun.file(`${import.meta.dir}/../ipc/types.ts`).text();

test("the card states opt-in, local-only, and no transmission", () => {
  expect(card).toContain("This setting is opt-in and local-only.");
  expect(card).toContain("Wyrd does not send diagnostic records anywhere and");
  expect(card).toContain("does not upload them.");
  expect(card).toContain("Detailed records may be sensitive, so export needs a deliberate");
});

test("the card states process-wide filter scope and keeps default errors", () => {
  expect(card).toContain("they apply to events");
  expect(card).toContain("emitted from the moment the level is applied, including work that started earlier");
  expect(card).toContain("error reporting keeps working when this is off.");
  expect(card).toContain("Default is the genuine absence state — no detailed records are kept.");
  expect(card).toContain("for events emitted from now on");
});

test("the card never claims an optimistic applied state", () => {
  expect(card).toContain("if (!result.ok) {");
  expect(card).toContain("if (result.value !== next) {");
  expect(card).toContain("if (savedLevel(observed) !== next) {");
  expect(card).toContain("const observed = await onRefresh();");
  expect(card).not.toContain('controlChecked = next === "detailed"');
});

test("the level comes from the persisted observation, not a live answer", () => {
  expect(card).toContain('persisted.level');
  expect(card).toContain('persisted.state === "nofile"');
  expect(card).toContain("snapshot: Stamped<Diagnostics> | null");
  // The card renders behind the Unavailable overlay's Troubleshoot
  // disclosure now, never on the drive Settings page.
  expect(unavailable).toContain("Troubleshoot");
  expect(unavailable).toContain("DiagnosticsCard");
  expect(unavailable).toContain("snapshot={diagnosticsSnapshot}");
  expect(unavailable).toContain("onSet={onDiagnosticsSet}");
  expect(settings).not.toContain("DiagnosticsCard");
  expect(settings).not.toContain("diagnosticsSnapshot");
  expect(settings).not.toContain("onDiagnosticsSet");
});

test("export is local, temporary, and distinct from sharing", () => {
  expect(card).toContain("Export a local bundle");
  expect(card).toContain("Collect the current local diagnostic records into one temporary file.");
  expect(card).toContain("Collect the current local diagnostic records into one temporary file. Wyrd does not send it");
  expect(card).toContain("anywhere. Sharing the file is a separate action you take yourself.");
  expect(card).toContain("onExport: () => Promise<DiagnosticsExport>");
});

test("the card names the signing cause instead of Finder's generic banner", () => {
  expect(card).toContain("Finder integration needs an App Group container");
  expect(card).toContain('finderIntegration === "unprovisioned"');
  expect(card).toContain("This build has no appex provisioning profile");
  expect(card).toContain("An ad-hoc extension cannot resolve the");
  expect(card).toContain("group container, so Finder can show a server or network error for a drive whose owner");
  expect(card).toContain("is running; the drive still works in Wyrd. The packaging README lists the signed-build");
  expect(card).toContain("options, with and without a profile. Reinstalling also restarts the drive agents for");
  expect(card).toContain('finderIntegration === "team-signed"');
  expect(card).toContain("The File Provider extension is team-signed without a provisioning profile");
  // The capability and socket observations travel with the card to
  // the Troubleshoot disclosure.
  expect(unavailable).toContain("{finderIntegration}");
  expect(unavailable).toContain("{socketResolution}");
  expect(settings).not.toContain("finderIntegration");
  expect(settings).not.toContain("socketResolution");
});

test("the socket resolution card shows deployment facts and no secrets", () => {
  expect(card).toContain("File Provider socket resolution");
  expect(card).toContain("the effective");
  expect(card).toContain("App Group, its container, the socket path and the domain's registry drive id");
  expect(card).toContain("No identity, passphrase, ciphertext or file content is included.");
  expect(card).toContain('socketResolution.state === "unresolvable"');
  expect(card).toContain("Socket resolution failed: {socketResolution.failure_class}");
  expect(card).toContain("Expected socket");
  expect(card).toContain("The socket resolved and the probe connected.");
  expect(card).toContain("No structured resolution recorded.");
  expect(card).toContain("No resolution observed yet");
  expect(card).toContain("App Group");
  expect(card).toContain("Expected socket");
  expect(settings).not.toContain("socketResolution");
});

test("the four diagnostics refusals stay in the typed code set", () => {
  for (const code of [
    "InvalidDiagnosticLevel",
    "DiagnosticsSettings",
    "DiagnosticsMirror",
    "DiagnosticsFilter",
  ]) {
    expect(errors).toContain(`"${code}"`);
  }
});
