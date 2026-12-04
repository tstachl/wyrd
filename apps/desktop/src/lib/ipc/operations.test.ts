// Per-operation wrapper checks (`./operations.ts`) through the
// mocked Tauri bridge. The mock stands in for the transport only:
// it asserts the command name and arguments each wrapper sends
// and returns backend-shaped payloads verbatim. No argument shape
// here is invented — names and shapes come from
// `crates/wyrd-desktop/src/commands.rs`.
//
// Run: `bun run test` from `apps/desktop/`.

import { beforeEach, expect, test } from "bun:test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import {
  applySettings,
  captureParent,
  diagnosticsExport,
  diagnosticsLevel,
  diagnosticsSet,
  diagnosticsSocketResolution,
  dismissInvitation,
  driveExport,
  finderIntegration,
  provisionDelete,
  driveCredentialReference,
  driveLock,
  driveSettings,
  driveUnlock,
  externalDrives,
  listDrives,
  lookup,
  observe,
  onboardingAdopt,
  onboardingCommit,
  onboardingDefaults,
  onboardingNewPassphrase,
  onboardingVerify,
  pauseDrive,
  policyEvict,
  policyPin,
  policyStatus,
  policyUnpin,
  provisionCreate,
  provisionJoin,
  provisionLeave,
  provisionMemberRead,
  provisionReconfigure,
  provisionRemove,
  provisionRotate,
  provisionSetOwner,
  reconnect,
  recordInvitation,
  resumeDrive,
  revealInFolder,
  roster,
  submit,
} from "./operations.js";
import { IpcTransportError } from "./client.js";

beforeEach(() => {
  clearMocks();
});

test("lookup sends the command name and path", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return [
      { File: { size: 11, executable: false, chunks: ["9be2"] } },
      3, 7,
    ];
  });
  const result = await lookup("/drives/alpha", "notes.txt");
  expect(seen).toEqual([
    { cmd: "lookup", args: { driveDir: "/drives/alpha", path: "notes.txt" } },
  ]);
  expect(result.ok).toBe(true);
});

test("observe sends no arguments", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    throw { kind: "unavailable", detail: "no owner" };
  });
  const result = await observe("/drives/alpha");
  expect(seen).toEqual([{ cmd: "observe", args: { driveDir: "/drives/alpha" } }]);
  expect(result).toEqual({
    ok: false,
    error: { kind: "unavailable", detail: "no owner" },
  });
});

test("submit forwards the mutation kind verbatim", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return "Done";
  });
  const result = await submit("/drives/alpha", { Unlink: { path: "notes.txt" } });
  expect(seen).toEqual([
    {
      cmd: "submit",
      args: { driveDir: "/drives/alpha", kind: { Unlink: { path: "notes.txt" } } },
    },
  ]);
  expect(result).toEqual({ ok: true, value: "Done" });
});

test("captureParent names the parent, reconnect names the drive", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    if (cmd === "capture_parent") return { instance: 2, counter: 5 };
    return null;
  });
  expect(await captureParent("/drives/alpha", "")).toEqual({
    ok: true,
    value: { instance: 2, counter: 5 },
  });
  expect(await reconnect("/drives/alpha")).toEqual({ ok: true, value: null });
  expect(seen).toEqual([
    { cmd: "capture_parent", args: { driveDir: "/drives/alpha", path: "" } },
    { cmd: "reconnect", args: { driveDir: "/drives/alpha" } },
  ]);
});

test("policy wrappers send the command name and path verbatim", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    if (cmd === "policy_status") {
      return [
        { files: [], conflicts: [], dirs: 1, symlinks_skipped: 0, complete: true },
        3, 7,
      ];
    }
    return [1, 0, 1, 0];
  });
  expect(await policyPin("/drives/alpha", "notes.txt")).toEqual({
    ok: true,
    value: [1, 0, 1, 0],
  });
  expect(await policyUnpin("/drives/alpha", "notes.txt")).toEqual({
    ok: true,
    value: [1, 0, 1, 0],
  });
  expect(await policyEvict("/drives/alpha", "notes.txt")).toEqual({
    ok: true,
    value: [1, 0, 1, 0],
  });
  expect(await policyStatus("/drives/alpha", "")).toEqual({
    ok: true,
    value: [
      { files: [], conflicts: [], dirs: 1, symlinks_skipped: 0, complete: true },
      3, 7,
    ],
  });
  expect(seen).toEqual([
    { cmd: "policy_pin", args: { driveDir: "/drives/alpha", path: "notes.txt" } },
    { cmd: "policy_unpin", args: { driveDir: "/drives/alpha", path: "notes.txt" } },
    { cmd: "policy_evict", args: { driveDir: "/drives/alpha", path: "notes.txt" } },
    { cmd: "policy_status", args: { driveDir: "/drives/alpha", path: "" } },
  ]);
});

