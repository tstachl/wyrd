// Per-operation wrappers over the Tauri command surface
// (`crates/wyrd-desktop/src/commands.rs`). One wrapper per
// command, same name, same arguments — this module invents no
// command names and no argument shapes. Owner-operation wrappers
// forward through the single `invokeCommand` path and return the
// typed `IpcResult`; the local query (`listDrives`) forwards
// through `invokeValue` and returns its state struct directly —
// unknown states ride inside the payload, and any rejection
// throws. Result shapes are mirrored in `./results.ts`.
//
// Every drive-scoped wrapper takes `driveDir` first: the absolute
// drive directory as an exact string, matching the backend's
// `drive_dir` command parameter (Tauri maps it to `driveDir` on
// the wire). The selected drive is presentation state, never an
// authorization boundary — the wrapper passes the caller's string
// through verbatim and resolves nothing implicitly.

import { invokeCommand, invokeValue } from "./client.js";
import type { IpcResult } from "./types.js";
import type {
  CredentialReference,
  Diagnostics,
  DiagnosticsExport,
  DriveSettingsState,
  ExternalDrivesState,
  FinderIntegration,
  KeyDefaults,
  OnboardingReport,
  ProvisionReport,
  RecordedInvitation,
  RegistryState,
  Served,
  SocketResolution,
  SettingsWriteReport,
  SparseUpdateArgs,
  WireAttr,
  WireDiagnosticLevel,
  WireDirEntry,
  WireFreshness,
  WireLiveness,
  WireMutationKind,
  WireMutationOutcome,
  WireNode,
  WireParentToken,
  WirePolicyStatus,
  WireRoster,
  WireSyncStatus,
} from "./results.js";

export function lookup(driveDir: string, path: string): Promise<IpcResult<Served<WireNode>>> {
  return invokeCommand<Served<WireNode>>("lookup", { driveDir, path });
}

export function stat(driveDir: string, path: string): Promise<IpcResult<Served<WireAttr>>> {
  return invokeCommand<Served<WireAttr>>("stat", { driveDir, path });
}

export function readdir(
  driveDir: string,
  path: string,
): Promise<IpcResult<Served<WireDirEntry[]>>> {
  return invokeCommand<Served<WireDirEntry[]>>("readdir", { driveDir, path });
}

export function read(driveDir: string, path: string): Promise<IpcResult<Served<number[]>>> {
  return invokeCommand<Served<number[]>>("read", { driveDir, path });
}

export function observe(driveDir: string): Promise<IpcResult<WireSyncStatus>> {
  return invokeCommand<WireSyncStatus>("observe", { driveDir });
}

/**
 * The membership projection with the invitation ledger joined in:
 * the viewer, its explicit permissions, and one row per tip member.
 * Read-only; ledger writes ride their own ops. An unobserved drive
 * refuses — never a known-but-empty roster.
 */
export function roster(driveDir: string): Promise<IpcResult<WireRoster>> {
  return invokeCommand<WireRoster>("roster", { driveDir });
}

/**
 * Record an invitation in this app's local ledger after the CLI
 * invite wrote the sealed file: the device, where the file went,
 * and the optional display label from the pairing material.
 * Answers the server-stamped write time.
 */
export function recordInvitation(
  driveDir: string,
  device: string,
  outPath: string,
  label?: string | null,
): Promise<IpcResult<RecordedInvitation>> {
  return invokeCommand<RecordedInvitation>("record_invitation", {
    driveDir,
    device,
    outPath,
    label: label ?? null,
  });
}

/**
 * Forget one invitation: delete its ledger entry. Absence is still
 * a success (`false`), never a refusal.
 */
export function dismissInvitation(driveDir: string, device: string): Promise<IpcResult<boolean>> {
  return invokeCommand<boolean>("dismiss_invitation", { driveDir, device });
}

export function liveness(driveDir: string): Promise<IpcResult<WireLiveness>> {
  return invokeCommand<WireLiveness>("liveness", { driveDir });
}

export function freshness(driveDir: string): Promise<IpcResult<WireFreshness>> {
  return invokeCommand<WireFreshness>("freshness", { driveDir });
}

export function captureParent(
  driveDir: string,
  path: string,
): Promise<IpcResult<WireParentToken>> {
  return invokeCommand<WireParentToken>("capture_parent", { driveDir, path });
}

