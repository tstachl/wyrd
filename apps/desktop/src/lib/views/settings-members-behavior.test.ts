// Behavioral pins for the Settings Members and Share cards
// (`SettingsView.svelte`): the roster readout authors nothing and
// renders verbatim, the view toggle re-affirms instead of clearing,
// and every mutation confirms through its dialog with the
// acknowledgement the CLI boundary requires. The Share forms admit
// only well-formed pairing material.
//
// Same one-document-per-file discipline as
// `unavailable-behavior.test.ts`: the view nests `{#if}` branches
// inside `Empty` slots, so the per-test document swap crashes the
// second mount.
//
// Run: `bun run test` from `apps/desktop/`.

import { afterAll, afterEach, beforeAll, expect, test } from "bun:test";
import { GlobalRegistrator } from "@happy-dom/global-registrator";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import SettingsView from "./SettingsView.svelte";
import type {
  DriveExportArgs,
  MemberReadView,
  PairingExportArgs,
  ProvisionDeleteArgs,
  ProvisionInviteArgs,
  ProvisionLeaveArgs,
  ProvisionMemberReadArgs,
  ProvisionReissueArgs,
  ProvisionRemoveArgs,
  ProvisionRotateArgs,
  ProvisionSetOwnerArgs,
} from "$lib/ipc/operations.js";
import type {
  CredentialReference,
  ProvisionReport,
  SessionState,
  SettingsWriteReport,
  SparseUpdateArgs,
  WireDiagnosticLevel,
} from "$lib/ipc/results.js";
import type { IpcResult } from "$lib/ipc/types.js";

beforeAll(async () => {
  await GlobalRegistrator.register();
});

afterAll(async () => {
  await GlobalRegistrator.unregister();
});

afterEach(async () => {
  cleanup();
});

const DEVICE_A = "a".repeat(64);
const DEVICE_B = "b".repeat(64);
const KEY_B = "c".repeat(64);

function report(detail = "exit 0, drive still listed"): ProvisionReport {
  return {
    result: { result: "completed", detail },
    observed: { status: "ready", drives: [], skipped: [] },
    membership: { epoch: 1, known_members: 2 },
  };
}

function props(overrides: Record<string, unknown> = {}) {
  const never = (): Promise<ProvisionReport | null> => Promise.resolve(null);
  return {
    driveDir: "/drives/alpha",
    driveName: "alpha",
    snapshot: null,
    credentialReference: { backend: "os-store", account: "wyrd-drive-alpha" } as CredentialReference,
    pending: false,
    transportNotice: null,
    identityFile: null,
    passphraseFile: null,
    onRefresh: () => {},
    onLeave: (_args: ProvisionLeaveArgs) => never(),
    onDelete: (_args: ProvisionDeleteArgs) => never(),
    onInvite: (_args: ProvisionInviteArgs) => never(),
    onReissue: (_args: ProvisionReissueArgs) => never(),
    onPairingExport: (_args: PairingExportArgs) => never(),
    onDriveExport: (_args: DriveExportArgs) => never(),
    onRemove: (_args: ProvisionRemoveArgs) => never(),
    onRotate: (_args: ProvisionRotateArgs) => never(),
    onSetOwner: (_args: ProvisionSetOwnerArgs) => never(),
    onMemberRead: (_args: ProvisionMemberReadArgs) => never(),
    onApply: (_update: SparseUpdateArgs): Promise<SettingsWriteReport> =>
      Promise.resolve({
        result: { result: "applied", detail: "saved" },
        observed: { state: "nofile", path: "/x/settings.json" },
      }),
    session: { state: "unlocked", detail: "open" } as SessionState,
    onRestartService: (_useStore: boolean) => Promise.resolve<string | null>(null),
    onRefreshDrives: () => {},
    diagnosticsSnapshot: null,
    finderIntegration: null,
    socketResolution: null,
    onRefreshDiagnostics: () => Promise.resolve(null),
    onDiagnosticsSet: (_level: WireDiagnosticLevel) =>
      Promise.resolve({ ok: true, value: "default" } satisfies IpcResult<WireDiagnosticLevel>),
    onExport: () => Promise.resolve({ state: "failed" as const, reason: "no" }),
    ...overrides,
  };
}

async function fill(label: string, value: string): Promise<void> {
  const field = document.getElementById(label);
  expect(field).not.toBeNull();
  await fireEvent.input(field!, { target: { value } });
  await tick();
}

test("the roster read authors nothing and renders the report verbatim", async () => {
  const seen: ProvisionMemberReadArgs[] = [];
  const { getByRole } = render(SettingsView, {
    props: props({
      onMemberRead: (args: ProvisionMemberReadArgs) => {
        seen.push(args);
        return Promise.resolve(report());
      },
    }),
  });
  await tick();
  await fireEvent.click(getByRole("button", { name: "Read roster" }));
  await tick();
  await tick();
  expect(seen).toEqual([
    expect.objectContaining({ driveDir: "/drives/alpha", view: "list" }),
  ]);
  // The report renders through the exit-line summary, never parsed.
  expect(document.body.textContent).toContain("Exit 0");
  expect(document.body.textContent).toContain("2 member(s)");
});

test("the view toggle re-affirms instead of clearing the selection", async () => {
  const seen: MemberReadView[] = [];
  const { getByRole } = render(SettingsView, {
    props: props({
      onMemberRead: (args: ProvisionMemberReadArgs) => {
        seen.push(args.view);
        return Promise.resolve(report());
      },
    }),
  });
  await tick();
  // The single-select group re-affirms instead of clearing: picking
  // the log view then reading passes the log view, not a cleared
  // selection. Items carry aria-labels, not their visible text.
  await fireEvent.click(getByRole("radio", { name: "Read the transition log" }));
  await tick();
  await fireEvent.click(getByRole("button", { name: "Read roster" }));
  await tick();
  await tick();
  expect(seen).toEqual(["log"]);
});

