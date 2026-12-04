// Pure display helpers for the shell views. No runes, no IPC, no
// owner facts — components call these so the wording pins in
// `format.test.ts` instead of drifting per view.
//
// Load-bearing rule repeated here because helpers are where it
// would rot: every label derived from cached data must read as
// historical ("last observed …"), and every unknown state must read
// as unknown — never as a negative, never as a default.

import type { WireFreshnessState, WireHeadSummary, WireRetention } from "$lib/ipc/results.js";
import type { WireRoster, WireRosterEntry } from "$lib/ipc/results.js";
import type { DriveAvailability, SessionState } from "$lib/ipc/results.js";
import type { ProvisionReport } from "$lib/ipc/results.js";
import type { CredentialReference } from "$lib/ipc/results.js";
import type { CredentialMode } from "$lib/ipc/provisioning-args.js";
import { isPairingHex } from "$lib/ipc/provisioning-args.js";

/**
 * Relative age of the shell's own observation stamp. It uses the local
 * clock, never UTC, and is explicitly "Checked …" — the shell's
 * observation, never a synchronization time. `nowMs` is injected so the
 * wording pins without waiting, and the view refreshes it on a timer.
 */
export function formatObservedAge(observedAtMs: number, nowMs: number): string {
  const seconds = Math.max(0, Math.floor((nowMs - observedAtMs) / 1000));
  if (seconds < 5) return "Checked just now";
  if (seconds < 60) return `Checked ${seconds} seconds ago`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `Checked ${minutes} minute${minutes === 1 ? "" : "s"} ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `Checked ${hours} hour${hours === 1 ? "" : "s"} ago`;
  const days = Math.floor(hours / 24);
  return `Checked ${days} day${days === 1 ? "" : "s"} ago`;
}

/**
 * Age of the last local projection publication (D-11). The value is a
 * unix-seconds stamp from the owner, not the shell's observation stamp:
 * never a sync time, never a heartbeat, never UTC. Zero or absent means
 * unknown and reads as such — never as a 1970 date. `nowMs` is injected
 * so the wording pins without waiting; the view refreshes it on a timer.
 */
export function formatPublicationAge(publishedUnixSecs: number | undefined, nowMs: number): string {
  if (
    publishedUnixSecs === undefined ||
    !Number.isFinite(publishedUnixSecs) ||
    publishedUnixSecs <= 0
  ) {
    return "not yet updated on this device";
  }
  const seconds = Math.max(0, Math.floor((nowMs - publishedUnixSecs * 1000) / 1000));
  if (seconds < 5) return "just now";
  if (seconds < 60) return `${seconds} seconds ago`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} minute${minutes === 1 ? "" : "s"} ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} hour${hours === 1 ? "" : "s"} ago`;
  const days = Math.floor(hours / 24);
  return `${days} day${days === 1 ? "" : "s"} ago`;
}

/** A byte count in the units the settings use (1024-based GiB). Never "disk". */
export function formatByteSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "unknown";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 ** 2) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
  return `${Number((bytes / 1024 ** 3).toFixed(2))} GiB`;
}

/**
 * Drive data kept on this device. A configured limit reads "Using X of Y";
 * no limit reads "Using X · no limit set" — no limit is a real answer,
 * not an unknown value. An absent field means the observer held no
 * accountant, so it reads as unknown, never as zero bytes kept.
 */
export function formatRetentionLine(retention: WireRetention | null | undefined): string {
  if (retention === null || retention === undefined) return "Not yet observed";
  const used = formatByteSize(retention.retained_bytes);
  return retention.ceiling === null
    ? `Using ${used} · no limit set`
    : `Using ${used} of ${formatByteSize(retention.ceiling)}`;
}

/** Shorten a content id for display. The full value stays in the snapshot; this is presentation only. */
export function shortId(id: string): string {
  return id.length <= 12 ? id : `${id.slice(0, 8)}…`;
}

/** One-line freshness judgment, interim (D-11): "Current" answers
 * whether the served data is current for this device. A retained
 * last-good names its staleness, never current health — and never a
 * convergence claim. */
export function freshnessLabel(state: WireFreshnessState): string {
  if (state === "FreshEmpty") return "Current (empty)";
  if (state === "FreshNonEmpty") return "Current";
  return `Last good copy — stale: ${state.RetainedLastGood.detail}`;
}

/** One-line reachability. Unavailable never claims the drive is gone; unknown never claims it is down. */
export function availabilityLabel(availability: DriveAvailability): string {
  switch (availability.state) {
    case "available":
      return "Available";
    case "unavailable":
      return `Unavailable — ${availability.detail}`;
    case "unknown":
      return `Unknown — ${availability.detail}`;
  }
}

/** The drive folder's own name, not a truncated path. */
export function folderNameFromPath(path: string): string {
  const trimmed = path.trim().replace(/[/\\]+$/, "");
  const leaf = trimmed.split(/[/\\]/).pop() ?? "";
  return leaf === "" ? (path.trim() === "" ? "Drive folder" : path.trim()) : leaf;
}

/** Observable facts a drive card can state; null where it never answered this session. */
export interface OverviewDriveFacts {
  availability: "available" | "unavailable" | "unknown";
  paused: boolean;
  connectedRelays: number;
  totalRelays: number;
  peers: number;
  knownMembers: number;
  stale: boolean;
}

/** Observable run state for a card, never a single health verdict. */
export function driveRunState(facts: OverviewDriveFacts | null): string {
  if (facts === null) return "Not yet observed";
  if (facts.availability === "unavailable") return "Not running";
  if (facts.availability === "unknown") return "Not yet observed";
  return facts.paused ? "Paused" : "Running";
}

