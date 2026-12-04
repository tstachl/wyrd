// Wording pins for the view helpers (`./format.ts`). Display
// text is a contract with the acceptance criterion — a person
// reads these states — so the labels pin here, not in components.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";
import {
  availabilityLabel,
  baseDirFromIdentity,
  boundLabel,
  connectionTile,
  createBlockersFor,
  credentialModeFor,
  describePolicyCounts,
  describeProvisionResult,
  devicesTile,
  deviceDisplayName,
  deviceRoleLabel,
  divergenceAttention,
  divergenceBranchLabel,
  divergenceVerdict,
  driveFactLine,
  driveNameValid,
  driveNeedsAttention,
  driveRunState,
  folderNameFromPath,
  formatBoundValue,
  formatByteSize,
  formatObservedAge,
  formatPublicationAge,
  formatRetentionLine,
  freshnessLabel,
  invitedLine,
  isFirstRun,
  joinBlockersFor,
  membershipSummary,
  neutralizeBidi,
  nextDriveDir,
  normalizeDriveName,
  observedRegistrySummary,
  parseBoundInput,
  parsePairingMaterial,
  plural,
  policyRefusalNote,
  provisionNotice,
  rosterLabelFor,
  shouldAdvanceAfterProvision,
  shouldRereadAfterProvision,
  shouldAdvanceAfterRemoval,
  standingNotices,
  restartKindFor,
  statusHero,
  syncTile,
  sessionLabel,
  settingsSurviveLock,
  SETTING_BOUNDS,
  shortId,
  sortDrivesByAttention,
  statusAttention,
  statusRunState,
  statusSummaryLine,
  storeAccountFor,
  SUGGESTED_RELAYS,
  suggestedDriveDirFor,
  validateBoundInput,
  withDevCliHint,
} from "./format.js";
import type { OverviewDriveFacts, StatusFacts } from "./format.js";
import type {
  CredentialReference,
  DriveView,
  ProvisionReport,
  RegistryState,
} from "$lib/ipc/results.js";

test("credential mode follows observation and keeps the fallback only when unknown", () => {
  const store: CredentialReference = { backend: "os-store", account: "wyrd-drive-alpha" };
  const file: CredentialReference = {
    backend: "file",
    identityFile: "/keys/id",
    passphraseFile: "/keys/pass",
  };
  const unknown: CredentialReference = { backend: "unknown", reason: "no config" };

  expect(credentialModeFor(store, "file")).toBe("store");
  expect(credentialModeFor(file, "store")).toBe("file");
  expect(credentialModeFor(unknown, "store")).toBe("store");
  expect(credentialModeFor(unknown, "file")).toBe("file");
  expect(credentialModeFor(null, "store")).toBe("store");
});

test("observation ages are relative, local and never a sync time", () => {
  const now = Date.UTC(2026, 4, 1, 7, 8, 9);
  expect(formatObservedAge(now, now)).toBe("Checked just now");
  expect(formatObservedAge(now - 12_000, now)).toBe("Checked 12 seconds ago");
  expect(formatObservedAge(now - 90_000, now)).toBe("Checked 1 minute ago");
  expect(formatObservedAge(now - 3 * 60_000, now)).toBe("Checked 3 minutes ago");
  expect(formatObservedAge(now - 2 * 3_600_000, now)).toBe("Checked 2 hours ago");
  expect(formatObservedAge(now - 26 * 3_600_000, now)).toBe("Checked 1 day ago");
  // A future stamp is clamped, never rendered as a negative age.
  expect(formatObservedAge(now + 5_000, now)).toBe("Checked just now");
});

test("publication ages are relative, local and unknown at zero", () => {
  const now = Date.UTC(2026, 4, 1, 7, 8, 9);
  const at = now / 1000;
  expect(formatPublicationAge(undefined, now)).toBe("not yet updated on this device");
  expect(formatPublicationAge(0, now)).toBe("not yet updated on this device");
  expect(formatPublicationAge(Number.NaN, now)).toBe("not yet updated on this device");
  // No "Updated" prefix: the row label already says "last updated".
  expect(formatPublicationAge(at, now)).toBe("just now");
  expect(formatPublicationAge(at - 12, now)).toBe("12 seconds ago");
  expect(formatPublicationAge(at - 90, now)).toBe("1 minute ago");
  expect(formatPublicationAge(at - 3 * 60, now)).toBe("3 minutes ago");
  expect(formatPublicationAge(at - 2 * 3_600, now)).toBe("2 hours ago");
  expect(formatPublicationAge(at - 26 * 3_600, now)).toBe("1 day ago");
  // A future publication is clamped, never a negative age.
  expect(formatPublicationAge(at + 5, now)).toBe("just now");
});

test("retention lines name drive data, a limit or no limit, never a disk figure", () => {
  expect(formatRetentionLine(undefined)).toBe("Not yet observed");
  expect(formatRetentionLine(null)).toBe("Not yet observed");
  expect(
    formatRetentionLine({ retained_bytes: 2 * 1024 ** 3, ceiling: 5 * 1024 ** 3 }),
  ).toBe("Using 2 GiB of 5 GiB");
  expect(formatRetentionLine({ retained_bytes: 1024 ** 3, ceiling: null })).toBe(
    "Using 1 GiB · no limit set",
  );
  expect(formatByteSize(1536)).toBe("1.5 KB");
  expect(formatByteSize(2 * 1024 ** 3)).toBe("2 GiB");
  expect(formatByteSize(Number.NaN)).toBe("unknown");
});

test("bidi controls cannot reorder display names, plurals stay grammatical", () => {
  const hostile = "\u202Ereversed\u202C label";
  expect(neutralizeBidi(hostile)).toBe("reversed label");
  expect(neutralizeBidi("bbbbbbbb")).toBe("bbbbbbbb");
  expect(
    deviceDisplayName({
      device_id: "f".repeat(64),
      role: "Member",
      invited_from_here: false,
      invited_at: null,
      label: hostile,
    }),
  ).toBe(
    "reversed label",
  );
  expect(plural(0, "carry", "carries")).toBe("0 carries");
  expect(plural(1, "carry", "carries")).toBe("1 carry");
  expect(plural(2, "outbox", "outboxes")).toBe("2 outboxes");
});

