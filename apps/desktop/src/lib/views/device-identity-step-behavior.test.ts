// Behavioral pins for the merged identity ensure step
// (`./DeviceIdentityStep.svelte`). Create refuses before commit
// where the re-typed copy differs from the effective passphrase,
// commits the pair (and reports identity-ready) where it matches;
// restore verifies, then adopts, then reports ready; a mismatched
// custom passphrase refuses before any commit. Mounts the real
// component under happy-dom through the test-setup Svelte loader.
//
// Run: `bun run test` from `apps/desktop/`.

import { afterAll, afterEach, beforeAll, expect, test } from "bun:test";
import { GlobalRegistrator } from "@happy-dom/global-registrator";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import DeviceIdentityStep from "./DeviceIdentityStep.svelte";
import type { OnboardingReport } from "$lib/ipc/results.js";

beforeAll(async () => {
  await GlobalRegistrator.register();
});

afterAll(async () => {
  await GlobalRegistrator.unregister();
});

afterEach(async () => {
  cleanup();
});

const GENERATED = "correct horse battery staple wire";
const DEFAULTS = {
  identity_file: "/k/identity",
  passphrase_file: "/k/passphrase",
  identity_exists: false,
  passphrase_exists: false,
  usable: true,
};

function completed(passphrase: string | null = null): OnboardingReport {
  return {
    result: { result: "completed", detail: "ok", passphrase },
    defaults: { ...DEFAULTS, identity_exists: true, passphrase_exists: true },
  };
}

async function settle(): Promise<void> {
  await tick();
  await tick();
  await tick();
}

function props(overrides: Record<string, unknown> = {}) {
  return {
    defaults: DEFAULTS,
    pending: false,
    verified: null,
    fixMode: false,
    credentialMode: "store" as const,
    onCredentialMode: () => {},
    onNewPassphrase: async () => completed(GENERATED),
    onCommit: async () => completed(null),
    onVerify: async () => completed(null),
    onAdopt: async () => completed(null),
    onReveal: async (_path: string) => true,
    onIdentityReady: () => {},
    onCreateNew: () => {},
    ...overrides,
  };
}

test("create refuses on a mismatched copy and reports ready on a match", async () => {
  const commits: Array<{ identityFile: string; passphraseFile: string; passphrase: string }> = [];
  const ready: Array<{ identityFile: string; passphraseFile: string }> = [];
  const { getByRole, getByLabelText, getByText, queryByText } = render(DeviceIdentityStep, {
    props: props({
      onCommit: async (args: { identityFile: string; passphraseFile: string; passphrase: string }) => {
        commits.push(args);
        return completed(null);
      },
      onIdentityReady: (identityFile: string, passphraseFile: string) => {
        ready.push({ identityFile, passphraseFile });
      },
    }),
  });

  // Acknowledge without proving the copy: generation runs inline
  // on press, then finishing refuses before any commit, and names
  // the stored copy as the source of truth.
  await fireEvent.click(getByRole("checkbox", { name: /stored my passphrase/ }));
  await settle();
  await fireEvent.click(getByRole("button", { name: "Create identity" }));
  await settle();
  expect(commits).toEqual([]);
  expect(ready).toEqual([]);
  getByText("That does not match the passphrase — check your stored copy and re-type it.");

  const confirm = getByLabelText("Confirm your passphrase") as HTMLInputElement;
  await fireEvent.input(confirm, { target: { value: "some other words entirely" } });
  await settle();
  await fireEvent.click(getByRole("button", { name: "Create identity" }));
  await settle();
  expect(commits).toEqual([]);
  expect(ready).toEqual([]);

  // The stored copy re-typed: commits the pair and reports ready.
  await fireEvent.input(confirm, { target: { value: GENERATED } });
  await settle();
  await fireEvent.click(getByRole("button", { name: "Create identity" }));
  await settle();
  expect(commits).toEqual([
    {
      identityFile: "/k/identity",
      passphraseFile: "/k/passphrase",
      passphrase: GENERATED,
    },
  ]);
  expect(ready).toEqual([{ identityFile: "/k/identity", passphraseFile: "/k/passphrase" }]);
  expect(queryByText("That does not match the passphrase — check your stored copy and re-type it.")).toBeNull();
});