/** One line of separate facts beneath the card title. */
export function driveFactLine(facts: OverviewDriveFacts | null, configuredRelays: number): string {
  if (facts === null) {
    return `${configuredRelays} relay${configuredRelays === 1 ? "" : "s"} configured · Status not read this session`;
  }
  const relays =
    facts.totalRelays === 0
      ? "No relays connected at the last pass"
      : `Connected to ${facts.connectedRelays} of ${facts.totalRelays} relays`;
  const sharing =
    facts.knownMembers <= 1 && facts.peers === 0
      ? "No other devices yet"
      : facts.peers > 0
        ? `${facts.peers} other device${facts.peers === 1 ? "" : "s"} connected at the last pass`
        : `${facts.knownMembers - 1} other device${facts.knownMembers - 1 === 1 ? "" : "s"} in this drive, none connected at the last pass`;
  return `${relays} · ${sharing}`;
}

/** Only observed problems put a drive in the attention group. */
export function driveNeedsAttention(facts: OverviewDriveFacts | null): boolean {
  if (facts === null) return false;
  return (
    facts.availability === "unavailable" ||
    facts.paused ||
    facts.totalRelays === 0 ||
    facts.connectedRelays === 0 ||
    facts.stale
  );
}

/** Stable partition: drives needing attention first, original order within each group. */
export function sortDrivesByAttention<T>(
  drives: T[],
  factsFor: (drive: T) => OverviewDriveFacts | null,
): T[] {
  return [...drives].sort((a, b) => {
    const aNeeds = driveNeedsAttention(factsFor(a)) ? 1 : 0;
    const bNeeds = driveNeedsAttention(factsFor(b)) ? 1 : 0;
    return bNeeds - aNeeds;
  });
}

/**
 * The separate observable facts the Status screen states in plain
 * language. No field is a verdict: reachability, relay connectivity,
 * membership, freshness and convergence stay distinct. Every value
 * comes from the last terminal answer plus the shell's observation,
 * never from a fabricated default.
 */
export interface StatusFacts {
  availability: "available" | "unavailable" | "unknown";
  paused: boolean;
  connectedRelays: number;
  totalRelays: number;
  knownMembers: number;
  peers: number;
  /** Present only for a retained last-good copy; never a sync timestamp. */
  staleDetail: string | null;
  freshEmpty: boolean;
  localObjects: number;
  /** Local retention figures, absent when the observer held no accountant. */
  retention: WireRetention | null | undefined;
}

/** How close to the configured storage limit counts as near the limit. */
const NEAR_LIMIT_RATIO = 0.9;

/** Observable run state. Paused still answers; unavailable never claims the drive is gone. */
export function statusRunState(facts: StatusFacts): string {
  if (facts.availability === "unavailable") return "Not running";
  if (facts.availability === "unknown") return "State not yet observed";
  return facts.paused ? "Paused" : "Running";
}

/** One plain sentence of separate facts — not a single green verdict. */
export function statusSummaryLine(facts: StatusFacts): string {
  const relays =
    facts.totalRelays === 0
      ? "no relays connected at the last pass"
      : `${facts.connectedRelays} of ${facts.totalRelays} relays connected`;
  const sharing =
    facts.knownMembers <= 1
      ? "not shared with another device yet"
      : facts.peers === 0
        ? `${facts.knownMembers - 1} other device${facts.knownMembers - 1 === 1 ? "" : "s"} in this drive, none connected at the last pass`
        : `${facts.peers} other device${facts.peers === 1 ? "" : "s"} connected at the last pass`;
  return `${statusRunState(facts)} · ${relays} · ${sharing}`;
}

/**
 * Only conditions the shell actually observed. An empty list renders
 * no attention area at all — there is no "all good" state to show.
 */
export function statusAttention(facts: StatusFacts): string[] {
  const items: string[] = [];
  if (facts.availability === "unavailable") {
    items.push("The drive is not answering. Its last reported state is still shown below.");
  }
  if (facts.paused) {
    items.push("Synchronization is paused. The drive is still running and can answer requests.");
  }
  if (facts.totalRelays === 0 || facts.connectedRelays === 0) {
    items.push(
      "No relays connected at the last pass. Nothing can be exchanged with other devices until a relay is reachable.",
    );
  }
  if (facts.staleDetail !== null) {
    items.push(`The served data is stale: ${facts.staleDetail}.`);
  }
  // Near-limit is a real observed condition only when a limit is set
  // and the byte count reaches it. No limit, no count, or an old
  // writer with no accountant adds nothing to the attention area.
  const retention = facts.retention;
  if (
    retention != null &&
    retention.ceiling !== null &&
    retention.ceiling > 0 &&
    retention.retained_bytes >= retention.ceiling * NEAR_LIMIT_RATIO
  ) {
    items.push(
      "This drive is close to its storage limit. Wyrd will refuse new drive data when the limit is reached.",
    );
  }
  return items;
}

/** One member, no peers and an empty served projection is a new drive, not a grid of zeros. */
export function isFirstRun(facts: StatusFacts): boolean {
  return facts.knownMembers === 1 && facts.peers === 0 && facts.freshEmpty;
}

/**
 * One-line session gate for definition-less drives. Null where a
 * service definition exists — managed recovery owns that drive, so
 * no gate renders. Observation only, never supervision.
 */
export function sessionLabel(session: SessionState | null): string | null {
  if (session === null) return null;
  switch (session.state) {
    case "unlocked":
      return "Unlocked for this session";
    case "locked":
      return "Locked — needs passphrase";
  }
}

/**
 * Locked drives keep their local settings surfaces: configured
 * bounds read from the settings file, and the identity-pair Leave
 * card both work without an owner — so the settings tab renders
 * them instead of the unavailable overlay. Owner-backed Status
 * stays gated on unlock; managed-down drives (no session gate)
 * keep the overlay with their Start/Reinstall recovery.
 */
export function settingsSurviveLock(session: SessionState | null): boolean {
  return session !== null && session.state === "locked";
}

/**
 * How saved bounds take effect for one drive, from its registry
 * posture: `service` where no session gate exists (managed — the
 * shell restarts the service), `session` where the app holds an
 * unlock session (lock, then unlock with the typed passphrase),
 * `null` where no owner runs (locked or stopped — saved values
 * apply at the next start). The Settings view renders from this;
 * it never decides posture itself.
 */
