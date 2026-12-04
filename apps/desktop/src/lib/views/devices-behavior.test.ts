// Behavioral pins for the Devices tab (`./DevicesView.svelte`).
// Five states: not-yet-read, unknown roster, known-but-empty,
// known rows, and a refused read — plus the mutation trigger
// boundary: admission gates on well-formed pairing material, and
// destructive mutations confirm through their dialogs with the
// acknowledgement the CLI boundary requires. Mounts the real
// component under happy-dom through the test-setup Svelte loader.
// The owner gate (locked/unavailable) lives in `App.svelte`, never
// here.
//
// One component per file: Svelte's cached templates do not survive
// a second file mounting this view in the same process.
//
// Run: `bun run test` from `apps/desktop/`.

import { afterAll, afterEach, beforeAll, expect, test } from "bun:test";
import { GlobalRegistrator } from "@happy-dom/global-registrator";
import { cleanup, fireEvent, render } from "@testing-library/svelte";
import { tick } from "svelte";
import DevicesView from "./DevicesView.svelte";
import {
  rosterInvited,
  rosterLarge,
  rosterNoCaps,
  rosterOwner,
  rosterReader,
  rosterUnknown,
  ROSTER_OTHER,
  ROSTER_SELF,
} from "../../shots/fixtures.js";
import type { CredentialReference, ProvisionReport, WireRoster } from "$lib/ipc/results.js";
import type { OwnerAvailability, Stamped } from "$lib/state/presentation.svelte.js";
import type { IpcResult } from "$lib/ipc/types.js";
import type {
  ProvisionInviteArgs,
  ProvisionRemoveArgs,
  ProvisionRotateArgs,
  ProvisionSetOwnerArgs,
} from "$lib/ipc/operations.js";

beforeAll(async () => {
  await GlobalRegistrator.register();
});

afterAll(async () => {
  await GlobalRegistrator.unregister();
});

afterEach(async () => {
  cleanup();
});

const SELF = "a".repeat(64);
const OTHER = "b".repeat(64);

function rostered(roster: WireRoster): Stamped<WireRoster> {
  return { data: roster, observedAtMs: Date.now() };
}

function base(overrides: Record<string, unknown> = {}) {
  return {
    driveDir: "/drives/alpha",
    driveName: "alpha",
    snapshot: null,
    availability: "available" as OwnerAvailability,
    pending: false,
    error: null,
    transportNotice: null,
    credentialReference: {
      backend: "os-store",
      account: "wyrd-drive-alpha",
    } as CredentialReference,
    identityFile: null,
    passphraseFile: null,
    onRefresh: () => {},
    onInvite: async () => null,
    onRecord: async () => ({ ok: true, value: [OTHER, 1700000001] }) as never,
    onReissue: async () => null,
    onDismiss: async () => ({ ok: true, value: true }) as never,
    onRemove: async () => null,
    onRotate: async () => null,
    onSetOwner: async () => null,
    onPairingExport: async () => null,
    onPairingMaterial: async () => ({ ok: true, value: "" }) as never,
    ...overrides,
  };
}

function known(entries: WireRoster["entries"]): WireRoster {
  return {
    observed_at: 1700000000,
    status: "Known",
    viewer: {
      device_id: SELF,
      can_invite: true,
      can_remove: true,
      can_transfer: true,
      can_delete: true,
    },
    entries,
  };
}

