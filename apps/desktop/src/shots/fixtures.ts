// Hand-written fixture answers for the local UI preview
// (`ShotsApp.svelte`) and the mounted behavior tests. Same
// components as the app, mocked data only: every payload here is
// invented for display, and nothing in this file may be mistaken
// for an owner answer. Shapes mirror
// `src/lib/ipc/results.ts` exactly (no new semantics), with values
// chosen to reach each state the behavior tests pin.
//
// The Devices roster states (owner, reader, invited, unknown)
// render in the Devices tab with the invitation ledger joined in.

import type {
  CredentialReference,
  DriveSettingsState,
  DriveView,
  ExternalDriveView,
  KeyDefaults,
  OnboardingReport,
  ProvisionReport,
  RegistryState,
  ServiceState,
  SessionState,
  WireFreshness,
  WireLiveness,
  WireRoster,
  WireSyncStatus,
} from "$lib/ipc/results.js";
import type { StatusSnapshot } from "$lib/state/presentation.svelte.js";

export const AUTHOR_A = "a".repeat(64);
export const AUTHOR_B = "b".repeat(64);
export const HEAD_A = "c".repeat(64);
export const HEAD_B = "d".repeat(64);

export function observe(overrides: Partial<WireSyncStatus> = {}): WireSyncStatus {
  return {
    tip: {
      epoch: 3,
      transition_id: "e".repeat(64),
      members_root: "f0".repeat(32),
      owners_root: "f1".repeat(32),
      readers_root: "f2".repeat(32),
    },
    held_epochs: [3],
    obligations: { announcements: [], transitions: [], capabilities: [] },
    totals: {
      announcements_queued: 0,
      announcements_delivered: 0,
      transitions_queued: 0,
      transitions_delivered: 0,
      capabilities_queued: 0,
      capabilities_delivered: 0,
    },
    live_heads: [{ id: HEAD_A, epoch: 3, author: AUTHOR_A }],
    head_classes: {
      eligible: 1,
      canonical_history: 0,
      superseded: 0,
      stranded: 0,
      voided: 0,
      pending: 0,
      rejected: 0,
    },
    mailbox: { configured_relays: 1 },
    known_members: 2,
    peers: [{ handle: 1, peer: AUTHOR_B, pending: 0 }],
    queue: { outbox: 0, carries: 0, fetch: 0 },
    reconciliation: {
      statements_received: 0,
      transitions_reconciled: 0,
      capabilities_reconciled: 0,
      announcements_reconciled: 0,
    },
    convergence: { converged: true, pending_heads: 0, unfetchable_heads: 0 },
    materialization: { pinned: 0, cached: 0, local_objects: 5 },
    durability: "Published",
    ...overrides,
  };
}

export function liveness(overrides: Partial<WireLiveness> = {}): WireLiveness {
  return {
    health: {
      stream_alive: true,
      connected_relays: 1,
      total_relays: 1,
      saturation_recoveries: 0,
      supervisor_ticks: 10,
      relay_attached: true,
      stream_recovery_attempts: 0,
      relay_recovery_attempts: 0,
      closed_subscriptions: 10,
    },
    report: null,
    passes: 4,
    paused: false,
    ...overrides,
  };
}

export function freshness(
  state: WireFreshness["state"] = "FreshNonEmpty",
  revision = 7,
  generation = 2,
  publishedUnixSecs: number | null = null,
): WireFreshness {
  return {
    state,
    revision,
    generation,
    ...(publishedUnixSecs === null ? {} : { published_unix_secs: publishedUnixSecs }),
  };
}

/** Five minutes before the fixture renders: data updated recently, read just now. */
function recentlyUpdated(): number {
  return Math.floor(Date.now() / 1000) - 300;
}

export function statusSnapshot(
  observeState: WireSyncStatus = observe(),
  freshnessState: WireFreshness["state"] = "FreshNonEmpty",
  livenessState: WireLiveness = liveness(),
  publishedUnixSecs: number | null = recentlyUpdated(),
): StatusSnapshot {
  return {
    observe: observeState,
    liveness: livenessState,
    freshness: freshness(freshnessState, 7, 2, publishedUnixSecs),
  };
}