const overviewFacts: OverviewDriveFacts = {
  availability: "available",
  paused: false,
  connectedRelays: 5,
  totalRelays: 5,
  peers: 0,
  knownMembers: 1,
  stale: false,
};

test("drive cards name the folder, not a truncated path", () => {
  expect(folderNameFromPath("/drives/alpha")).toBe("alpha");
  expect(folderNameFromPath("/Users/t/drives/project-x/")).toBe("project-x");
  expect(folderNameFromPath("C:\\drives\\beta")).toBe("beta");
});

test("drive cards state observable run state and separate facts", () => {
  expect(driveRunState(overviewFacts)).toBe("Running");
  expect(driveRunState({ ...overviewFacts, paused: true })).toBe("Paused");
  expect(driveRunState({ ...overviewFacts, availability: "unavailable" })).toBe("Not running");
  expect(driveRunState(null)).toBe("Not yet observed");
  expect(driveFactLine(overviewFacts, 5)).toBe(
    "Connected to 5 of 5 relays · No other devices yet",
  );
  expect(driveFactLine(null, 3)).toBe("3 relays configured · Status not read this session");
  expect(driveFactLine({ ...overviewFacts, totalRelays: 0, connectedRelays: 0 }, 0)).toContain(
    "No relays connected at the last pass",
  );
});

test("only observed problems move a drive into the attention group", () => {
  expect(driveNeedsAttention(null)).toBe(false);
  expect(driveNeedsAttention(overviewFacts)).toBe(false);
  expect(driveNeedsAttention({ ...overviewFacts, paused: true })).toBe(true);
  expect(driveNeedsAttention({ ...overviewFacts, connectedRelays: 0 })).toBe(true);
  expect(driveNeedsAttention({ ...overviewFacts, stale: true })).toBe(true);
  const quiet = { name: "quiet", facts: overviewFacts };
  const busy = { name: "busy", facts: { ...overviewFacts, paused: true } };
  const middle = { name: "middle", facts: overviewFacts };
  expect(
    sortDrivesByAttention([quiet, busy, middle], (drive) => drive.facts).map((d) => d.name),
  ).toEqual(["busy", "quiet", "middle"]);
});

const baseFacts: StatusFacts = {
  availability: "available",
  paused: false,
  connectedRelays: 5,
  totalRelays: 5,
  knownMembers: 1,
  peers: 0,
  staleDetail: null,
  freshEmpty: true,
  localObjects: 0,
  retention: undefined,
};

test("the status summary is separate facts, never a green verdict", () => {
  expect(statusSummaryLine(baseFacts)).toBe(
    "Running · 5 of 5 relays connected · not shared with another device yet",
  );
  expect(statusRunState({ ...baseFacts, paused: true })).toBe("Paused");
  expect(statusRunState({ ...baseFacts, availability: "unavailable" })).toBe("Not running");
  expect(statusRunState({ ...baseFacts, availability: "unknown" })).toBe("State not yet observed");
  expect(
    statusSummaryLine({ ...baseFacts, knownMembers: 3, peers: 2 }),
  ).toBe("Running · 5 of 5 relays connected · 2 other devices connected at the last pass");
  expect(
    statusSummaryLine({ ...baseFacts, totalRelays: 0, connectedRelays: 0 }),
  ).toContain("no relays connected at the last pass");
});

test("attention appears only for observed problems", () => {
  expect(statusAttention(baseFacts)).toEqual([]);
  expect(statusAttention({ ...baseFacts, paused: true })).toContain(
    "Synchronization is paused. The drive is still running and can answer requests.",
  );
  expect(statusAttention({ ...baseFacts, connectedRelays: 0 })).toContain(
    "No relays connected at the last pass. Nothing can be exchanged with other devices until a relay is reachable.",
  );
  expect(statusAttention({ ...baseFacts, staleDetail: "relay quiet" })).toContain(
    "The served data is stale: relay quiet.",
  );
  expect(statusAttention({ ...baseFacts, availability: "unavailable" })).toContain(
    "The drive is not answering. Its last reported state is still shown below.",
  );
  // Near-limit is observed: a set ceiling and a count that reaches it.
  const near = "This drive is close to its storage limit. Wyrd will refuse new drive data when the limit is reached.";
  expect(
    statusAttention({
      ...baseFacts,
      retention: { retained_bytes: 950, ceiling: 1000 },
    }),
  ).toContain(near);
  // No limit, no count, or an old writer with no accountant adds nothing.
  expect(
    statusAttention({ ...baseFacts, retention: { retained_bytes: 950, ceiling: null } }),
  ).toEqual([]);
  expect(statusAttention({ ...baseFacts, retention: null })).toEqual([]);
  expect(
    statusAttention({
      ...baseFacts,
      retention: { retained_bytes: 100, ceiling: 1000 },
    }),
  ).toEqual([]);
});

test("a drive with one member, no peers and no data is a first run", () => {
  expect(isFirstRun(baseFacts)).toBe(true);
  expect(isFirstRun({ ...baseFacts, knownMembers: 2 })).toBe(false);
  expect(isFirstRun({ ...baseFacts, peers: 1 })).toBe(false);
  expect(isFirstRun({ ...baseFacts, freshEmpty: false })).toBe(false);
});

test("short ids keep short values whole", () => {
  expect(shortId("9be2")).toBe("9be2");
  expect(shortId("9be2c4d6e8f0a2b4c6d8")).toBe("9be2c4d6…");
});

test("freshness names currency, never convergence or health", () => {
  expect(freshnessLabel("FreshEmpty")).toBe("Current (empty)");
  expect(freshnessLabel("FreshNonEmpty")).toBe("Current");
  expect(
    freshnessLabel({ RetainedLastGood: { detail: "relay quiet" } }),
  ).toBe("Last good copy — stale: relay quiet");
});