test("the read button stays disabled without credentials", async () => {
  const { getByRole } = render(SettingsView, {
    props: props({ driveName: null, credentialReference: null }),
  });
  await tick();
  expect((getByRole("button", { name: "Read roster" }) as HTMLButtonElement).disabled).toBe(true);
});

test("a refused read reports its outcome on the card", async () => {
  const { getByRole } = render(SettingsView, {
    props: props({
      onMemberRead: () => Promise.reject(new Error("owner.sock never appeared")),
    }),
  });
  await tick();
  await fireEvent.click(getByRole("button", { name: "Read roster" }));
  await tick();
  await tick();
  expect(document.body.textContent).toContain("owner.sock never appeared");
});

// bits-ui `AlertDialog` content does not mount under happy-dom
// (verified with a minimal `bind:open` repro: the portal stays
// comment anchors even with `open` initially true), so the
// confirm-through-dialog step cannot be driven here. These tests
// pin the trigger boundary instead: the trigger buttons gate on
// valid input and never run the mutation themselves — the dialog
// the copy pins (`members-copy.test.ts`, `removal-modal.test.ts`)
// own the confirmed call, and the arg builders plus the
// acknowledged flag ride the operations-layer tests. A dialog
// capable harness (real browser) owns the through-dialog path.

test("remove gates on a device and confirms instead of running", async () => {
  let removed = 0;
  const { getByRole } = render(SettingsView, {
    props: props({
      onRemove: () => {
        removed += 1;
        return Promise.resolve(report());
      },
    }),
  });
  await tick();
  const trigger = () => getByRole("button", { name: "Remove device…" }) as HTMLButtonElement;
  expect(trigger().disabled).toBe(true);
  await fill("members-remove-device", DEVICE_A);
  expect(trigger().disabled).toBe(false);
  await fireEvent.click(trigger());
  await tick();
  await tick();
  // The trigger opens the confirm dialog; it never runs the removal.
  expect(removed).toBe(0);
});

test("rotate confirms without an acknowledgement and never runs direct", async () => {
  let rotated = 0;
  const { getByRole } = render(SettingsView, {
    props: props({
      onRotate: () => {
        rotated += 1;
        return Promise.resolve(report());
      },
    }),
  });
  await tick();
  await fireEvent.click(getByRole("button", { name: "Rotate epoch secret…" }));
  await tick();
  await tick();
  expect(rotated).toBe(0);
});

test("handover gates on a named owner and confirms instead of running", async () => {
  let handedOver = 0;
  const { getByRole } = render(SettingsView, {
    props: props({
      onSetOwner: () => {
        handedOver += 1;
        return Promise.resolve(report());
      },
    }),
  });
  await tick();
  const trigger = () => getByRole("button", { name: "Hand over…" }) as HTMLButtonElement;
  expect(trigger().disabled).toBe(true);
  await fill("members-set-owner-device", DEVICE_B);
  expect(trigger().disabled).toBe(false);
  await fireEvent.click(trigger());
  await tick();
  await tick();
  // The trigger opens the confirm dialog; it never runs the handover.
  expect(handedOver).toBe(0);
});

test("invite admits only well-formed pairing material, reader flag included", async () => {
  const seen: ProvisionInviteArgs[] = [];
  const { getByRole } = render(SettingsView, {
    props: props({
      onInvite: (args: ProvisionInviteArgs) => {
        seen.push(args);
        return Promise.resolve(report());
      },
    }),
  });
  await tick();
  const create = () => getByRole("button", { name: "Create invitation" }) as HTMLButtonElement;
  expect(create().disabled).toBe(true);
  // A short device line is not pairing material.
  await fill("share-invite-device", "abc");
  await fill("share-invite-key", KEY_B);
  await fill("share-invite-out", "/tmp/invite.sealed");
  await tick();
  expect(create().disabled).toBe(true);
  await fill("share-invite-device", DEVICE_B);
  await tick();
  expect(create().disabled).toBe(false);
  await fireEvent.click(
    getByRole("checkbox", { name: "Admit as a reader instead of a full member" }),
  );
  await tick();
  await fireEvent.click(create());
  await tick();
  await tick();
  expect(seen).toEqual([
    expect.objectContaining({ device: DEVICE_B, encryptionKey: KEY_B, reader: true }),
  ]);
});

test("reissue and pairing export write sealed material, never secrets", async () => {
  const reissued: ProvisionReissueArgs[] = [];
  const exported: PairingExportArgs[] = [];
  const { getByRole } = render(SettingsView, {
    props: props({
      onReissue: (args: ProvisionReissueArgs) => {
        reissued.push(args);
        return Promise.resolve(report());
      },
      onPairingExport: (args: PairingExportArgs) => {
        exported.push(args);
        return Promise.resolve(report());
      },
    }),
  });
  await tick();
  await fill("share-reissue-device", DEVICE_A);
  await fill("share-reissue-out", "/tmp/reissue.sealed");
  await tick();
  await fireEvent.click(getByRole("button", { name: "Reissue invitation" }));
  await tick();
  await tick();
  expect(reissued).toEqual([expect.objectContaining({ device: DEVICE_A })]);
  await fill("share-pairing-out", "/tmp/pairing.txt");
  await tick();
  await fireEvent.click(getByRole("button", { name: "Write pairing material" }));
  await tick();
  await tick();
  expect(exported).toHaveLength(1);
});
