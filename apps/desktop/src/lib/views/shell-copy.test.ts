// Wording pins for the frozen shell wording
// (`docs/design/product-terminology.md`, R-D1, R-D3, R-D4, R-D5,
// R-D8). Ordinary copy uses observable-state wording, the approved
// settings explanations, the device-removal explanation and the
// frozen navigation names — so the approved sentences pin here
// against the views that render them, and the retired strings pin
// absent.
//
// Source is comment-stripped and whitespace-normalized before
// pinning: comments are dev-facing, and sentences wrap across
// source lines. Pins cover rendered copy only.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

/** Rendered copy only: no comments, one space between words. */
function rendered(source: string): string {
  return source
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/\s+/g, " ");
}

const dir = `${import.meta.dir}`;
const app = rendered(await Bun.file(`${dir}/../../App.svelte`).text());
const lifecycle = rendered(
  await Bun.file(`${dir}/LifecycleView.svelte`).text(),
);
const provisioning = rendered(
  await Bun.file(`${dir}/ProvisioningView.svelte`).text(),
);
const credentialToggle = rendered(
  await Bun.file(`${dir}/credential-storage-toggle.svelte`).text(),
);
const onboarding = rendered(
  await Bun.file(`${dir}/DeviceIdentityStep.svelte`).text(),
);
const adopt = rendered(
  await Bun.file(`${dir}/AdoptDriveView.svelte`).text(),
);
const settings = rendered(
  await Bun.file(`${dir}/SettingsView.svelte`).text(),
);
const formatSrc = await Bun.file(`${dir}/format.ts`).text();
const unlock = rendered(await Bun.file(`${dir}/UnlockView.svelte`).text());
const unavailable = rendered(
  await Bun.file(`${dir}/UnavailableView.svelte`).text(),
);

test("background process uses observable-state wording", () => {
  for (const line of [
    "this drive isn't running",
    "The drive keeps its startup values until it restarts.",
    "Service restarted and the drive is answering",
    "The drive is not answering after the restart",
  ]) {
    expect(settings + app + unlock + unavailable).toContain(line);
  }
  for (const retired of [
    "running owner",
    "the owner is answering",
    "owner stops and starts",
    "owner will read them",
    "no owner serves",
  ]) {
    expect(settings + app + unlock).not.toContain(retired);
  }
});

test("settings header, tooltip and null bound use the approved explanations", () => {
  expect(settings).toContain("This drive's details, limits, files, and removal.");
  expect(settings).toContain(
    "Unchanged fields use Wyrd's default, which the app cannot see.",
  );
  expect(settings).not.toContain("The app cannot see that default value, so it does not show a number");
  expect(settings).toContain("About these limits");
  // The null-bound badge names the default; the helper in
  // `format.ts` renders it for values.
  expect(settings).toContain("Using Wyrd's default");
  expect(formatSrc).toContain("Using Wyrd's default");
  expect(settings).not.toContain("These settings let you change the limits for this drive");
  expect(settings).not.toContain("configured bounds, as configured");
  expect(settings).not.toContain("About editing bounds");
  expect(settings).not.toContain("unknown to the shell");
});

test("one removal action offers keep-local-data and remove-local-data-too", () => {
  expect(settings).toContain("Remove this drive");
  expect(settings).toContain("Keep local data");
  expect(settings).toContain("Remove local data too");
  expect(settings).not.toContain("Leave this drive");
  expect(settings).not.toContain("Remove local drive data");
  expect(settings).not.toContain("Leave report");
});

test("removal states the membership, locality and terminal consequences once", () => {
  for (const line of [
    "Both choices end this device's membership going forward",
    "Neither erases copies this device already obtained",
    "neither changes any other member's copy",
    "Takes the directory, registry entry, service definition, credential item",
    "group socket and label",
    "The drive's service is stopped for this action and restarted if the removal is refused",
    "The removed files' blocks stay recoverable from this device until overwritten",
    "the owner set becomes empty",
    "hand over ownership before removing if the drive should remain manageable",
    "A non-owner or a frozen drive is refused before anything is removed",
  ]) {
    expect(settings).toContain(line);
  }
  expect(settings).not.toContain("freezes permanently");
  expect(settings).not.toContain("sole owner");
  expect(settings).not.toContain("Stop the drive's service first if it holds the store");
  expect(settings).not.toContain("Clean up");
});

test("lock names the session consequence", () => {
  expect(app).toContain("unlocking needs the passphrase to open it again");
  expect(app).toContain("Quitting the app leaves the drive running");
});

test("navigation uses the frozen names", () => {
  expect(app).toContain("Back to drives");
  expect(app).not.toContain("All drives");
  expect(lifecycle).toContain(
    "Drives available on this device sync independently.",
  );
  expect(lifecycle).not.toContain("Registered on this device.");
  expect(provisioning).toContain('title="Add drive"');
  expect(provisioning).toContain("Back to drives");
  expect(provisioning).not.toContain("Add a drive");
  expect(provisioning).not.toContain("Sealed invitation");
});

test("in-window Add drive routes to the provision view", () => {
  // The header "Add drive" button fires `onAdd` (pinned behaviorally
  // in `lifecycle-add.test.ts`); the App wires that leg to the
  // provision view on the create tab. Both halves pin here so the
  // route survives without the removed backend event.
  expect(app).toContain('onAdd={() => openProvisioning("create")}');
  expect(app).toContain('function openProvisioning(mode: DrivePath)');
  expect(app).toContain('presentation.selectView("provision")');
});