test("reachability never claims what transport alone cannot prove", () => {
  expect(availabilityLabel({ state: "available" })).toBe("Available");
  expect(availabilityLabel({ state: "unavailable", detail: "no owner" })).toBe(
    "Unavailable — no owner",
  );
  expect(availabilityLabel({ state: "unknown", detail: "no terminal answer" })).toBe(
    "Unknown — no terminal answer",
  );
});

test("session gate names the per-session posture, managed drives render nothing", () => {
  expect(sessionLabel(null)).toBeNull();
  expect(sessionLabel({ state: "unlocked", detail: "open" })).toBe(
    "Unlocked for this session",
  );
  expect(sessionLabel({ state: "locked", detail: "needs passphrase" })).toBe(
    "Locked — needs passphrase",
  );
});

test("locked drives keep their local settings surfaces, everything else gates on the owner", () => {
  // Locked: configured bounds read from the settings file and the
  // identity-pair Leave card need no owner, so the settings tab
  // renders them instead of the unavailable overlay.
  expect(settingsSurviveLock({ state: "locked", detail: "needs passphrase" })).toBe(true);
  // Unlocked drives render settings through the available path.
  expect(settingsSurviveLock({ state: "unlocked", detail: "open" })).toBe(false);
  // Managed-down drives (no session gate) keep the overlay with
  // its Start/Reinstall recovery — file facts alone would bury it.
  expect(settingsSurviveLock(null)).toBe(false);
});

test("restart routing follows registry posture, never the view", () => {
  // Managed (no session gate): the shell restarts the service.
  expect(restartKindFor(null)).toBe("service");
  // Unlocked session: lock, then unlock with the typed passphrase —
  // one click can never restart without holding the secret.
  expect(restartKindFor({ state: "unlocked", detail: "open" })).toBe("session");
  // Locked or stopped: no owner runs, so saving is the whole
  // operation — values apply at the next start.
  expect(restartKindFor({ state: "locked", detail: "needs passphrase" })).toBe(null);
});

test("absent bounds stay unknown, never defaulted", () => {
  expect(boundLabel(null, "bytes")).toBe("Using Wyrd's default");
  expect(boundLabel(undefined, "bytes")).toBe("Using Wyrd's default");
  expect(boundLabel(0, "bytes")).toBe("0 bytes");
});

test("drive suggestions derive from the credential base, never guesses", () => {
  expect(baseDirFromIdentity("")).toBeNull();
  expect(baseDirFromIdentity("/keys/identity")).toBeNull();
  expect(baseDirFromIdentity("/a/keys/identity")).toBe("/a");
  expect(
    baseDirFromIdentity("/Users/t/Library/Application Support/Wyrd/keys/identity"),
  ).toBe("/Users/t/Library/Application Support/Wyrd");
  expect(
    baseDirFromIdentity("/home/t/.local/state/wyrd/keys/passphrase"),
  ).toBe("/home/t/.local/state/wyrd");
  expect(baseDirFromIdentity("/a/other/identity")).toBeNull();
  expect(baseDirFromIdentity("/a/keys/other")).toBeNull();
  expect(
    suggestedDriveDirFor("", "/a/keys/identity"),
  ).toBe("/a/drives/alpha");
  expect(
    suggestedDriveDirFor("beta", "/a/keys/identity"),
  ).toBe("/a/drives/beta");
  expect(suggestedDriveDirFor("beta", "")).toBeNull();
});

test("drive names format themselves into the registry token shape", () => {
  expect(normalizeDriveName("My Drive!")).toBe("my-drive");
  expect(normalizeDriveName("  Alpha--Beta  ")).toBe("alpha-beta");
  expect(normalizeDriveName("Éclair")).toBe("clair");
  expect(driveNameValid(normalizeDriveName("My Drive!"))).toBe(true);
  expect(driveNameValid("")).toBe(false);
  expect(driveNameValid("has space")).toBe(false);
  expect(driveNameValid("has_underscore")).toBe(false);
  // The registry reserves six characters for the service prefix.
  expect(normalizeDriveName("a".repeat(70)).length).toBe(58);
  expect(driveNameValid(normalizeDriveName("a".repeat(70)))).toBe(true);
});

test("store accounts derive one label per drive name", () => {
  expect(storeAccountFor("alpha")).toBe("wyrd-drive-alpha");
  expect(storeAccountFor("  beta-2  ")).toBe("wyrd-drive-beta-2");
  expect(storeAccountFor("")).toBe("wyrd-drive-alpha");
  expect(storeAccountFor("   ")).toBe("wyrd-drive-alpha");
});

test("the relay suggestion names the probed default set", () => {
  // The 2026-11-19 live policy probes picked these five (no auth on
  // gift-wrap reads, no payment, unrestricted writes, write accepted
  // and read back, 3/3 repeat consistency); the form pre-fills from
  // this constant, so the set pins here. A copy keeps RelayEditor
  // from mutating the shared list.
  expect(SUGGESTED_RELAYS).toEqual([
    "wss://relay.primal.net",
    "wss://relay.ditto.pub",
    "wss://purplerelay.com",
    "wss://relay.snort.social",
    "wss://offchain.pub",
  ]);
});

test("the suggestion follows the name while untouched", () => {
  // Untouched create follows the suggestion, including renames.
  expect(nextDriveDir(false, "", "/b/drives/alpha")).toBe("/b/drives/alpha");
  expect(nextDriveDir(false, "/b/drives/alpha", "/b/drives/project-x")).toBe(
    "/b/drives/project-x",
  );
  // Touched fields keep the operator's value, including clears.
  expect(nextDriveDir(true, "/custom/dir", "/b/drives/alpha")).toBe("/custom/dir");
  expect(nextDriveDir(true, "", "/b/drives/alpha")).toBe("");
  // No suggestion keeps whatever is there.
  expect(nextDriveDir(false, "/operator/kept", null)).toBe("/operator/kept");
});