export function submit(
  driveDir: string,
  kind: WireMutationKind,
): Promise<IpcResult<WireMutationOutcome>> {
  return invokeCommand<WireMutationOutcome>("submit", { driveDir, kind });
}

export function reconcileLookup(
  driveDir: string,
  path: string,
): Promise<IpcResult<Served<WireNode> | null>> {
  return invokeCommand<Served<WireNode> | null>("reconcile_lookup", { driveDir, path });
}

export type PolicyCounts = [number, number, number, number];

/**
 * Promise retention for every chunk under a path. A
 * policy-executor operation, not the mutation queue — it never
 * authors drive content, only what this device keeps.
 */
export function policyPin(driveDir: string, path: string): Promise<IpcResult<PolicyCounts>> {
  return invokeCommand<PolicyCounts>("policy_pin", { driveDir, path });
}

/** Release the retention promise for every pinned chunk under a path. */
export function policyUnpin(driveDir: string, path: string): Promise<IpcResult<PolicyCounts>> {
  return invokeCommand<PolicyCounts>("policy_unpin", { driveDir, path });
}

/**
 * Return unpinned content under a path to remote-only. Local
 * availability only — never deletion, never remote removal. A
 * pinned subtree refuses with `PinnedPresent` before committing
 * anything; that refusal arrives verbatim.
 */
export function policyEvict(driveDir: string, path: string): Promise<IpcResult<PolicyCounts>> {
  return invokeCommand<PolicyCounts>("policy_evict", { driveDir, path });
}

/**
 * One on-demand policy status read. `complete: false` is a prefix,
 * never the whole — narrow the path or accept the aggregate as
 * partial.
 */
export function policyStatus(
  driveDir: string,
  path: string,
): Promise<IpcResult<Served<WirePolicyStatus>>> {
  return invokeCommand<Served<WirePolicyStatus>>("policy_status", { driveDir, path });
}

/**
 * Defer network work and obligation discharge from the next pass.
 * Idempotent; answers with the switch as it reads back.
 * Configuration, never a mutation.
 */
export function pauseDrive(driveDir: string): Promise<IpcResult<boolean>> {
  return invokeCommand<boolean>("pause", { driveDir });
}

/**
 * Return to an ordinary pass. Idempotent; answers with the switch
 * as it reads back. Configuration, like `pauseDrive`.
 */
export function resumeDrive(driveDir: string): Promise<IpcResult<boolean>> {
  return invokeCommand<boolean>("resume", { driveDir });
}

/**
 * Drop the connection for one drive and mint a new instance
 * against the same drive. Called explicitly (the unavailable
 * view's retry) after an unconfirmed answer — never
 * automatically, and recovery proves nothing about the prior
 * operation. Where no connection exists yet, this establishes
 * one.
 */
export function reconnect(driveDir: string): Promise<IpcResult<null>> {
  return invokeCommand<null>("reconnect", { driveDir });
}

/**
 * Every registered drive plus per-drive reachability, verified this
 * session. Infallible: unknown states ride inside the payload.
 */
export function listDrives(): Promise<RegistryState> {
  return invokeValue<RegistryState>("list_drives");
}

/**
 * One drive's configured bounds, as configured — never defaults,
 * never effective posture. `driveDir` selects the section without
 * touching any owner connection. Infallible: unknown states ride
 * inside the payload.
 */
export function driveSettings(driveDir: string): Promise<DriveSettingsState> {
  return invokeValue<DriveSettingsState>("drive_settings", { driveDir });
}

/**
 * One drive's credential backend, observed from its deployment
 * config through the installed CLI. A reference only — never secret
 * contents. Infallible: the unknown state rides inside the payload.
 */
export function driveCredentialReference(driveDir: string): Promise<CredentialReference> {
  return invokeValue<CredentialReference>("drive_credential_reference", { driveDir });
}

/**
 * Apply one sparse update to one drive's settings section through
 * the installed CLI, then re-read. One drive plus one sparse update
 * (set-list with values, clear-list) — never a whole-document
 * replacement. Infallible: the outcome plus the post-run
 * observation ride inside the payload.
 */