test("pause and resume send the switch commands and return its reading", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    // Read-back semantics: pausing reads paused, resuming reads running.
    return cmd === "resume" ? false : true;
  });
  expect(await pauseDrive("/drives/alpha")).toEqual({ ok: true, value: true });
  expect(await resumeDrive("/drives/alpha")).toEqual({ ok: true, value: false });
  expect(seen).toEqual([
    { cmd: "pause", args: { driveDir: "/drives/alpha" } },
    { cmd: "resume", args: { driveDir: "/drives/alpha" } },
  ]);
});

test("listDrives sends no arguments and returns the state struct", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return { status: "nofile", drives: [], skipped: [] };
  });
  expect(await listDrives()).toEqual({ status: "nofile", drives: [], skipped: [] });
  expect(seen).toEqual([{ cmd: "list_drives", args: {} }]);
});

test("driveSettings returns configured bounds verbatim", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return {
      state: "configured",
      retained_bytes_quota: 0,
      max_admit_per_pass: 50,
      fetch_pass_budget_secs: null,
      max_mutation_wait_secs: null,
      open_timeout_secs: 45,
    };
  });
  expect(await driveSettings("/drives/alpha")).toEqual({
    state: "configured",
    retained_bytes_quota: 0,
    max_admit_per_pass: 50,
    fetch_pass_budget_secs: null,
    max_mutation_wait_secs: null,
    open_timeout_secs: 45,
  });
  expect(seen).toEqual([
    { cmd: "drive_settings", args: { driveDir: "/drives/alpha" } },
  ]);
});

test("the credential reference wrapper sends one drive dir and returns the observation verbatim", async () => {
  const reference = { backend: "os-store", account: "wyrd-drive-alpha" } as const;
  let seen: unknown = null;
  mockIPC((cmd, args) => {
    seen = { cmd, args };
    return reference;
  });
  expect(await driveCredentialReference("/drives/alpha")).toEqual(reference);
  expect(seen).toEqual({
    cmd: "drive_credential_reference",
    args: { driveDir: "/drives/alpha" },
  });
});

test("local-query rejections throw a transport error, never taxonomy", async () => {
  mockIPC(() => {
    throw { kind: "unavailable", detail: "no owner" };
  });
  // A rejection here is a shell bug, not an owner answer: even a
  // taxonomy-shaped payload throws instead of masquerading as one.
  // The mock stands in for the transport; the backend never
  // rejects these commands with the taxonomy.
  const seen = await listDrives().then(
    () => null,
    (error: unknown) => error,
  );
  expect(seen).toBeInstanceOf(IpcTransportError);
});

test("provisioning wrappers send one args object per command", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return {
      result: { result: "completed", detail: "ready" },
      observed: { status: "nofile", drives: [], skipped: [] },
    };
  });
  const created = await provisionCreate({
    name: "alpha",
    driveDir: "/drives/alpha",
    relays: ["wss://relay.example"],
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    mode: "vault",
    noService: false,
  });
  expect(created.observed.status).toBe("nofile");
  const joined = await provisionJoin({
    name: "beta",
    driveDir: "/drives/beta",
    relays: [],
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    invitationFile: "/tmp/invite.sealed",
    mode: "vault",
    noService: true,
  });
  expect(joined.result.result).toBe("completed");
  const left = await provisionLeave({
    driveDir: "/drives/alpha",
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    acknowledged: true,
  });
  expect(left.result.result).toBe("completed");
  const removed = await provisionDelete({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    acknowledged: true,
  });
  expect(removed.result.result).toBe("completed");
  expect(seen).toEqual([
    {
      cmd: "provision_create",
      args: {
        args: {
          name: "alpha",
          driveDir: "/drives/alpha",
          relays: ["wss://relay.example"],
          identityFile: "/keys/identity",
          passphraseFile: "/keys/passphrase",
          mode: "vault",
          noService: false,
        },
      },
    },
    {
      cmd: "provision_join",
      args: {
        args: {
          name: "beta",
          driveDir: "/drives/beta",
          relays: [],
          identityFile: "/keys/identity",
          passphraseFile: "/keys/passphrase",
          invitationFile: "/tmp/invite.sealed",
          mode: "vault",
          noService: true,
        },
      },
    },
    {
      cmd: "provision_leave",
      args: {
        args: {
          driveDir: "/drives/alpha",
          identityFile: "/keys/identity",
          passphraseFile: "/keys/passphrase",
          acknowledged: true,
        },
      },
    },
    {
      cmd: "provision_delete",
      args: {
        args: {
          driveDir: "/drives/alpha",
          credentialBackend: "os-store",
          credentialAccount: "wyrd-drive-alpha",
          acknowledged: true,
        },
      },
    },
  ]);
});