export function restartKindFor(
  session: SessionState | null,
): "service" | "session" | null {
  if (session === null) return "service";
  return session.state === "unlocked" ? "session" : null;
}

/**
 * One configured bound for the settings view. Absent stays absent:
 * the compiled default applies and the shell does not know it, so
 * the label says exactly that — "Using Wyrd's default" — and the
 * view carries the disclosure that the shell cannot see the value.
 */
export function boundLabel(value: number | null | undefined, unit: string): string {
  if (value === null || value === undefined) {
    return "Using Wyrd's default";
  }
  return `${value} ${unit}`;
}

/** One editable bound: the key the file carries plus its UI contract. */
export interface SettingBound {
  /** The settings-file key (and sparse-update member). */
  key: string;
  /** The row label the editor shows: what the setting means to the user. */
  label: string;
  /** One line beneath the label: precisely what the implementation enforces. */
  description: string;
  /** The unit the settings file stores (validation messages only). */
  unit: string;
  /** The human unit shown beside the input. Storage is never shown in raw bytes. */
  inputUnit: string;
  /** Raw units per human unit. Storage uses 1024³ bytes; the rest are 1:1. */
  inputScale: number;
  /** Smallest acceptable whole number of raw units. Zero only where zero is meaningful (the quota: refuse-all). */
  min: number;
  /** Largest acceptable whole number of raw units. */
  max: number;
  /**
   * Slim-Settings grouping: the storage bound renders on its own
   * row; the other four collapse under "More limits" under their
   * Sync or Responsiveness heading.
   */
  group: "storage" | "sync" | "responsiveness";
  /** One consequence-focused line for the slim row; the description stays behind the ⓘ hint. */
  summary: string;
  /** Short name used in the collapsed "More limits" subtitle. */
  short: string;
}

/** Bytes in one storage unit as entered in the form (1024³, binary GB). */
const BYTES_PER_STORAGE_UNIT = 1024 * 1024 * 1024;

/**
 * The five bounds the editor owns, in file order. Labels say what
 * the setting means; descriptions say what the implementation
 * enforces — jargon (`quota`, `admitted`, `mutation`) lives here
 * in the description at most, never in the label. The validation
 * ranges mirror the shared contract (`wyrd-settings`): the backend
 * enforces them again, so this is fast feedback, never authority.
 *
 * The form shows storage in GB (1024³ bytes), never as a raw byte
 * count; the other four bound values already carry a human unit.
 * The Advanced disclosure states the byte definition so the display
 * cannot imply a different guarantee.
 */
export const SETTING_BOUNDS: SettingBound[] = [
  { key: "retained_bytes_quota", label: "Storage limit", description: "The most drive data Wyrd will keep on this device. When that limit is reached, Wyrd refuses new data before writing anything. This is not a limit on your disk's free space.", unit: "bytes", inputUnit: "GiB", inputScale: BYTES_PER_STORAGE_UNIT, min: 0, max: Number.MAX_SAFE_INTEGER, group: "storage", summary: "Most data kept on this device. New data is refused beyond it.", short: "Storage" },
  { key: "max_admit_per_pass", label: "Sync work limit", description: "How many items of sync work Wyrd starts in each sync pass. Anything beyond this waits for the next pass; nothing is dropped.", unit: "items", inputUnit: "items", inputScale: 1, min: 1, max: 1000000, group: "sync", summary: "Sync work started in each pass. Anything beyond this waits for the next pass.", short: "Sync work" },
  { key: "fetch_pass_budget_secs", label: "Download time per sync pass", description: "How long Wyrd spends downloading in one sync pass. When that time runs out, unfinished downloads wait for the next pass.", unit: "seconds", inputUnit: "seconds", inputScale: 1, min: 1, max: 86400, group: "sync", summary: "Time spent downloading in one pass. Unfinished downloads wait for the next pass.", short: "Download time" },
  { key: "max_mutation_wait_secs", label: "File change wait limit", description: "How long a change you make can wait for the content it needs from other devices. If that content does not arrive in time, the change fails and you can retry it; nothing is saved.", unit: "seconds", inputUnit: "seconds", inputScale: 1, min: 1, max: 86400, group: "responsiveness", summary: "How long a change you make waits for content it needs before it fails.", short: "File change wait" },
  { key: "open_timeout_secs", label: "File open wait limit", description: "How long Wyrd waits for a file's content to become available on this device when you open or read it. If it takes longer, the open or read fails and you can try again while the download continues.", unit: "seconds", inputUnit: "seconds", inputScale: 1, min: 1, max: 86400, group: "responsiveness", summary: "How long opening a file waits for its content before it fails.", short: "File open wait" },
];

/** The parsed result of one input: a raw value for the sparse update, or a key-named error. */
export type ParsedBound = { ok: true; raw: number } | { ok: false; error: string };

/** The bound for a key, or null for an unknown key. */
export function boundFor(key: string): SettingBound | null {
  return SETTING_BOUNDS.find((candidate) => candidate.key === key) ?? null;
}

/**
 * Initial text for one input: the configured value in the bound's
 * human unit, or empty for an absent key (Wyrd's default). Scaled
 * values drop trailing zeroes so a stored 1024³ bytes reads "1".
 */
export function formatBoundValue(bound: SettingBound, raw: number | null | undefined): string {
  if (raw === null || raw === undefined) return "";
  const scaled = raw / bound.inputScale;
  return Number(scaled.toFixed(9)).toString();
}

/**
 * Parse one input's text into the raw value the settings file takes.
 * Storage accepts a decimal number of GB; the other bounds take a
 * whole number of their unit. Every failure names the field, and the
 * raw value is always a safe integer so the sparse update is exact.
 */
