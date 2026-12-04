// Structure and copy pins for the Remove this drive modal
// (`SettingsView.svelte`). One shared sentence carries the common
// consequences; two one-line radio options select what happens to
// local data, and the delete option adds inline type-the-name
// confirmation. The owner warning follows the observed fact: only
// `Sole` warns, `NotSole` gets a short report, and unknown keeps the
// conditional.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const source = await Bun.file(`${import.meta.dir}/SettingsView.svelte`).text();
/** Rendered copy only: dev comments cannot satisfy a wording pin. */
const view = source
  .replace(/<!--[\s\S]*?-->/g, "")
  .replace(/^\s*\/\/.*$/gm, "");
/** Whitespace-normalized for clauses that wrap in source. */
const flat = view.replace(/\s+/g, " ");

test("the modal offers two one-line alternatives under one shared sentence", () => {
  expect(view).toContain("Both choices end this device's membership going forward.");
  expect(flat).toContain("Neither erases copies this device already obtained");
  expect(view).not.toContain("No other member's copy changes");
  expect(view).toContain("Keep local data");
  expect(view).toContain("Remove local data too");
  expect(view).toContain("RadioGroup.Root");
  expect(view).toContain('value={removeChoice}');
  // Each option keeps its own consequence on one line.
  expect(view).toContain("This drive's files and settings stay here.");
  expect(view).toContain(
    "Takes the directory, registry entry, service definition, credential item",
  );
});

test("the delete option gates on typing the drive name", () => {
  expect(view).not.toContain('id="removal-acknowledged"');
  expect(view).not.toContain("I understand:");
  expect(view).toContain("Type");
  expect(view).toContain("to confirm");
  expect(view).toContain('id="remove-confirm-name"');
  expect(view).toContain('removeChoice === "delete"');
  expect(view).toContain('deleteConfirmName !== driveName');
  expect(view).toContain('disabled={busy || driveName === null}');
  expect(view).toMatch(/Remove drive\s*<\/AlertDialog\.Action>/);
  expect(view).toContain('deleteConfirmName = ""');
});

test("the choice maps to one removal call, kept or deleted", () => {
  expect(view).toContain("void remove(removeChoice === \"keep\")");
  expect(view).toContain("acknowledged: true");
});

test("internal store wording is gone from the removal card", () => {
  expect(view).not.toContain("Reads this drive's store item");
  expect(view).not.toContain("derive its store item");
  expect(view).not.toContain("Operator deployments only: reads the verified identity pair below.");
});

test("the owner warning follows the observed fact, never the member count", () => {
  // Unknown keeps the conditional explanation.
  expect(view).toContain("If this device is the drive's only owner, the owner set becomes empty");
  // Sole is the only branch that warns, and it is labelled as a report.
  expect(view).toContain('{#if soleOwner === "Sole"}');
  expect(view).toContain("As last reported, this device is the drive's only owner");
  expect(view).toContain('{:else if soleOwner === "NotSole"}');
  // NotSole stays short and never claims a green verdict.
  expect(view).toContain("As last reported, other devices also own this drive.");
  expect(view).not.toContain("sole owner");
});

test("the strong consequence clauses survive the restructure", () => {
  for (const clause of [
    "Both choices end this device's membership going forward",
    "Neither erases copies this device already obtained",
    "The removed files' blocks stay recoverable from this device until overwritten",
    "The drive's service is stopped for this action and restarted if the removal is",
  ]) {
    expect(flat).toContain(clause);
  }
  expect(flat).toContain("Takes the directory, registry entry, service definition, credential item");
  expect(flat).toContain("group socket and label");
});