test("the advance decision needs a clean exit and a naming observation", () => {
  const betaDrive = { name: "beta", drive_dir: "/drives/beta" } as DriveView;
  const named: ProvisionReport = {
    result: { result: "completed", detail: "wrote" },
    observed: { status: "ready", drives: [betaDrive], skipped: [] },
    membership: null,
  };
  // Clean exit plus ready observation naming the drive: advance.
  expect(shouldAdvanceAfterProvision(named, "/drives/beta")).toBe(true);
  // Any other registry state keeps the form.
  expect(shouldAdvanceAfterProvision(named, "/drives/gamma")).toBe(false);
  expect(
    shouldAdvanceAfterProvision(
      { ...named, observed: { status: "nofile", drives: [], skipped: [] } },
      "/drives/beta",
    ),
  ).toBe(false);
  expect(
    shouldAdvanceAfterProvision(
      { ...named, observed: { status: "unreadable", reason: "denied", drives: [], skipped: [] } },
      "/drives/beta",
    ),
  ).toBe(false);
  // A refused or uncertain outcome never advances, even where the
  // observation still names the drive — its reason stays on the form.
  // A restart failure is uncertain by construction: the operation
  // may have committed while the drive is down.
  for (const result of [
    { result: "expectedfailure", detail: "refused" },
    { result: "helddrive", detail: "held" },
    { result: "versionmismatch", detail: "mismatch" },
    { result: "busy", drive_dir: "/drives/beta" },
    { result: "unknown", detail: "torn" },
    { result: "restartfailed", operation: "committed", detail: "down; unlock the drive again" },
  ] as ProvisionReport["result"][]) {
    expect(shouldAdvanceAfterProvision({ ...named, result }, "/drives/beta")).toBe(false);
  }
});

test("only a completed but unobserved create gets one re-read", () => {
  const betaDrive = { name: "beta", drive_dir: "/drives/beta" } as DriveView;
  const completed: ProvisionReport = {
    result: { result: "completed", detail: "wrote" },
    observed: { status: "ready", drives: [betaDrive], skipped: [] },
    membership: null,
  };
  expect(shouldRereadAfterProvision(completed, "/drives/beta")).toBe(false);
  expect(
    shouldRereadAfterProvision(
      { ...completed, observed: { status: "nofile", drives: [], skipped: [] } },
      "/drives/beta",
    ),
  ).toBe(true);
  for (const result of [
    { result: "expectedfailure", detail: "refused" },
    { result: "helddrive", detail: "held" },
    { result: "busy", drive_dir: "/drives/beta" },
    { result: "versionmismatch", detail: "mismatch" },
    { result: "unknown", detail: "torn" },
    { result: "restartfailed", operation: "committed", detail: "down; unlock the drive again" },
  ] as ProvisionReport["result"][]) {
    expect(shouldRereadAfterProvision({ ...completed, result }, "/drives/beta")).toBe(false);
  }
});

const emptyRegistry: RegistryState = { status: "ready", drives: [], skipped: [] };

function report(result: ProvisionReport["result"], membership: ProvisionReport["membership"] = null): ProvisionReport {
  return { result, observed: emptyRegistry, membership };
}

test("the removal decision is the observation, never the exit code alone", () => {
  const drive = { name: "beta", drive_dir: "/drives/beta" } as DriveView;
  const listed: RegistryState = { status: "ready", drives: [drive], skipped: [] };
  const tip = { epoch: 4, known_members: 2 };
  const completed: ProvisionReport["result"] = { result: "completed", detail: "removed" };

  // Full delete: the ready registry must no longer name the drive dir.
  expect(
    shouldAdvanceAfterRemoval({ result: completed, observed: emptyRegistry, membership: null }, "/drives/beta", false),
  ).toBe(true);
  expect(
    shouldAdvanceAfterRemoval({ result: completed, observed: listed, membership: null }, "/drives/beta", false),
  ).toBe(false);
  // A still-listed drive with no tip is not a confirmed leave.
  expect(
    shouldAdvanceAfterRemoval({ result: completed, observed: listed, membership: null }, "/drives/beta", true),
  ).toBe(false);
  // Keep-local leave: local data stays registered; the owner's tip
  // answering alongside the still-listed drive is the confirmation.
  expect(
    shouldAdvanceAfterRemoval({ result: completed, observed: listed, membership: tip }, "/drives/beta", true),
  ).toBe(true);
  // A leave that removed the registry entry is not this path.
  expect(
    shouldAdvanceAfterRemoval({ result: completed, observed: emptyRegistry, membership: tip }, "/drives/beta", true),
  ).toBe(false);

  // An unreadable registry proves nothing either way.
  const unreadable: RegistryState = { status: "unreadable", reason: "denied", drives: [], skipped: [] };
  expect(shouldAdvanceAfterRemoval({ result: completed, observed: unreadable, membership: tip }, "/drives/beta", false)).toBe(false);
  expect(shouldAdvanceAfterRemoval({ result: completed, observed: unreadable, membership: tip }, "/drives/beta", true)).toBe(false);

  // A refusal, held drive, or uncertain outcome never advances even
  // where the observation would otherwise allow it. The report stays
  // visible with a way back; a no-op is never a finished removal.
  // Restart failure joins the uncertain class: the membership may
  // have changed while the drive is down.
  for (const result of [
    { result: "expectedfailure", detail: "refused" },
    { result: "helddrive", detail: "held" },
    { result: "versionmismatch", detail: "mismatch" },
    { result: "busy", drive_dir: "/drives/beta" },
    { result: "unknown", detail: "torn" },
    { result: "restartfailed", operation: "committed", detail: "down; unlock the drive again" },
  ] as ProvisionReport["result"][]) {
    expect(
      shouldAdvanceAfterRemoval({ result, observed: emptyRegistry, membership: tip }, "/drives/beta", false),
    ).toBe(false);
    expect(
      shouldAdvanceAfterRemoval({ result, observed: listed, membership: tip }, "/drives/beta", true),
    ).toBe(false);
  }
});