export function parseBoundInput(key: string, text: string): ParsedBound {
  const bound = boundFor(key);
  if (bound === null) return { ok: false, error: `Unknown settings key "${key}"` };
  const trimmed = text.trim();
  const pattern = bound.inputScale === 1 ? /^[0-9]+$/ : /^[0-9]+(?:\.[0-9]+)?$/;
  const wholeWord = bound.inputScale === 1 ? "whole number" : "number";
  if (!pattern.test(trimmed)) {
    return { ok: false, error: `${bound.label}: enter a ${wholeWord} of ${bound.inputUnit}` };
  }
  const raw = Number(trimmed) * bound.inputScale;
  if (!Number.isSafeInteger(raw) || raw < bound.min || raw > bound.max) {
    return { ok: false, error: `${bound.label}: enter a ${wholeWord} of ${bound.inputUnit} within the allowed range` };
  }
  return { ok: true, raw };
}

/**
 * Validate one bound's input text, naming the field on refusal. Kept
 * as the error-only face of `parseBoundInput` for callers that only
 * need a message. Empty text is not an error here — the editor
 * treats it as "no change", never as zero.
 */
export function validateBoundInput(key: string, text: string): string | null {
  const parsed = parseBoundInput(key, text);
  return parsed.ok ? null : parsed.error;
}

/**
 * Base dir for suggested drive dirs: two levels up from a
 * `<base>/keys/<leaf>` credential path (leaf starting with
 * `identity` or `passphrase`), else null. Parents are the store's
 * business (it creates the chain, hardening only the leaf), so a
 * nested `<base>/drives/<name>` suggestion is safe. Pure over the
 * input so the provisioning form pins without a filesystem.
 */
export function baseDirFromIdentity(path: string): string | null {
  const trimmed = path.trim();
  if (trimmed === "") return null;
  const stripped = trimmed.endsWith("/") ? trimmed.slice(0, -1) : trimmed;
  const parts = stripped.split("/");
  if (parts.length < 4) return null;
  const leaf = parts[parts.length - 1] ?? "";
  const parent = parts[parts.length - 2] ?? "";
  if (parent !== "keys") return null;
  if (!(leaf.startsWith("identity") || leaf.startsWith("passphrase"))) return null;
  return parts.slice(0, -2).join("/") || "/";
}

/**
 * Suggested relays pre-filled in the Add-drive form (create and join
 * tabs share the entry state, so both start with this set — the user
 * keeps, edits, or clears it, and the drive saves exactly what is
 * listed). Selection method, decided for this issue: live policy
 * probes from 2026-11-19, one fresh throwaway keypair per relay,
 * publishing then reading back a gift wrap shaped like Wyrd's wire
 * format with NIP-42 auth disabled. Hard gates: no auth on
 * gift-wrap reads (trust.md T16), no payment, no restricted writes,
 * write accepted, wrap returned — then 3/3 repeat consistency and
 * NIP-66 monitor breadth. `relay.primal.net` doubles as the relay
 * the opt-in interop test already proves. Vantage-dependent
 * (availability varies by network) and unmeasured on retention, so
 * re-check periodically — this is a starting suggestion, never a
 * standing endorsement.
 */
export const SUGGESTED_RELAYS: string[] = [
  "wss://relay.primal.net",
  "wss://relay.ditto.pub",
  "wss://purplerelay.com",
  "wss://relay.snort.social",
  "wss://offchain.pub",
];

/** Suggested drive dir `<base>/drives/<name>` (`alpha` where the name is blank), else null. */
export function suggestedDriveDirFor(nameValue: string, identityPath: string): string | null {
  const base = baseDirFromIdentity(identityPath);
  if (base === null) return null;
  const safeName = nameValue.trim() === "" ? "alpha" : nameValue.trim();
  return `${base}/drives/${safeName}`;
}

/**
 * Auto-format a typed drive name into the shape the registry
 * accepts: lowercase letters, digits and dashes, at most 58
 * characters (the registry reserves six for the service prefix).
 * Runs of other characters become one dash so "My Drive!" reads
 * "my-drive" as the user types. Pure over the input so the form
 * pins without a component.
 */
export function normalizeDriveName(value: string): string {
  return value
    .toLowerCase()
    .replace(/[^a-z0-9-]+/g, "-")
    .replace(/-+/g, "-")
    .replace(/^-|-$/g, "")
    .slice(0, 58)
    .replace(/-$/g, "");
}

/** Whether a name is a committable registry token after formatting. */
export function driveNameValid(value: string): boolean {
  return value.length > 0 && value.length <= 58 && /^[a-z0-9-]+$/.test(value);
}

/**
 * Why the primary action is unavailable, in the order the person
 * fixes it. Pure over the form state so the tabs pin without a
 * component. Null entries never survive the filter: an empty array
 * means go. The filter is load-bearing, not cosmetic — an
 * unfiltered list is always non-empty, which disables the action
 * with no visible reason (the join tab shipped exactly that).
 */
export interface ProvisionBlockersInput {
  name: string;
  relaysEmpty: boolean;
  driveDir: string;
  credentialMode: CredentialMode;
  seedsReady: boolean;
  identityFile: string;
  passphraseFile: string;
  invitationFile: string;
  expectationsValid: boolean;
}

/** Create-tab blockers: identity, relays, directory, credentials. */
export function createBlockersFor(input: ProvisionBlockersInput): string[] {
  const credentialsReady =
    input.credentialMode === "store"
      ? input.seedsReady
      : input.identityFile.trim() !== "" && input.passphraseFile.trim() !== "";
  return [
    input.name.trim() === "" ? "Enter a drive name" : null,
    !driveNameValid(input.name) ? "Use a name of up to 58 lowercase letters, digits or dashes" : null,
    input.relaysEmpty ? "Add at least one relay" : null,
    input.driveDir.trim() === "" ? "Choose a drive directory under Advanced" : null,
    !credentialsReady
      ? input.credentialMode === "store"
        ? "This device's identity is unavailable — finish the identity check first"
        : "Add the identity and passphrase file paths"
      : null,
  ].filter((reason): reason is string => reason !== null);
}

