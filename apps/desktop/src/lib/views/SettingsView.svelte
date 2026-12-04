<!-- Settings in four slim sections: General (read-only rows),
Storage & sync (the storage limit up front, the other four limits
collapsed under More limits), Export a copy (one row over the
hybrid picker-plus-entry form), and a Remove this drive danger row.
Membership lives on the Devices tab — no share or member forms
here. App-wide diagnostics live behind the Unavailable overlay's
Troubleshoot disclosure instead of a drive-page card.

The single storage field and the four grouped fields share one
bound snippet; absent keys leave Wyrd's default in place, and the
shell does not know that value — so a field renders "Using Wyrd's
default", never a filled-in number. The settings-file JSON sits
behind an Edit settings file toggle with no suggested values. Edits
commit one sparse update (set-list plus clear-list for this drive
only) through the installed CLI and the shared transaction; the
saved limits take effect at the drive's next start, never live. The
Save/Cancel bar renders only once something has changed.

One removal action ends this device's membership. Its confirmation
offers two choices: keep local data (the `member leave` path) or take
local data too (the installed CLI's `drive delete`). Both are
alternatives, not a sequence — both author this device's removal, so
leaving first makes a later local-data cleanup refuse. The credential
backend is observed from this drive's deployment config through the
installed CLI: a known store account or file pair is pinned, and the
selector appears only where the backend is missing or explicitly
unknown. References only — no secret contents. The modal states both
consequences and takes an explicit choice; the local-data choice adds
a typed-name confirmation. The CLI stops the drive's managed service
after the choice and resumes it on a refusal. -->
<script lang="ts">
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as Alert from "$lib/components/ui/alert/index.js";
  import * as Field from "$lib/components/ui/field/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";
  import * as RadioGroup from "$lib/components/ui/radio-group/index.js";
  import * as Empty from "$lib/components/ui/empty/index.js";
  import { Badge } from "$lib/components/ui/badge/index.js";
  import { Checkbox } from "$lib/components/ui/checkbox/index.js";
  import { Spinner } from "$lib/components/ui/spinner/index.js";
  import DetailRow from "$lib/components/detail-row.svelte";
  import PageHeader from "$lib/components/page-header.svelte";
  import CopyButton from "$lib/components/copy-button.svelte";
  import InfoHint from "$lib/components/info-hint.svelte";
  import CredentialStorageToggle from "./credential-storage-toggle.svelte";
  import RepairView from "./RepairView.svelte";
  import type { Stamped } from "$lib/state/presentation.svelte.js";
  import type { CredentialReference, DriveSettingsState, EnablementState, KeyDefaults, OnboardingReport, ProvisionReport, ServiceState, SessionState, SettingsWriteReport, SparseUpdateArgs, WireSoleOwnerState } from "$lib/ipc/results.js";
  import type { OnboardingAdoptArgs, OnboardingVerifyArgs, ProvisionDeleteArgs, ProvisionLeaveArgs, DriveExportArgs } from "$lib/ipc/operations.js";
  import { buildDeleteArgs, buildDriveExportArgs, buildLeaveArgs, type CredentialMode } from "$lib/ipc/provisioning-args.js";
  import {
    credentialModeFor,
    describeProvisionResult,
    formatBoundValue,
    membershipSummary,
    observedRegistrySummary,
    parseBoundInput,
    restartKindFor,
    SETTING_BOUNDS,
    storeAccountFor,
    validateBoundInput,
    type SettingBound,
  } from "./format.js";
  import {
    buildSparseDraft,
    isDraftDirty,
    keepsDraftAfterVerdict,
    toggleCleared,
  } from "./settings-draft.js";
  import { pickExistingDirectory } from "$lib/ipc/files.js";
  import ObservedNote from "./ObservedNote.svelte";
  import { previewOpenAll } from "../preview-open.js";
  import FileQuestionIcon from "@lucide/svelte/icons/file-question";
  import RefreshCwIcon from "@lucide/svelte/icons/refresh-cw";
  import CircleAlertIcon from "@lucide/svelte/icons/circle-alert";

  interface Props {
    driveDir: string;
    /** Registry entry name for this drive; derives the store account label. */
    driveName: string | null;
    snapshot: Stamped<DriveSettingsState> | null;
    /**
     * Advisory owner standing from the last status observation. Null
     * or `Unknown` keeps the conditional explanation; `Sole` carries
     * the warning; `NotSole` gets the short report. Never a gate.
     */
    soleOwner?: WireSoleOwnerState | null;
    /**
     * This drive's credential backend as observed from its deployment
     * config. `null` until observed; an explicit `unknown` answer
     * keeps the selector and names why.
     */
    credentialReference: CredentialReference | null;
    pending: boolean;
    transportNotice: string | null;
    /** The pair the verified identity check produced; paths only, never contents. */
    identityFile: string | null;
    passphraseFile: string | null;
    onRefresh: () => void;
    /**
     * End membership and keep local data — the dialog's "Keep local
     * data" choice. Null on a confirmed removal: navigation took
     * over and the card unmounts, so no inline report renders.
     */
    onLeave: (args: ProvisionLeaveArgs) => Promise<ProvisionReport | null>;
    /** End membership and remove local data — the dialog's other choice. Same null-on-advance contract. */
    onDelete: (args: ProvisionDeleteArgs) => Promise<ProvisionReport | null>;
    /**
     * Materialize this drive's namespace to a plain tree — the
     * Export row's form. The output needs no wyrd software to
     * read afterward. Same report contract; reports render inline.
     */
    onDriveExport: (args: DriveExportArgs) => Promise<ProvisionReport | null>;
    /** Apply one sparse update; the report carries the outcome plus the post-run observation. */
    onApply: (update: SparseUpdateArgs) => Promise<SettingsWriteReport>;
    /**
     * This drive's session gate (`null` where a service definition
     * owns the drive — managed). Decides how saved bounds take
     * effect via `restartKindFor`, never by this view.
     */
    session: SessionState | null;
    /**
     * Restart the managed service with unchanged supervision so saved
     * bounds apply. Takes the toggle-named backend: store reference or
     * verified pair. Resolves the refusal detail, or null where the
     * restart completed and the post-restart probe answered — the
     * verdict consults the observation, never restart acceptance
     * alone.
     */
    onRestartService: (useStore: boolean) => Promise<string | null>;
    /**
     * The service-manager fact beside the transport verdict, where
     * the registry named it. Decides whether the login-start
     * toggle renders: managed stop states only.
     */
    serviceState?: ServiceState | null;
    /**
     * The login-start preference as the manager records it, where
     * the registry named it. Independent of `serviceState`.
     */
    enablement?: EnablementState | null;
    /**
     * Flip the login-start preference; resolves the refusal detail,
     * or null where the toggle completed and the post-toggle probe
     * answered — the verdict consults the observation, never toggle
     * acceptance alone.
     */
    onToggleEnablement?: (enable: boolean) => Promise<string | null>;
    /** Re-read the registry and return to the drive list. */
    onRefreshDrives: () => void;
    /**
     * Device identity repair (settings surface, not first run):
     * the expected pair plus the last check detail, or nulls where
     * the gate never produced them. Renders the repair screen
     * below for post-setup breakage — changed permissions, moved
     * files, re-pointing — while the first-run gate keeps its own
     * entry path for a pair that never verified.
     */
    identityDefaults?: KeyDefaults | null;
    identityDetail?: string;
    onIdentityVerify?: (args: OnboardingVerifyArgs) => Promise<OnboardingReport>;
    onIdentityAdopt?: (args: OnboardingAdoptArgs) => Promise<OnboardingReport>;
    onIdentityAdopted?: (identityFile: string, passphraseFile: string) => void;
    onIdentityCreateNew?: () => void;
  }

  let { driveDir, driveName, snapshot, credentialReference, pending, transportNotice, identityFile, passphraseFile, onRefresh, onLeave, onDelete, onDriveExport, onApply, session, onRestartService, serviceState = null, enablement = null, onToggleEnablement, onRefreshDrives, soleOwner = null, identityDefaults = null, identityDetail = "No check has reported a problem.", onIdentityVerify, onIdentityAdopt, onIdentityAdopted, onIdentityCreateNew }: Props = $props();

  const restartKind = $derived(restartKindFor(session));

  const settings = $derived(snapshot?.data ?? null);

  /**
   * The settings-file shape behind the Advanced disclosure. Only
   * keys this drive actually configured appear, with their real
   * values — never suggested numbers that could read as defaults.
   * An unconfigured drive shows an empty section, which is what the
   * file looks like before anything is saved for it.
   */
  const advancedJson = $derived(
    JSON.stringify(
      {
        version: 1,
        drives: {
          [driveDir]: Object.fromEntries(
            SETTING_BOUNDS
              .map((bound) => [bound.key, configuredValue(bound.key)] as const)
              .filter(([, value]) => value !== null),
          ),
        },
      },
      null,
      2,
    ),
  );

  /** The file path is carried only by the nofile/nosection observations. */
  const settingsPath = $derived(
    settings !== null && "path" in settings ? settings.path : null,
  );

  /** Configured value by key for the row being rendered, from the latest observation. */
  function configuredValue(key: string): number | null {
    if (settings === null || settings.state !== "configured") return null;
    switch (key) {
      case "retained_bytes_quota":
        return settings.retained_bytes_quota;
      case "max_admit_per_pass":
        return settings.max_admit_per_pass;
      case "fetch_pass_budget_secs":
        return settings.fetch_pass_budget_secs;
      case "max_mutation_wait_secs":
        return settings.max_mutation_wait_secs;
      case "open_timeout_secs":
        return settings.open_timeout_secs;
      default:
        return null;
    }
  }

  // One removal surface: a two-choice dialog, a typed confirmation for
  // the destructive choice, and one report. The
  // credential backend comes from observation, never from a guess:
  // a known reference fixes both the mode and the reference it
  // carries; an unknown answer keeps the operator selector and its
  // reason. The two dialog choices stay alternatives, not a sequence
  // (see the module comment).
  let confirmRemoval = $state(false);
  let removeChoice: "keep" | "delete" = $state("keep");
  let deleteConfirmName = $state("");
  let removalWorking = $state(false);
  let removalReport = $state<ProvisionReport | null>(null);
  let removalError = $state<string | null>(null);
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
  // Observed paths are this drive's own reference; the verified pair
  // from onboarding is only the fallback for an unobserved drive.
  const effectiveIdentityFile = $derived(
    credentialReference?.backend === "file"
      ? credentialReference.identityFile
      : identityFile,
  );
  const effectivePassphraseFile = $derived(
    credentialReference?.backend === "file"
      ? credentialReference.passphraseFile
      : passphraseFile,
  );
  const fileCredentialsReady = $derived(
    effectiveIdentityFile !== null && effectivePassphraseFile !== null,
  );
  const credentialsReady = $derived(
    credentialMode === "store" ? storeAccount !== null : fileCredentialsReady,
  );

  /** What the credential backend is still missing, in plain words. */
  const credentialBlocker = $derived(
    !credentialsReady
      ? credentialMode === "store" && storeAccount === null
        ? "this drive's registry name"
        : "this device's verified identity"
      : null,
  );

  // Draft: one pending sparse update for this drive. `inputs` holds
  // each field's human-unit text (empty means no change), `cleared`
  // names keys the operator returned to Wyrd's default. Validation
  // runs over the whole draft on save — no partial writes — and Cancel
  // discards it untouched.
  let inputs = $state<Record<string, string>>({});
  let cleared = $state<string[]>([]);
  let fieldErrors = $state<Record<string, string>>({});
  let saving = $state(false);
  let saveReport = $state<SettingsWriteReport | null>(null);
  let saveError = $state<string | null>(null);

  /** Configured values by key for the draft helpers, from the latest observation. */
  function configuredRecord(): Record<string, number | null> {
    const record: Record<string, number | null> = {};
    for (const bound of SETTING_BOUNDS) {
      record[bound.key] = configuredValue(bound.key);
    }
    return record;
  }

  function resetDraft(): void {
    inputs = {};
    cleared = [];
    fieldErrors = {};
    saveReport = null;
    saveError = null;
  }

  /** A typed value takes the field off its default and clears its error. */
  function setInput(key: string, text: string): void {
    inputs = { ...inputs, [key]: text };
    if (cleared.includes(key)) cleared = toggleCleared(cleared, key);
    if (fieldErrors[key] !== undefined) {
      const next = { ...fieldErrors };
      delete next[key];
      fieldErrors = next;
    }
  }

  /** Leaving a field validates it at once, so a bad value errors
   * under the field instead of waiting for Save — and Save stays
   * disabled while any visible error stands. */
  function validateField(key: string): void {
    const text = inputs[key];
    if (text === undefined || text === "") return;
    const error = validateBoundInput(key, text);
    const next = { ...fieldErrors };
    if (error === null) {
      delete next[key];
    } else {
      next[key] = error;
    }
    fieldErrors = next;
  }

  const invalid = $derived(Object.keys(fieldErrors).length > 0);

  /** Per-field reset: empty text always, plus a clear only for a key that was set. */
  function resetBound(key: string): void {
    const next = { ...inputs };
    delete next[key];
    inputs = next;
    const errors = { ...fieldErrors };
    delete errors[key];
    fieldErrors = errors;
    if (configuredValue(key) !== null && !cleared.includes(key)) {
      cleared = toggleCleared(cleared, key);
    }
  }

  function toggleClear(key: string): void {
    const wasCleared = cleared.includes(key);
    cleared = toggleCleared(cleared, key);
    if (!wasCleared) {
      const next = { ...fieldErrors };
      delete next[key];
      fieldErrors = next;
    }
  }

  const dirty = $derived(
    isDraftDirty(
      inputs,
      cleared,
      configuredRecord(),
      SETTING_BOUNDS.map((bound) => bound.key),
    ),
  );

  async function save(): Promise<void> {
    const draft = buildSparseDraft(
      inputs,
      cleared,
      configuredRecord(),
      SETTING_BOUNDS.map((bound) => bound.key),
      parseBoundInput,
    );
    const { set, clear, errors } = draft;
    fieldErrors = errors;
    if (Object.keys(errors).length > 0) return;
    saving = true;
    saveError = null;
    restartReport = null;
    try {
      // The report carries the outcome; the paired re-read behind
      // `onApply` decides what the display says. Committed verdicts
      // discard the draft, uncommitted ones keep it for retry.
      saveReport = await onApply({ set, clear });
      if (!keepsDraftAfterVerdict(saveReport.result.result)) {
        // Keep the report: it carries the apply/restart verdict.
        inputs = {};
        cleared = [];
        fieldErrors = {};
      }
    } catch (failure: unknown) {
      saveError = failure instanceof Error ? failure.message : String(failure);
      saveReport = null;
    } finally {
      saving = false;
    }
  }

  /**
   * Restart-to-apply for a managed drive: saved bounds are inert
   * until the owner restarts, and the restart interrupts
   * availability — so it runs behind an explicit confirmation, and
   * the outcome renders as applied-on-restartup vs
   * saved-but-restart-failed from the post-restart observation, not
   * from restart acceptance. Null detail means the restart
   * completed; observed state decides the rest.
   */
  let confirmRestart = $state(false);
  let restarting = $state(false);
  let restartReport = $state<{ ok: boolean; detail?: string } | null>(null);
  let restartUseStore = $state(true);
  let toggling = $state(false);
  let toggleReport = $state<{ ok: boolean; detail?: string } | null>(null);

  // Export-row state joins the same per-drive busy discipline.
  // Closed by default: the product shows one Export… button, and
  // the preview opens it explicitly per shot instead of ?open=1.
  let showExportForm = $state(false);
  let exportOut = $state("");
  let exportWorking = $state(false);
  let exportError = $state<string | null>(null);
  let exportReport = $state<ProvisionReport | null>(null);

  // Provisioning reports are per-drive: a refusal from one drive
  // never greets another. driveDir is this view's identity; a change
  // discards the removal and export report/error pairs the previous
  // drive left behind, plus the pending limits draft — a draft edits
  // one drive's file section only, so carrying it across drives
  // would write one drive's numbers onto another. (Restart/toggle
  // reports are intentionally left alone.)
  let lastDriveDir: string | null = $state(null);
  $effect(() => {
    if (driveDir === lastDriveDir) return;
    lastDriveDir = driveDir;
    removalReport = null;
    removalError = null;
    exportReport = null;
    exportError = null;
    resetDraft();
  });

  const busy = $derived(pending || removalWorking || exportWorking || saving || restarting || toggling);

  async function toggleEnablement(enable: boolean): Promise<void> {
    if (onToggleEnablement === undefined) return;
    toggling = true;
    toggleReport = null;
    try {
      const detail = await onToggleEnablement(enable);
      toggleReport = detail === null ? { ok: true } : { ok: false, detail };
    } finally {
      toggling = false;
    }
  }

  async function restartService(): Promise<void> {
    confirmRestart = false;
    restarting = true;
    restartReport = null;
    try {
      const detail = await onRestartService(restartUseStore);
      restartReport = detail === null ? { ok: true } : { ok: false, detail };
    } finally {
      restarting = false;
    }
  }

  /**
   * Carry the one acknowledgement and credential reference into the
   * chosen removal command. The dialog's choice selects only whether
   * local data goes too; both author this device's removal. The
   * report carries the post-run observation — only that decides what
   * changed, a transport throw is not an outcome.
   */
  async function remove(keepLocalData: boolean): Promise<void> {
    if (!credentialsReady) return;
    if (credentialMode === "store" && storeAccount === null) return;
    removalWorking = true;
    removalError = null;
    removalReport = null;
    const args = {
      driveDir,
      credentialMode,
      storeAccount,
      identityFile: effectiveIdentityFile,
      passphraseFile: effectivePassphraseFile,
      acknowledged: true,
    };
    try {
      removalReport = keepLocalData
        ? await onLeave(buildLeaveArgs(args))
        : await onDelete(buildDeleteArgs(args));
    } catch (failure: unknown) {
      removalError = failure instanceof Error ? failure.message : String(failure);
    } finally {
      removalWorking = false;
    }
  }

  // The export and removal commands share one credential
  // reference: the observed backend (or the removal dialog's
  // choice where it is unobserved).
  function shareCredentialInput() {
    return {
      driveDir,
      credentialMode,
      storeAccount,
      identityFile: effectiveIdentityFile,
      passphraseFile: effectivePassphraseFile,
    };
  }

  // One export surface: a destination plus the same credential
  // reference the removal uses. The destination must not
  // exist or must be empty — a populated tree refuses before any
  // process spawns, so no run ever merges into another tree. The
  // native directory picker claims an existing empty folder where
  // the dialog capability answers; manual entry stays the
  // fallback for a fresh path. Reports render inline with their
  // exit line; only the post-run observation decides what changed.
  const exportValid = $derived(exportOut.trim() !== "");

  async function browseExportDestination(): Promise<void> {
    const picked = await pickExistingDirectory("Export destination");
    if (picked !== null) exportOut = picked;
  }

  async function exportDrive(): Promise<void> {
    if (!credentialsReady || exportWorking) return;
    if (exportOut.trim() === "") return;
    exportWorking = true;
    exportError = null;
    exportReport = null;
    try {
      exportReport = await onDriveExport(
        buildDriveExportArgs({ ...shareCredentialInput(), out: exportOut.trim() }),
      );
    } catch (failure: unknown) {
      exportError = failure instanceof Error ? failure.message : String(failure);
    } finally {
      exportWorking = false;
    }
  }

  const storageBound: SettingBound = SETTING_BOUNDS[0]!;
  const groupedBounds: { heading: string; bounds: SettingBound[] }[] = [
    { heading: "Sync", bounds: SETTING_BOUNDS.filter((bound) => bound.group === "sync") },
    { heading: "Responsiveness", bounds: SETTING_BOUNDS.filter((bound) => bound.group === "responsiveness") },
  ];
  const moreBounds: SettingBound[] = SETTING_BOUNDS.filter((bound) => bound.group !== "storage");
  const moreConfigured = $derived(moreBounds.filter((bound) => configuredValue(bound.key) !== null));

  /** The credential-storage row for General: read-only text, never a control. */
  const credentialLabel = $derived(
    credentialReference === null
      ? "Not observed yet"
      : credentialReference.backend === "os-store"
        ? "OS credential store"
        : credentialReference.backend === "file"
          ? "Credential files"
          : `Unknown — ${credentialReference.reason}`,
  );

  /** One collapsed section open at a time: more limits, export form, or settings JSON. */
  let moreLimitsOpen = $state(previewOpenAll);
  let showSettingsFile = $state(previewOpenAll);

  /** Collapsed, the More-limits row summarizes the covered limits and
   * their state; open, the rows below show their own state, so only
   * the names remain. */
  const moreSubtitle = $derived(
    moreLimitsOpen
      ? moreBounds.map((bound) => bound.short).join(", ")
      : moreConfigured.length === 0
        ? `${moreBounds.map((bound) => bound.short).join(", ")} · all using Wyrd's defaults`
        : `${moreBounds.map((bound) => bound.short).join(", ")} · ${moreConfigured.length} of ${moreBounds.length} changed from Wyrd's defaults`,
  );

  // Read on open: landing on an unread page with a Refresh button
  // is a dead end. Once per drive; a refusal renders its outcome
  // and stays put instead of retrying.
  let readAttemptedFor: string | null = $state(null);
  $effect(() => {
    if (snapshot === null && !pending && readAttemptedFor !== driveDir) {
      readAttemptedFor = driveDir;
      onRefresh();
    }
  });
</script>

<PageHeader
  title="Settings"
  size="section"
  description="This drive's details, limits, files, and removal. Unchanged fields use Wyrd's default, which the app cannot see."
>
  {#snippet actions()}
    <span class="flex items-center gap-3">
      {#if snapshot !== null && settings !== null}
        <ObservedNote observedAtMs={snapshot.observedAtMs} />
      {/if}
      <Button variant="outline" size="sm" disabled={pending} onclick={onRefresh}>
        {#if pending}
          <Spinner data-icon="inline-start" />
          Reading…
        {:else}
          <RefreshCwIcon data-icon="inline-start" />
          Refresh
        {/if}
      </Button>
    </span>
  {/snippet}
</PageHeader>

{#if transportNotice !== null}
  <Alert.Root class="mt-4">
    <p>{transportNotice}</p>
  </Alert.Root>
{/if}

<!-- General: read-only rows. Drive name and location are not
     settable through IPC, and credential storage stays read-only
     until an IPC op exists to change it — the choice lives inside
     the removal dialog below. -->
<Card.Root class="mt-6">
  <Card.Header>
    <Card.Title>General</Card.Title>
  </Card.Header>
  <Card.Content>
    <dl>
      <DetailRow label="Name">
        <span>{driveName ?? "Unknown"}</span>
      </DetailRow>
      <DetailRow label="Location">
        <span class="inline-flex min-w-0 items-center gap-1.5">
          <span class="break-all font-mono text-xs">{driveDir}</span>
          <CopyButton text={driveDir} label="drive location" />
        </span>
      </DetailRow>
      <DetailRow label="Credential storage" hint={credentialStorageHint} hintLabel="About credential storage">
        <span>{credentialLabel}</span>
      </DetailRow>
    </dl>
  </Card.Content>
</Card.Root>

{#snippet credentialStorageHint()}
  {#if credentialReference === null}
    <p>
      Choose one inside the removal dialog below if you remove this drive.
    </p>
  {:else if credentialReference.backend === "os-store"}
    <p>
      Wyrd keeps one credential entry for this drive, named from its drive name. No secret is
      shown here.
    </p>
  {:else if credentialReference.backend === "file"}
    <p>
      This drive uses the credential files its configuration names; only the paths pass to the
      CLI. The files' contents never enter the shell.
    </p>
    <p class="mt-1 font-mono text-xs break-all">{effectiveIdentityFile ?? "Unknown"}</p>
    <p class="font-mono text-xs break-all">{effectivePassphraseFile ?? "Unknown"}</p>
  {:else}
    <p>
      This drive's credential backend could not be observed: {credentialReference.reason}. Choose
      one inside the removal dialog below if you remove this drive.
    </p>
  {/if}
{/snippet}

<!-- Device identity: the repair screen for post-setup breakage
     (changed permissions, moved files, re-pointing at a restored
     pair, starting over). The first-run gate keeps its own entry
     path for a pair that never verified; this section is the
     settings-surface home the repair screen moved to. -->
{#if identityDefaults !== null && onIdentityVerify !== undefined && onIdentityAdopt !== undefined && onIdentityAdopted !== undefined && onIdentityCreateNew !== undefined}
  <Card.Root class="mt-6">
    <Card.Header>
      <Card.Title>Device identity</Card.Title>
      <Card.Description>
        The identity files this device uses. Verify, re-point, or start over without leaving settings.
      </Card.Description>
    </Card.Header>
    <Card.Content>
      <RepairView
        defaults={identityDefaults}
        kind="credentials"
        detail={identityDetail}
        pending={pending}
        bare
        onVerify={onIdentityVerify}
        onAdopt={onIdentityAdopt}
        onAdopted={onIdentityAdopted}
        onCreateNew={onIdentityCreateNew}
      />
    </Card.Content>
  </Card.Root>
{/if}

{#if session === null && onToggleEnablement !== undefined && serviceState !== null && serviceState.state !== "notinstalled" && serviceState.state !== "unsupported"}
  {@const toggleChecked = enablement !== null && enablement.enablement === "enabled"}
  {@const toggleUnknown = enablement === null || enablement.enablement === "unknown"}
  <!-- Managed drives only: a session-posture drive has no unit to
       enable. Kept as its own slim row — the mock's four sections do
       not cover it, but no other surface offers it while the drive
       is up. -->
  <Card.Root class="mt-6">
    <Card.Content class="flex items-center justify-between gap-6">
      <div class="min-w-0">
        <p class="text-sm font-medium">Start at login</p>
        <p class="mt-1 text-sm leading-relaxed text-muted-foreground">
          Start this drive automatically when you log in. Turning this off doesn't delete anything.
        </p>
        {#if toggleReport !== null}
          {#if toggleReport.ok}
            <p class="mt-1 text-xs text-muted-foreground">
              Saved — this takes effect after the next check.
            </p>
          {:else}
            <Alert.Root variant="destructive" class="mt-2">
              <p>{toggleReport.detail}</p>
            </Alert.Root>
          {/if}
        {/if}
      </div>
      <Checkbox
        id="settings-auto-start-toggle"
        aria-label="Start drive service at login"
        checked={toggleChecked}
        indeterminate={toggleUnknown}
        disabled={busy}
        onCheckedChange={(next) => {
          if (typeof next === "boolean") void toggleEnablement(next);
        }}
      />
    </Card.Content>
  </Card.Root>
{/if}

{#snippet restartAfterSave()}
  <div class="mt-3 flex flex-wrap items-center gap-2">
    <Button variant="outline" size="sm" disabled={busy} onclick={() => (confirmRestart = true)}>
      {#if restarting}
        <Spinner data-icon="inline-start" />
        Restarting…
      {:else}
        Restart service
      {/if}
    </Button>
  </div>
  {#if restartReport !== null}
    {#if restartReport.ok}
      <p class="mt-2">Service restarted and the drive is answering — the saved values apply from this start.</p>
    {:else}
      <p class="mt-2">Saved, but the restart failed: {restartReport.detail} — the saved values wait for the next start.</p>
    {/if}
  {/if}
{/snippet}

{#snippet saveAlerts()}
{#if saveReport !== null && saveReport.result.result === "applied"}
  <Alert.Root class="mt-6">
    {#if restartKind === "service"}
      <Alert.Title>Limits saved — restart to apply</Alert.Title>
      <Alert.Description>
        <p>The drive service keeps its startup values until it restarts. Restarting briefly interrupts availability.</p>
        {@render restartAfterSave()}
      </Alert.Description>
    {:else if restartKind === "session"}
      <Alert.Title>Limits saved — lock and unlock to apply</Alert.Title>
      <Alert.Description>
        <p>The drive keeps its startup values until it restarts. Use Lock in the header to end this session, then unlock with the passphrase to start it again — or restart the service now.</p>
        {@render restartAfterSave()}
      </Alert.Description>
    {:else}
      <p>Limits saved. They apply the next time the drive starts — the current values stay in effect until then, or restart the service now.</p>
      {@render restartAfterSave()}
    {/if}
  </Alert.Root>
{/if}
{#if saveReport !== null && saveReport.result.result === "unverified"}
  <Alert.Root class="mt-6">
    <Alert.Title>Saved but unverified</Alert.Title>
    <Alert.Description>
      <p>{saveReport.result.reason} — the write landed; the observation below is the fresh re-read.</p>
    </Alert.Description>
  </Alert.Root>
{/if}
{#if saveReport !== null && saveReport.result.result !== "applied" && saveReport.result.result !== "unverified"}
  <Alert.Root
    variant={saveReport.result.result === "conflict" ? "default" : "destructive"}
    class="mt-6"
  >
    <Alert.Title>
      {#if saveReport.result.result === "conflict"}
        Settings changed under you
      {:else if saveReport.result.result === "refused"}
        Save refused
      {:else}
        Save failed
      {/if}
    </Alert.Title>
    <Alert.Description>
      {#if saveReport.result.result === "conflict"}
        <p>{saveReport.result.reason} — your draft is kept; save again to retry it against the current file.</p>
      {:else if saveReport.result.result === "refused"}
        <p>{saveReport.result.reason}</p>
      {:else}
        <p>{saveReport.result.reason}</p>
      {/if}
    </Alert.Description>
  </Alert.Root>
{/if}
{#if saveError !== null}
  <Alert.Root variant="destructive" class="mt-6">
    <Alert.Title>Save failed</Alert.Title>
    <Alert.Description>{saveError}</Alert.Description>
  </Alert.Root>
{/if}
{/snippet}

{#snippet boundField(bound: SettingBound)}
  {@const hasError = fieldErrors[bound.key] !== undefined}
  {@const current = configuredValue(bound.key)}
  {#snippet boundHint()}
    <p>{bound.description}</p>
  {/snippet}
  <DetailRow
    label={bound.label}
    description={bound.summary}
    hint={boundHint}
    hintLabel={`About ${bound.label.toLowerCase()}`}
  >
    {#if cleared.includes(bound.key)}
      <span class="inline-flex items-center justify-end gap-2">
        <Badge variant="outline" class="text-muted-foreground">Using Wyrd's default</Badge>
        <Button variant="ghost" size="sm" disabled={busy} onclick={() => toggleClear(bound.key)}>
          Change
        </Button>
      </span>
    {:else}
      <Field.Field data-invalid={hasError || undefined}>
        <span class="flex flex-col items-end gap-1.5">
          <span class="inline-flex items-center justify-end gap-1.5">
            <Input
              class="w-52 font-mono tabular-nums"
              inputmode={bound.inputScale === 1 ? "numeric" : "decimal"}
              autocomplete="off"
              spellcheck={false}
              disabled={busy}
              placeholder="Using Wyrd's default"
              value={inputs[bound.key] ?? formatBoundValue(bound, current)}
              oninput={(event) => setInput(bound.key, event.currentTarget.value)}
              onblur={() => validateField(bound.key)}
              aria-label={bound.label}
              aria-invalid={hasError || undefined}
            />
            <span class="w-14 shrink-0 text-left text-xs text-muted-foreground">{bound.inputUnit}</span>
          </span>
          {#if current !== null || (inputs[bound.key] ?? "") !== ""}
            <Button variant="ghost" size="sm" disabled={busy} onclick={() => resetBound(bound.key)}>
              Use Wyrd's default
            </Button>
          {/if}
        </span>
        {#if fieldErrors[bound.key]}
          <Field.Error>{fieldErrors[bound.key]}</Field.Error>
        {/if}
      </Field.Field>
    {/if}
  </DetailRow>
{/snippet}

{#if snapshot === null || settings === null}
  <Empty.Root class="mt-6 border border-dashed border-border bg-card/50 px-6 py-14">
    <Empty.Header>
      <Empty.Media variant="icon" class="size-10"><FileQuestionIcon class="size-5" /></Empty.Media>
      {#if readAttemptedFor === null || pending}
        <Empty.Title>Reading settings…</Empty.Title>
        <Empty.Description>
          This drive's limits will appear here.
        </Empty.Description>
      {:else}
        <Empty.Title>Couldn't read settings</Empty.Title>
        <Empty.Description>
          The drive didn't answer.
        </Empty.Description>
      {/if}
    </Empty.Header>
    {#if readAttemptedFor !== null && !pending}
      <Empty.Content class="flex justify-center">
        <Button size="sm" variant="outline" onclick={onRefresh}>Try again</Button>
      </Empty.Content>
    {/if}
  </Empty.Root>
{:else}
  {#if settings.state !== "unreadable"}
  {@render saveAlerts()}
  <Card.Root class="mt-6">
    <Card.Header>
      <Card.Title class="flex items-center gap-1.5">
        Storage & sync
        <InfoHint label="About these limits">
          <p>
            Set each limit here, or return it to Wyrd's default. Every change is checked before
            anything is saved — there are no partial saves. Saved limits take effect the next time
            this drive starts; they do not change a drive that is already running.
          </p>
        </InfoHint>
      </Card.Title>
      <Card.Description>
        Limits for this drive. Anything you leave unchanged uses Wyrd's default.
      </Card.Description>
    </Card.Header>
    <Card.Content class="flex flex-col">
      <dl>
        {@render boundField(storageBound)}
        <DetailRow label="More limits" description={moreSubtitle}>
          <Button
            variant="outline"
            size="sm"
            disabled={busy}
            aria-expanded={moreLimitsOpen}
            onclick={() => (moreLimitsOpen = !moreLimitsOpen)}
          >
            {moreLimitsOpen ? "Hide" : "Show"}
          </Button>
        </DetailRow>
      </dl>
      {#if moreLimitsOpen}
        {#each groupedBounds as group (group.heading)}
          <h3 class="mt-4 text-sm font-medium">{group.heading}</h3>
          <dl>
            {#each group.bounds as bound (bound.key)}
              {@render boundField(bound)}
            {/each}
          </dl>
        {/each}
      {/if}
      <div class="mt-2 flex items-center justify-between gap-6 border-t border-border/60 py-2.5">
        <p class="text-sm text-muted-foreground">Changes apply the next time the drive starts.</p>
        <Button
          variant="ghost"
          size="sm"
          aria-expanded={showSettingsFile}
          onclick={() => (showSettingsFile = !showSettingsFile)}
        >
          {showSettingsFile ? "Hide settings file" : "Edit settings file"}
        </Button>
      </div>
      {#if showSettingsFile}
        <div class="flex flex-col gap-2 rounded-lg border border-border/60 px-3 py-2">
          {#if settingsPath !== null}
            <p class="text-xs leading-relaxed text-muted-foreground">
              Saved limits live at
              <span class="inline-flex min-w-0 items-center gap-1.5 align-middle">
                <span class="break-all font-mono text-xs">{settingsPath}</span>
                <CopyButton text={settingsPath} label="settings file path" />
              </span>.
            </p>
          {:else}
            <p class="text-xs leading-relaxed text-muted-foreground">
              Saved limits live in this drive's per-user settings file.
            </p>
          {/if}
          <p class="text-xs leading-relaxed text-muted-foreground">
            Storage is entered in GiB, where 1 GiB means 1,073,741,824 bytes; the file stores that
            byte count. Every key is optional — leave one out to use Wyrd's default.
          </p>
          <pre class="w-full overflow-auto rounded-lg border border-border bg-ink px-3 py-2 text-left text-xs break-words whitespace-pre-wrap text-bone">{advancedJson}</pre>
        </div>
      {/if}
    </Card.Content>
    {#if dirty}
      <!-- The bar renders only once something has changed: a clean
           draft shows no disabled buttons. -->
      <Card.Footer class="justify-end gap-2">
        <Button variant="outline" size="sm" disabled={busy} onclick={resetDraft}>
          Cancel
        </Button>
        <Button size="sm" disabled={busy || invalid} onclick={() => void save()}>
          {#if saving}
            <Spinner data-icon="inline-start" />
            Saving…
          {:else}
            Save limits
          {/if}
        </Button>
      </Card.Footer>
    {/if}
  </Card.Root>
{:else}
  <Alert.Root variant="destructive" class="mt-6">
    <p>
      Settings unreadable: {settings.reason} — showing nothing rather than defaults that were never
      configured.
    </p>
  </Alert.Root>
  {/if}
{/if}

<!-- Export a copy: one row, with the hybrid picker-plus-entry
     form behind the button (native folder picker claims an existing
     empty folder where the dialog capability answers; manual entry
     stays the fallback for a fresh path). -->
<Card.Root class="mt-6">
  <Card.Content class="flex items-center justify-between gap-6">
    <div class="min-w-0">
      <p class="flex items-center gap-1.5 text-sm font-medium">
        Export a copy
        <InfoHint label="About drive export">
          <p>
            Materialize the drive's namespace to a plain directory tree — files, directories,
            symlinks, and the executable bit — that needs no wyrd software to read afterward.
            Remote-only content fails the export closed instead of fetching.
          </p>
        </InfoHint>
      </p>
      <p class="mt-1 text-sm leading-relaxed text-muted-foreground">
        Write a plain copy of this drive's files to a folder. Briefly pauses sync.
      </p>
    </div>
    <Button
      variant="outline"
      size="sm"
      class="shrink-0"
      aria-expanded={showExportForm}
      disabled={busy}
      onclick={() => (showExportForm = !showExportForm)}
    >
      {showExportForm ? "Hide" : "Export…"}
    </Button>
  </Card.Content>
  {#if showExportForm}
    <Card.Content class="flex flex-col gap-4 border-t border-border/60 pt-4">
      <Field.FieldGroup>
        <Field.Field>
          <Field.Label for="export-out">Destination</Field.Label>
          <div class="flex items-center gap-2">
            <Input
              id="export-out"
              class="font-mono"
              autocomplete="off"
              spellcheck={false}
              disabled={busy}
              placeholder="/path/to/plain-tree"
              bind:value={exportOut}
            />
            <Button
              size="sm"
              variant="outline"
              disabled={busy}
              onclick={() => void browseExportDestination()}
            >
              Browse…
            </Button>
          </div>
          <Field.Description>
            A new folder, or an existing empty one — a populated destination refuses rather
            than merging.
          </Field.Description>
        </Field.Field>
      </Field.FieldGroup>
      <div>
        <Button
          size="sm"
          disabled={busy || !credentialsReady || !exportValid}
          onclick={() => void exportDrive()}
        >
          {#if exportWorking}
            <Spinner data-icon="inline-start" />
            Exporting…
          {:else}
            Export drive
          {/if}
        </Button>
      </div>
      {#if !exportWorking && (!credentialsReady || !exportValid)}
        <p class="text-sm text-muted-foreground">
          {!credentialsReady
            ? `Export needs ${credentialBlocker ?? "this device's credential"}.`
            : "Choose a destination folder above."}
        </p>
      {/if}
      {#if exportError !== null}
        <Alert.Root variant="destructive">
          <p>{exportError}</p>
        </Alert.Root>
      {/if}
      {#if exportReport !== null}
        <div class="rounded-xl border border-border bg-card px-4 py-3 text-sm leading-relaxed">
          <p>{describeProvisionResult(exportReport)}</p>
          <p class="mt-1 text-muted-foreground">{observedRegistrySummary(exportReport)}</p>
          <p class="mt-1 text-muted-foreground">{membershipSummary(exportReport)}</p>
        </div>
      {/if}
    </Card.Content>
  {/if}
</Card.Root>

<!-- The danger row: one consequence line and the dialog trigger.
     The credential choice lives inside the dialog, shown only where
     the backend is unobserved — a known store account or file pair
     is pinned by the drive's own deployment config. -->
<Card.Root class="mt-6 border-destructive/30 bg-destructive/5">
  <Card.Content class="flex items-center justify-between gap-6">
    <div class="min-w-0">
      <p class="text-sm font-medium text-destructive">Remove this drive</p>
      <p class="mt-1 text-sm leading-relaxed text-muted-foreground">
        Ends this device's membership. You choose whether to keep local data.
      </p>
    </div>
    {#if removalReport !== null}
      <!-- A confirmed removal already navigated away; the row keeps
        the report only for a refusal or uncertain outcome, with a
        prominent way back that never discards the text. -->
      <Button variant="outline" size="sm" class="shrink-0" disabled={busy} onclick={onRefreshDrives}>
        <RefreshCwIcon data-icon="inline-start" />
        Back to drives
      </Button>
    {:else}
      <Button
        variant="destructive"
        size="sm"
        class="shrink-0"
        disabled={busy || !credentialsReady}
        onclick={() => {
          removeChoice = "keep";
          deleteConfirmName = "";
          confirmRemoval = true;
        }}
      >
        {#if removalWorking}
          <Spinner data-icon="inline-start" />
          Removing…
        {:else}
          Remove drive…
        {/if}
      </Button>
    {/if}
  </Card.Content>
  {#if removalReport !== null || removalError !== null || (removalReport === null && !credentialsReady)}
    <Card.Content class="flex flex-col gap-4 border-t border-destructive/20">
      {#if removalReport !== null}
        <Alert.Root>
          <CircleAlertIcon />
          <Alert.Title>Removal report</Alert.Title>
          <Alert.Description class="flex flex-col gap-1 text-foreground/80">
            <p>{describeProvisionResult(removalReport)}</p>
            <p>{observedRegistrySummary(removalReport)}</p>
            <p>{membershipSummary(removalReport)}</p>
          </Alert.Description>
        </Alert.Root>
      {/if}
      {#if removalError !== null}
        <Alert.Root variant="destructive">
          <CircleAlertIcon />
          <Alert.Title>Removal failed</Alert.Title>
          <Alert.Description>{removalError}</Alert.Description>
        </Alert.Root>
      {/if}
      {#if removalReport === null && !credentialsReady}
        <p class="text-sm text-destructive">
          {#if credentialMode === "store"}
            This drive has no name to find its credentials with, so removal is disabled.
          {:else}
            This device's verified identity pair is unavailable, so removal is disabled.
          {/if}
        </p>
      {/if}
    </Card.Content>
  {/if}
</Card.Root>

<AlertDialog.Root bind:open={confirmRemoval}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Remove this drive?</AlertDialog.Title>
      <AlertDialog.Description>
        Both choices end this device's membership going forward. Neither erases copies this
        device already obtained, and neither changes any other member's copy.
      </AlertDialog.Description>
    </AlertDialog.Header>
    <!-- The backend is observed, not chosen. Where the
      observation is missing or explicitly unknown the dialog takes
      the choice — a known store account or file pair is pinned by
      the drive's own deployment config. Toggle extracted to a child
      component: sibling interactive templates inline here break the
      happy-dom re-registration the mounted tests rely on. -->
    {#if !backendKnown}
      <div class="py-2">
        <CredentialStorageToggle
          useStore={overrideMode === "store"}
          onSelect={(next) => (overrideMode = next ? "store" : "file")}
        />
        {#if credentialReference?.backend === "unknown"}
          <p class="mt-1 text-xs leading-relaxed text-foreground/80">
            This drive's credential backend could not be observed: {credentialReference.reason}. Choose one.
          </p>
        {:else}
          <p class="mt-1 text-xs leading-relaxed text-foreground/80">
            This drive's credential backend has not been observed yet. Choose one.
          </p>
        {/if}
      </div>
    {/if}
    <!-- One choice, one line each: the shared sentence above carries
      the common consequences, so the options stay scannable. -->
    <RadioGroup.Root
      value={removeChoice}
      onValueChange={(value) => (removeChoice = value === "delete" ? "delete" : "keep")}
      disabled={busy}
    >
      <Field.Label for="remove-keep">
        <Field.Field orientation="horizontal">
          <Field.Content>
            <Field.Title>Keep local data</Field.Title>
            <Field.Description>This drive's files and settings stay here.</Field.Description>
          </Field.Content>
          <RadioGroup.Item value="keep" id="remove-keep" disabled={busy} />
        </Field.Field>
      </Field.Label>
      <Field.Label for="remove-delete">
        <Field.Field orientation="horizontal">
          <Field.Content>
            <Field.Title>Remove local data too</Field.Title>
            <Field.Description>
              Takes the directory, registry entry, service definition, credential item and
              group socket and label off this device.
            </Field.Description>
          </Field.Content>
          <RadioGroup.Item value="delete" id="remove-delete" disabled={busy || driveName === null} />
        </Field.Field>
      </Field.Label>
    </RadioGroup.Root>
    {#if removeChoice === "delete"}
      <div class="py-2">
        {#if driveName === null}
          <p class="text-sm text-destructive">
            This drive has no name to confirm, so removing its local data is unavailable.
          </p>
        {:else}
          <Field.Label for="remove-confirm-name">
            Type <span class="font-mono">{driveName}</span> to confirm
          </Field.Label>
          <Input
            id="remove-confirm-name"
            class="mt-1"
            bind:value={deleteConfirmName}
            disabled={busy}
            autocomplete="off"
            spellcheck={false}
            aria-label="Drive name to confirm"
          />
        {/if}
      </div>
    {/if}
    <p class="mt-1 text-xs leading-relaxed text-foreground/80">
      The removed files' blocks stay recoverable from this device until overwritten, like any
      removed file. The drive's service is stopped for this action and restarted if the removal
      is refused. A non-owner or a frozen drive is refused before anything is removed.
    </p>
    {#if soleOwner === "Sole"}
      <Alert.Root variant="destructive" class="mt-3">
        <Alert.Title>As last reported, this device is the drive's only owner</Alert.Title>
        <Alert.Description>
          Removing it empties the owner set and no future membership or ownership change can be
          authorized — hand over ownership before removing if the drive should remain manageable.
        </Alert.Description>
      </Alert.Root>
    {:else if soleOwner === "NotSole"}
      <p class="mt-1 text-xs leading-relaxed text-foreground/80">
        As last reported, other devices also own this drive.
      </p>
    {:else}
      <p class="mt-1 text-xs leading-relaxed text-foreground/80">
        If this device is the drive's only owner, the owner set becomes empty and no future
        membership or ownership change can be authorized — hand over ownership before removing if
        the drive should remain manageable.
      </p>
    {/if}
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
      <AlertDialog.Action
        variant="destructive"
        disabled={busy || (removeChoice === "delete" &&
          (driveName === null || deleteConfirmName !== driveName))}
        onclick={() => {
          // bits-ui's Action does not close the root; close it so
          // the report lands in the card, not behind a modal.
          confirmRemoval = false;
          void remove(removeChoice === "keep");
        }}
      >
        Remove drive
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>

<AlertDialog.Root bind:open={confirmRestart}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Restart the service?</AlertDialog.Title>
      <AlertDialog.Description>
        Restarting briefly interrupts availability while the drive service stops and starts again. The limits you saved apply when it comes back.
      </AlertDialog.Description>
      <div class="py-2">
        <CredentialStorageToggle
          useStore={restartUseStore}
          onSelect={(next) => (restartUseStore = next)}
        />
        {#if restartUseStore}
          <p class="mt-2 text-sm text-muted-foreground">
            Restarts the drive service against this drive's store item.
          </p>
        {:else}
          <p class="mt-2 text-sm text-muted-foreground">
            Operator deployments only: restarts against the verified identity pair.
          </p>
        {/if}
      </div>
    </AlertDialog.Header>
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Not now</AlertDialog.Cancel>
      <AlertDialog.Action
        disabled={busy}
        onclick={() => {
          // bits-ui's Action does not close the root; close it so
          // the report lands in the card, not behind a modal.
          void restartService();
        }}
      >
        Restart service
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