test("provisioning outcomes name the exit code without claiming state", () => {
  expect(describeProvisionResult(report({ result: "completed", detail: "wrote" }))).toContain(
    "Only the observation below says what happened",
  );
  expect(describeProvisionResult(report({ result: "expectedfailure", detail: "refused" }))).toContain(
    "Exit 2",
  );
  expect(describeProvisionResult(report({ result: "helddrive", detail: "held" }))).toContain(
    "not retried",
  );
  const pending = describeProvisionResult(
    report({ result: "permissionpending", detail: "owner.sock never appeared" }),
  );
  expect(pending).toContain("Waiting on the owner socket (exit 79)");
  expect(pending).toContain("registered but not verified");
  expect(pending).toContain("if macOS is asking for permission, accept the request");
  expect(describeProvisionResult(report({ result: "busy", drive_dir: "/d/alpha" }))).toContain(
    "already running on",
  );
  expect(describeProvisionResult(report({ result: "unknown", detail: "torn" }))).toContain(
    "observation below decides",
  );
  const restartFailed = describeProvisionResult(
    report({ result: "restartfailed", operation: "committed", detail: "down; unlock the drive again" }),
  );
  expect(restartFailed).toContain("committed");
  expect(restartFailed).toContain("not serving");
  expect(restartFailed).toContain("unlock the drive again");
});

test("post-run observation names the registry and the membership tip", () => {
  expect(observedRegistrySummary(report({ result: "completed", detail: "" }))).toBe(
    "Drives on this device: 0.",
  );
  expect(membershipSummary(report({ result: "completed", detail: "" }))).toBe(
    "Membership: unknown (the owner did not answer).",
  );
  expect(
    membershipSummary(report({ result: "completed", detail: "" }, { epoch: 3, known_members: 2 })),
  ).toBe("Membership: 2 members, epoch 3.");
});

test("missing dev CLI names the build that provides it", () => {
  const missing =
    "`__build_info` failed (no exit code): cannot execute /tmp/wyrd: No such file or directory (os error 2)";
  expect(withDevCliHint(missing)).toContain("cargo build -p wyrd-cli");
  expect(withDevCliHint("CLI build 9.9.9 does not match")).toBe(
    "CLI build 9.9.9 does not match",
  );
});

test("bound inputs validate per key, naming the field", () => {
  expect(SETTING_BOUNDS.map((bound) => bound.key)).toEqual([
    "retained_bytes_quota",
    "max_admit_per_pass",
    "fetch_pass_budget_secs",
    "max_mutation_wait_secs",
    "open_timeout_secs",
  ]);
  // Labels stay plain-worded and units stay honest: the suite
  // pins them so wording cannot drift per view.
  expect(SETTING_BOUNDS.map((bound) => [bound.key, bound.label, bound.unit])).toEqual([
    ["retained_bytes_quota", "Storage limit", "bytes"],
    ["max_admit_per_pass", "Sync work limit", "items"],
    ["fetch_pass_budget_secs", "Download time per sync pass", "seconds"],
    ["max_mutation_wait_secs", "File change wait limit", "seconds"],
    ["open_timeout_secs", "File open wait limit", "seconds"],
  ]);
  // Descriptions say what the implementation enforces, beneath
  // each label — pinned here alongside the labels.
  expect(SETTING_BOUNDS.map((bound) => bound.description)).toEqual([
    "The most drive data Wyrd will keep on this device. When that limit is reached, Wyrd refuses new data before writing anything. This is not a limit on your disk's free space.",
    "How many items of sync work Wyrd starts in each sync pass. Anything beyond this waits for the next pass; nothing is dropped.",
    "How long Wyrd spends downloading in one sync pass. When that time runs out, unfinished downloads wait for the next pass.",
    "How long a change you make can wait for the content it needs from other devices. If that content does not arrive in time, the change fails and you can retry it; nothing is saved.",
    "How long Wyrd waits for a file's content to become available on this device when you open or read it. If it takes longer, the open or read fails and you can try again while the download continues.",
  ]);
  expect(validateBoundInput("max_admit_per_pass", "64")).toBeNull();
  expect(validateBoundInput("retained_bytes_quota", "0")).toBeNull();
  expect(validateBoundInput("open_timeout_secs", " 30 ")).toBeNull();
  expect(validateBoundInput("max_admit_per_pass", "0")).toContain("Sync work limit");
  expect(validateBoundInput("max_admit_per_pass", "1000001")).toContain("Sync work limit");
  expect(validateBoundInput("open_timeout_secs", "0")).toContain("File open wait limit");
  expect(validateBoundInput("open_timeout_secs", "86401")).toContain("File open wait limit");
  expect(validateBoundInput("open_timeout_secs", "1.5")).toContain("File open wait limit");
  expect(validateBoundInput("open_timeout_secs", "-3")).toContain("File open wait limit");
  expect(validateBoundInput("open_timeout_secs", "")).toContain("File open wait limit");
  expect(validateBoundInput("admit_all", "1")).toContain("admit_all");
});

test("storage is entered and shown in GB, never as a raw byte count", () => {
  const storage = SETTING_BOUNDS[0]!;
  expect([storage.inputUnit, storage.inputScale]).toEqual(["GiB", 1073741824]);
  expect(formatBoundValue(storage, null)).toBe("");
  expect(formatBoundValue(storage, 1073741824)).toBe("1");
  expect(formatBoundValue(storage, 1610612736)).toBe("1.5");
  // Whole-number bounds stay 1:1 with the file value.
  const work = SETTING_BOUNDS[1]!;
  expect([work.inputUnit, work.inputScale]).toEqual(["items", 1]);
  expect(formatBoundValue(work, 64)).toBe("64");

  expect(parseBoundInput("retained_bytes_quota", "1")).toEqual({ ok: true, raw: 1073741824 });
  expect(parseBoundInput("retained_bytes_quota", " 1.5 ")).toEqual({ ok: true, raw: 1610612736 });
  // A fraction that would not land on a whole number of bytes is refused,
  // and every refusal names the key rather than a remote component.
  expect(parseBoundInput("retained_bytes_quota", "0.0000000001").ok).toBe(false);
  expect(parseBoundInput("retained_bytes_quota", "abc")).toHaveProperty("error");
});

