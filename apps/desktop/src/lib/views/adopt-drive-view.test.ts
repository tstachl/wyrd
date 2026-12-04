// Behavioral pin for the external-drive adoption entry
// (`./AdoptDriveView.svelte`). A drive found outside the shell must
// not invite a second identity: no generate affordance, no drive
// actions — the chosen credential paths go through the existing
// verify/adopt boundary and report ready, never a new commit.
//
// Run: `bun run test` from `apps/desktop/`.

import { afterAll, afterEach, beforeAll, expect, test } from "bun:test";
import { GlobalRegistrator } from "@happy-dom/global-registrator";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import AdoptDriveView from "./AdoptDriveView.svelte";
import type { ExternalDriveView, OnboardingReport } from "$lib/ipc/results.js";

beforeAll(async () => {
  await GlobalRegistrator.register();
});

afterAll(async () => {
  await GlobalRegistrator.unregister();
});

afterEach(async () => {
  cleanup();
});

const DEFAULTS = {
  identity_file: "/k/identity",
  passphrase_file: "/k/passphrase",
  identity_exists: false,
  passphrase_exists: false,
  usable: true,
};

const EXTERNAL: ExternalDriveView = {
  name: "outside",
  source: "alias",
  drive_dir: null,
  drive_id: "ab".repeat(32),
  reachable: true,
};

function completed(): OnboardingReport {
  return {
    result: { result: "completed", detail: "ok", passphrase: null },
    defaults: { ...DEFAULTS, identity_exists: true, passphrase_exists: true },
  };
}

async function settle(): Promise<void> {
  await tick();
  await tick();
  await tick();
}

test("an external drive adopts without offering a new identity", async () => {
  const verified: Array<{ identityFile: string; passphraseFile: string }> = [];
  const adopted: Array<{ identityFile: string; passphraseFile: string }> = [];
  const ready: Array<{ identityFile: string; passphraseFile: string }> = [];
  const { getByLabelText, getByRole, getByText, queryByText } = render(AdoptDriveView, {
    props: {
      defaults: DEFAULTS,
      externalDrive: EXTERNAL,
      pending: false,
      onVerify: async (args) => {
        verified.push(args);
        return completed();
      },
      onAdopt: async (args) => {
        adopted.push(args);
        return completed();
      },
      onDone: (identityFile: string, passphraseFile: string) => {
        ready.push({ identityFile, passphraseFile });
      },
    },
  });
  await settle();

  getByText("Adopt a drive on this device");
  getByText(/Wyrd found/);
  getByText((text) => text.includes("live File Provider alias"));
  getByText((text) => text.includes("no new identity is generated"));
  // No generation and no drive actions on the adoption entry.
  expect(queryByText("Create a new identity")).toBeNull();
  expect(queryByText("Generate one for me")).toBeNull();
  expect(queryByText("Create a drive")).toBeNull();
  expect(queryByText("Join with an invitation")).toBeNull();

  await fireEvent.input(getByLabelText("Identity file"), {
    target: { value: "/outside/identity.bin" },
  });
  await fireEvent.input(getByLabelText("Passphrase file"), {
    target: { value: "/outside/passphrase.txt" },
  });
  await settle();
  await fireEvent.click(getByRole("button", { name: "Verify and adopt" }));
  await settle();

  // The existing verify/adopt boundary receives the chosen pair and
  // reports ready; nothing commits a fresh identity.
  expect(verified).toEqual([
    { identityFile: "/outside/identity.bin", passphraseFile: "/outside/passphrase.txt" },
  ]);
  expect(adopted).toEqual([
    { identityFile: "/outside/identity.bin", passphraseFile: "/outside/passphrase.txt" },
  ]);
  expect(ready).toEqual([
    { identityFile: "/outside/identity.bin", passphraseFile: "/outside/passphrase.txt" },
  ]);
});
