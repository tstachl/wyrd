// Fixture checks for the result-shape mirrors (`./results.ts`).
// Fixture values are copied from the Rust test
// `result_shapes_serialize_verbatim` in
// `crates/wyrd-desktop/src/commands.rs` — they pin the JSON the
// backend produces, not a second implementation of it. Tuples
// arrive as arrays, enums stay externally tagged, `Option` arrives
// as `null`.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";
import type {
  Diagnostics,
  DiagnosticsExport,
  ExternalDrivesState,
  FinderIntegration,
  ProvisionReport,
  ProvisionResult,
  Served,
  SocketResolution,
  WireAttr,
  WireDiagnosticLevel,
  WireDirEntry,
  WireFreshness,
  WireMutationError,
  WireMutationKind,
  WireMutationOutcome,
  WireNode,
  WireParentToken,
  WirePolicyStatus,
} from "./results.js";

function singleKey(value: object): string {
  const keys = Object.keys(value);
  if (keys.length !== 1) throw new Error("expected a singly-tagged enum");
  return keys[0] as string;
}

// App-wide diagnostics fixtures, copied from the Rust test
// `diagnostics_shapes_serialize_verbatim` in `commands/mod.rs`.
test("diagnostics level is a closed bare lowercase string", () => {
  const level: WireDiagnosticLevel = "detailed";
  expect(level).toBe("detailed");
});

test("finder integration is a closed bare lowercase string", () => {
  const states: FinderIntegration[] = [
    "provisioned",
    "team-signed",
    "unprovisioned",
    "not-applicable",
  ];
  expect(states).toEqual(["provisioned", "team-signed", "unprovisioned", "not-applicable"]);
});

test("local bundle export result is internally tagged", () => {
  const written: DiagnosticsExport = {
    state: "written",
    path: "/tmp/wyrd-diagnostics-ab.json",
    records: 3,
    generated_at: 1_700_000_000,
  };
  const failed: DiagnosticsExport = { state: "failed", reason: "no temp dir" };
  expect(written.state).toBe("written");
  expect(failed.state).toBe("failed");
});

// Copied from `result_shapes_serialize_verbatim` in commands/mod.rs.
// Resolution carries only deployment facts, never secret material.
test("socket resolution is internally tagged with deployment facts", () => {
  const resolved: SocketResolution = {
    state: "resolved",
    group: "team.group.md.enesis.wyrd",
    container: "/Users/me/Group Containers/g",
    socket_path: "/Users/me/Group Containers/g/Sockets/399a8bbca022f440.sock",
    drive_id: "a".repeat(64),
  };
  const unresolvable: SocketResolution = {
    state: "unresolvable",
    group: "team.group.md.enesis.wyrd",
    container: null,
    socket_path: null,
    drive_id: "a".repeat(64),
    failure_class: "aliasMissing",
  };
  const absent: SocketResolution = { state: "absent" };
  expect(Object.keys(resolved).sort()).toEqual([
    "container",
    "drive_id",
    "group",
    "socket_path",
    "state",
  ]);
  expect(
    unresolvable.state === "unresolvable" ? unresolvable.failure_class : null,
  ).toBe("aliasMissing");
  expect(absent.state).toBe("absent");
  const json = JSON.stringify([resolved, unresolvable, absent]);
  for (const forbidden of ["passphrase", "ciphertext", "identity", "content"]) {
    expect(json).not.toContain(forbidden);
  }
});

test("persisted diagnostics view is internally tagged", () => {
  const configured: Diagnostics = {
    state: "configured",
    level: "detailed",
    explicit: true,
    path: "/x/settings.json",
  };
  expect(configured.state).toBe("configured");
  expect(configured.explicit).toBe(true);
  const nofile: Diagnostics = { state: "nofile", path: "/x/settings.json" };
  const unreadable: Diagnostics = { state: "unreadable", reason: "parse settings.json" };
  expect(nofile.state).toBe("nofile");
  expect(unreadable.state).toBe("unreadable");
});

// First-run discovery fixtures, copied from the Rust test
// `local_query_shapes_serialize_verbatim` in `commands/mod.rs`.
test("external drive discovery flattens the status and keeps null facts", () => {
  const ready: ExternalDrivesState = {
    status: "ready",
    drives: [
      {
        name: "outside",
        source: "alias",
        drive_dir: null,
        drive_id: "ab".repeat(32),
        reachable: true,
      },
    ],
  };
  expect(ready.status).toBe("ready");
  expect(ready.drives[0]?.drive_dir).toBeNull();
  expect(ready.drives[0]?.source).toBe("alias");
  const unreadable: ExternalDrivesState = {
    status: "unreadable",
    reason: "drive registry: parse /x/drives.json",
    drives: [],
  };
  expect(unreadable.status).toBe("unreadable");
  expect(unreadable.drives).toEqual([]);
});