export function applySettings(
  driveDir: string,
  update: SparseUpdateArgs,
): Promise<SettingsWriteReport> {
  return invokeValue<SettingsWriteReport>("drive_settings_write", { driveDir, update });
}

/**
 * The persisted application-wide diagnostics level. A local query:
 * no owner connection, no drive identity — the level is read from
 * `settings.json`, so it is visible even while every drive is
 * locked. Infallible: unreadable states ride inside the payload.
 */
export function diagnosticsLevel(): Promise<Diagnostics> {
  return invokeValue<Diagnostics>("diagnostics_level");
}

/**
 * Set the application-wide diagnostics level on one drive's running
 * owner and read it back over the same exchange. The owner persists
 * the setting and publishes the File Provider mirror; this answer
 * only confirms delivery. The shell re-reads `diagnosticsLevel` to
 * decide what the UI shows — never this optimistic answer.
 */
export function diagnosticsSet(
  driveDir: string,
  level: WireDiagnosticLevel,
): Promise<IpcResult<WireDiagnosticLevel>> {
  return invokeCommand<WireDiagnosticLevel>("diagnostics_set", { driveDir, level });
}

/**
 * Explicitly build a temporary local diagnostics bundle. No drive,
 * no owner, no network: the backend writes one private file and
 * returns its path. The user takes any further step themselves.
 */
export function diagnosticsExport(): Promise<DiagnosticsExport> {
  return invokeValue<DiagnosticsExport>("diagnostics_export");
}

/**
 * Latest structured socket resolution from the File Provider
 * extension's allowlisted sink. A local query: no drive, no owner,
 * no network, and no parse of an opaque unified-log line. `absent`
 * means no detailed resolution record is observable yet.
 */
export function diagnosticsSocketResolution(): Promise<SocketResolution> {
  return invokeValue<SocketResolution>("diagnostics_socket_resolution");
}

/**
 * Finder integration state of this installed build. A local query:
 * no drive, no owner, no network. The backend inspects the bundled
 * appex's provisioning profile, so an ad-hoc or stable-identity dev
 * install is reported honestly instead of through Finder's generic
 * server/network banner.
 */
export function finderIntegration(): Promise<FinderIntegration> {
  return invokeValue<FinderIntegration>("finder_integration");
}

// Provisioning operations (constrained CLI adapter surface). One
// wrapper per command, same names and argument shapes — this module
// invents nothing. Secret paths travel, never contents; every call
// returns the operation outcome plus the post-run observation, and
// observed state decides the display. Infallible: outcomes ride
// inside the payload, rejections throw `IpcTransportError`.

export interface ProvisionCreateArgs {
  name: string;
  driveDir: string;
  relays: string[];
  /** Credential path, never contents. Required with the file backend; the seed identity beside a store bootstrap. */
  identityFile?: string;
  /** Credential path, never contents. Required with the file backend; the seed passphrase beside a store bootstrap. */
  passphraseFile?: string;
  /** Credential backend selector: absent or `"file"` reads files; `"os-store"` resolves the drive through the OS credential store. */
  credentialBackend?: string;
  /** OS credential-store account naming the drive's item. Required exactly where the backend is `"os-store"`. */
  credentialAccount?: string;
  mode: string;
  mountpoint?: string;
  noService: boolean;
}

export interface ProvisionJoinArgs extends ProvisionCreateArgs {
  invitationFile: string;
  /** Expected owner pin (64 hex): the inviter the invitee meant to trust. */
  expectedOwner?: string;
  /** Expected drive pin (64 hex): the drive being joined. */
  expectedDrive?: string;
  /** Expected genesis pin (64 hex): the genesis transition the invitation must carry. */
  expectedGenesis?: string;
}

export interface ProvisionLeaveArgs {
  driveDir: string;
  /** Credential path, never contents. Required with the file backend; refused beside a store reference. */
  identityFile?: string;
  /** Credential path, never contents. Required with the file backend; refused beside a store reference. */
  passphraseFile?: string;
  /** Credential backend selector: absent or `"file"` reads files; `"os-store"` resolves the drive through the OS credential store. */
  credentialBackend?: string;
  /** OS credential-store account naming the drive's item. Required exactly where the backend is `"os-store"`. */
  credentialAccount?: string;
  acknowledged: boolean;
}