test("not-yet-read renders an empty state, never an empty drive", () => {
  const rendered = render(DevicesView, { props: base() });
  expect(rendered.getByText("No roster read yet")).toBeTruthy();
  expect(rendered.queryByText(/Members \(/)).toBeNull();
});

test("an unknown roster gates the admit form behind a refresh", () => {
  const rendered = render(DevicesView, { props: base({ snapshot: rostered(rosterUnknown()) }) });
  expect(rendered.getByText("Membership not yet observed")).toBeTruthy();
  // One sentence, once: the description line is gone.
  expect(rendered.getByText("Membership is not observed yet — the form unlocks after the next successful read.")).toBeTruthy();
  expect(rendered.queryByText("Admission unlocks once membership is observed.")).toBeNull();
  expect(rendered.queryByText("Admit and record invitation")).toBeNull();
  // Header refresh plus the gate card's own refresh.
  expect(rendered.getAllByRole("button", { name: "Refresh" })).toHaveLength(2);
});

test("a known-but-empty tip names its transient state", () => {
  const rendered = render(DevicesView, {
    props: base({ snapshot: rostered(known([])) }),
  });
  expect(rendered.getByText("No members named")).toBeTruthy();
});

test("known rows render labels, short ids, roles, and the Invited chip", () => {
  const rendered = render(DevicesView, {
    props: base({
      snapshot: rostered(
        known([
          {
            device_id: SELF,
            role: "Owner",
            invited_from_here: false,
            invited_at: null,
            label: "Field laptop",
          },
          {
            device_id: OTHER,
            role: "Member",
            invited_from_here: true,
            invited_at: 1700000001,
            label: null,
          },
        ]),
      ),
    }),
  });
  expect(rendered.getByText("Members (2)")).toBeTruthy();
  expect(rendered.getByText("Field laptop")).toBeTruthy();
  expect(rendered.getByText("This device")).toBeTruthy();
  expect(rendered.getByText("Device bbbbbbbb")).toBeTruthy();
  expect(rendered.getByText("Invited")).toBeTruthy();
  expect(rendered.getByText(/Invited from here/)).toBeTruthy();
  expect(rendered.queryByText("Pending")).toBeNull();
  // No presence column: the headers name device, role, and
  // invitation only — never presence, never connectivity.
  const headers = rendered.container.querySelectorAll("th");
  const names = [...headers].map((head) => head.textContent?.trim() ?? "");
  expect(names.join("|")).not.toContain("Presence");
});

test("a refused read renders its outcome, never a table", () => {
  const rendered = render(DevicesView, {
    props: base({ error: "owner refused (NotFound): no membership tip" }),
  });
  expect(rendered.getByText("Roster read failed")).toBeTruthy();
  expect(rendered.getByText("owner refused (NotFound): no membership tip")).toBeTruthy();
  expect(rendered.queryByText(/Members \(/)).toBeNull();
});

test("a reader sees the roster with no owner actions", () => {
  const rendered = render(DevicesView, { props: base({ snapshot: rostered(rosterReader()) }) });
  expect(rendered.getByText("Members (2)")).toBeTruthy();
  expect(rendered.getByText("Owner device")).toBeTruthy();
  expect(rendered.getByText("Reader")).toBeTruthy();
  expect(rendered.getByText("Read-only membership")).toBeTruthy();
  expect(rendered.queryByText("Add a device")).toBeNull();
  expect(rendered.queryByText("Remove…")).toBeNull();
  expect(rendered.queryByText("Make owner…")).toBeNull();
  expect(rendered.queryByText("Epoch secret")).toBeNull();
});

test("unknown capabilities arm nothing even where rows are known", () => {
  const rendered = render(DevicesView, { props: base({ snapshot: rostered(rosterNoCaps()) }) });
  expect(rendered.getByText("Members (2)")).toBeTruthy();
  expect(rendered.queryAllByRole("button", { name: / actions for / })).toHaveLength(0);
  expect(rendered.queryByText("Add a device")).toBeNull();
  expect(rendered.getByText("Read-only membership")).toBeTruthy();
});

test("an invited row carries one menu with reissue, forget, and membership actions", () => {
  const rendered = render(DevicesView, {
    props: base({
      snapshot: rostered(
        known([
          {
            device_id: SELF,
            role: "Owner",
            invited_from_here: false,
            invited_at: null,
            label: "Field laptop",
          },
          {
            device_id: OTHER,
            role: "Member",
            invited_from_here: true,
            invited_at: 1700000001,
            label: null,
          },
        ]),
      ),
    }),
  });
  expect(rendered.getByText("Invited")).toBeTruthy();
  expect(rendered.getByText(/Invited from here/)).toBeTruthy();
  // One ⋯ menu per actionable row: the invitation items ride the
  // row's menu beside the membership ones.
  expect(rendered.queryByRole("button", { name: "Reissue invitation…" })).toBeNull();
  const menus = rendered.getAllByRole("button", { name: / actions for / });
  expect(menus).toHaveLength(1);
  expect(menus[0]!.getAttribute("aria-haspopup")).toBe("menu");
});

test("switching drives discards the previous drive's reports", () => {
  const rendered = render(DevicesView, { props: base() });
  expect(rendered.getByText("No roster read yet")).toBeTruthy();
  cleanup();
  const next = render(DevicesView, {
    props: base({ driveDir: "/drives/beta", driveName: "beta" }),
  });
  expect(next.getByText("No roster read yet")).toBeTruthy();
});

function report(detail = "exit 0, drive still listed"): ProvisionReport {
  return {
    result: { result: "completed", detail },
    observed: { status: "ready", drives: [], skipped: [] },
    membership: { epoch: 1, known_members: 2 },
  };
}

async function fill(id: string, value: string): Promise<void> {
  const field = document.getElementById(id);
  expect(field).not.toBeNull();
  await fireEvent.input(field!, { target: { value } });
  await tick();
}

function ownerRoster(): WireRoster {
  return known([
    {
      device_id: SELF,
      role: "Owner",
      invited_from_here: false,
      invited_at: null,
      label: "Field laptop",
    },
    {
      device_id: OTHER,
      role: "Member",
      invited_from_here: false,
      invited_at: null,
      label: null,
    },
  ]);
}

test("admission gates on well-formed pairing material, member-only", async () => {
  const invited: ProvisionInviteArgs[] = [];
  const recorded: string[] = [];
  const { getByRole, queryByRole } = render(DevicesView, {
    props: base({
      snapshot: rostered(known([])),
      onInvite: (args: ProvisionInviteArgs) => {
        invited.push(args);
        return Promise.resolve(report());
      },
      onRecord: (device: string) => {
        recorded.push(device);
        return Promise.resolve({ ok: true, value: [device, 1700000001] } as IpcResult<[string, number]>);
      },
    }),
  });
  await tick();
  const admit = () => getByRole("button", { name: "Admit and record invitation" }) as HTMLButtonElement;
  expect(admit().disabled).toBe(true);
  // A short device line is not pairing material.
  await fill("devices-invite-device", "abc");
  await fill("devices-invite-key", "c".repeat(64));
  await fill("devices-invite-out", "/tmp/invite.sealed");
  await tick();
  expect(admit().disabled).toBe(true);
  await fill("devices-invite-device", OTHER);
  await tick();
  expect(admit().disabled).toBe(false);
  await fireEvent.click(admit());
  await tick();
  await tick();
  // Member-only: no role choice rides the form.
  expect(queryByRole("checkbox", { name: "Admit as reader" })).toBeNull();
  expect(invited).toEqual([expect.objectContaining({ device: OTHER, reader: false })]);
  expect(recorded).toEqual([OTHER]);
  expect(document.body.textContent).toContain("Recorded invitation");
});

// bits-ui `AlertDialog` content does not mount under happy-dom
// (verified with a minimal `bind:open` repro: the portal stays
// comment anchors even with `open` initially true), so the
// confirm-through-dialog step cannot be driven here. These tests
// pin the trigger boundary instead: the trigger buttons gate on
// valid input and never run the mutation themselves.

test("remove opens its confirm, never runs direct", async () => {
  let removed = 0;
  const { getByRole } = render(DevicesView, {
    props: base({
      snapshot: rostered(ownerRoster()),
      onRemove: () => {
        removed += 1;
        return Promise.resolve(report());
      },
    }),
  });
  await tick();
  // One ⋯ menu per row: open it, then the item only opens the
  // confirm dialog (a portal happy-dom cannot mount).
  await fireEvent.click(getByRole("button", { name: "Row actions for bbbbbbbb…" }));
  await tick();
  await fireEvent.click(getByRole("menuitem", { name: "Remove…" }));
  await tick();
  await tick();
  // The menu item opens the confirm dialog; it never runs the removal.
  expect(removed).toBe(0);
});

test("rotate runs through the caller with the drive input", async () => {
  const rotated: ProvisionRotateArgs[] = [];
  const { getByRole } = render(DevicesView, {
    props: base({
      snapshot: rostered(known([])),
      onRotate: (args: ProvisionRotateArgs) => {
        rotated.push(args);
        return Promise.resolve(report());
      },
    }),
  });
  await tick();
  // Rotation lives in the tab-level More menu and runs at once —
  // no confirm, no dialog.
  await fireEvent.click(getByRole("button", { name: "More device actions" }));
  await tick();
  await fireEvent.click(getByRole("menuitem", { name: "Rotate epoch secret" }));
  await tick();
  await tick();
  expect(rotated).toHaveLength(1);
  expect(rotated[0]).toEqual(expect.objectContaining({ driveDir: "/drives/alpha" }));
});

test("handover opens its confirm, never runs direct", async () => {
  let handedOver = 0;
  const { getByRole } = render(DevicesView, {
    props: base({
      snapshot: rostered(ownerRoster()),
      onSetOwner: () => {
        handedOver += 1;
        return Promise.resolve(report());
      },
    }),
  });
  await tick();
  await fireEvent.click(getByRole("button", { name: "Row actions for bbbbbbbb…" }));
  await tick();
  await fireEvent.click(getByRole("menuitem", { name: "Make owner…" }));
  await tick();
  await tick();
  // The menu item opens the confirm dialog; it never runs the handover.
  expect(handedOver).toBe(0);
});

test("a refused admission renders its outcome, never a record", async () => {
  let recorded = 0;
  const { getByRole } = render(DevicesView, {
    props: base({
      snapshot: rostered(known([])),
      onInvite: () => Promise.reject(new Error("invitation file already exists")),
      onRecord: () => {
        recorded += 1;
        return Promise.resolve({ ok: true, value: [OTHER, 1700000001] } as IpcResult<[string, number]>);
      },
    }),
  });
  await tick();
  await fill("devices-invite-device", ROSTER_OTHER);
  await fill("devices-invite-key", "c".repeat(64));
  await fill("devices-invite-out", "/tmp/taken.sealed");
  await tick();
  await fireEvent.click(getByRole("button", { name: "Admit and record invitation" }));
  await tick();
  await tick();
  expect(document.body.textContent).toContain("invitation file already exists");
  expect(recorded).toBe(0);
});

test("a large roster collapses after eight rows behind Show all", async () => {
  const rendered = render(DevicesView, { props: base({ snapshot: rostered(rosterLarge()) }) });
  expect(rendered.getByText("Members (12)")).toBeTruthy();
  // Owners then invited rows sort first, so the first page holds
  // the self row plus seven actionable rows — one menu each.
  expect(rendered.getAllByRole("button", { name: / actions for / })).toHaveLength(7);
  expect(rendered.getByRole("button", { name: "Show all 12" })).toBeTruthy();
  expect(rendered.queryByText("Spare tablet")).toBeTruthy();
  await fireEvent.click(rendered.getByRole("button", { name: "Show all 12" }));
  expect(rendered.getByText("Old phone")).toBeTruthy();
  expect(rendered.getByText("Spare tablet")).toBeTruthy();
  // Eleven actionable rows, one menu each: invitation items ride
  // the row's menu beside the membership ones.
  expect(rendered.getAllByRole("button", { name: / actions for / })).toHaveLength(11);
  expect(rendered.getByRole("button", { name: "Show fewer" })).toBeTruthy();
});

test("hostile labels render as text with the id beside them", async () => {
  const rendered = render(DevicesView, { props: base({ snapshot: rostered(rosterLarge()) }) });
  await fireEvent.click(rendered.getByRole("button", { name: "Show all 12" }));
  // ID-lookalike and a 200-character name render verbatim; bidi
  // controls are stripped so display-only text cannot reorder the
  // row — never identity either way.
  expect(rendered.getByText("bbbbbbbb")).toBeTruthy();
  expect(document.body.textContent).toContain("x".repeat(200));
  expect(document.body.textContent).toContain("reversed label");
  expect(document.body.textContent).not.toContain("\u202E");
  // The hostile-label flag names the collision; the short id still
  // renders beside every label.
  expect(document.body.textContent).toContain("Label looks like a device id");
  expect(document.body.textContent).toContain("Device bbbbbbbb");
});

test("reissue and pairing export open dialogs, never run direct", async () => {
  let reissued = 0;
  let exported = 0;
  const invitedRoster = rosterInvited();
  const { getByRole } = render(DevicesView, {
    props: base({
      snapshot: rostered(invitedRoster),
      onReissue: () => {
        reissued += 1;
        return Promise.resolve(report());
      },
      onPairingExport: () => {
        exported += 1;
        return Promise.resolve(report());
      },
    }),
  });
  await tick();
  // Row menu items only open their dialogs (portals happy-dom
  // cannot mount); the tab menu item likewise opens the pairing
  // dialog. None of them runs the mutation.
  await fireEvent.click(getByRole("button", { name: "Row actions for bbbbbbbb…" }));
  await tick();
  await fireEvent.click(getByRole("menuitem", { name: "Reissue invitation…" }));
  await tick();
  await tick();
  expect(reissued).toBe(0);
  await fireEvent.click(getByRole("button", { name: "More device actions" }));
  await tick();
  await fireEvent.click(getByRole("menuitem", { name: "Write pairing material…" }));
  await tick();
  await tick();
  expect(exported).toBe(0);
});

test("the paste box fills the invite fields from pairing material", async () => {
  const invited: ProvisionInviteArgs[] = [];
  const { getByRole } = render(DevicesView, {
    props: base({
      snapshot: rostered(known([])),
      onInvite: (args: ProvisionInviteArgs) => {
        invited.push(args);
        return Promise.resolve(report());
      },
      onRecord: (device: string) => {
        return Promise.resolve({ ok: true, value: [device, 1700000001] } as IpcResult<[string, number]>);
      },
    }),
  });
  await tick();
  const paste = document.getElementById("devices-invite-paste");
  expect(paste).not.toBeNull();
  await fireEvent.input(paste!, {
    target: { value: [OTHER, "c".repeat(64), "Field laptop"].join("\n") },
  });
  await tick();
  // A complete paste collapses the fields into a read-only summary.
  expect(document.getElementById("devices-invite-device")).toBeNull();
  expect(document.body.textContent).toContain(`bbbb…${"b".repeat(4)}`);
  expect(document.body.textContent).toContain("Field laptop");
  // Edit re-opens the raw fields with the pasted values intact.
  await fireEvent.click(getByRole("button", { name: "Edit" }));
  await tick();
  expect((document.getElementById("devices-invite-device") as HTMLInputElement).value).toBe(OTHER);
  expect((document.getElementById("devices-invite-key") as HTMLInputElement).value).toBe(
    "c".repeat(64),
  );
  expect((document.getElementById("devices-invite-label") as HTMLInputElement).value).toBe(
    "Field laptop",
  );
  const admit = () => getByRole("button", { name: "Admit and record invitation" }) as HTMLButtonElement;
  // Invitation file still missing: the button stays disabled with its reason.
  expect(admit().disabled).toBe(true);
  expect(document.body.textContent).toContain("Fill the newcomer's device id");
  await fill("devices-invite-out", "/tmp/invite.sealed");
  await tick();
  expect(admit().disabled).toBe(false);
  await fireEvent.click(admit());
  await tick();
  await tick();
  expect(invited).toEqual([
    expect.objectContaining({ device: OTHER, encryptionKey: "c".repeat(64) }),
  ]);
});