test("served node: tuple array with an externally tagged node", () => {
  const served: Served<WireNode> = [
    { File: { size: 11, executable: false, chunks: ["9be2"], identity: "ab".repeat(32) } },
    3, 7,
  ];
  expect(Array.isArray(served)).toBe(true);
  expect(served).toHaveLength(3);
  expect(singleKey(served[0])).toBe("File");
  expect(served[1]).toBe(3);
  expect(served[2]).toBe(7);
});

test("served attr keeps snake_case fields", () => {
  const served: Served<WireAttr> = [
    { kind: "File", size: 11, executable: false, identity: null },
    3, 7,
  ];
  expect(served[0].kind).toBe("File");
});

test("directory entries nest tagged nodes", () => {
  const served: Served<WireDirEntry[]> = [
    [
      {
        name: "notes.txt",
        node: { File: { size: 11, executable: false, chunks: ["9be2"], identity: "ab".repeat(32) } },
      },
    ],
    3, 7,
  ];
  expect(served[0][0]?.name).toBe("notes.txt");
  expect(singleKey(served[0][0]?.node ?? {})).toBe("File");
});

test("file bytes arrive as a number array", () => {
  const served: Served<number[]> = [[104, 105], 3, 7];
  expect(served[0]).toEqual([104, 105]);
});

test("freshness state stays externally tagged", () => {
  const freshness: WireFreshness = {
    state: { RetainedLastGood: { detail: "relay quiet" } },
    revision: 9,
    generation: 4,
    published_unix_secs: 1_700_000_000,
  };
  expect(singleKey(freshness.state as object)).toBe("RetainedLastGood");
});

test("parent token is plain data", () => {
  const token: WireParentToken = { instance: 2, counter: 5 };
  expect(token).toEqual({ instance: 2, counter: 5 });
});

test("setattrs keeps absent fields as null", () => {
  const kind: WireMutationKind = {
    SetAttrs: { path: "notes.txt", size: null, executable: true, base: null },
  };
  const inner = (kind as { SetAttrs: Record<string, unknown> })["SetAttrs"];
  expect(inner["size"]).toBeNull();
  expect(inner["executable"]).toBe(true);
  expect(inner["base"]).toBeNull();
});

test("outcomes stay tagged; Done is bare", () => {
  const created: WireMutationOutcome = {
    Created: { size: 11, executable: false, chunks: ["9be2"] },
  };
  expect(singleKey(created as object)).toBe("Created");
  const done: WireMutationOutcome = "Done";
  expect(done).toBe("Done");
});

test("reconcile absence is null, never a refusal shape", () => {
  const absent: Served<WireNode> | null = null;
  expect(absent).toBeNull();
});

test("policy status rides the tuple envelope with bare policy strings", () => {
  const status: Served<WirePolicyStatus> = [
    {
      files: [{ path: "notes.txt", policy: "PINNED", presence: "PRESENT" }],
      conflicts: ["duel.txt"],
      dirs: 2,
      symlinks_skipped: 1,
      complete: false,
    },
    3, 7,
  ];
  expect(status[0].files[0]?.policy).toBe("PINNED");
  expect(status[0].complete).toBe(false);
  expect(status[1]).toBe(3);
  expect(status[2]).toBe(7);
});

test("mutation errors keep code and message verbatim", () => {
  const error: WireMutationError = { code: "NotFound", message: "no such path" };
  expect(error).toEqual({ code: "NotFound", message: "no such path" });
});

// Fixtures for the local-query mirrors. Copied from the Rust test
// `local_query_shapes_serialize_verbatim` in
// `crates/wyrd-desktop/src/commands.rs` — they pin the JSON the
// backend produces, not a second implementation of it. Internally
// tagged enums carry their tag alongside flattened content.

import type {
  DriveAvailability,
  DriveSettingsState,
  DriveView,
  EnablementState,
  RecordedInvitation,
  RegistryState,
  ServiceState,
  SessionState,
  SettingsWriteReport,
  WireRoster,
} from "./results.js";