/**
 * Join-tab blockers: everything create needs, plus the invitation
 * file and the optional expected pins. Filtered like the create
 * list — the unfiltered join list disabled the button permanently.
 */
export function joinBlockersFor(input: ProvisionBlockersInput): string[] {
  return [
    ...createBlockersFor(input),
    input.invitationFile.trim() === "" ? "Choose an invitation file" : null,
    !input.expectationsValid ? "Check the optional expected values — each is 64 hex characters" : null,
  ].filter((reason): reason is string => reason !== null);
}

/**
 * OS credential-store account for one drive (`wyrd-drive-<name>`,
 * `alpha` where the name is blank so the label stays stable while
 * typing). One account per drive; the label is a reference, never a
 * secret. Registry names keep the label inside the account shape
 * (1–128 bytes, no control bytes, no surrounding whitespace); the
 * form gates only on non-empty, so anything outside the registry
 * alphabet refuses at the CLI with the account rule before anything
 * provisions.
 */
export function storeAccountFor(nameValue: string): string {
  const safeName = nameValue.trim() === "" ? "alpha" : nameValue.trim();
  return `wyrd-drive-${safeName}`;
}

/**
 * Credential mode from observation: a known store or file reference
 * fixes the mode; a missing or explicitly unknown observation keeps
 * the caller's fallback so the operator selector still renders. No
 * backend is inferred from a registry name.
 */
export function credentialModeFor(
  reference: CredentialReference | null,
  fallback: CredentialMode,
): CredentialMode {
  if (reference?.backend === "os-store") return "store";
  if (reference?.backend === "file") return "file";
  return fallback;
}

/**
 * Next drive-dir value from the form's state (pure, pinned below):
 * while untouched, follow the suggestion; otherwise keep the
 * operator's value. An explicit clear marks the field touched
 * upstream, so it sticks.
 */
export function nextDriveDir(
  touched: boolean,
  current: string,
  suggested: string | null,
): string {
  if (!touched && suggested !== null && current !== suggested) return suggested;
  return current;
}

/**
 * Missing-CLI hint for version-mismatch detail: the desktop resolves
 * the version-matched `wyrd` binary as a sibling of its own binary
 * (never `PATH`), so a checkout without a built CLI reports
 * `cannot execute … No such file`. Append the build pointer where
 * the reason names that case — in a development checkout that is the
 * fix; in a packaged install the same sentence degrades to the
 * reinstall line above it. Otherwise return the reason unchanged.
 * Pure over the input, pinned below.
 */
export function withDevCliHint(reason: string): string {
  if (reason.includes("cannot execute") && reason.includes("No such file")) {
    return `${reason} — if this is a development checkout, build the CLI (cargo build -p wyrd-cli) so wyrd sits beside the desktop binary; in a packaged install, reinstall the matched pair`;
  }
  return reason;
}

/**
 * One lifecycle-operation outcome line. The exit code says what the
 * adapter ran, never what exists; the observation below carries the
 * state. Unknown and held-drive outcomes name themselves instead of
 * collapsing into failure.
 */
export function describeProvisionResult(report: ProvisionReport): string {
  const result = report.result;
  switch (result.result) {
    case "completed":
      return `Exit 0 — the CLI reported no error. Only the observation below says what happened: ${result.detail}`;
    case "expectedfailure":
      return `Exit 2 — expected failure. Only the observation below says what actually exists: ${result.detail}`;
    case "helddrive":
      return `Held drive (another process holds it — not retried): ${result.detail}`;
    case "permissionpending":
      return `Waiting on the owner socket (exit 79). The drive is registered but not verified; if macOS is asking for permission, accept the request, then check the drive again. ${result.detail}`;
    case "versionmismatch":
      return `Version mismatch (reinstall the matched pair): ${withDevCliHint(result.reason)}`;
    case "busy":
      return `Another operation is already running on ${result.drive_dir}. Wait for it to finish and try again.`;
    case "unknown":
      return `Outcome unknown: ${result.detail}. The observation below decides.`;
    case "restartfailed":
      return `The operation ${result.operation}, but the owner could not be restarted and the drive is not serving: ${result.detail}.`;
  }
}

/** Post-run drive-list summary. Never a claim about the operated drive's membership. */
export function observedRegistrySummary(report: ProvisionReport): string {
  const observed = report.observed;
  if (observed.status !== "ready") return `The drive list is not ready (${observed.status}).`;
  const names = observed.drives.map((drive) => drive.name).join(", ");
  return `Drives on this device: ${observed.drives.length}${names.length > 0 ? ` (${names})` : ""}.`;
}

/**
 * Whether one provision should leave the form: the CLI reported no
 * error (`completed`) and the post-run observation names the drive
 * dir (the registry read ready and lists it). Both halves are
 * required — a clean exit alone never advances (the registry has
 * the last word), and a refused or uncertain outcome never
 * advances even where the observation still names the drive (its
 * reason stays on the form). An unreadable or missing registry
 * proves nothing and stays false.
 */
export function shouldAdvanceAfterProvision(report: ProvisionReport, driveDir: string): boolean {
  if (report.result.result !== "completed") return false;
  const observed = report.observed;
  return (
    observed.status === "ready" &&
    observed.drives.some((drive) => drive.drive_dir === driveDir)
  );
}

/**
 * A completed operation whose post-run observation has not caught up yet.
 * The registry is read again once before the form keeps the report: a
 * create can be committed when the immediate read still shows `nofile`.
 * Refused, held or unknown outcomes never get a second read — they stay
 * on the form with their reason.
 */
export function shouldRereadAfterProvision(report: ProvisionReport, driveDir: string): boolean {
  return report.result.result === "completed" && !shouldAdvanceAfterProvision(report, driveDir);
}