test("drive export sends the drive, destination, and credential reference", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return {
      result: { result: "completed", detail: "ready" },
      observed: { status: "nofile", drives: [], skipped: [] },
    };
  });
  const exported = await driveExport({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    out: "/tmp/plain-tree",
  });
  expect(exported.result.result).toBe("completed");
  expect(seen).toEqual([
    {
      cmd: "drive_export",
      args: {
        args: {
          driveDir: "/drives/alpha",
          credentialBackend: "os-store",
          credentialAccount: "wyrd-drive-alpha",
          out: "/tmp/plain-tree",
        },
      },
    },
  ]);
});

test("member wrappers send one args object per command", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return {
      result: { result: "completed", detail: "ready" },
      observed: { status: "nofile", drives: [], skipped: [] },
    };
  });
  const removed = await provisionRemove({
    driveDir: "/drives/alpha",
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    device: "a".repeat(64),
    acknowledged: false,
  });
  expect(removed.result.result).toBe("completed");
  const rotated = await provisionRotate({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
  });
  expect(rotated.result.result).toBe("completed");
  const handedOver = await provisionSetOwner({
    driveDir: "/drives/alpha",
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    device: "c".repeat(64),
  });
  expect(handedOver.result.result).toBe("completed");
  const roster = await provisionMemberRead({
    driveDir: "/drives/alpha",
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    view: "list",
  });
  expect(roster.result.result).toBe("completed");
  expect(seen).toEqual([
    {
      cmd: "provision_remove",
      args: {
        args: {
          driveDir: "/drives/alpha",
          identityFile: "/keys/identity",
          passphraseFile: "/keys/passphrase",
          device: "a".repeat(64),
          acknowledged: false,
        },
      },
    },
    {
      cmd: "provision_rotate",
      args: {
        args: {
          driveDir: "/drives/alpha",
          credentialBackend: "os-store",
          credentialAccount: "wyrd-drive-alpha",
        },
      },
    },
    {
      cmd: "provision_set_owner",
      args: {
        args: {
          driveDir: "/drives/alpha",
          identityFile: "/keys/identity",
          passphraseFile: "/keys/passphrase",
          device: "c".repeat(64),
        },
      },
    },
    {
      cmd: "provision_member_read",
      args: {
        args: {
          driveDir: "/drives/alpha",
          identityFile: "/keys/identity",
          passphraseFile: "/keys/passphrase",
          view: "list",
        },
      },
    },
  ]);
});

test("provisioning wrappers send the store reference for os-store drives", async () => {  // Wire-agreement pin for the store backend: the camelCase keys
  // and the file-or-reference shapes below must match
  // `crates/wyrd-desktop/src/commands.rs` verbatim — types alone
  // do not prove the boundary agrees.
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return {
      result: { result: "completed", detail: "ok" },
      observed: { status: "nofile", drives: [], skipped: [] },
      membership: null,
    };
  });
  // A fresh store-backed create seeds from the input files.
  await provisionCreate({
    name: "alpha",
    driveDir: "/drives/alpha",
    relays: [],
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    mode: "vault",
    noService: false,
  });
  // A converged store-backed join names only the item.
  await provisionJoin({
    name: "beta",
    driveDir: "/drives/beta",
    relays: [],
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-beta",
    invitationFile: "/tmp/invite.sealed",
    mode: "vault",
    noService: true,
  });
  await provisionLeave({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    acknowledged: true,
  });
  await provisionReconfigure({
    driveDir: "/drives/alpha",
    relays: [],
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    mode: "vault",
    noService: true,
  });
  await driveUnlock({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    passphrase: "hunter2-hunter2",
  });
  expect(seen).toEqual([
    {
      cmd: "provision_create",
      args: {
        args: {
          name: "alpha",
          driveDir: "/drives/alpha",
          relays: [],
          identityFile: "/keys/identity",
          passphraseFile: "/keys/passphrase",
          credentialBackend: "os-store",
          credentialAccount: "wyrd-drive-alpha",
          mode: "vault",
          noService: false,
        },
      },
    },
    {
      cmd: "provision_join",
      args: {
        args: {
          name: "beta",
          driveDir: "/drives/beta",
          relays: [],
          credentialBackend: "os-store",
          credentialAccount: "wyrd-drive-beta",
          invitationFile: "/tmp/invite.sealed",
          mode: "vault",
          noService: true,
        },
      },
    },
    {
      cmd: "provision_leave",
      args: {
        args: {
          driveDir: "/drives/alpha",
          credentialBackend: "os-store",
          credentialAccount: "wyrd-drive-alpha",
          acknowledged: true,
        },
      },
    },
    {
      cmd: "provision_reconfigure",
      args: {
        args: {
          driveDir: "/drives/alpha",
          relays: [],
          credentialBackend: "os-store",
          credentialAccount: "wyrd-drive-alpha",
          mode: "vault",
          noService: true,
        },
      },
    },
    {
      cmd: "drive_unlock",
      args: {
        args: {
          driveDir: "/drives/alpha",
          credentialBackend: "os-store",
          credentialAccount: "wyrd-drive-alpha",
          passphrase: "hunter2-hunter2",
        },
      },
    },
  ]);
});