/** Shared credential reference for the sharing commands: paths, never contents; one backend per drive. */
export interface SharingCredentials {
  driveDir: string;
  /** Credential path, never contents. Required with the file backend; refused beside a store reference. */
  identityFile?: string;
  /** Credential path, never contents. Required with the file backend; refused beside a store reference. */
  passphraseFile?: string;
  /** Credential backend selector: absent or `"file"` reads files; `"os-store"` resolves the drive through the OS credential store. */
  credentialBackend?: string;
  /** OS credential-store account naming the drive's item. Required exactly where the backend is `"os-store"`. */
  credentialAccount?: string;
}

/** Invite one device through the installed CLI (`member invite`). */
export interface ProvisionInviteArgs extends SharingCredentials {
  /** Device id to admit, 64 hex characters (the pairing material's `device` line). Public, never a secret. */
  device: string;
  /** Registered encryption key, 64 hex characters (the pairing material's `encryption-key` line). Public, never a secret. */
  encryptionKey: string;
  /** Where to write the sealed invitation file. Refused where the file already exists. */
  out: string;
  /** Admit as a reader instead of a full member. */
  reader: boolean;
}

/** Reissue one device's sealed invitation through the installed CLI (`member reissue`). Authors nothing new. */
export interface ProvisionReissueArgs extends SharingCredentials {
  /** Device whose invitation to reissue, 64 hex characters. Public, never a secret. */
  device: string;
  /** Where to write the sealed invitation file. Refused where the file already exists. */
  out: string;
}

/** Export this device's pairing material through the installed CLI (`device pairing-request`). */
export interface PairingExportArgs extends SharingCredentials {
  /** Where to write the pairing material file (two public lines). Refused where the file already exists. */
  out: string;
}

/** Export one drive's namespace through the installed CLI (`export`). */
export interface DriveExportArgs extends SharingCredentials {
  /** Where to write the plain tree. Must not exist or must be empty — a populated destination refuses. */
  out: string;
}

/** Remove a device from the membership through the installed CLI (`member remove`). */
export interface ProvisionRemoveArgs extends SharingCredentials {
  /** Device to remove, 64 hex characters. Public, never a secret. */
  device: string;
  /** Last-owner terminal confirmation carried to the CLI's `--yes`. */
  acknowledged: boolean;
}

/** Force a fresh epoch secret through the installed CLI (`member rotate`). Membership unchanged. */
export interface ProvisionRotateArgs extends SharingCredentials {}

/** Hand ownership to a member through the installed CLI (`member set-owner`). */
export interface ProvisionSetOwnerArgs extends SharingCredentials {
  /** The new owner, 64 hex characters. Public, never a secret. */
  device: string;
}

/** Which offline membership projection to read. */
export type MemberReadView = "list" | "log" | "status";

/** Read one offline membership projection through the installed CLI (`member list|log|status`). Authors nothing. */
export interface ProvisionMemberReadArgs extends SharingCredentials {
  /** Which projection to read. */
  view: MemberReadView;
}

/** Remove one drive's local data through the installed CLI. */
export interface ProvisionDeleteArgs {
  driveDir: string;
  /** Credential path, never contents. Required with the file backend; refused beside a store reference. */
  identityFile?: string;
  /** Credential path, never contents. Required with the file backend; refused beside a store reference. */
  passphraseFile?: string;
  /** Credential backend selector: absent or `"file"` reads files; `"os-store"` resolves the drive through the OS credential store. */
  credentialBackend?: string;
  /** OS credential-store account naming the drive's item. Required exactly where the backend is `"os-store"`. */
  credentialAccount?: string;
  /** Terminal confirmation carried to the CLI's `--yes`. */
  acknowledged: boolean;
}

export interface ProvisionReconfigureArgs {
  driveDir: string;
  relays: string[];
  /** Credential path, never contents. Required with the file backend; refused beside a store reference. */
  identityFile?: string;
  /** Credential path, never contents. Required with the file backend; refused beside a store reference. */
  passphraseFile?: string;
  /** Credential backend selector: absent or `"file"` reads files; `"os-store"` resolves the drive through the OS credential store. */
  credentialBackend?: string;
  /** OS credential-store account naming the drive's item. Required exactly where the backend is `"os-store"`. */
  credentialAccount?: string;
  mode: string;
  mountpoint?: string;
  noService: boolean;
}