/**
 * Whether one removal has been confirmed by its post-run observation.
 * The inverse of the add rule: a clean exit alone never advances; the
 * observed state has the last word. A full delete is confirmed only
 * when a ready registry no longer names the drive dir. A keep-local
 * leave keeps the drive registered on purpose, so its confirmation is
 * the owner's terminal membership tip answering *alongside* the still
 * listed drive. An unreadable registry, an absent tip, or any refusal
 * or held outcome proves nothing and keeps the report on screen with
 * a way back.
 *
 * Known limit: a non-owner leave authors nothing yet also exits 0 with
 * the tip still answering — the shell cannot tell it from a real leave
 * through this observation. The overview banner carries the full
 * report on the advance path so that refusal text stays visible and a
 * no-op is never presented as a finished removal.
 */
export function shouldAdvanceAfterRemoval(
  report: ProvisionReport,
  driveDir: string,
  keepLocalData: boolean,
): boolean {
  if (report.result.result !== "completed") return false;
  if (report.observed.status !== "ready") return false;
  const listed = report.observed.drives.some((drive) => drive.drive_dir === driveDir);
  return keepLocalData ? listed && report.membership !== null : !listed;
}

/** Post-run membership tip for the operated drive; absent owner answer stays unknown. */
export function membershipSummary(report: ProvisionReport): string {
  const membership = report.membership;
  if (membership === null) return "Membership: unknown (the owner did not answer).";
  const epoch = membership.epoch === null ? "no tip yet" : `epoch ${membership.epoch}`;
  return `Membership: ${plural(membership.known_members, "member", "members")}, ${epoch}.`;
}

/**
 * Divergence input, read straight from one terminal observe answer:
 * the owner's eligible-head count plus its live-head rows and the
 * pending/unfetchable remainder. Nothing is inferred, nothing is
 * fetched — the verdict below only restates what the owner reported.
 * The derivation mirrors `wyrd-core`'s `DivergenceState::from_branches`
 * (more than one eligible head means diverged); the label mirrors
 * `BranchHead::label` (`epoch … author … snapshot …`, first 8 hex of
 * the snapshot id, never `@N`).
 */
export interface DivergenceInput {
  eligible: number;
  liveHeads: WireHeadSummary[];
  pendingHeads: number;
  unfetchableHeads: number;
}

/** One diverged branch, labelled by facts the owner already holds. */
export interface DivergenceBranch {
  epoch: number;
  author: string;
  snapshot: string;
  label: string;
}

/**
 * The desktop's divergence verdict. `diverged` and `none-observed`
 * both require a complete head picture; `incomplete` makes no
 * convergence claim at all — the observed rows ride along only so
 * the card can show what was seen, never as a verdict.
 */
export type DivergenceVerdict =
  | { kind: "diverged"; branches: DivergenceBranch[] }
  | { kind: "none-observed" }
  | { kind: "incomplete"; branches: DivergenceBranch[] };

/** Branch label in the core's words: facts, never a number. */
export function divergenceBranchLabel(epoch: number, author: string, id: string): string {
  return `epoch ${epoch} author ${author} snapshot ${id.slice(0, 8)}`;
}

function divergenceBranches(liveHeads: WireHeadSummary[]): DivergenceBranch[] {
  return liveHeads.map((head) => ({
    epoch: head.epoch,
    author: head.author,
    snapshot: head.id,
    label: divergenceBranchLabel(head.epoch, head.author, head.id),
  }));
}

/**
 * Verdict from one observe answer. Pending or unfetchable heads mean
 * the head picture is incomplete, so no claim is made either way; a
 * complete picture with two or more eligible heads is diverged,
 * anything else is "no divergence observed" — never "converged",
 * which would claim more than the observation supports.
 */
export function divergenceVerdict(input: DivergenceInput): DivergenceVerdict {
  const branches = divergenceBranches(input.liveHeads);
  if (input.pendingHeads > 0 || input.unfetchableHeads > 0) {
    return { kind: "incomplete", branches };
  }
  if (input.eligible >= 2) {
    return { kind: "diverged", branches };
  }
  return { kind: "none-observed" };
}

/**
 * Divergence adds no attention banner: the hero names the Diverged
 * headline with the next step, and the card carries the branch
 * detail. A third repetition would stack the same sentence three
 * times down the page.
 */
export function divergenceAttention(_input: DivergenceInput): string[] {
  return [];
}

/**
 * One policy-operation outcome line. The counts are the owner's
 * terminal answer — `(kept, already, files, dirs)` — never an
 * optimistic update: the view re-reads status after success and
 * renders that instead.
 */
export function describePolicyCounts(
  op: "pin" | "unpin" | "evict",
  counts: [number, number, number, number],
): string {
  const [kept, already, files, dirs] = counts;
  switch (op) {
    case "pin":
      return `Kept ${kept} chunks (${already} already kept) across ${files} files, ${dirs} dirs.`;
    case "unpin":
      return `Released ${kept} chunks (${already} already released) across ${files} files, ${dirs} dirs.`;
    case "evict":
      return `Released ${kept} local chunks (${already} already remote) across ${files} files, ${dirs} dirs. Nothing was deleted.`;
  }
}

/**
 * The one refusal with a load-bearing meaning for the storage
 * card: evicting under a pinned subtree refuses before committing
 * anything. Every other code renders with its own message.
 */
export function policyRefusalNote(code: string): string | null {
  if (code === "PinnedPresent") {
    return "Kept data blocks this: the path holds pinned content. Unpin first, then release — nothing changed.";
  }
  return null;
}

/** The toast channel for one provisioning verdict. */
export type ProvisionToast = "success" | "error" | "warning" | "info";

/**
 * One provisioning verdict as a notification: the toast channel,
 * the short title, and the full verbatim detail. The title names
 * the operation the caller labels (e.g. "Removal"); the detail is
 * the `describeProvisionResult` text the inline card renders, so
 * the toast, the center entry, and the card never disagree. Toasts
 * render `shortDetail` (truncated display, never reworded); the
 * center entry and the card carry the full text.
 */