test("externalDrives sends no arguments and returns the discovery state", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return { status: "ready", drives: [] };
  });
  const state = await externalDrives();
  expect(state.status).toBe("ready");
  expect(state.drives).toEqual([]);
  expect(seen).toEqual([{ cmd: "external_drives", args: {} }]);
});

test("onboarding wrappers send paths-only args plus the stdin-pipe passphrase", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    if (cmd === "onboarding_defaults") {
      return {
        identity_file: "/k/identity",
        passphrase_file: "/k/passphrase",
        identity_exists: false,
        passphrase_exists: false,
      };
    }
    return {
      result: { result: "completed", detail: "ok", passphrase: null },
      defaults: {
        identity_file: "/k/identity",
        passphrase_file: "/k/passphrase",
        identity_exists: true,
        passphrase_exists: true,
      },
    };
  });
  const defaults = await onboardingDefaults();
  expect(defaults.identity_exists).toBe(false);
  // new-passphrase sends nothing but the command: writes nothing.
  await onboardingNewPassphrase();
  // commit sends paths plus the passphrase text (stdin pipe, never argv).
  await onboardingCommit({
    identityFile: "/k/identity",
    passphraseFile: "/k/passphrase",
    passphrase: "abcd6e-789abc-d6e789-abcd6e",
  });
  // verify sends paths only, never contents; adopt records the
  // verified pair so the gate resolves it after the session.
  await onboardingVerify({ identityFile: "/k/identity", passphraseFile: "/k/passphrase" });
  await onboardingAdopt({ identityFile: "/k/identity", passphraseFile: "/k/passphrase" });
  await revealInFolder("/k/identity");
  expect(seen).toEqual([
    { cmd: "onboarding_defaults", args: {} },
    { cmd: "onboarding_new_passphrase", args: {} },
    {
      cmd: "onboarding_commit",
      args: {
        args: {
          identityFile: "/k/identity",
          passphraseFile: "/k/passphrase",
          passphrase: "abcd6e-789abc-d6e789-abcd6e",
        },
      },
    },
    {
      cmd: "onboarding_verify",
      args: { args: { identityFile: "/k/identity", passphraseFile: "/k/passphrase" } },
    },
    {
      cmd: "onboarding_adopt",
      args: { args: { identityFile: "/k/identity", passphraseFile: "/k/passphrase" } },
    },
    { cmd: "reveal_in_folder", args: { args: { path: "/k/identity" } } },
  ]);
});

test("applySettings sends one drive plus one sparse update", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return {
      result: { result: "applied", detail: "settings applied" },
      observed: {
        state: "configured",
        retained_bytes_quota: null,
        max_admit_per_pass: 64,
        fetch_pass_budget_secs: null,
        max_mutation_wait_secs: null,
        open_timeout_secs: 30,
      },
    };
  });
  const report = await applySettings("/drives/alpha", {
    set: { max_admit_per_pass: 64 },
    clear: ["open_timeout_secs"],
  });
  expect(report.result).toEqual({ result: "applied", detail: "settings applied" });
  expect(seen).toEqual([
    {
      cmd: "drive_settings_write",
      args: {
        driveDir: "/drives/alpha",
        update: { set: { max_admit_per_pass: 64 }, clear: ["open_timeout_secs"] },
      },
    },
  ]);
});