export interface ProvisionServiceStartArgs {
  driveDir: string;
}

export interface ProvisionServiceEnableArgs {
  driveDir: string;
}

export interface ProvisionServiceDisableArgs {
  driveDir: string;
}

/**
 * Create one drive through the installed CLI, then re-read and
 * probe. `mode` is `vault` or `mount` (`mount` needs `mountpoint`).
 */
export function provisionCreate(args: ProvisionCreateArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_create", { args });
}

/**
 * Join one drive through the installed CLI with the sealed
 * invitation file, then re-read and probe.
 */
export function provisionJoin(args: ProvisionJoinArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_join", { args });
}

/**
 * Leave the drive through the installed CLI, then re-observe.
 * `acknowledged` carries the sole-owner terminal confirmation.
 */
export function provisionLeave(args: ProvisionLeaveArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_leave", { args });
}

/**
 * Invite one device through the installed CLI (`member invite`), then re-observe.
 * `device` and `encryptionKey` are the pairing material's public lines;
 * `out` refuses where the file already exists.
 */
export function provisionInvite(args: ProvisionInviteArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_invite", { args });
}

/**
 * Reissue one device's sealed invitation through the installed CLI
 * (`member reissue`), then re-observe. Authors nothing new.
 */
export function provisionReissue(args: ProvisionReissueArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_reissue", { args });
}

/**
 * Export this device's pairing material through the installed CLI
 * (`device pairing-request`), then re-observe (unchanged by design).
 * The file holds two public lines and travels out-of-band to the owner.
 */
export function pairingExport(args: PairingExportArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("pairing_export", { args });
}

/**
 * Read this device's pairing material text through the installed
 * CLI in display mode (`device pairing-request` with no `out`
 * path): stages (or reuses) the secret and returns the two public
 * lines for display or copy. No file is written and no membership
 * is authored. Refusals follow the owner taxonomy (`describe`
 * renders them); the text itself is public, never a secret.
 */
export interface PairingMaterialArgs extends SharingCredentials {}

export function pairingMaterial(args: PairingMaterialArgs): Promise<IpcResult<string>> {
  return invokeCommand<string>("pairing_material", { args });
}

/**
 * Export one drive's namespace through the installed CLI
 * (`export`), then re-observe. `out` must not exist or must be
 * empty — a populated destination refuses before any process
 * spawns. Authors nothing; the output needs no wyrd software to
 * read afterward.
 */
export function driveExport(args: DriveExportArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("drive_export", { args });
}

/**
 * Remove a device from the membership through the installed CLI
 * (`member remove`), then re-observe. `acknowledged` carries the
 * last-owner terminal confirmation to `--yes`.
 */
export function provisionRemove(args: ProvisionRemoveArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_remove", { args });
}

/**
 * Force a fresh epoch secret through the installed CLI (`member
 * rotate`), then re-observe. Membership unchanged.
 */
export function provisionRotate(args: ProvisionRotateArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_rotate", { args });
}

/**
 * Hand ownership to a member through the installed CLI (`member
 * set-owner`), then re-observe.
 */
export function provisionSetOwner(args: ProvisionSetOwnerArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_set_owner", { args });
}

/**
 * Read one offline membership projection through the installed CLI
 * (`member list|log|status`), then re-observe. Authors nothing; the
 * report travels as opaque display detail, never parsed.
 */
export function provisionMemberRead(args: ProvisionMemberReadArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_member_read", { args });
}

/**
 * Remove one drive's local data through the installed CLI, then
 * re-read and re-observe. `acknowledged` carries the terminal
 * confirmation to `--yes`.
 */
export function provisionDelete(args: ProvisionDeleteArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_delete", { args });
}

/**
 * Reconfigure the drive's supervision through the installed CLI
 * (stop, clear, rewrite, reinstall, restart, verify), then
 * re-read and probe. The reinstall recovery for "no service
 * definition installed" — empty `relays` keeps the registered set.
 */
export function provisionReconfigure(args: ProvisionReconfigureArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_reconfigure", { args });
}

/**
 * Start the drive's installed service through the installed CLI
 * (start the existing definition now without touching its
 * login-start preference, verify the socket), then re-read and
 * probe. The recovery for "installed but stopped" — explicit,
 * never automatic; no credentials travel.
 */