test("drive availability states stay tagged and distinct", () => {
  const available: DriveAvailability = { state: "available" };
  expect(available).toEqual({ state: "available" });
  const unavailable: DriveAvailability = {
    state: "unavailable",
    detail: "no owner",
  };
  expect(unavailable).toEqual({ state: "unavailable", detail: "no owner" });
  const unknown: DriveAvailability = {
    state: "unknown",
    detail: "no terminal answer",
  };
  expect(unknown).toEqual({ state: "unknown", detail: "no terminal answer" });
});

test("drive view carries facts plus the live verdict", () => {
  const drive: DriveView = {
    name: "alpha",
    drive_dir: "/drives/alpha",
    relays: ["wss://relay.example"],
    service: "drive-alpha",
    mode: "vault",
    mountpoint: null,
    availability: { state: "available" },
    service_state: {
      state: "running",
      detail: "the service manager reports the owner running",
    },
    enablement: {
      enablement: "enabled",
      detail: "login start recorded",
    },
    finder_domain: {
      state: "pending",
      detail: 'Click Enable in Finder for "Wyrd - alpha".',
      url: null,
      name: "alpha",
    },
    session: {
      state: "unlocked",
      detail: "the owner answered this session — the drive is open",
    },
  };
  expect(drive).toEqual({
    name: "alpha",
    drive_dir: "/drives/alpha",
    relays: ["wss://relay.example"],
    service: "drive-alpha",
    mode: "vault",
    mountpoint: null,
    availability: { state: "available" },
    service_state: {
      state: "running",
      detail: "the service manager reports the owner running",
    },
    enablement: {
      enablement: "enabled",
      detail: "login start recorded",
    },
    finder_domain: {
      state: "pending",
      detail: 'Click Enable in Finder for "Wyrd - alpha".',
      url: null,
      name: "alpha",
    },
    session: {
      state: "unlocked",
      detail: "the owner answered this session — the drive is open",
    },
  });
});

test("session states stay tagged and distinct, managed drives carry null", () => {
  const unlocked: SessionState = {
    state: "unlocked",
    detail: "the owner answered this session — the drive is open",
  };
  expect(unlocked.state).toBe("unlocked");
  const locked: SessionState = {
    state: "locked",
    detail: "no owner serves and no service definition exists",
  };
  expect(locked.state).toBe("locked");
  const managed: SessionState | null = null;
  expect(managed).toBeNull();
});

test("service states distinguish the three unavailable causes", () => {
  const stopped: ServiceState = {
    state: "stopped",
    detail: "installed but stopped",
  };
  expect(stopped.state).toBe("stopped");
  const wedged: ServiceState = {
    state: "wedged",
    detail: "running but socket-absent",
  };
  expect(wedged.state).toBe("wedged");
  const notinstalled: ServiceState = {
    state: "notinstalled",
    detail: "no definition",
  };
  expect(notinstalled.state).toBe("notinstalled");
  const unsupported: ServiceState = {
    state: "unsupported",
    detail: "no managed service in this build",
  };
  expect(unsupported.state).toBe("unsupported");
  const unknown: ServiceState = {
    state: "unknown",
    detail: "the service manager did not answer",
  };
  expect(unknown.state).toBe("unknown");
});

test("enablement states pair with lifecycle states instead of merging", () => {
  const enabled: EnablementState = {
    enablement: "enabled",
    detail: "login start recorded",
  };
  expect(enabled.enablement).toBe("enabled");
  const disabled: EnablementState = {
    enablement: "disabled",
    detail: "no login start",
  };
  expect(disabled.enablement).toBe("disabled");
  const unknown: EnablementState = {
    enablement: "unknown",
    detail: "the manager did not answer",
  };
  expect(unknown.enablement).toBe("unknown");
});

test("registry states flatten the status without stutter", () => {
  const ready: RegistryState = {
    status: "ready",
    drives: [
      {
        name: "alpha",
        drive_dir: "/drives/alpha",
        relays: ["wss://relay.example"],
        service: "drive-alpha",
        mode: "vault",
        mountpoint: null,
        availability: { state: "available" },
        service_state: {
          state: "running",
          detail: "the service manager reports the owner running",
        },
        enablement: {
          enablement: "enabled",
          detail: "login start recorded",
        },
        finder_domain: {
          state: "pending",
          detail: 'Click Enable in Finder for "Wyrd - alpha".',
          url: null,
          name: "alpha",
        },
        session: {
          state: "unlocked",
          detail: "the owner answered this session — the drive is open",
        },
      },
    ],
    skipped: ['entry "bad": key "bad" does not match entry name "other"'],
  };
  expect(ready.status).toBe("ready");
  expect(ready.drives).toHaveLength(1);
  const nofile: RegistryState = { status: "nofile", drives: [], skipped: [] };
  expect(nofile).toEqual({ status: "nofile", drives: [], skipped: [] });
  const unreadable: RegistryState = {
    status: "unreadable",
    reason: "registry /x/drives.json is version 2, this shell reads 1",
    drives: [],
    skipped: [],
  };
  expect(unreadable.reason).toContain("version 2");
});