export function provisionNotice(
  report: ProvisionReport,
  label: string,
): { toast: ProvisionToast; title: string; detail: string; shortDetail: string; ok: boolean } {
  const detail = describeProvisionResult(report);
  const shortDetail = detail.length > 180 ? `${detail.slice(0, 180)}…` : detail;
  const result = report.result;
  switch (result.result) {
    case "completed":
      return { toast: "success", title: `${label} completed`, detail, shortDetail, ok: true };
    case "expectedfailure":
      return { toast: "error", title: `${label} refused`, detail, shortDetail, ok: false };
    case "helddrive":
      return { toast: "warning", title: `${label} held`, detail, shortDetail, ok: false };
    case "permissionpending":
      return { toast: "info", title: `${label} waiting`, detail, shortDetail, ok: false };
    case "versionmismatch":
      return { toast: "error", title: `${label} mismatched`, detail, shortDetail, ok: false };
    case "busy":
      return { toast: "warning", title: `${label} busy`, detail, shortDetail, ok: false };
    case "unknown":
      return { toast: "warning", title: `${label} unconfirmed`, detail, shortDetail, ok: false };
    case "restartfailed":
      return { toast: "error", title: `${label} needs attention`, detail, shortDetail, ok: false };
  }
}

/** One live state worth a person's attention, derived at render
 * from the last status answer — never stored, never toasted. */
export interface StandingNotice {
    /** Stable key for list rendering (e.g. "diverged"). */
    key: string;
    /** Short state name, e.g. "Drive diverged". */
    title: string;
    /** Verbatim state line in the core's words. */
    detail: string;
}

/**
 * Standing attention states from the last status answer. Empty
 * where nothing needs attention (zero or one eligible head with a
 * complete picture). Branch labels name facts, never numbers.
 */
export function standingNotices(input: DivergenceInput): StandingNotice[] {
    const verdict = divergenceVerdict(input);
    if (verdict.kind === "diverged") {
        const branches = verdict.branches.map((branch) => branch.label).join("; ");
        return [
            {
                key: "diverged",
                title: "Drive diverged",
                detail: `This drive has diverged (${input.eligible} eligible heads). ${branches}`,
            },
        ];
    }
    if (verdict.kind === "incomplete") {
        return [
            {
                key: "incomplete",
                title: "Head picture incomplete",
                detail: `Head status is incomplete: ${input.pendingHeads} pending, ${input.unfetchableHeads} unfetchable. No divergence claim is made until every head is fetched.`,
            },
        ];
    }
    return [];
}

/**
 * The hero headline for the redesigned Status screen: one
 * per-state headline plus a plain body, never a whole-drive green
 * verdict. Priority is first-run, divergence, pause, stale data,
 * then any other observed problem; a drive with none of those
 * reads "Up to date". The first-run body is the mock's sharing
 * invitation, and only it offers the Add-device route.
 */
export interface StatusHero {
    headline: string;
    body: string;
    tone: "ok" | "attention" | "busy" | "paused";
    showAddDevice: boolean;
    /** Paused owns the primary action: resume lives in the hero, as Add-device does in first-run. */
    showResumeSync: boolean;
}

export interface StatusHeroInput {
    firstRun: boolean;
    diverged: boolean;
    incomplete: boolean;
    paused: boolean;
    staleDetail: string | null;
    waiting: number;
    attentionCount: number;
}

export function statusHero(input: StatusHeroInput): StatusHero {
    if (input.firstRun) {
        return {
            headline: "Ready to share",
            body: "Only this device is a member, so there is nothing to sync yet. Add a device to start sharing this drive.",
            tone: "ok",
            showAddDevice: true,
            showResumeSync: false,
        };
    }
    if (input.diverged) {
        return {
            headline: "Diverged",
            body: "Decide with the person using that device — drives do not merge themselves.",
            tone: "attention",
            showAddDevice: false,
            showResumeSync: false,
        };
    }
    if (input.incomplete) {
        return {
            headline: "Catching up",
            body: "Some updates have not arrived yet.",
            tone: "busy",
            showAddDevice: false,
            showResumeSync: false,
        };
    }
    if (input.paused) {
        return {
            headline: "Paused",
            body: "Nothing moves until you resume it.",
            tone: "paused",
            showAddDevice: false,
            showResumeSync: true,
        };
    }
    if (input.staleDetail !== null) {
        return {
            headline: "Stale copy",
            body: `The served data is stale: ${input.staleDetail}.`,
            tone: "attention",
            showAddDevice: false,
            showResumeSync: false,
        };
    }
    if (input.attentionCount > 0) {
        return {
            headline: "Needs attention",
            body: "The drive reported something that needs attention — see below.",
            tone: "attention",
            showAddDevice: false,
            showResumeSync: false,
        };
    }
    if (input.waiting > 0) {
        return {
            headline: "Syncing",
            body: `${input.waiting} item${input.waiting === 1 ? "" : "s"} waiting to move.`,
            tone: "busy",
            showAddDevice: false,
            showResumeSync: false,
        };
    }
    return {
        headline: "Up to date",
        body: "The drive is running and nothing needs attention.",
        tone: "ok",
        showAddDevice: false,
        showResumeSync: false,
    };
}

/** One Status tile: a small label, a headline fact, and its subline. */
export interface StatusTile {
    label: string;
    headline: string;
    subline: string;
}

/** Membership as a tile: the count plus who else is here, if anyone. */
export function devicesTile(knownMembers: number, peers: number): StatusTile {
    if (knownMembers <= 1 && peers === 0) {
        return { label: "Devices", headline: "1", subline: "This device only" };
    }
    if (peers > 0) {
        return {
            label: "Devices",
            headline: `${knownMembers}`,
            subline: `${peers} other device${peers === 1 ? "" : "s"} connected`,
        };
    }
    const others = knownMembers - 1;
    return {
        label: "Devices",
        headline: `${knownMembers}`,
        subline: `${others} other device${others === 1 ? "" : "s"}, none connected`,
    };
}