test("the limits rows mirror the bounds table, never their own wording", async () => {
  // One snippet renders every row and iterates nothing per state:
  // the storage bound renders up front, the other four group under
  // "More limits". The table's summaries render as the row lines
  // and the table's descriptions sit behind the ⓘ hints, so the
  // approved wording still lives once in `format.ts`.
  const view = await Bun.file(`${import.meta.dir}/SettingsView.svelte`).text();
  const source = await Bun.file(`${import.meta.dir}/format.ts`).text();
  expect(view).toContain("{#snippet boundField(bound: SettingBound)}");
  expect(view).toContain("{@render boundField(storageBound)}");
  expect(view).toContain("groupedBounds");
  expect(view).toContain("<DetailRow");
  expect(view).toContain("label={bound.label}");
  expect(view).toContain("description={bound.summary}");
  expect(view).not.toContain("{#each SETTING_BOUNDS as bound (bound.key)}");
  for (const bound of SETTING_BOUNDS) {
    expect(source).toContain(bound.description);
    expect(source).toContain(bound.summary);
  }
});

test("the bounds table partitions storage, sync, and responsiveness", () => {
  expect(SETTING_BOUNDS.filter((bound) => bound.group === "storage").map((bound) => bound.key)).toEqual([
    "retained_bytes_quota",
  ]);
  expect(SETTING_BOUNDS.filter((bound) => bound.group === "sync").map((bound) => bound.key)).toEqual([
    "max_admit_per_pass",
    "fetch_pass_budget_secs",
  ]);
  expect(
    SETTING_BOUNDS.filter((bound) => bound.group === "responsiveness").map((bound) => bound.key),
  ).toEqual(["max_mutation_wait_secs", "open_timeout_secs"]);
  expect(SETTING_BOUNDS.map((bound) => bound.short)).toEqual([
    "Storage",
    "Sync work",
    "Download time",
    "File change wait",
    "File open wait",
  ]);
});

test("divergence verdict needs a complete head picture, never a bare count", () => {
  const heads = [
    { id: "a1b2c3d4e5f6", epoch: 3, author: "deadbeef" },
    { id: "f6e5d4c3b2a1", epoch: 3, author: "cafef00d" },
  ];
  // Two eligible heads on a complete picture is diverged, labelled by
  // facts in the core's words — never @N, never a version number.
  const diverged = divergenceVerdict({ eligible: 2, liveHeads: heads, pendingHeads: 0, unfetchableHeads: 0 });
  expect(diverged.kind).toBe("diverged");
  if (diverged.kind === "diverged") {
    expect(diverged.branches.map((b) => b.label)).toEqual([
      "epoch 3 author deadbeef snapshot a1b2c3d4",
      "epoch 3 author cafef00d snapshot f6e5d4c3",
    ]);
    for (const branch of diverged.branches) {
      expect(branch.label).not.toContain("@");
    }
  }
  // Zero or one eligible head on a complete picture is observed
  // non-divergence — never "converged", which claims more than shown.
  expect(divergenceVerdict({ eligible: 0, liveHeads: [], pendingHeads: 0, unfetchableHeads: 0 }).kind).toBe(
    "none-observed",
  );
  expect(divergenceVerdict({ eligible: 1, liveHeads: heads.slice(0, 1), pendingHeads: 0, unfetchableHeads: 0 }).kind).toBe(
    "none-observed",
  );
  // Pending or unfetchable heads make no claim either way, even with
  // two eligible heads already observed.
  const pending = divergenceVerdict({ eligible: 2, liveHeads: heads, pendingHeads: 1, unfetchableHeads: 0 });
  expect(pending.kind).toBe("incomplete");
  const unfetchable = divergenceVerdict({ eligible: 0, liveHeads: [], pendingHeads: 0, unfetchableHeads: 2 });
  expect(unfetchable.kind).toBe("incomplete");
  // The label is exactly the core's shape: epoch, author, 8-hex snapshot.
  expect(divergenceBranchLabel(7, "aa", "0123456789abcdef")).toBe("epoch 7 author aa snapshot 01234567");
});

test("divergence carries no attention banner of its own", () => {
  // The hero names Diverged with the next step and the card carries
  // the branch detail — a banner would stack the same sentence a
  // third time down the page.
  const heads = [{ id: "a1b2c3d4e5f6", epoch: 3, author: "deadbeef" }];
  expect(divergenceAttention({ eligible: 1, liveHeads: heads, pendingHeads: 0, unfetchableHeads: 0 })).toEqual([]);
  expect(divergenceAttention({ eligible: 0, liveHeads: [], pendingHeads: 1, unfetchableHeads: 0 })).toEqual([]);
  expect(
    divergenceAttention({
      eligible: 2,
      liveHeads: [...heads, { id: "f6e5d4c3b2a1", epoch: 3, author: "cafef00d" }],
      pendingHeads: 0,
      unfetchableHeads: 0,
    }),
  ).toEqual([]);
});

test("policy outcomes name kept and released counts, never predictions", () => {
  expect(describePolicyCounts("pin", [5, 2, 1, 1])).toBe(
    "Kept 5 chunks (2 already kept) across 1 files, 1 dirs.",
  );
  expect(describePolicyCounts("unpin", [5, 2, 1, 1])).toBe(
    "Released 5 chunks (2 already released) across 1 files, 1 dirs.",
  );
  const evicted = describePolicyCounts("evict", [5, 2, 1, 1]);
  expect(evicted).toContain("Released 5 local chunks (2 already remote)");
  expect(evicted).toContain("Nothing was deleted.");
});

test("only PinnedPresent carries a storage meaning; other codes ride their own message", () => {
  expect(policyRefusalNote("PinnedPresent")).toContain("Unpin first");
  expect(policyRefusalNote("PinnedPresent")).toContain("nothing changed");
  expect(policyRefusalNote("NotFound")).toBeNull();
  expect(policyRefusalNote("anything-else")).toBeNull();
});