test("drive settings distinguish configured from unknown", () => {
  const configured: DriveSettingsState = {
    state: "configured",
    retained_bytes_quota: 0,
    max_admit_per_pass: 50,
    fetch_pass_budget_secs: null,
    max_mutation_wait_secs: null,
    open_timeout_secs: 45,
  };
  expect(configured).toEqual({
    state: "configured",
    retained_bytes_quota: 0,
    max_admit_per_pass: 50,
    fetch_pass_budget_secs: null,
    max_mutation_wait_secs: null,
    open_timeout_secs: 45,
  });
  const nosection: DriveSettingsState = { state: "nosection", path: "/x/settings.json" };
  expect(nosection).toEqual({ state: "nosection", path: "/x/settings.json" });
  const nofile: DriveSettingsState = { state: "nofile", path: "/x/settings.json" };
  expect(nofile).toEqual({ state: "nofile", path: "/x/settings.json" });
  const unreadable: DriveSettingsState = {
    state: "unreadable",
    reason: "settings /x/settings.json is version 2, this shell reads 1",
  };
  expect(unreadable.reason).toContain("version 2");
});

test("provisioning report pairs the outcome with the observation", () => {
  // Copied from the Rust test `provision_report_serializes_verbatim`
  // in `crates/wyrd-desktop/src/commands.rs` — pins the JSON the
  // backend produces, not a second implementation of it.
  const ready: ProvisionReport = {
    result: {
      result: "completed",
      detail: "drive alpha verified available (socket /drives/alpha/owner.sock)",
    },
    observed: { status: "nofile", drives: [], skipped: [] },
    membership: { epoch: 2, known_members: 1 },
  };
  expect(ready.result.result).toBe("completed");
  expect(ready.observed.status).toBe("nofile");
  expect(ready.membership).toEqual({ epoch: 2, known_members: 1 });
  const busy: ProvisionReport = {
    result: { result: "busy", drive_dir: "/drives/alpha" },
    observed: { status: "nofile", drives: [], skipped: [] },
    membership: null,
  };
  expect(busy.result).toEqual({ result: "busy", drive_dir: "/drives/alpha" });
  expect(busy.membership).toBeNull();
  const failed: ProvisionResult = {
    result: "expectedfailure",
    detail: "error: drive alpha registered but unavailable: verify-socket",
  };
  expect(failed.result).toBe("expectedfailure");
  // Exit 79 is a named outcome from the code alone: a bootstrap
  // whose owner socket was not observed, where a macOS consent
  // wait may still be open. The detail stays opaque.
  const pending: ProvisionResult = {
    result: "permissionpending",
    detail: "drive alpha registered but unavailable: verify-socket: owner.sock never appeared",
  };
  expect(pending.result).toBe("permissionpending");
  // The restart-failure state carries both halves: what the
  // operation did and why the drive is down. Copied from the Rust
  // test `provision_report_serializes_verbatim` verbatim — the
  // shell branches its recovery on the tag, never on the text.
  const restartFailed: ProvisionResult = {
    result: "restartfailed",
    operation: "committed",
    detail: "connection refused; unlock the drive again to resume serving",
  };
  expect(restartFailed.result).toBe("restartfailed");
  if (restartFailed.result !== "restartfailed") throw new Error("narrow");
  expect(restartFailed.operation).toBe("committed");
});

// Onboarding mirrors. Source of truth: `report_serializes_verbatim`
// in `crates/wyrd-desktop/src/onboarding.rs` — pins the JSON the
// backend produces. The generated passphrase travels only in
// `new-passphrase` answers; every other success carries
// `passphrase: null`.

import type { KeyDefaults, OnboardingReport, OnboardingResult } from "./results.js";

