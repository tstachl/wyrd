<!-- Devices: the structured membership projection plus the
  invitation ledger joined in. Rows come from the owner's
  `roster` answer — wire types only, never parsed CLI text. The
  ledger chip reads "Invited", never a join-wait word: the ledger
  cannot know a device has not joined, only that this app invited
  it and nobody dismissed the entry. There is no peer-liveness
  column.

  Owner actions ride the existing constrained CLI adapter (invite,
  reissue, remove, rotate, set-owner, pairing export and pairing
  display) plus the two ledger ops (record, dismiss). `can_remove` means removing *other*
  devices; self-removal always routes to the Settings leave/delete
  flow, so the self row never offers Remove. Destructive confirms
  show the device ID prominently with the label as secondary text,
  so a friendly name cannot impersonate its target. -->
<script lang="ts">
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as Alert from "$lib/components/ui/alert/index.js";
  import * as Field from "$lib/components/ui/field/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";
  import * as Empty from "$lib/components/ui/empty/index.js";
  import { Badge } from "$lib/components/ui/badge/index.js";
  import { Checkbox } from "$lib/components/ui/checkbox/index.js";
  import { Spinner } from "$lib/components/ui/spinner/index.js";
  import PageHeader from "$lib/components/page-header.svelte";
  import CopyButton from "$lib/components/copy-button.svelte";
  import InfoHint from "$lib/components/info-hint.svelte";
  import RowMenu from "$lib/components/row-menu.svelte";
  import qrcode from "$lib/vendor/qrcode-generator.mjs";
  import ObservedNote from "./ObservedNote.svelte";
  import { pickSaveFile } from "$lib/ipc/files.js";
  import type { Stamped, OwnerAvailability } from "$lib/state/presentation.svelte.js";
  import type {
    CredentialReference,
    ProvisionReport,
    RecordedInvitation,
    WireRoster,
    WireRosterEntry,
  } from "$lib/ipc/results.js";
  import type { IpcResult } from "$lib/ipc/types.js";
  import type {
    PairingExportArgs,
    PairingMaterialArgs,
    ProvisionInviteArgs,
    ProvisionReissueArgs,
    ProvisionRemoveArgs,
    ProvisionRotateArgs,
    ProvisionSetOwnerArgs,
  } from "$lib/ipc/operations.js";
  import {
    buildInviteArgs,
    buildReissueArgs,
    buildRemoveArgs,
    buildRotateArgs,
    buildSetOwnerArgs,
    buildPairingExportArgs,
    buildPairingMaterialArgs,
    isPairingHex,
    type CredentialMode,
  } from "$lib/ipc/provisioning-args.js";
  import {
    credentialModeFor,
    describeProvisionResult,
    deviceDisplayName,
    deviceRoleLabel,
    invitedLine,
    labelFlag,
    membershipSummary,
    neutralizeBidi,
    parsePairingMaterial,
    shortId,
    storeAccountFor,
  } from "./format.js";
  import { describe } from "$lib/ipc/errors.js";
  import UsersIcon from "@lucide/svelte/icons/users";
  import RefreshCwIcon from "@lucide/svelte/icons/refresh-cw";
  import CircleAlertIcon from "@lucide/svelte/icons/circle-alert";

  interface Props {
    driveDir: string;
    /** Registry entry name for this drive; derives the store account label. */
    driveName: string | null;
    snapshot: Stamped<WireRoster> | null;
    availability: OwnerAvailability;
    pending: boolean;
    /** The selected drive's last owner error as display text, or null. */
    error: string | null;
    transportNotice: string | null;
    credentialReference: CredentialReference | null;
    /** The pair the verified identity check produced; paths only, never contents. */
    identityFile: string | null;
    passphraseFile: string | null;
    onRefresh: () => void;
    /** Admit one device through the CLI (`member invite`). Null on advance — not used here; reports stay inline. */
    onInvite: (args: ProvisionInviteArgs) => Promise<ProvisionReport | null>;
    /** Record the sealed invitation in this app's local ledger. Runs after a completed invite. */
    onRecord: (
      device: string,
      outPath: string,
      label: string | null,
    ) => Promise<IpcResult<RecordedInvitation>>;
    /** Reissue one device's sealed invitation (`member reissue`). Authors nothing new. */
    onReissue: (args: ProvisionReissueArgs) => Promise<ProvisionReport | null>;
    /** Forget one ledger entry. Absence is still success. */
    onDismiss: (device: string) => Promise<IpcResult<boolean>>;
    /** Remove one device (`member remove`). Never offered for the self row. */
    onRemove: (args: ProvisionRemoveArgs) => Promise<ProvisionReport | null>;
    /** Force a fresh epoch secret (`member rotate`). Membership unchanged. */
    onRotate: (args: ProvisionRotateArgs) => Promise<ProvisionReport | null>;
    /** Hand ownership to a member (`member set-owner`). */
    onSetOwner: (args: ProvisionSetOwnerArgs) => Promise<ProvisionReport | null>;
    /** Stage this device's pairing secret and write the public material (`device pairing-request`). */
    onPairingExport: (args: PairingExportArgs) => Promise<ProvisionReport | null>;
    /**
     * Read this device's pairing material text for display or
     * copy (`device pairing-request` with no `out` path). No file
     * is written and no membership is authored.
     */
    onPairingMaterial: (args: PairingMaterialArgs) => Promise<IpcResult<string>>;
    /** Leave for the Settings danger row, where removal lives. Absent keeps the plain pointer. */
    onOpenSettings?: () => void;
  }

  let {
    driveDir,
    driveName,
    snapshot,
    availability,
    pending,
    error,
    transportNotice,
    credentialReference,
    identityFile,
    passphraseFile,
    onRefresh,
    onInvite,
    onRecord,
    onReissue,
    onDismiss,
    onRemove,
    onRotate,
    onSetOwner,
    onPairingExport,
    onPairingMaterial,
    onOpenSettings,
  }: Props = $props();

  const roster = $derived(snapshot?.data ?? null);
  const viewer = $derived(roster?.viewer ?? null);
  const selfId = $derived(viewer?.device_id ?? null);
  const canInvite = $derived(viewer?.can_invite ?? false);
  const canRemove = $derived(viewer?.can_remove ?? false);
  const canTransfer = $derived(viewer?.can_transfer ?? false);

  function isSelf(entry: WireRosterEntry): boolean {
    return selfId !== null && entry.device_id === selfId;
  }

  // Roster order: owners first, then rows invited from here, then
  // the rest by device id. The invitation chip marks this device's
  // work — it sorts with the row, never as a separate group.
  const entries = $derived(
    [...(roster?.entries ?? [])].sort((a, b) => {
      const rank = (entry: WireRosterEntry) =>
        entry.role === "Owner" ? 0 : entry.invited_from_here ? 1 : 2;
      return rank(a) - rank(b) || (a.device_id < b.device_id ? -1 : a.device_id > b.device_id ? 1 : 0);
    }),
  );

  // Long rosters collapse: eight rows read at a glance, the rest
  // behind one Show-all. Resets on drive switch with the reports.
  let showAllRows = $state(false);

  // Credential reference: observed, never guessed — same shape as
  // the Settings removal dialog. A known reference fixes the mode;
  // an unknown answer keeps the operator selector.
  let overrideMode = $state<CredentialMode>("store");
  const backendKnown = $derived(
    credentialReference !== null && credentialReference.backend !== "unknown",
  );
  const credentialMode = $derived(credentialModeFor(credentialReference, overrideMode));
  const storeAccount = $derived(
    credentialReference?.backend === "os-store"
      ? credentialReference.account
      : driveName === null
        ? null
        : storeAccountFor(driveName),
  );
  const effectiveIdentityFile = $derived(
    credentialReference?.backend === "file" ? credentialReference.identityFile : identityFile,
  );
  const effectivePassphraseFile = $derived(
    credentialReference?.backend === "file" ? credentialReference.passphraseFile : passphraseFile,
  );
  const fileCredentialsReady = $derived(
    effectiveIdentityFile !== null && effectivePassphraseFile !== null,
  );
  const credentialsReady = $derived(
    credentialMode === "store" ? storeAccount !== null : fileCredentialsReady,
  );

  function shareInput() {
    return {
      driveDir,
      credentialMode,
      storeAccount,
      identityFile: effectiveIdentityFile,
      passphraseFile: effectivePassphraseFile,
    };
  }

  // Add-device stepper: the guided two-device path. Step 1 reads the
  // newcomer's pairing material (two public hex lines plus its
  // optional self-chosen label); step 2 names the sealed-invitation
  // destination and the reader toggle; step 3 admits through the CLI
  // then records the ledger entry. The ledger write is what raises
  // the "Invited" chip — a CLI invite alone never appears there.
  let inviteDevice = $state("");
  let inviteKey = $state("");
  let inviteLabel = $state("");
  let inviteOut = $state("");
  let invitePaste = $state("");
  let inviteCollapsed = $state(false);
  let inviteWorking = $state(false);
  let inviteReport = $state<ProvisionReport | null>(null);
  let inviteError = $state<string | null>(null);
  let recordLine = $state<string | null>(null);
  let recordError = $state<string | null>(null);

  const inviteValid = $derived(
    isPairingHex(inviteDevice.trim()) &&
      isPairingHex(inviteKey.trim()) &&
      inviteOut.trim() !== "" &&
      inviteLabel.length <= 64,
  );

  /** What the credential backend is still missing, in plain words.
   * Shared by the admit and pairing reasons: a missing drive name
   * in store mode, otherwise the verified identity. */
  const credentialBlocker = $derived(
    !credentialsReady
      ? credentialMode === "store" && storeAccount === null
        ? "this drive's registry name"
        : "this device's verified identity"
      : null,
  );

  /** Unknown membership gates the whole tab: capabilities observed
   * nowhere means no action can be armed. */
  const rosterKnown = $derived(roster?.status === "Known");

  /** One plain reason under a disabled Admit — never a bare grey button. */
  const admitBlocker = $derived(
    !credentialsReady
      ? `Admission needs ${credentialBlocker ?? "this device's credential"}.`
      : !rosterKnown
        ? "Membership is not observed yet — actions unlock after the next successful read."
        : !inviteValid
          ? "Fill the newcomer's device id, encryption key, and invitation file."
          : null,
  );

  /** Pasting the newcomer's material fills the three fields instead
   * of requiring typing. First two hex lines are device and key;
   * the first other short line is the label. A complete paste
   * collapses the fields into a read-only summary until edited. */
  function pastePairing(text: string): void {
    const parsed = parsePairingMaterial(text);
    if (parsed.device !== null) inviteDevice = parsed.device;
    if (parsed.encryptionKey !== null) inviteKey = parsed.encryptionKey;
    if (parsed.label !== null) inviteLabel = parsed.label;
    if (parsed.device !== null && parsed.encryptionKey !== null) inviteCollapsed = true;
  }

  async function admitDevice(): Promise<void> {
    if (!credentialsReady || !rosterKnown || inviteWorking || !inviteValid) return;
    inviteWorking = true;
    inviteError = null;
    inviteReport = null;
    recordLine = null;
    recordError = null;
    try {
      const label = inviteLabel.trim() === "" ? null : inviteLabel.trim();
      inviteReport = await onInvite(
        buildInviteArgs({
          ...shareInput(),
          device: inviteDevice.trim(),
          encryptionKey: inviteKey.trim(),
          out: inviteOut.trim(),
          // Member-only: the pairing flow admits full members. No
          // role choice rides this form.
          reader: false,
        }),
      );
      if (inviteReport === null || inviteReport.result.result !== "completed") return;
      const recorded = await onRecord(inviteDevice.trim(), inviteOut.trim(), label);
      if (!recorded.ok) {
        recordError = describe(recorded.error);
        return;
      }
      recordLine = `Recorded invitation for ${recorded.value[0].slice(0, 8)}… at ${recorded.value[1]}.`;
      inviteDevice = "";
      inviteKey = "";
      inviteLabel = "";
    } catch (failure: unknown) {
      inviteError = failure instanceof Error ? failure.message : String(failure);
    } finally {
      inviteWorking = false;
    }
  }

  // Per-row ledger and membership actions. Reports are per-device:
  // keyed state below keeps one row's verdict off every other row.
  // Reissue and forget confirm through dialogs asking for the
  // destination or the acknowledgement — the ⋯ menu only opens
  // them, never runs the mutation.
  let rowBusy = $state<string | null>(null);
  let rowReport = $state<{ device: string; text: string } | null>(null);
  let rowError = $state<{ device: string; text: string } | null>(null);
  let reissueTarget = $state<WireRosterEntry | null>(null);
  let reissuePath = $state("");
  let forgetTarget = $state<WireRosterEntry | null>(null);

  function noteRowReport(device: string, text: string): void {
    rowReport = { device, text };
    if (rowError?.device === device) rowError = null;
  }

  function noteRowError(device: string, text: string): void {
    rowError = { device, text };
  }

  async function reissueConfirmed(): Promise<void> {
    const target = reissueTarget;
    const out = reissuePath.trim();
    if (target === null || out === "" || rowBusy !== null) return;
    reissueTarget = null;
    reissuePath = "";
    rowBusy = target.device_id;
    try {
      const report = await onReissue(
        buildReissueArgs({ ...shareInput(), device: target.device_id, out }),
      );
      if (report !== null) noteRowReport(target.device_id, describeProvisionResult(report));
    } catch (failure: unknown) {
      noteRowError(target.device_id, failure instanceof Error ? failure.message : String(failure));
    } finally {
      rowBusy = null;
    }
  }

  /** Native save dialog for the sealed-invitation path; manual entry stays the fallback. */
  async function browseReissuePath(): Promise<void> {
    const picked = await pickSaveFile("Sealed invitation file");
    if (picked !== null) reissuePath = picked;
  }

  /** Same picker for the admit card's invitation file; manual entry stays the fallback. */
  async function browseInvitePath(): Promise<void> {
    const picked = await pickSaveFile("Sealed invitation file");
    if (picked !== null) inviteOut = picked;
  }

  /** Same picker for the pairing material file; manual entry stays the fallback. */
  async function browsePairingPath(): Promise<void> {
    const picked = await pickSaveFile("Pairing material file");
    if (picked !== null) pairingOut = picked;
  }

  async function forgetConfirmed(): Promise<void> {
    const target = forgetTarget;
    if (target === null || rowBusy !== null) return;
    forgetTarget = null;
    rowBusy = target.device_id;
    try {
      const result = await onDismiss(target.device_id);
      if (!result.ok) {
        noteRowError(target.device_id, describe(result.error));
        return;
      }
      noteRowReport(
        target.device_id,
        result.value
          ? "Forgot the invitation entry."
          : "No invitation entry named that device — nothing to forget.",
      );
    } catch (failure: unknown) {
      noteRowError(target.device_id, failure instanceof Error ? failure.message : String(failure));
    } finally {
      rowBusy = null;
    }
  }

  // Destructive membership confirms: the device ID renders
  // prominently with the label as secondary text, so a friendly name
  // cannot impersonate its target.
  let removeTarget = $state<WireRosterEntry | null>(null);
  let removeAck = $state(false);
  let ownerTarget = $state<WireRosterEntry | null>(null);
  let ownerConfirmId = $state("");
  let rotateWorking = $state(false);
  let rotateReport = $state<ProvisionReport | null>(null);
  let rotateError = $state<string | null>(null);

  async function remove(): Promise<void> {
    const target = removeTarget;
    if (target === null || !removeAck || rowBusy !== null) return;
    removeTarget = null;
    removeAck = false;
    rowBusy = target.device_id;
    try {
      const report = await onRemove(
        buildRemoveArgs({ ...shareInput(), device: target.device_id, acknowledged: true }),
      );
      if (report !== null) noteRowReport(target.device_id, describeProvisionResult(report));
    } catch (failure: unknown) {
      noteRowError(target.device_id, failure instanceof Error ? failure.message : String(failure));
    } finally {
      rowBusy = null;
    }
  }

  async function makeOwner(): Promise<void> {
    const target = ownerTarget;
    if (target === null || ownerConfirmId.trim() !== target.device_id.slice(0, 8) || rowBusy !== null) return;
    ownerTarget = null;
    ownerConfirmId = "";
    rowBusy = target.device_id;
    try {
      const report = await onSetOwner(
        buildSetOwnerArgs({ ...shareInput(), device: target.device_id }),
      );
      if (report !== null) noteRowReport(target.device_id, describeProvisionResult(report));
    } catch (failure: unknown) {
      noteRowError(target.device_id, failure instanceof Error ? failure.message : String(failure));
    } finally {
      rowBusy = null;
    }
  }

  async function rotate(): Promise<void> {
    if (rotateWorking) return;
    rotateWorking = true;
    rotateError = null;
    rotateReport = null;
    try {
      rotateReport = await onRotate(buildRotateArgs(shareInput()));
    } catch (failure: unknown) {
      rotateError = failure instanceof Error ? failure.message : String(failure);
    } finally {
      rotateWorking = false;
    }
  }

  // Pairing export: the newcomer side of the
  // two-device flow. Stages the secret and writes two public lines
  // (plus the optional label) for out-of-band delivery to the owner.
  let pairingOpen = $state(false);
  let pairingOut = $state("");
  let pairingLabel = $state("");
  let pairingWorking = $state(false);
  let pairingReport = $state<ProvisionReport | null>(null);
  let pairingError = $state<string | null>(null);
  // Display-first pairing material: the staged public text plus
  // its QR, shown without writing a file. The text is exactly the
  // two lines the file flow writes (device plus encryption key);
  // the label input below stays out-of-band, as with the file.
  let pairingText = $state<string | null>(null);
  let pairingShowWorking = $state(false);
  let pairingShowError = $state<string | null>(null);

  /** QR for the staged material: auto version, M tolerance, SVG
   * for crisp display at any size. The payload is the raw
   * material text — the same bytes the file and the paste box
   * carry, so every channel agrees. Black modules on white in
   * both themes with a quiet-zone margin: the contrast scanners
   * expect. Over-long input cannot reach here (the backend
   * bounds it), and the encoder throw stays a missing code,
   * never a crash. */
  const pairingQrSvg = $derived.by(() => {
    if (pairingText === null || pairingText.trim() === "") return null;
    try {
      const qr = qrcode(0, "M");
      qr.addData(pairingText);
      qr.make();
      return qr.createSvgTag({ scalable: true });
    } catch {
      return null;
    }
  });

  async function showPairing(): Promise<void> {
    if (pairingShowWorking) return;
    pairingShowWorking = true;
    pairingShowError = null;
    pairingText = null;
    try {
      const result = await onPairingMaterial(buildPairingMaterialArgs(shareInput()));
      if (result.ok) {
        pairingText = result.value;
      } else {
        pairingShowError = describe(result.error);
      }
    } catch (failure: unknown) {
      pairingShowError = failure instanceof Error ? failure.message : String(failure);
    } finally {
      pairingShowWorking = false;
    }
  }

  async function exportPairing(): Promise<void> {
    if (pairingOut.trim() === "" || pairingWorking) return;
    pairingWorking = true;
    pairingError = null;
    pairingReport = null;
    try {
      // The label travels beside the pairing material out-of-band;
      // the CLI reads the files, so the arg builder carries only the
      // destination here. The owner types the label into the invite
      // form above when admitting.
      pairingReport = await onPairingExport(
        buildPairingExportArgs({ ...shareInput(), out: pairingOut.trim() }),
      );
      pairingOpen = false;
    } catch (failure: unknown) {
      pairingError = failure instanceof Error ? failure.message : String(failure);
    } finally {
      pairingWorking = false;
    }
  }

  const busy = $derived(pending || inviteWorking || rowBusy !== null || rotateWorking || pairingWorking || pairingShowWorking);
  const visibleEntries = $derived(showAllRows ? entries : entries.slice(0, 8));

  /** Tab-level overflow: epoch rotation runs at once, pairing
   * material asks for its destination in a dialog. Standing cards
   * would repeat the tab's length for occasional actions. Rotation
   * authors no membership change and deletes nothing, so it runs
   * at once like Refresh: no ellipsis (it needs no input) and no
   * confirm (there is nothing to review) — the report names the
   * rotation, not the CLI template. */
  const moreActions = $derived([
    ...(canInvite
      ? [
          {
            label: "Rotate epoch secret",
            disabled: busy || !credentialsReady,
            onclick: () => void rotate(),
          },
        ]
      : []),
    {
      label: "Write pairing material…",
      disabled: busy || !credentialsReady,
      onclick: () => {
        pairingOpen = true;
      },
    },
  ]);

  // Per-drive report hygiene: a roster from one drive never greets
  // another. The invite draft is this drive's pending admission, so
  // it resets with the reports.
  let lastDriveDir: string | null = $state(null);
  $effect(() => {
    if (driveDir === lastDriveDir) return;
    lastDriveDir = driveDir;
    inviteReport = null;
    inviteError = null;
    recordLine = null;
    recordError = null;
    rowReport = null;
    rowError = null;
    rotateReport = null;
    rotateError = null;
    pairingReport = null;
    pairingError = null;
    inviteDevice = "";
    inviteKey = "";
    inviteLabel = "";
    invitePaste = "";
    inviteCollapsed = false;
    inviteOut = "";
    showAllRows = false;
    pairingOut = "";
    pairingLabel = "";
  });