test("join blockers filter to empty when the form is complete", () => {
  // Regression: the join list once missed its filter, so null
  // entries kept the button disabled with separators and no
  // visible reason. An empty array means go on both tabs.
  const ready = {
    name: "twodev-261202-102948-20610",
    relaysEmpty: false,
    driveDir: "/Users/admin/Library/Application Support/Wyrd/drives/twodev-261202-102948-20610",
    credentialMode: "store" as const,
    seedsReady: true,
    identityFile: "",
    passphraseFile: "",
    invitationFile: "/tmp/twodev-invite.sealed",
    expectationsValid: true,
  };
  expect(createBlockersFor(ready)).toEqual([]);
  expect(joinBlockersFor(ready)).toEqual([]);
  // Each gate names exactly its own reason, in fix order.
  expect(joinBlockersFor({ ...ready, invitationFile: " " })).toEqual(["Choose an invitation file"]);
  expect(joinBlockersFor({ ...ready, expectationsValid: false })).toEqual([
    "Check the optional expected values — each is 64 hex characters",
  ]);
  expect(joinBlockersFor({ ...ready, driveDir: " " })).toEqual([
    "Choose a drive directory under Advanced",
  ]);
  expect(joinBlockersFor({ ...ready, seedsReady: false })).toEqual([
    "This device's identity is unavailable — finish the identity check first",
  ]);
  expect(
    joinBlockersFor({ ...ready, credentialMode: "file", seedsReady: false }),
  ).toEqual(["Add the identity and passphrase file paths"]);
  expect(
    joinBlockersFor({
      ...ready,
      credentialMode: "file",
      seedsReady: false,
      identityFile: "/k/id",
      passphraseFile: "/k/pass",
    }),
  ).toEqual([]);
});

test("provisioning verdicts map to one toast channel and title each", () => {
  const completed = provisionNotice(report({ result: "completed", detail: "wrote" }), "Removal");
  expect(completed.toast).toBe("success");
  expect(completed.title).toBe("Removal completed");
  expect(completed.ok).toBe(true);
  expect(completed.detail).toContain("Only the observation below says what happened");
  const refused = provisionNotice(report({ result: "expectedfailure", detail: "refused" }), "Removal");
  expect(refused.toast).toBe("error");
  expect(refused.title).toBe("Removal refused");
  expect(refused.ok).toBe(false);
  const held = provisionNotice(report({ result: "helddrive", detail: "held" }), "Invite");
  expect(held.toast).toBe("warning");
  expect(held.title).toBe("Invite held");
  const waiting = provisionNotice(
    report({ result: "permissionpending", detail: "socket never appeared" }),
    "Create",
  );
  expect(waiting.toast).toBe("info");
  expect(waiting.title).toBe("Create waiting");
  const mismatch = provisionNotice(report({ result: "versionmismatch", reason: "old" }), "Rotate");
  expect(mismatch.toast).toBe("error");
  const busy = provisionNotice(report({ result: "busy", drive_dir: "/drives/alpha" }), "Rotate");
  expect(busy.toast).toBe("warning");
  expect(busy.title).toBe("Rotate busy");
  const unknown = provisionNotice(report({ result: "unknown", detail: "torn" }), "Handover");
  expect(unknown.toast).toBe("warning");
  expect(unknown.title).toBe("Handover unconfirmed");
  const restartFailed = provisionNotice(
    report({ result: "restartfailed", operation: "committed", detail: "down" }),
    "Removal",
  );
  expect(restartFailed.toast).toBe("error");
  expect(restartFailed.title).toBe("Removal needs attention");
});

test("toast text truncates display without rewording", () => {
  const long = provisionNotice(report({ result: "completed", detail: "x".repeat(300) }), "Removal");
  expect(long.detail).toContain("x".repeat(300));
  expect(long.shortDetail.length).toBeLessThan(long.detail.length);
  expect(long.shortDetail.endsWith("…")).toBe(true);
  expect(long.shortDetail).toContain("x".repeat(90));
  const short = provisionNotice(report({ result: "completed", detail: "wrote" }), "Removal");
  expect(short.shortDetail).toBe(short.detail);
});

test("standing notices name divergence and incompleteness, or nothing", () => {
  const diverged = standingNotices({
    eligible: 2,
    liveHeads: [
      { id: "a".repeat(64), epoch: 3, author: "d".repeat(64) },
      { id: "b".repeat(64), epoch: 4, author: "e".repeat(64) },
    ],
    pendingHeads: 0,
    unfetchableHeads: 0,
  });
  expect(diverged).toHaveLength(1);
  expect(diverged[0]).toMatchObject({ key: "diverged", title: "Drive diverged" });
  expect(diverged[0]?.detail).toContain("epoch 3 author");
  expect(diverged[0]?.detail).not.toContain("@");
  const incomplete = standingNotices({
    eligible: 1,
    liveHeads: [],
    pendingHeads: 2,
    unfetchableHeads: 1,
  });
  expect(incomplete).toHaveLength(1);
  expect(incomplete[0]).toMatchObject({ key: "incomplete" });
  expect(incomplete[0]?.detail).toContain("No divergence claim is made");
  expect(
    standingNotices({ eligible: 1, liveHeads: [], pendingHeads: 0, unfetchableHeads: 0 }),
  ).toEqual([]);
});

test("device rows prefer the self-chosen label and fall back to a short id", () => {
  expect(
    deviceDisplayName({
      device_id: "a".repeat(64),
      role: "Owner",
      invited_from_here: false,
      invited_at: null,
      label: "Field laptop",
    }),
  ).toBe("Field laptop");
  expect(
    deviceDisplayName({
      device_id: "b".repeat(64),
      role: "Member",
      invited_from_here: true,
      invited_at: 1700000001,
      label: null,
    }),
  ).toBe(`Device ${"b".repeat(8)}`);
  expect(
    deviceDisplayName({
      device_id: "c".repeat(64),
      role: "Reader",
      invited_from_here: false,
      invited_at: null,
      label: "  ",
    }),
  ).toBe(`Device ${"c".repeat(8)}`);
});