export function provisionServiceStart(args: ProvisionServiceStartArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_service_start", { args });
}

/**
 * Enable the drive's login start through the installed CLI
 * (record the preference with the service manager without
 * starting anything, verify the record), then re-read and probe.
 * No credentials travel.
 */
export function provisionServiceEnable(args: ProvisionServiceEnableArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_service_enable", { args });
}

/**
 * Disable the drive's login start and stop it now through the
 * installed CLI (record the preference, verify the record and the
 * stopped state, keep the definition file), then re-read and
 * probe. No credentials travel.
 */
export function provisionServiceDisable(
  args: ProvisionServiceDisableArgs,
): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("provision_service_disable", { args });
}

/**
 * Unlock one drive for the session: spawn the persistent owner
 * through the version-matched CLI with the passphrase on the
 * stdin pipe (never argv), verify the socket answers, then hold
 * the child under the session monitor. The passphrase text travels
 * here like the onboarding commit pipe — never persisted in the
 * frontend, never logged.
 */
export interface DriveUnlockArgs {
  driveDir: string;
  /** Credential path, never contents. Absent beside a store reference, which names the identity instead. */
  identityFile?: string;
  /** Credential backend selector: absent or `"file"` reads the identity file; `"os-store"` loads the identity from the drive's store item. */
  credentialBackend?: string;
  /** OS credential-store account naming the drive's item. Required exactly where the backend is `"os-store"`. */
  credentialAccount?: string;
  passphrase: string;
}

export function driveUnlock(args: DriveUnlockArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("drive_unlock", { args });
}

/**
 * Lock one drive for the session: kill the app-held unlock child
 * and scrub the session secret, then re-read and probe. Refuses
 * where this app holds no unlock session — a reattached owner the
 * app did not start is never killed.
 */
export interface DriveLockArgs {
  driveDir: string;
}

export function driveLock(args: DriveLockArgs): Promise<ProvisionReport> {
  return invokeValue<ProvisionReport>("drive_lock", { args });
}

// Onboarding operations (first-run identity surface). Paths travel,
// never secret contents — except the two documented passphrase
// transits: `new-passphrase` returns the generated text for
// write-down, and `commit` sends the write-down text back on the
// stdin pipe (never argv). The identity secret never leaves the CLI.

export interface OnboardingCommitArgs {
  identityFile: string;
  passphraseFile: string;
  passphrase: string;
}

export interface OnboardingVerifyArgs {
  identityFile: string;
  passphraseFile: string;
}

export interface OnboardingAdoptArgs {
  identityFile: string;
  passphraseFile: string;
}

export interface RevealArgs {
  path: string;
}

/** Platform key defaults plus existence (no secret reads). */
export function onboardingDefaults(): Promise<KeyDefaults> {
  return invokeValue<KeyDefaults>("onboarding_defaults");
}

/** Drives found outside this shell, for the first-run gate. A local query: discovery facts ride inside the payload. */
export function externalDrives(): Promise<ExternalDrivesState> {
  return invokeValue<ExternalDrivesState>("external_drives");
}

/** One generated passphrase for write-down: writes nothing. */
export function onboardingNewPassphrase(): Promise<OnboardingReport> {
  return invokeValue<OnboardingReport>("onboarding_new_passphrase");
}

/** Commit both credential files (passphrase via stdin pipe, never argv). */
export function onboardingCommit(args: OnboardingCommitArgs): Promise<OnboardingReport> {
  return invokeValue<OnboardingReport>("onboarding_commit", { args });
}

/** Verify both files through the hardened reader (exit codes only). */
export function onboardingVerify(args: OnboardingVerifyArgs): Promise<OnboardingReport> {
  return invokeValue<OnboardingReport>("onboarding_verify", { args });
}

/** Verify the pair, then record it as the adopted credential pair so the gate and later launches resolve it. */
export function onboardingAdopt(args: OnboardingAdoptArgs): Promise<OnboardingReport> {
  return invokeValue<OnboardingReport>("onboarding_adopt", { args });
}

/** Best-effort reveal of one path in the platform file manager. */
export function revealInFolder(path: string): Promise<boolean> {
  return invokeValue<boolean>("reveal_in_folder", { args: { path } });
}