test("custom passphrase mismatch refuses before any commit", async () => {
  const commits: unknown[] = [];
  const { getByLabelText, getByRole, getByText } = render(DeviceIdentityStep, {
    props: props({
      onCommit: async (args: unknown) => {
        commits.push(args);
        return completed(null);
      },
    }),
  });
  await fireEvent.click(getByRole("radio", { name: /Choose my own/ }));
  await settle();
  await fireEvent.input(getByLabelText("Passphrase"), { target: { value: "a long enough custom passphrase" } });
  await fireEvent.input(getByLabelText("Confirm passphrase"), { target: { value: "something else entirely here" } });
  await settle();
  await fireEvent.click(getByRole("checkbox", { name: /stored my passphrase/ }));
  await settle();
  // The recovery confirm must also match for the finish to run;
  // the custom mismatch refuses first.
  const confirm = getByLabelText("Confirm your passphrase") as HTMLInputElement;
  await fireEvent.input(confirm, { target: { value: "a long enough custom passphrase" } });
  await settle();
  await fireEvent.click(getByRole("button", { name: "Create identity" }));
  await settle();
  expect(commits).toEqual([]);
  getByText("The two passphrases do not match.");
});

test("restore verifies, then adopts, then reports ready", async () => {
  const verified: Array<{ identityFile: string; passphraseFile: string }> = [];
  const adopted: Array<{ identityFile: string; passphraseFile: string }> = [];
  const ready: Array<{ identityFile: string; passphraseFile: string }> = [];
  const { getByLabelText, getByRole, getByText } = render(DeviceIdentityStep, {
    props: props({
      onVerify: async (args: { identityFile: string; passphraseFile: string }) => {
        verified.push(args);
        return completed(null);
      },
      onAdopt: async (args: { identityFile: string; passphraseFile: string }) => {
        adopted.push(args);
        return completed(null);
      },
      onIdentityReady: (identityFile: string, passphraseFile: string) => {
        ready.push({ identityFile, passphraseFile });
      },
    }),
  });
  await fireEvent.click(getByRole("radio", { name: /Restore from backup/ }));
  await settle();
  await fireEvent.input(getByLabelText("Identity file"), { target: { value: "/r/identity" } });
  await fireEvent.input(getByLabelText("Passphrase file"), { target: { value: "/r/passphrase" } });
  await settle();
  // Both files chosen: the verify step runs first and surfaces the
  // readable pair (asserted by path — the sentence wraps them in
  // spans, so a whole-string text query would not match).
  await fireEvent.click(getByRole("button", { name: "Verify files" }));
  await settle();
  expect(verified).toEqual([{ identityFile: "/r/identity", passphraseFile: "/r/passphrase" }]);
  getByText("/r/identity");
  getByText("/r/passphrase");
  // Acknowledge, then adopt: the pair records and reports ready.
  // The footer button relabels once the pair verified above.
  await fireEvent.click(getByRole("checkbox", { name: /stored my passphrase/ }));
  await settle();
  await fireEvent.click(getByRole("button", { name: "Adopt identity" }));
  await settle();
  expect(adopted).toEqual([{ identityFile: "/r/identity", passphraseFile: "/r/passphrase" }]);
  expect(ready).toEqual([{ identityFile: "/r/identity", passphraseFile: "/r/passphrase" }]);
});

test("fix mode adopts a pair without offering generation", async () => {
  const adopted: Array<{ identityFile: string; passphraseFile: string }> = [];
  let createNewCalls = 0;
  const { getByLabelText, getByRole, getByText, queryByText } = render(DeviceIdentityStep, {
    props: props({
      fixMode: true,
      onAdopt: async (args: { identityFile: string; passphraseFile: string }) => {
        adopted.push(args);
        return completed(null);
      },
      onCreateNew: () => {
        createNewCalls += 1;
      },
    }),
  });
  // No generation path in fix mode: no generate radio, no custom
  // passphrase entry — the pair is adopted or created fresh.
  expect(queryByText("Generate one for me")).toBeNull();
  expect(queryByText("Choose my own")).toBeNull();
  getByText("Fix this device's identity");
  await fireEvent.input(getByLabelText("Identity file"), { target: { value: "/r/identity" } });
  await fireEvent.input(getByLabelText("Passphrase file"), { target: { value: "/r/passphrase" } });
  await settle();
  await fireEvent.click(getByRole("checkbox", { name: /stored my passphrase/ }));
  await settle();
  await fireEvent.click(getByRole("button", { name: "Verify and adopt" }));
  await settle();
  expect(adopted).toEqual([{ identityFile: "/r/identity", passphraseFile: "/r/passphrase" }]);
  // The create-new path asks first: the button only arms the
  // confirm dialog (whose copy pins in the copy test — the dialog
  // renders in a portal, outside the mounted container), so the
  // destructive call has not fired yet.
  await fireEvent.click(getByRole("button", { name: /Create a new identity instead/ }));
  await settle();
  expect(createNewCalls).toBe(0);
});