test("onboarding report carries fresh existence with the outcome", () => {
  const generated: OnboardingReport = {
    result: { result: "completed", detail: "generated passphrase ready for write-down", passphrase: "abcd6e-789abc-d6e789-abcd6e" },
    defaults: {
      identity_file: "/k/identity",
      passphrase_file: "/k/passphrase",
      identity_exists: false,
      passphrase_exists: false,
      usable: true,
    },
  };
  expect(generated.result.result).toBe("completed");
  if (generated.result.result !== "completed") throw new Error("narrow");
  expect(generated.result.passphrase).toBe("abcd6e-789abc-d6e789-abcd6e");
  expect(generated.defaults.identity_exists).toBe(false);
  const committed: OnboardingReport = {
    result: { result: "completed", detail: "ok", passphrase: null },
    defaults: {
      identity_file: "/k/identity",
      passphrase_file: "/k/passphrase",
      identity_exists: true,
      passphrase_exists: true,
      usable: true,
    },
  };
  if (committed.result.result !== "completed") throw new Error("narrow");
  expect(committed.result.passphrase).toBeNull();
  expect(committed.defaults.identity_exists).toBe(true);
  const refused: OnboardingResult = {
    result: "expectedfailure",
    detail: "credential file /k/identity already exists: refusing to overwrite (choose Repair to inspect it)",
  };
  expect(refused.result).toBe("expectedfailure");
  if (refused.result !== "expectedfailure") throw new Error("narrow");
  expect(refused.detail).toContain("refusing to overwrite");
});

test("key defaults separate intended paths from actual files", () => {
  const intended: KeyDefaults = {
    identity_file: "/k/identity",
    passphrase_file: "/k/passphrase",
    identity_exists: false,
    passphrase_exists: false,
    usable: true,
  };
  expect(intended.identity_exists).toBe(false);
  // Created-vs-backed-up stays explicit: existence is the only
  // signal, and showing a path never claims a backup exists.
  const unusable: KeyDefaults = {
    identity_file: "",
    passphrase_file: "",
    identity_exists: false,
    passphrase_exists: false,
    usable: false,
  };
  expect(unusable.usable).toBe(false);
});

test("settings write report pairs the outcome with the observation", () => {
  // Copied from the Rust test `settings_write_report_serialize_verbatim`
  // in `crates/wyrd-desktop/src/commands.rs` — pins the JSON the
  // backend produces, not a second implementation of it.
  const applied: SettingsWriteReport = {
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
  expect(applied.result.result).toBe("applied");
  expect(applied.observed.state).toBe("configured");
  const conflict: SettingsWriteReport = {
    result: { result: "conflict", reason: "changed under" },
    observed: { state: "nosection", path: "/x/settings.json" },
  };
  expect(conflict.result).toEqual({ result: "conflict", reason: "changed under" });
  // Exit 4 lands committed-but-unverified: never a refusal, paired
  // with the fresh re-read. Mirrors the `unverified` row in the
  // Rust `settings_write_report_serializes_verbatim` test.
  const unverified: SettingsWriteReport = {
    result: { result: "unverified", reason: "verification read failed" },
    observed: { state: "nosection", path: "/x/settings.json" },
  };
  expect(unverified.result).toEqual({ result: "unverified", reason: "verification read failed" });
});

// Roster mirrors. Source of truth: `roster_shapes_serialize_verbatim`
// in `crates/wyrd-desktop/src/commands.rs` — pins the JSON the
// backend produces. Roles and roster status are bare strings, never
// tagged objects; `invited_at`/`label` absent from an uninvited row
// arrive as `null`, never dropped; the record answer is a tuple
// array; the dismiss answer is a bare boolean.
test("roster carries the viewer, bare role strings, and nullable ledger fields", () => {
  const roster: WireRoster = {
    observed_at: 1700000000,
    status: "Known",
    viewer: {
      device_id: "a".repeat(64),
      can_invite: true,
      can_remove: true,
      can_transfer: true,
      can_delete: true,
    },
    entries: [
      {
        device_id: "a".repeat(64),
        role: "Owner",
        invited_from_here: false,
        invited_at: null,
        label: "alpha",
      },
      {
        device_id: "b".repeat(64),
        role: "Member",
        invited_from_here: true,
        invited_at: 1700000001,
        label: null,
      },
    ],
  };
  expect(roster.status).toBe("Known");
  expect(roster.entries).toHaveLength(2);
  expect(roster.entries[0]?.role).toBe("Owner");
  expect(roster.entries[1]?.invited_at).toBe(1700000001);
  const recorded: RecordedInvitation = ["b".repeat(64), 1700000001];
  expect(Array.isArray(recorded)).toBe(true);
  expect(recorded[1]).toBe(1700000001);
  const dismissed: boolean = false;
  expect(dismissed).toBe(false);
});