/** Relay connectivity as a tile: how many of the configured relays answered. */
export function connectionTile(connectedRelays: number, totalRelays: number): StatusTile {
    if (totalRelays === 0) {
        return { label: "Connection", headline: "No relays", subline: "Nothing connected at the last pass" };
    }
    return {
        label: "Connection",
        headline: `${connectedRelays} of ${totalRelays}`,
        subline: totalRelays === 1 ? "relay connected" : "relays connected",
    };
}

export interface SyncTileInput {
    paused: boolean;
    stale: boolean;
    diverged: boolean;
    waiting: number;
    converged: boolean;
}

/** Sync progress as a tile: pause, staleness, diverged branches,
 * waiting work, or convergence — never a drive verdict. */
export function syncTile(input: SyncTileInput): StatusTile {
    if (input.paused) {
        return { label: "Sync", headline: "Paused", subline: "Resumes when you resume sync" };
    }
    if (input.stale) {
        return { label: "Sync", headline: "Stale", subline: "Showing the last good copy" };
    }
    if (input.diverged) {
        return { label: "Sync", headline: "Branches differ", subline: "Needs a decision" };
    }
    if (input.waiting > 0) {
        return {
            label: "Sync",
            headline: "Syncing",
            subline: `${input.waiting} item${input.waiting === 1 ? "" : "s"} waiting`,
        };
    }
    if (!input.converged) {
        return { label: "Sync", headline: "Catching up", subline: "Some updates pending" };
    }
    return { label: "Sync", headline: "Up to date", subline: "Nothing waiting" };
}

/**
 * Display name for one roster row: the self-chosen label where the
 * pairing material carried one, else a short-id fallback ("Device
 * 1a2b3c4d"). The label is display-only text — never a key, never
 * a path, never authorization — and a missing label means nothing
 * about whether the device joined. Bidi controls (overrides,
 * embeds and isolates) are stripped: a label renders left-to-right
 * and cannot reorder the row around it.
 */
export function deviceDisplayName(entry: WireRosterEntry): string {
  if (entry.label !== null && entry.label.trim() !== "") return neutralizeBidi(entry.label);
  return `Device ${entry.device_id.slice(0, 8)}`;
}

/** Strip Unicode bidi controls so display-only text cannot reorder its row. */
export function neutralizeBidi(text: string): string {
  // Overrides, embeds and their pop (U+202A–U+202E) plus the isolate
  // controls (U+2066–U+2069). Directional marks (U+200E/U+200F) stay:
  // legitimate text uses them and they cannot reorder content.
  return text.replace(/[\u202A-\u202E\u2066-\u2069]/g, "");
}

/** A counted noun that stays grammatical at one and zero: "1 carry", "0 carries". */
export function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

/** Role in the roster's own words: exactly the log's sets at the tip. */
export function deviceRoleLabel(entry: WireRosterEntry): string {
  switch (entry.role) {
    case "Owner":
      return "Owner";
    case "Member":
      return "Member";
    case "Reader":
      return "Reader";
  }
}

/**
 * Invited line for a ledger-joined row. The chip beside it already
 * reads "Invited", so this line never repeats the word — it names
 * the source and the ledger date instead. The ledger cannot know a
 * device has not joined, only that this app invited it and nobody
 * dismissed the entry — so the chip reads "Invited", never
 * "Pending" or "Waiting to join".
 */
export function invitedLine(invitedAt: number | null): string {
  if (invitedAt === null || !Number.isFinite(invitedAt) || invitedAt <= 0) {
    return "Invited from here";
  }
  const date = new Date(invitedAt * 1000);
  const month = date.toLocaleString("en-US", { month: "short", timeZone: "UTC" });
  const day = date.getUTCDate();
  return `Invited from here · ${month} ${day}`;
}

/**
 * Pasted pairing material, split into the invite form's fields. The
 * material is two public 64-hex lines (device id, then encryption
 * key) with the self-chosen label beside them out-of-band — pasting
 * the whole block fills all three fields instead of requiring
 * typing. First two hex lines win; the first other non-empty line
 * (at most 64 characters) is the label.
 */
export interface ParsedPairing {
  device: string | null;
  encryptionKey: string | null;
  label: string | null;
}

export function parsePairingMaterial(text: string): ParsedPairing {
  const parsed: ParsedPairing = { device: null, encryptionKey: null, label: null };
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (line === "") continue;
    if (isPairingHex(line)) {
      if (parsed.device === null) parsed.device = line;
      else if (parsed.encryptionKey === null) parsed.encryptionKey = line;
      continue;
    }
    if (parsed.label === null && line.length <= 64) parsed.label = line;
  }
  return parsed;
}

/**
 * Integrity flag for a roster label, or null where the label is
 * fine. Two cases: the label duplicates another row's label, or it
 * looks like a device id (8+ hex characters) and could be mistaken
 * for one. Display-only text can impersonate — the ID below the
 * label stays the authority, and the confirms lead with it.
 */
export function labelFlag(entry: WireRosterEntry, entries: WireRosterEntry[]): string | null {
  const label = entry.label?.trim() ?? "";
  if (label === "") return null;
  if (entries.some((other) => other !== entry && other.label?.trim() === label)) {
    return "Same label as another row — use the ID below.";
  }
  if (/^[0-9a-fA-F]{8,}$/.test(label)) {
    return "Label looks like a device id — the ID below is the real one.";
  }
  return null;
}

/**
 * Author display for one divergence branch: the roster's
 * self-chosen label where this device knows one, else the short-id
 * fallback. Display-only, like every other device name.
 */
export function rosterLabelFor(author: string, roster: WireRoster | null): string {
  if (roster !== null) {
    const entry = roster.entries.find((candidate) => candidate.device_id === author);
    if (entry !== undefined) return deviceDisplayName(entry);
  }
  return `Device ${author.slice(0, 8)}`;
}