</script>

<PageHeader
  title="Devices"
  size="section"
  description="Who belongs to this drive, and who you invited from this device. Labels are display-only names the devices chose — they prove nothing about identity."
>
  {#snippet actions()}
    <Button variant="outline" size="sm" disabled={pending} onclick={onRefresh}>
      {#if pending}
        <Spinner data-icon="inline-start" />
        Reading…
      {:else}
        <RefreshCwIcon data-icon="inline-start" />
        Refresh
      {/if}
    </Button>
    {#if rosterKnown}
      <RowMenu label="More device actions" items={moreActions} />
    {/if}
  {/snippet}
</PageHeader>

{#if snapshot !== null}
  <div class="mt-4">
    <ObservedNote observedAtMs={snapshot.observedAtMs} />
  </div>
{/if}

{#if rotateReport !== null || pairingReport !== null}
  <div class="mt-4 rounded-xl border border-border bg-card px-4 py-3 text-sm leading-relaxed">
    {#if rotateReport !== null}
      <p>Epoch secret rotated.</p>
      <p class="mt-1 text-muted-foreground">{membershipSummary(rotateReport)}</p>
    {/if}
    {#if pairingReport !== null}
      <p>{describeProvisionResult(pairingReport)}</p>
    {/if}
  </div>
{/if}
{#if rotateError !== null}
  <Alert.Root variant="destructive" class="mt-4">
    <p>{rotateError}</p>
  </Alert.Root>
{/if}
{#if pairingError !== null}
  <Alert.Root variant="destructive" class="mt-4">
    <p>{pairingError}</p>
  </Alert.Root>
{/if}

{#if transportNotice !== null}
  <Alert.Root class="mt-4">
    <p>{transportNotice}</p>
  </Alert.Root>
{/if}

{#if viewer !== null && !canInvite}
  <Alert.Root class="mt-6">
    <Alert.Title>Read-only membership</Alert.Title>
    <Alert.Description>
      This device cannot admit further devices. Only owner rows show the invite, remove, and handover actions.
    </Alert.Description>
  </Alert.Root>
{/if}

{#if error !== null}
  <Alert.Root variant="destructive" class="mt-6">
    <CircleAlertIcon />
    <Alert.Title>Roster read failed</Alert.Title>
    <Alert.Description>{error}</Alert.Description>
  </Alert.Root>
{:else if snapshot === null}
  <Empty.Root class="mt-6 border border-dashed border-border bg-card/50 px-6 py-14">
    <Empty.Header>
      <Empty.Media variant="icon" class="size-10"><UsersIcon class="size-5" /></Empty.Media>
      <Empty.Title>No roster read yet</Empty.Title>
      <Empty.Description>
        Refresh to read who belongs to this drive. Nothing is filled in from memory.
      </Empty.Description>
    </Empty.Header>
  </Empty.Root>
{:else if roster !== null && roster.status !== "Known"}
  <Empty.Root class="mt-6 border border-dashed border-border bg-card/50 px-6 py-14">
    <Empty.Header>
      <Empty.Media variant="icon" class="size-10"><UsersIcon class="size-5" /></Empty.Media>
      <Empty.Title>Membership not yet observed</Empty.Title>
      <Empty.Description>
        The owner has no membership to report yet. Refresh to re-read.
      </Empty.Description>
    </Empty.Header>
  </Empty.Root>
{:else if entries.length === 0}
  <Empty.Root class="mt-6 border border-dashed border-border bg-card/50 px-6 py-14">
    <Empty.Header>
      <Empty.Media variant="icon" class="size-10"><UsersIcon class="size-5" /></Empty.Media>
      <Empty.Title>No members named</Empty.Title>
      <Empty.Description>
        The tip names no members — a transient state, never a healthy empty drive. Refresh to re-read.
      </Empty.Description>
    </Empty.Header>
  </Empty.Root>
{:else}
  <Card.Root class="mt-6">
    <Card.Header>
      <Card.Title>Members ({entries.length})</Card.Title>
      <Card.Description>
        One row per member, readers included. The invitation chip marks rows this device invited.
      </Card.Description>
    </Card.Header>
    <Card.Content class="overflow-x-auto p-0">
      <table class="w-full min-w-[36rem] table-fixed text-left text-sm">
        <thead>
          <tr class="border-b border-border/60 text-xs text-muted-foreground">
            <th scope="col" class="px-4 py-2 font-medium">Device</th>
            <th scope="col" class="w-24 px-4 py-2 font-medium">Role</th>
            <th scope="col" class="w-56 px-4 py-2 font-medium">Invitation</th>
            <th scope="col" class="w-40 px-4 py-2 font-medium"><span class="sr-only">Actions</span></th>
          </tr>
        </thead>
        <tbody>
          {#each visibleEntries as entry, rowIndex (entry.device_id)}
            <tr class="border-b border-border/40 last:border-0">
              <td class="px-4 py-3 align-top">
                <div class="flex min-w-0 flex-col gap-1">
                  <span class="flex min-w-0 flex-wrap items-center gap-1.5">
                    <span
                      class="max-w-56 truncate font-medium"
                      dir="auto"
                      title={entry.label ?? entry.device_id}
                    >
                      {deviceDisplayName(entry)}
                    </span>
                    {#if labelFlag(entry, entries) !== null}
                      <span class="text-xs text-amber-800 dark:text-amber-300">{labelFlag(entry, entries)}</span>
                    {/if}
                    {#if isSelf(entry)}
                      <Badge variant="secondary">This device</Badge>
                    {/if}
                  </span>
                  <span class="inline-flex min-w-0 items-center gap-1.5">
                    <span class="break-all font-mono text-xs text-muted-foreground" title={entry.device_id}>
                      {shortId(entry.device_id)}
                    </span>
                    <CopyButton text={entry.device_id} label="device id" />
                  </span>
                </div>
              </td>
              <td class="px-4 py-3 align-top">
                <span>{deviceRoleLabel(entry)}</span>
              </td>
              <td class="px-4 py-3 align-top">
                {#if entry.invited_from_here}
                  <div class="flex flex-col items-start gap-1">
                    <span><Badge variant="outline">Invited</Badge></span>
                    <span class="text-xs text-muted-foreground">{invitedLine(entry.invited_at)}</span>

                  </div>
                {:else}
                  <span class="text-xs text-muted-foreground">—</span>
                {/if}
              </td>
              <td class="px-4 py-3 text-right align-top">
                {#if isSelf(entry)}
                  {#if onOpenSettings !== undefined}
                    <Button variant="ghost" size="sm" class="h-auto px-2 text-xs" onclick={onOpenSettings}>
                      Remove drive…
                    </Button>
                  {:else}
                    <span class="text-xs text-muted-foreground">
                      Leaving lives under Settings → Remove this drive.
                    </span>
                  {/if}
                {:else if canInvite || canRemove || canTransfer}
                  <span class="inline-block text-left">
                    <RowMenu
                      label={`Row actions for ${shortId(entry.device_id)}`}
                      disabled={busy}
                      dropUp={rowIndex >= visibleEntries.length - 2}
                      items={[
                        ...(canInvite && entry.invited_from_here
                          ? [
                              {
                                label: "Reissue invitation…",
                                onclick: () => {
                                  reissueTarget = entry;
                                  reissuePath = "";
                                },
                              },
                              {
                                label: "Forget invitation…",
                                danger: true,
                                onclick: () => {
                                  forgetTarget = entry;
                                },
                              },
                            ]
                          : []),
                        ...(canRemove && !isSelf(entry)
                          ? [
                              {
                                label: "Remove…",
                                danger: true,
                                onclick: () => {
                                  removeAck = false;
                                  removeTarget = entry;
                                },
                              },
                            ]
                          : []),
                        ...(canTransfer && !isSelf(entry) && entry.role !== "Owner"
                          ? [
                              {
                                label: "Make owner…",
                                onclick: () => {
                                  ownerConfirmId = "";
                                  ownerTarget = entry;
                                },
                              },
                            ]
                          : []),
                      ]}
                    />
                  </span>
                {/if}
                {#if rowReport?.device === entry.device_id}
                  <p class="mt-1 text-xs leading-relaxed text-muted-foreground">{rowReport.text}</p>
                {/if}
                {#if rowError?.device === entry.device_id}
                  <p class="mt-1 text-xs leading-relaxed text-destructive">{rowError.text}</p>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Card.Content>
    {#if entries.length > 8}
      <Card.Content class="border-t border-border/60">
        <Button variant="outline" size="sm" onclick={() => (showAllRows = !showAllRows)}>
          {showAllRows ? "Show fewer" : `Show all ${entries.length}`}
        </Button>
      </Card.Content>
    {/if}
  </Card.Root>
{/if}

{#if canInvite && rosterKnown}
  <Card.Root class="mt-6">
    <Card.Header>
      <Card.Title class="flex items-center gap-1.5">
        Add a device
        <InfoHint label="About adding a device">
          <p>
            Admitting takes two steps across two devices: the newcomer exports its pairing
            material below, then you admit it here and record the sealed invitation. Recording
            is what raises the "Invited" chip — a CLI invite alone never appears there.
          </p>
        </InfoHint>
      </Card.Title>
      <Card.Description>
        Step 1 — the newcomer's pairing material. Step 2 — where the sealed invitation goes. Step 3 — admit and record.
      </Card.Description>
    </Card.Header>
    <Card.Content class="flex flex-col gap-4">
      <Field.FieldGroup>
        <Field.Field>
          <Field.Label for="devices-invite-paste">Paste pairing material (optional)</Field.Label>
          <textarea
            id="devices-invite-paste"
            class="min-h-16 rounded-md border border-input bg-transparent px-3 py-2 font-mono text-sm shadow-xs outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-ring/50 focus-visible:ring-[3px] disabled:cursor-not-allowed disabled:opacity-50"
            autocomplete="off"
            spellcheck={false}
            disabled={busy}
            placeholder="Device line, encryption-key line, label line"
            value={invitePaste}
            oninput={(event) => {
              invitePaste = event.currentTarget.value;
              pastePairing(event.currentTarget.value);
            }}
          ></textarea>
          <Field.Description>Pasting the newcomer's material fills the three fields below — check them before admitting.</Field.Description>
        </Field.Field>
        {#if inviteCollapsed}
          <div class="flex items-center justify-between gap-6 rounded-lg border border-border/60 px-3 py-2">
            <p class="min-w-0 text-sm">
              <span class="font-mono tabular-nums">{inviteDevice.slice(0, 4)}…{inviteDevice.slice(-4)}</span>
              <span class="text-muted-foreground"> · {inviteLabel.trim() === "" ? "No label" : inviteLabel.trim()}</span>
            </p>
            <Button variant="ghost" size="sm" class="shrink-0" disabled={busy} onclick={() => (inviteCollapsed = false)}>
              Edit
            </Button>
          </div>
        {:else}
        <Field.Field>
          <Field.Label for="devices-invite-device">New device id</Field.Label>
          <Input
            id="devices-invite-device"
            class="font-mono"
            autocomplete="off"
            spellcheck={false}
            disabled={busy}
            placeholder="64 hex characters"
            bind:value={inviteDevice}
          />
          <Field.Description>The pairing material's device line. Public, never a secret.</Field.Description>
        </Field.Field>
        <Field.Field>
          <Field.Label for="devices-invite-key">Encryption key</Field.Label>
          <Input
            id="devices-invite-key"
            class="font-mono"
            autocomplete="off"
            spellcheck={false}
            disabled={busy}
            placeholder="64 hex characters"
            bind:value={inviteKey}
          />
          <Field.Description>The pairing material's encryption-key line. Public, never a secret.</Field.Description>
        </Field.Field>
        <Field.Field>
          <Field.Label for="devices-invite-label">Device label (optional)</Field.Label>
          <Input
            id="devices-invite-label"
            autocomplete="off"
            spellcheck={false}
            disabled={busy}
            maxlength={64}
            placeholder="e.g. Field laptop"
            bind:value={inviteLabel}
          />
          <Field.Description>Display-only text from the pairing material. Never authorization.</Field.Description>
        </Field.Field>
        <Field.Field>
          <Field.Label for="devices-invite-out">Invitation file</Field.Label>
          <div class="flex items-center gap-2">
            <Input
              id="devices-invite-out"
              class="font-mono"
              autocomplete="off"
              spellcheck={false}
              disabled={busy}
              placeholder="/path/to/invite.sealed"
              bind:value={inviteOut}
            />
            <Button
              size="sm"
              variant="outline"
              disabled={busy}
              onclick={() => void browseInvitePath()}
            >
              Browse…
            </Button>
          </div>
          <Field.Description>Where the sealed invitation is written for delivery on another channel. Refuses where the file already exists. Sealed files travel by file transfer — they are too large for QR codes.</Field.Description>
        </Field.Field>
        {/if}
      </Field.FieldGroup>
      <div>
        <Button size="sm" disabled={busy || admitBlocker !== null} onclick={() => void admitDevice()}>
          {#if inviteWorking}
            <Spinner data-icon="inline-start" />
            Admitting…
          {:else}
            Admit and record invitation
          {/if}
        </Button>
      </div>
      {#if !inviteWorking && admitBlocker !== null}
        <p class="text-sm text-muted-foreground">{admitBlocker}</p>
      {/if}
      {#if inviteError !== null}
        <Alert.Root variant="destructive">
          <p>{inviteError}</p>
        </Alert.Root>
      {/if}
      {#if inviteReport !== null}
        <div class="rounded-xl border border-border bg-card px-4 py-3 text-sm leading-relaxed">
          <p>{describeProvisionResult(inviteReport)}</p>
        </div>
      {/if}
      {#if recordError !== null}
        <Alert.Root variant="destructive">
          <Alert.Title>Invite completed, recording failed</Alert.Title>
          <Alert.Description>
            <p>{recordError} — the admission committed; only the local "Invited" chip is missing. Forgetting nothing; re-recording is safe.</p>
          </Alert.Description>
        </Alert.Root>
      {/if}
      {#if recordLine !== null}
        <Alert.Root>
          <p>{recordLine}</p>
        </Alert.Root>
      {/if}
    </Card.Content>
  </Card.Root>
{:else if canInvite}
  <Card.Root class="mt-6">
    <Card.Header>
      <Card.Title>Add a device</Card.Title>
    </Card.Header>
    <Card.Content class="flex flex-col items-start gap-3">
      <p class="text-sm leading-relaxed text-muted-foreground">
        Membership is not observed yet — the form unlocks after the next successful read.
      </p>
      <Button variant="outline" size="sm" disabled={pending} onclick={onRefresh}>
        {#if pending}
          <Spinner data-icon="inline-start" />
          Reading…
        {:else}
          <RefreshCwIcon data-icon="inline-start" />
          Refresh
        {/if}
      </Button>
    </Card.Content>
  </Card.Root>
{/if}

{#snippet targetIdentity(entry: WireRosterEntry | null)}
  <span class="block break-all font-mono text-xs">{entry?.device_id ?? ""}</span>
  {#if entry?.label?.trim()}
    <span class="mt-1 block text-xs">
      Label: {neutralizeBidi(entry.label)} — a display-only name that device chose. The ID above is the target.
    </span>
  {:else}
    <span class="mt-1 block text-xs">No label — that device chose none. The ID above is the target.</span>
  {/if}
{/snippet}

<AlertDialog.Root open={removeTarget !== null} onOpenChange={(open) => { if (!open) { removeTarget = null; removeAck = false; } }}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Remove this device?</AlertDialog.Title>
      <AlertDialog.Description>
        {@render targetIdentity(removeTarget)}
        <span class="mt-1 block">Removing ends that device's membership going forward. It does not erase copies that device already obtained.</span>
      </AlertDialog.Description>
    </AlertDialog.Header>
    <div class="flex items-start gap-2 py-2">
      <Checkbox
        id="devices-remove-ack"
        aria-label="Confirm device removal"
        checked={removeAck}
        disabled={busy}
        onCheckedChange={(next) => {
          if (typeof next === "boolean") removeAck = next;
        }}
      />
      <label for="devices-remove-ack" class="text-sm leading-relaxed">
        I understand this removes the device above.
      </label>
    </div>
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
      <AlertDialog.Action variant="destructive" disabled={busy || !removeAck} onclick={() => void remove()}>
        Remove device
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>

<AlertDialog.Root open={ownerTarget !== null} onOpenChange={(open) => { if (!open) { ownerTarget = null; ownerConfirmId = ""; } }}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Make this device the owner?</AlertDialog.Title>
      <AlertDialog.Description>
        {@render targetIdentity(ownerTarget)}
        <span class="mt-1 block">Ownership moves to that device. This device stops being an owner; only the new owner can admit or remove afterwards.</span>
      </AlertDialog.Description>
    </AlertDialog.Header>
    <div class="py-2">
      <Field.Label for="devices-owner-confirm-id">Type the first 8 characters of the device ID to confirm</Field.Label>
      <Input
        id="devices-owner-confirm-id"
        class="mt-1 font-mono"
        bind:value={ownerConfirmId}
        disabled={busy}
        autocomplete="off"
        spellcheck={false}
        placeholder={ownerTarget?.device_id.slice(0, 8) ?? "1a2b3c4d"}
        aria-label="First 8 characters of the new owner's device ID"
      />
    </div>
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
      <AlertDialog.Action
        disabled={busy || ownerTarget === null || ownerConfirmId.trim() !== ownerTarget.device_id.slice(0, 8)}
        onclick={() => void makeOwner()}
      >
        Make owner
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>

<AlertDialog.Root open={reissueTarget !== null} onOpenChange={(open) => { if (!open) { reissueTarget = null; reissuePath = ""; } }}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Reissue this invitation?</AlertDialog.Title>
      <AlertDialog.Description>
        {@render targetIdentity(reissueTarget)}
        <span class="mt-1 block">Writes a fresh sealed invitation file for delivery on another channel. Nothing else about this device changes.</span>
      </AlertDialog.Description>
    </AlertDialog.Header>
    <Field.Field>
      <Field.Label for="devices-reissue-out">Invitation file</Field.Label>
      <div class="flex items-center gap-2">
        <Input
          id="devices-reissue-out"
          class="font-mono"
          autocomplete="off"
          spellcheck={false}
          disabled={busy}
          placeholder="/path/to/invite.sealed"
          bind:value={reissuePath}
        />
        <Button
          size="sm"
          variant="outline"
          disabled={busy}
          onclick={() => void browseReissuePath()}
        >
          Browse…
        </Button>
      </div>
      <Field.Description>Refuses where the file already exists.</Field.Description>
    </Field.Field>
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
      <AlertDialog.Action disabled={busy || reissuePath.trim() === ""} onclick={() => void reissueConfirmed()}>
        Reissue invitation
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>

<AlertDialog.Root open={forgetTarget !== null} onOpenChange={(open) => { if (!open) forgetTarget = null; }}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Forget this invitation?</AlertDialog.Title>
      <AlertDialog.Description>
        {@render targetIdentity(forgetTarget)}
        <span class="mt-1 block">Removes the Invited mark on your device. It doesn't change that device's access.</span>
      </AlertDialog.Description>
    </AlertDialog.Header>
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
      <AlertDialog.Action variant="outline" disabled={busy} onclick={() => void forgetConfirmed()}>
        Forget invitation
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>

<AlertDialog.Root open={pairingOpen} onOpenChange={(open) => { if (!open) { pairingOpen = false; pairingText = null; pairingShowError = null; } }}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Pairing material</AlertDialog.Title>
      <AlertDialog.Description>
        Two public lines (device plus encryption key, no secrets) for delivery on another channel to
        the owner, who admits this device. Show them here for copy or QR, or write them to a file
        for the offline fallback. Re-running returns the same key.
      </AlertDialog.Description>
    </AlertDialog.Header>
    <!-- Display-first: stage and show the material without
      requiring a file. The text below is exactly the bytes the
      file flow writes, so scanning, copying, or pasting all
      agree; the label input stays out-of-band, as with the file. -->
    <div class="flex flex-wrap items-center gap-2 py-2">
      <Button variant="outline" size="sm" disabled={busy || !credentialsReady} onclick={() => void showPairing()}>
        {#if pairingShowWorking}
          <Spinner data-icon="inline-start" />
          Staging…
        {:else}
          Show pairing material
        {/if}
      </Button>
    </div>
    {#if pairingText !== null}
      <div class="flex flex-col gap-2 rounded-lg border border-border/60 px-3 py-2 sm:flex-row sm:items-start sm:gap-4">
        <div class="min-w-0 flex-1">
          <p class="break-all font-mono text-xs">{pairingText}</p>
          <p class="mt-2">
            <CopyButton text={pairingText} label="pairing material" />
          </p>
          <p class="mt-1 text-xs leading-relaxed text-muted-foreground">
            Scan the code with the owner's camera, or copy the text — the same bytes the file below holds.
          </p>
        </div>
        {#if pairingQrSvg !== null}
          <div class="shrink-0 rounded-lg bg-white p-2" role="img" aria-label="QR code for this device's pairing material">
            <div class="size-36 [&>svg]:block [&>svg]:size-full">{@html pairingQrSvg}</div>
          </div>
        {/if}
      </div>
    {/if}
    {#if pairingShowError !== null}
      <Alert.Root variant="destructive">
        <p>{pairingShowError}</p>
      </Alert.Root>
    {/if}
    <Field.FieldGroup>
      <Field.Field>
        <Field.Label for="devices-pairing-out">Material file</Field.Label>
        <div class="flex items-center gap-2">
          <Input
            id="devices-pairing-out"
            class="font-mono"
            autocomplete="off"
            spellcheck={false}
            disabled={busy}
            placeholder="/path/to/pairing.txt"
            bind:value={pairingOut}
          />
          <Button
            size="sm"
            variant="outline"
            disabled={busy}
            onclick={() => void browsePairingPath()}
          >
            Browse…
          </Button>
        </div>
        <Field.Description>Refuses where the file already exists.</Field.Description>
      </Field.Field>
      <Field.Field>
        <Field.Label for="devices-pairing-label">Device label (optional)</Field.Label>
        <Input
          id="devices-pairing-label"
          autocomplete="off"
          spellcheck={false}
          disabled={busy}
          maxlength={64}
          placeholder="e.g. Field laptop"
          bind:value={pairingLabel}
        />
        <Field.Description>Self-chosen display name carried with the material for the owner's roster.</Field.Description>
      </Field.Field>
    </Field.FieldGroup>
    {#if !credentialsReady}
      <p class="text-sm text-muted-foreground">Writing needs {credentialBlocker ?? "this device's credential"}.</p>
    {/if}
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
      <AlertDialog.Action disabled={busy || !credentialsReady || pairingOut.trim() === ""} onclick={() => void exportPairing()}>
        {#if pairingWorking}
          <Spinner data-icon="inline-start" />
          Writing…
        {:else}
          Write pairing material
        {/if}
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
