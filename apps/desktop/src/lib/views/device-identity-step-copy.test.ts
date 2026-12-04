// Disclosure and structure pins for the merged identity ensure
// step (`./DeviceIdentityStep.svelte`). The same load-bearing
// strings the wizard carried now pin here: the device split, the
// choice names without a nudge, the passphrase floor, the
// two-layer recovery with the either/or rule, the write-down
// proof, and the security boundary. `docs/design/first-run-onboarding.md`
// is the norm — sections 2–3 copy, the either/or rule, the
// on-device / another-device split, and the security boundary (no
// copy may imply the remembered passphrase authenticates anyone or
// stops same-user attackers).
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";

const step = await Bun.file(`${import.meta.dir}/DeviceIdentityStep.svelte`).text();

test("mental model states the key pair and the device split", () => {
  for (const line of [
    "This device is recognized by a public identity key and a private key.",
    "Identity key",
    "Unlock passphrase",
    "You need both",
    "On this device:",
    "Wyrd remembers your passphrase",
    "accessible to your user account",
    "Full-disk encryption and your login are the actual protection here.",
    "On another device:",
  ]) {
    expect(step).toContain(line);
  }
});

test("identity choice names create and restore without a nudge", () => {
  for (const line of [
    "This device needs its own identity to join drives.",
    "Create a new identity for this device.",
    "Restore from backup",
  ]) {
    expect(step).toContain(line);
  }
  expect(step).not.toContain("Recommended");
});

test("restore branch names cloning as one device", () => {
  for (const line of [
    "Choose the files belonging to the identity",
    "A second device that stays in use needs its own identity",
  ]) {
    expect(step).toContain(line);
  }
});

test("passphrase section states the floor and the remembered rule", () => {
  for (const line of [
    "Choose a passphrase",
    "Generate one for me",
    "Choose my own",
    "This device will remember it",
    "12 characters is the floor; longer is better.",
    "generated locally on this device",
    "your stored copy is the backup, not the clipboard",
  ]) {
    expect(step).toContain(line);
  }
});

test("recovery is two layers with the either/or rule", () => {
  for (const line of [
    "Plan for losing this device",
    "Wyrd cannot recover this device's identity for you.",
    "To restore it, you need a backup",
    "If you lose either one, Wyrd cannot restore your identity.",
    "Keep your identity files and passphrase in separate places.",
    "(created when you finish)",
    "what restore does and doesn't cover",
  ]) {
    expect(step).toContain(line);
  }
  // "Lose both" logic fails the fixture: losing *either* is fatal.
  expect(step).not.toContain("If you lose both");
});

test("acknowledgement is a single checkbox with the comprehension statement", () => {
  expect(step).toContain(
    "I've stored my passphrase somewhere safe, and I understand Wyrd cannot recover this device's identity if I lose my identity-file backup or my passphrase.",
  );
});

test("recovery proves the write-down with a confirm entry", () => {
  for (const line of [
    "Confirm your passphrase",
    "Re-type the passphrase from your stored copy",
    "That does not match the passphrase",
  ]) {
    expect(step).toContain(line);
  }
});

test("verified identity shows stored locations, never a backup status", () => {
  for (const line of [
    "Device identity verified",
    "Stored on this device:",
  ]) {
    expect(step).toContain(line);
  }
  // No recovery/backup status is rendered beyond the confirm-entry
  // match — backup is acknowledged and matched, never independently
  // verified.
  expect(step).not.toContain("Backup complete");
  expect(step).not.toContain("backup verified");
});

test("security boundary never overpromises the remembered credential", () => {
  for (const banned of [
    "only you can access",
    "protects against malware",
    "secure against other apps",
    "authenticates you",
  ]) {
    expect(step.toLowerCase()).not.toContain(banned);
  }
  expect(step).toContain("anyone or anything with your login's file access can use them");
});

test("the store choice is surfaced with the store preselected", () => {
  expect(step).toContain("Where should new drives keep their credentials?");
  expect(step).toContain("OS credential store (recommended)");
  expect(step).toContain("The OS credential store is preselected");
});

test("quitting mid-flow discards back to the start", () => {
  expect(step).toContain("Discard and start over?");
  expect(step).toContain("Starting over leaves nothing behind.");
});

test("written-but-unreadable commits offer verify-only recovery", () => {
  expect(step).toContain("Verify the existing files");
  expect(step).toContain("The files are still not readable.");
  expect(step).toContain("The restored files were not adopted.");
});