/** A brand-new drive: no peers, no heads, no tip, revision 0/0, never published. */
export const statusFirstRun: StatusSnapshot = {
  observe: observe({ known_members: 1, peers: [], live_heads: [], tip: null, held_epochs: [] }),
  liveness: liveness(),
  freshness: freshness("FreshEmpty", 0, 0, null),
};

export const statusDiverged = statusSnapshot(
  observe({
    head_classes: {
      eligible: 2,
      canonical_history: 0,
      superseded: 0,
      stranded: 0,
      voided: 0,
      pending: 0,
      rejected: 0,
    },
    live_heads: [
      { id: HEAD_A, epoch: 3, author: AUTHOR_A },
      { id: HEAD_B, epoch: 4, author: AUTHOR_B },
    ],
  }),
);

export const statusIncomplete = statusSnapshot(
  observe({ convergence: { converged: false, pending_heads: 1, unfetchable_heads: 0 } }),
);

/** Paused loop: the hero names the state, the Sync tile agrees. */
export const statusPaused = statusSnapshot(
  observe(),
  "FreshNonEmpty",
  liveness({ paused: true }),
);

/** Work waiting: queue items with a converged picture read Syncing. */
export const statusSyncing = statusSnapshot(
  observe({ queue: { outbox: 2, carries: 1, fetch: 0 } }),
);

export const lockedSession: SessionState = {
  state: "locked",
  detail: "no owner serves and no service definition exists",
};

export const stoppedService: ServiceState = {
  state: "stopped",
  detail: "the service is installed but stopped",
};

export const missingService: ServiceState = {
  state: "notinstalled",
  detail: "no service definition installed",
};

export const storeCredentials: CredentialReference = {
  backend: "os-store",
  account: "wyrd-drive-alpha",
};

/** A loaded settings observation: one bound set, the rest default. */
export function settingsConfigured(): DriveSettingsState {
  return {
    state: "configured",
    retained_bytes_quota: 10_737_418_240,
    max_admit_per_pass: null,
    fetch_pass_budget_secs: null,
    max_mutation_wait_secs: null,
    open_timeout_secs: null,
  };
}

export const demoDrive: DriveView = {
  name: "alpha",
  drive_dir: "/drives/alpha",
  relays: ["wss://relay.example"],
  service: "drive-alpha",
  mode: "vault",
  mountpoint: null,
  availability: { state: "available" },
  service_state: { state: "running", detail: "the service manager reports the owner running" },
  enablement: { enablement: "enabled", detail: "login start recorded" },
  finder_domain: { state: "unknown", detail: "no registrar answer", url: null, name: "alpha" },
  session: { state: "unlocked", detail: "the owner answered this session" },
};

export const demoRegistry: RegistryState = {
  status: "ready",
  drives: [demoDrive],
  skipped: [],
};

export function demoReport(detail = "exit 0, drive still listed"): ProvisionReport {
  return {
    result: { result: "completed", detail },
    observed: demoRegistry,
    membership: { epoch: 1, known_members: 2 },
  };
}

/** First-run fixtures: device credential defaults, a discovered
 * external drive, and a completed onboarding call. Shapes mirror
 * `src/lib/ipc/results.ts` exactly; values are invented. */
export const demoKeys: KeyDefaults = {
  identity_file: "/Users/demo/Library/Wyrd/identity.bin",
  passphrase_file: "/Users/demo/Library/Wyrd/passphrase.txt",
  identity_exists: false,
  passphrase_exists: false,
  usable: true,
};

export const demoExternalDrive: ExternalDriveView = {
  name: "field-notes",
  source: "alias",
  drive_dir: null,
  drive_id: "ab".repeat(32),
  reachable: true,
};

export function demoOnboarding(passphrase: string | null = null): OnboardingReport {
  return {
    result: { result: "completed", detail: "ok", passphrase },
    defaults: { ...demoKeys, identity_exists: true, passphrase_exists: true },
  };
}