test("diagnosticsLevel reads the persisted level with no drive identity", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  const persisted = {
    state: "configured",
    level: "detailed",
    explicit: true,
    path: "/x/settings.json",
  } as const;
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return persisted;
  });
  expect(await diagnosticsLevel()).toEqual(persisted);
  expect(seen).toEqual([{ cmd: "diagnostics_level", args: {} }]);
});

test("diagnosticsSet forwards the level and drive, keeping refusals typed", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    if (cmd === "diagnostics_set") {
      throw { kind: "refused", code: "DiagnosticsMirror", message: "no app-group container" };
    }
    return "detailed";
  });
  const result = await diagnosticsSet("/drives/alpha", "detailed");
  expect(result).toEqual({
    ok: false,
    error: {
      kind: "refused",
      code: "DiagnosticsMirror",
      message: "no app-group container",
    },
  });
  expect(seen).toEqual([
    {
      cmd: "diagnostics_set",
      args: { driveDir: "/drives/alpha", level: "detailed" },
    },
  ]);
});

test("diagnosticsExport sends no arguments and returns the local state", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  const report = {
    state: "written",
    path: "/tmp/wyrd-diagnostics-ab.json",
    records: 3,
    generated_at: 1_700_000_000,
  } as const;
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return report;
  });
  expect(await diagnosticsExport()).toEqual(report);
  expect(seen).toEqual([{ cmd: "diagnostics_export", args: {} }]);
});

test("diagnosticsSocketResolution is a local query with no drive identity", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  const report = { state: "absent" } as const;
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return report;
  });
  expect(await diagnosticsSocketResolution()).toEqual(report);
  expect(seen).toEqual([{ cmd: "diagnostics_socket_resolution", args: {} }]);
});

test("finderIntegration is a local query with no drive identity", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return "unprovisioned";
  });
  expect(await finderIntegration()).toBe("unprovisioned");
  expect(seen).toEqual([{ cmd: "finder_integration", args: {} }]);
});

test("roster sends the drive and returns the projection verbatim", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  const payload = {
    observed_at: 1700000000,
    status: "Known" as const,
    viewer: {
      device_id: "a".repeat(64),
      can_invite: true,
      can_remove: true,
      can_transfer: true,
      can_delete: true,
    },
    entries: [],
  };
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return payload;
  });
  expect(await roster("/drives/alpha")).toEqual({ ok: true, value: payload });
  expect(seen).toEqual([{ cmd: "roster", args: { driveDir: "/drives/alpha" } }]);
});

test("record and dismiss send the ledger device plus out path and label", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    if (cmd === "record_invitation") return ["b".repeat(64), 1700000001];
    return true;
  });
  expect(await recordInvitation("/drives/alpha", "b".repeat(64), "/tmp/invite.sealed", "field")).toEqual({
    ok: true,
    value: ["b".repeat(64), 1700000001],
  });
  expect(await dismissInvitation("/drives/alpha", "b".repeat(64))).toEqual({
    ok: true,
    value: true,
  });
  expect(seen).toEqual([
    {
      cmd: "record_invitation",
      args: {
        driveDir: "/drives/alpha",
        device: "b".repeat(64),
        outPath: "/tmp/invite.sealed",
        label: "field",
      },
    },
    { cmd: "dismiss_invitation", args: { driveDir: "/drives/alpha", device: "b".repeat(64) } },
  ]);
});

test("driveUnlock sends the passphrase in args, driveLock names the drive", async () => {
  const seen: Array<{ cmd: string; args: unknown }> = [];
  mockIPC((cmd, args) => {
    seen.push({ cmd, args });
    return {
      result: { result: "completed", detail: "owner answering" },
      observed: { status: "nofile", drives: [], skipped: [] },
      membership: null,
    };
  });
  const unlocked = await driveUnlock({
    driveDir: "/drives/alpha",
    identityFile: "/keys/identity",
    passphrase: "hunter2-hunter2",
  });
  expect(unlocked.result.result).toBe("completed");
  const locked = await driveLock({ driveDir: "/drives/alpha" });
  expect(locked.result.result).toBe("completed");
  expect(seen).toEqual([
    {
      cmd: "drive_unlock",
      args: {
        args: {
          driveDir: "/drives/alpha",
          identityFile: "/keys/identity",
          passphrase: "hunter2-hunter2",
        },
      },
    },
    {
      cmd: "drive_lock",
      args: { args: { driveDir: "/drives/alpha" } },
    },
  ]);
});