test("invitation carries the protection explanation", () => {
  expect(provisioning).toContain("Invitation file");
  expect(provisioning).toContain("Only the intended device can open it.");
});

test("the removal backend is observed before it is chosen", () => {
  // A known store account or configured file pair pins the mode, so
  // the selector renders only while the observation is missing or
  // explicitly unknown. The unknown reason stays visible; no secret
  // contents are rendered or guessed.
  for (const line of [
    "This drive's credential backend could not be observed",
    "This drive's credential backend has not been observed yet",
    "This drive uses the credential files its configuration names",
    "Wyrd keeps one credential entry for this drive, named from its drive name. No secret is shown here.",
  ]) {
    expect(settings).toContain(line);
  }
  expect(settings).toContain('{#if !backendKnown}');
  expect(settings).toContain('useStore={overrideMode === "store"}');
  expect(settings).not.toContain('useStore={credentialMode === "store"}');
  expect(settings).not.toContain("always defaulted to the OS credential store");
});

test("reinstall and restart name the backend choice", () => {
  // The reinstall recovery and the restart-to-apply dialog carry the
  // same store/file choice as the add and leave flows, so a
  // file-backed operator drive keeps its UI recovery.
  for (const line of ["OS credential store", "Credential files (operator)"]) {
    expect(settings + credentialToggle).toContain(line);
    expect(unavailable + credentialToggle).toContain(line);
  }
  expect(unavailable).toContain("Reinstalls the drive service against this drive's store item");
});

test("successful adds leave the form, failures keep it", () => {
  // The App routes create/join through `provisionAndAdvance`, which
  // advances off the form only on a clean exit whose post-run
  // observation names the new drive (`driveAdvanceVerified`, the
  // per-path wrapper over `shouldAdvanceAfterProvision` pinned in
  // `format.test.ts`); the form renders no report and
  // re-reads nothing on a null return (pinned behaviorally in
  // `provisioning-submit.test.ts`).
  expect(app).toContain("provisionAndAdvance(args.driveDir");
  expect(app).toContain("driveAdvanceVerified(path, report, driveDir)");
  expect(app).not.toContain("onCreate={(args: ProvisionCreateArgs) => runProvision(");
  expect(provisioning).toContain("if (report !== null) onDone();");
});

test("confirmed removals leave the settings and carry the result to the overview", () => {
  // Both removal choices route through `removalAndAdvance`, the
  // inverse of `provisionAndAdvance`: a confirmed delete (registry no
  // longer names the drive) or leave (tip answered, still local)
  // navigates away and refreshes the list, while a refusal keeps the
  // report inline beside a prominent Back to drives action. The
  // overview banner keeps the report visible on the advance path too,
  // so a no-op leave is never silently shown as complete.
  for (const line of [
    "removalAndAdvance(args.driveDir, true",
    "removalAndAdvance(args.driveDir, false",
    "shouldAdvanceAfterRemoval(report, driveDir, keepLocalData)",
    "removalNotice = report",
    "Removal result",
  ]) {
    expect(app).toContain(line);
  }
  expect(app).not.toContain("onLeave={(args: ProvisionLeaveArgs) => runProvision(");
  expect(app).not.toContain("onDelete={(args: ProvisionDeleteArgs) => runProvision(");
  expect(settings).toContain("Back to drives");
  expect(settings).not.toContain("Refresh drives");
});

test("new drives start with the suggested relays", () => {
  // The relay field pre-fills from `SUGGESTED_RELAYS` (the set pins
  // in `format.test.ts`); the copy promises the suggestion is
  // editable and that the drive saves exactly what is listed, with a
  // restore affordance where the list drifts. The old starts-empty
  // wording retires with the empty default.
  for (const line of [
    "The field starts with Wyrd's suggested relays",
    "The drive saves exactly what is listed",
    "Suggested relays are pre-filled",
    "Restore suggested relays",
  ]) {
    expect(provisioning).toContain(line);
  }
  expect(provisioning).not.toContain("No product default relay set ships in the repo");
  expect(provisioning).not.toContain("the field starts empty");
});

test("new drives default to the OS credential store", () => {

  for (const line of [
    "OS credential store (recommended)",
    "Credential files (operator)",
    "no passphrase file is created",
  ]) {
    expect(provisioning + credentialToggle).toContain(line);
  }
  // The store item derives from the drive name; the label is a
  // reference, never a secret (the derivation itself pins in
  // `format.test.ts`).
  expect(provisioning).toContain("Credential entry");
});

test("onboarding follows the approved key explanation", () => {
  expect(onboarding).toContain(
    "A device is recognized by its public identity key.",
  );
  expect(onboarding).toContain("Identity key");
  expect(onboarding).not.toContain("establishes who this device is");
});

test("adoption names the discovered drive without drive actions", () => {
  expect(adopt).toContain("Adopt a drive on this device");
  expect(adopt).toContain("instead of creating a second one");
  // The banner names provenance at runtime through the helper
  // (pinned in `onboarding-gate.test.ts`); the view only wires it.
  expect(adopt).toContain("{describeAdoptedDrive(externalDrive)}");
  expect(adopt).not.toContain("Create a drive");
  expect(adopt).not.toContain("Join with an invitation");
});