/** Roster builders for the Devices preview and behavior pins. Shapes
 * mirror `src/lib/ipc/results.ts` exactly; values are invented. */
export const ROSTER_SELF = "a".repeat(64);
export const ROSTER_OTHER = "b".repeat(64);

export function rosterOwner(): WireRoster {
  return {
    observed_at: 1700000000,
    status: "Known",
    viewer: {
      device_id: ROSTER_SELF,
      can_invite: true,
      can_remove: true,
      can_transfer: true,
      can_delete: true,
    },
    entries: [
      {
        device_id: ROSTER_SELF,
        role: "Owner",
        invited_from_here: false,
        invited_at: null,
        label: "Field laptop",
      },
      {
        device_id: ROSTER_OTHER,
        role: "Member",
        invited_from_here: false,
        invited_at: null,
        label: null,
      },
    ],
  };
}

export function rosterReader(): WireRoster {
  const roster = rosterOwner();
  return {
    ...roster,
    viewer: {
      device_id: ROSTER_SELF,
      can_invite: false,
      can_remove: false,
      can_transfer: false,
      can_delete: false,
    },
    entries: [
      {
        device_id: ROSTER_SELF,
        role: "Reader",
        invited_from_here: false,
        invited_at: null,
        label: null,
      },
      {
        device_id: ROSTER_OTHER,
        role: "Owner",
        invited_from_here: false,
        invited_at: null,
        label: "Owner device",
      },
    ],
  };
}

export function rosterInvited(): WireRoster {
  const roster = rosterOwner();
  return {
    ...roster,
    entries: [
      {
        device_id: ROSTER_SELF,
        role: "Owner",
        invited_from_here: false,
        invited_at: null,
        label: "Field laptop",
      },
      {
        device_id: ROSTER_OTHER,
        role: "Member",
        invited_from_here: true,
        invited_at: 1700000001,
        label: null,
      },
    ],
  };
}

export function rosterUnknown(): WireRoster {
  return {
    observed_at: 1700000000,
    status: "Unknown",
    viewer: {
      device_id: ROSTER_SELF,
      can_invite: true,
      can_remove: true,
      can_transfer: true,
      can_delete: true,
    },
    entries: [],
  };
}

/** Twelve rows: owners, members, one reader row, and hostile
 * labels — an ID-lookalike, bidi controls, and a 200-character
 * name. Labels render verbatim; confirms still lead with the ID. */
export function rosterLarge(): WireRoster {
  const hex = (char: string) => char.repeat(64);
  const entries: WireRoster["entries"] = [
    { device_id: ROSTER_SELF, role: "Owner", invited_from_here: false, invited_at: null, label: "Field laptop" },
    { device_id: ROSTER_OTHER, role: "Member", invited_from_here: true, invited_at: 1700000001, label: null },
  ];
  const extra: Array<[string, WireRoster["entries"][number]["role"], string | null]> = [
    ["c", "Member", null],
    ["d", "Member", "Relay box"],
    ["e", "Reader", null],
    ["f", "Member", "bbbbbbbb"],
    ["1", "Member", "\u202Ereversed\u202C label"],
    ["2", "Member", "x".repeat(200)],
    ["3", "Member", null],
    ["4", "Member", "Spare tablet"],
    ["5", "Reader", "Old phone"],
    ["6", "Member", null],
  ];
  for (const [char, role, label] of extra) {
    entries.push({ device_id: hex(char), role, invited_from_here: false, invited_at: null, label });
  }
  return {
    observed_at: 1700000000,
    status: "Known",
    viewer: {
      device_id: ROSTER_SELF,
      can_invite: true,
      can_remove: true,
      can_transfer: true,
      can_delete: true,
    },
    entries,
  };
}

/** Known rows with unknown capabilities: the viewer answers with
 * no permissions (mixed-version skew), so no action arms even
 * though the membership is fully observed. */
export function rosterNoCaps(): WireRoster {
  const roster = rosterOwner();
  return {
    ...roster,
    viewer: {
      device_id: "9".repeat(64),
      can_invite: false,
      can_remove: false,
      can_transfer: false,
      can_delete: false,
    },
  };
}