test("device roles read in the roster's own words", () => {
  const base = {
    device_id: "a".repeat(64),
    invited_from_here: false,
    invited_at: null,
    label: null,
  } as const;
  expect(deviceRoleLabel({ ...base, role: "Owner" })).toBe("Owner");
  expect(deviceRoleLabel({ ...base, role: "Member" })).toBe("Member");
  expect(deviceRoleLabel({ ...base, role: "Reader" })).toBe("Reader");
});

test("the ledger chip reads Invited, never Pending", () => {
  // A missing stamp still reads as invited: absence of the chip,
  // not the word Pending, is the only other state. The chip beside
  // this line already reads "Invited", so the line names the source
  // instead of repeating the word.
  expect(invitedLine(null)).toBe("Invited from here");
  expect(invitedLine(0)).toBe("Invited from here");
  expect(invitedLine(1700000001)).toContain("Invited from here");
  expect(invitedLine(1700000001)).not.toContain("Pending");
});

test("pasted pairing material fills the invite fields", () => {
  const full = parsePairingMaterial(
    ["b".repeat(64), "c".repeat(64), "Field laptop"].join("\n"),
  );
  expect(full).toEqual({
    device: "b".repeat(64),
    encryptionKey: "c".repeat(64),
    label: "Field laptop",
  });
  // Order is positional: first hex line is the device, second the key.
  const swapped = parsePairingMaterial(`  ${"c".repeat(64)}  \n\n${"b".repeat(64)}\n`);
  expect(swapped.device).toBe("c".repeat(64));
  expect(swapped.encryptionKey).toBe("b".repeat(64));
  expect(swapped.label).toBeNull();
  // A 200-character line is not a label — labels cap at 64.
  expect(parsePairingMaterial(`x${"y".repeat(200)}`).label).toBeNull();
  expect(parsePairingMaterial("").device).toBeNull();
});

test("branch authors resolve to roster labels, else short ids", () => {
  const roster = {
    observed_at: 1,
    status: "Known" as const,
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
        role: "Owner" as const,
        invited_from_here: false,
        invited_at: null,
        label: "Field laptop",
      },
    ],
  };
  expect(rosterLabelFor("a".repeat(64), roster)).toBe("Field laptop");
  expect(rosterLabelFor("b".repeat(64), roster)).toBe("Device bbbbbbbb");
  expect(rosterLabelFor("b".repeat(64), null)).toBe("Device bbbbbbbb");
});

test("the status hero names one per-state headline with the sharing invitation first", () => {
  const idle = {
    firstRun: false,
    diverged: false,
    incomplete: false,
    paused: false,
    staleDetail: null,
    waiting: 0,
    attentionCount: 0,
  };
  expect(statusHero({ ...idle, firstRun: true })).toMatchObject({
    headline: "Ready to share",
    tone: "ok",
    showAddDevice: true,
  });
  expect(statusHero({ ...idle, firstRun: true }).body).toContain(
    "Only this device is a member, so there is nothing to sync yet.",
  );
  expect(statusHero({ ...idle, diverged: true }).headline).toBe("Diverged");
  expect(statusHero({ ...idle, diverged: true }).body).toContain("Decide with the person using that device");
  expect(statusHero({ ...idle, incomplete: true }).headline).toBe("Catching up");
  expect(statusHero({ ...idle, paused: true }).body).toContain("Nothing moves until you resume it.");
  expect(statusHero({ ...idle, incomplete: true }).tone).toBe("busy");
  expect(statusHero({ ...idle, paused: true }).tone).toBe("paused");
  expect(statusHero({ ...idle, waiting: 3 }).tone).toBe("busy");
  expect(statusHero({ ...idle, paused: true }).showResumeSync).toBe(true);
  expect(statusHero({ ...idle, waiting: 3 }).showResumeSync).toBe(false);
  expect(statusHero({ ...idle, staleDetail: "relay quiet" }).headline).toBe("Stale copy");
  expect(statusHero({ ...idle, waiting: 3 }).headline).toBe("Syncing");
  expect(statusHero({ ...idle, attentionCount: 2 }).headline).toBe("Needs attention");
  expect(statusHero(idle).headline).toBe("Up to date");
  expect(statusHero(idle).showAddDevice).toBe(false);
  // The worst input wins: an incomplete picture never reads "Up to
  // date", and waiting work never outranks a problem.
  expect(statusHero({ ...idle, incomplete: true, waiting: 3 }).headline).toBe("Catching up");
  expect(statusHero({ ...idle, diverged: true, incomplete: true }).headline).toBe("Diverged");
  expect(statusHero({ ...idle, attentionCount: 1, waiting: 3 }).headline).toBe(
    "Needs attention",
  );
});

test("the tiles state membership, connectivity and progress as separate facts", () => {
  expect(devicesTile(1, 0)).toEqual({ label: "Devices", headline: "1", subline: "This device only" });
  expect(devicesTile(3, 2).subline).toBe("2 other devices connected");
  expect(devicesTile(3, 0).subline).toBe("2 other devices, none connected");
  expect(connectionTile(0, 0).headline).toBe("No relays");
  expect(connectionTile(5, 5)).toEqual({
    label: "Connection",
    headline: "5 of 5",
    subline: "relays connected",
  });
  expect(
    syncTile({ paused: false, stale: false, diverged: false, waiting: 0, converged: true }),
  ).toEqual({
    label: "Sync",
    headline: "Up to date",
    subline: "Nothing waiting",
  });
  expect(
    syncTile({ paused: false, stale: false, diverged: false, waiting: 3, converged: true }).headline,
  ).toBe("Syncing");
  expect(
    syncTile({ paused: true, stale: false, diverged: false, waiting: 0, converged: true }).headline,
  ).toBe("Paused");
  expect(
    syncTile({ paused: false, stale: true, diverged: false, waiting: 0, converged: true }).headline,
  ).toBe("Stale");
  expect(
    syncTile({ paused: false, stale: false, diverged: true, waiting: 0, converged: true }),
  ).toEqual({ label: "Sync", headline: "Branches differ", subline: "Needs a decision" });
});
