// Hand-written fixture answers for the local UI preview
// (`ShotsApp.svelte`). Same components as the app, mocked data
// only: every payload here is invented for display, and nothing
// in this file may be mistaken for an owner answer. Shapes mirror
// `src/lib/ipc/results.ts` exactly (no new semantics), with values
// chosen to reach each state the behavior tests pin.
//
// The five Devices states land here as they land in the product:
// locked and unavailable render today; reader, invited, and
// unknown-roster have no component expression yet (the roster
// projection is not wired into the UI) and arrive with the
// Devices-tab work, not as invented previews.

import type {
  CredentialReference,
  DriveView,
  ProvisionReport,
  RegistryState,
  ServiceState,
  SessionState,
  WireFreshness,
  WireLiveness,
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

export function liveness(): WireLiveness {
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
  };
}

export function freshness(state: WireFreshness["state"] = "FreshNonEmpty"): WireFreshness {
  return { state, revision: 7, generation: 2 };
}

export function statusSnapshot(
  observeState: WireSyncStatus = observe(),
  freshnessState: WireFreshness["state"] = "FreshNonEmpty",
): StatusSnapshot {
  return { observe: observeState, liveness: liveness(), freshness: freshness(freshnessState) };
}

/** The status states the Tart preview used to screenshot. */
export const statusFirstRun = statusSnapshot(
  observe({ known_members: 1, peers: [], live_heads: [] }),
  "FreshEmpty",
);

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
