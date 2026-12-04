// Copy and shape pins for the slim settings page
// (`SettingsView.svelte`). General holds read-only rows, Storage &
// sync renders the storage limit up front with the other four bounds
// collapsed under "More limits", and the settings-file JSON sits
// behind an "Edit settings file" toggle with no suggested values.
// The Rust payload
// (`DriveSettings::{Configured,Nofile,Nosection}`) is the source of
// truth; these pins only hold the display end of it.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const view = await Bun.file(`${import.meta.dir}/SettingsView.svelte`).text();

test("the unread states read, fail, and retry — never a dead page", () => {
  // Landing triggers one read; a refusal renders with Try again
  // instead of parking on a Refresh button.
  expect(view).toContain("Reading settings…");
  expect(view).toContain("Couldn't read settings");
  expect(view).toContain("The drive didn't answer");
  expect(view).toContain(">Try again<");
  expect(view).not.toContain("No settings read yet");
});

test("one snippet serves every observation state", () => {
  // No per-state editor toggles and no five-field loop: the storage
  // bound renders up front through one snippet, the other four group
  // under "More limits" — configured, nofile and nosection all fall
  // through the same fields, and the old JSON prompt is gone.
  expect(view).toContain("{#snippet boundField(bound: SettingBound)}");
  expect(view).toContain("{@render boundField(storageBound)}");
  expect(view).toContain("More limits");
  expect(view).toContain("groupedBounds");
  expect(view).not.toContain("{#each SETTING_BOUNDS as bound (bound.key)}");
  expect(view).not.toContain("No settings file yet");
  expect(view).not.toContain("No section for this drive");
  expect(view).not.toContain("Set bounds for this drive");
  expect(view).not.toContain("Edit bounds");
});

test("absent values read as Wyrd's default with a per-field reset", () => {
  expect(view).toContain('placeholder="Using Wyrd\'s default"');
  expect(view).toContain("Using Wyrd's default</Badge>");
  expect(view).toContain("Use Wyrd's default");
  expect(view).not.toContain("Using default</Badge>");
  expect(view).not.toContain("compiled defaults");
});

test("when changes take effect is stated on the section", () => {
  expect(view).toContain("Changes apply the next time the drive starts.");
  expect(view).not.toContain(
    "Changes take effect the next time this drive starts — they don't change a running drive.",
  );
});

test("the file JSON sits behind the Edit settings file toggle with no sample values", () => {
  expect(view).toContain("Edit settings file");
  expect(view).not.toContain("Advanced: edit the settings file directly");
  expect(view).not.toContain("<details");
  expect(view).toContain("{advancedJson}");
  // The toggle shows only keys this drive actually configured,
  // filtered from the live observation — the old literal sample
  // object (and its 64/30/120/45 values) is gone.
  expect(view).not.toContain("emptyExample");
  expect(view).not.toContain("1073741824");
  expect(view).not.toContain("120,");
  expect(view).toContain(".filter(([, value]) => value !== null)");
  expect(view).toContain("Every key is optional — leave one out to use Wyrd's default.");
});

test("General holds read-only rows for name, location, and credential storage", () => {
  expect(view).toContain("General");
  expect(view).toContain("driveName ??");
  expect(view).toContain('label="drive location"');
  expect(view).toContain("Credential storage");
  expect(view).toContain("OS credential store");
  expect(view).not.toContain("Set bounds for this drive");
});

test("the resolved file path stays visible where the observation carries it", () => {
  expect(view).toContain('const settingsPath = $derived(');
  expect(view).toContain('"path" in settings ? settings.path : null');
  expect(view).toContain("{settingsPath}");
  expect(view).toContain('label="settings file path"');
});

test("the unread page reads on open instead of waiting for Refresh", () => {
  // Landing on an unread page with only a Refresh button is a dead
  // end: one read per drive, then the refusal (if any) renders and
  // stays put instead of retrying.
  expect(view).toContain("readAttemptedFor");
  expect(view).toContain("if (snapshot === null && !pending && readAttemptedFor !== driveDir)");
});

test("the header intro is two sentences and the credential row says it once", () => {
  expect(view).toContain(
    "This drive's details, limits, files, and removal. Unchanged fields use Wyrd's default, which the app cannot see.",
  );
  expect(view).not.toContain("The app cannot see that default value");
  // The row names the unobserved state; the null-branch hint only says what to do.
  expect(view).toContain('"Not observed yet"');
  expect(view).toContain(`{#if credentialReference === null}
    <p>
      Choose one inside the removal dialog below if you remove this drive.
    </p>`);
});
