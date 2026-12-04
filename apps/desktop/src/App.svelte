<script lang="ts">
  import Brand from "$lib/components/brand.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Badge } from "$lib/components/ui/badge/index.js";
  import { Toaster } from "$lib/components/ui/sonner/index.js";
  import { toast } from "svelte-sonner";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as Alert from "$lib/components/ui/alert/index.js";
  import * as Tabs from "$lib/components/ui/tabs/index.js";
  import { Spinner } from "$lib/components/ui/spinner/index.js";
  import AvailabilityBadge from "$lib/components/availability-badge.svelte";
  import CopyButton from "$lib/components/copy-button.svelte";
  import { describe } from "$lib/ipc/errors.js";
  import { IpcTransportError } from "$lib/ipc/client.js";
  import {
    applySettings,
    dismissInvitation,
    driveLock,
    driveCredentialReference,
    diagnosticsExport,
    diagnosticsLevel,
    diagnosticsSet,
    diagnosticsSocketResolution,
    driveExport,
    finderIntegration,
    driveSettings,
    driveUnlock,
    externalDrives,
    freshness,
    listDrives,
    liveness,
    observe,
    onboardingAdopt,
    onboardingCommit,
    onboardingDefaults,
    onboardingNewPassphrase,
    onboardingVerify,
    pairingExport,
    pairingMaterial,
    pauseDrive,
    policyStatus,
    provisionCreate,
    provisionDelete,
    provisionInvite,
    provisionJoin,
    provisionLeave,
    provisionReconfigure,
    provisionReissue,
    provisionRemove,
    provisionRotate,
    provisionServiceDisable,
    provisionServiceEnable,
    provisionServiceStart,
    provisionSetOwner,
    recordInvitation,
    reconnect,
    resumeDrive,
    revealInFolder,
    roster,
  } from "$lib/ipc/operations.js";
  import { observeAfterCreate } from "$lib/ipc/provision-advance.js";
  import { buildReconfigureArgs } from "$lib/ipc/provisioning-args.js";
  import type {
    DriveExportArgs,
    OnboardingAdoptArgs,
    OnboardingCommitArgs,
    OnboardingVerifyArgs,
    PairingExportArgs,
    PairingMaterialArgs,
    ProvisionCreateArgs,
    ProvisionDeleteArgs,
    ProvisionInviteArgs,
    ProvisionJoinArgs,
    ProvisionLeaveArgs,
    ProvisionReissueArgs,
    ProvisionRemoveArgs,
    ProvisionRotateArgs,
    ProvisionServiceDisableArgs,
    ProvisionServiceEnableArgs,
    ProvisionServiceStartArgs,
    ProvisionSetOwnerArgs,
  } from "$lib/ipc/operations.js";
  import type { IpcResult } from "$lib/ipc/types.js";
  import type {
    Diagnostics,
    DiagnosticsExport,
    DriveView,
    ExternalDriveView,
    FinderIntegration,
    KeyDefaults,
    OnboardingReport,
    ProvisionReport,
    RecordedInvitation,
    SettingsWriteReport,
    SocketResolution,
    WireDiagnosticLevel,
    WireRoster,
  } from "$lib/ipc/results.js";
  import type { SparseUpdateArgs } from "$lib/ipc/results.js";
  import {
    describeProvisionResult,
    membershipSummary,
    observedRegistrySummary,
    provisionNotice,
    settingsSurviveLock,
    shouldAdvanceAfterRemoval,
    standingNotices,
    storeAccountFor,
    withDevCliHint,
  } from "$lib/views/format.js";
  import {
    autoOpenTarget,
    headerAffordance,
    soleDriveDir,
  } from "$lib/views/single-drive-select.js";
  import type { HeaderAffordance } from "$lib/views/single-drive-select.js";
  import { classifyFirstRun } from "$lib/views/onboarding-gate.js";
  import type { DrivePath } from "$lib/views/onboarding-states.js";
  import { driveAdvanceVerified } from "$lib/views/onboarding-states.js";
  import { presentation } from "$lib/state/presentation.svelte.js";
  import type { ShellView } from "$lib/state/presentation.svelte.js";
  import { notifications } from "$lib/state/notifications.svelte.js";
  import type { NotificationView } from "$lib/state/notifications.svelte.js";
  import NotificationsSheet from "$lib/views/NotificationsSheet.svelte";
  import LifecycleView from "$lib/views/LifecycleView.svelte";
  import DevicesView from "$lib/views/DevicesView.svelte";
  import AdoptDriveView from "$lib/views/AdoptDriveView.svelte";
  import ProvisioningView from "$lib/views/ProvisioningView.svelte";
  import RepairView from "$lib/views/RepairView.svelte";
  import SettingsView from "$lib/views/SettingsView.svelte";
  import StatusView from "$lib/views/StatusView.svelte";
  import UnavailableView from "$lib/views/UnavailableView.svelte";
  import UnlockView from "$lib/views/UnlockView.svelte";
  import LayoutGridIcon from "@lucide/svelte/icons/layout-grid";
  import BellIcon from "@lucide/svelte/icons/bell";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import LockIcon from "@lucide/svelte/icons/lock";
  import RefreshCwIcon from "@lucide/svelte/icons/refresh-cw";
  import { onMount } from "svelte";

  // macOS keeps its native traffic lights over the ink header
  // (`titleBarStyle: "Overlay"` + `hiddenTitle`). Reserve the strip
  // they occupy so the lockup never sits under them; other platforms
  // keep native decorations and need no inset.
  const trafficLightInset =
    typeof navigator !== "undefined" && navigator.userAgent.includes("Mac");

  const drives = $derived<DriveView[]>(
    presentation.lifecycleSnapshot === null ? [] : registryDrives(),
  );

  function registryDrives(): DriveView[] {
    const snapshot = presentation.lifecycleSnapshot;
    if (snapshot === null) return [];
    return snapshot.data.status === "ready" || snapshot.data.status === "nofile"
      ? snapshot.data.drives
      : [];
  }

  const selectedDriveDir = $derived<string | null>(
    presentation.selectedDriveDir,
  );

  const selectedDrive = $derived<DriveView | null>(
    selectedDriveDir === null
      ? null
      : (drives.find((drive) => drive.drive_dir === selectedDriveDir) ?? null),
  );

  // The registry owns the drive's name. Where the registry cannot be
  // read (or the entry was skipped), the path below still identifies
  // the drive; the heading never invents a name.
  const selectedDriveName = $derived(selectedDrive?.name ?? "Drive");

  const selectedAvailability = $derived(
    selectedDriveDir === null
      ? "unknown"
      : presentation.availabilityFor(selectedDriveDir),
  );

  // The owner can answer while Finder still holds the domain disabled.
  // A pending domain is a presentation gate on the human path: the
  // drive is not ready until the operator clicks Enable and the URL
  // materialises. `unknown` is inert and never overrides availability.
  const selectedFinderDomain = $derived(selectedDrive?.finder_domain ?? null);
  const finderPending = $derived(selectedFinderDomain?.state === "pending");
  const finderReadyToPresent = $derived(finderPending && selectedAvailability === "available");

  // The registrar republishes domain state every five seconds. While
  // the selected drive is pending, re-read the lifecycle on the same
  // cadence so clicking Enable in Finder advances the view without
  // a manual refresh. The timer is torn down as soon as the state
  // leaves pending or the selection changes.
  $effect(() => {
    if (!finderPending) return;
    const timer = setInterval(() => void refreshLifecycle(), 5000);
    return () => clearInterval(timer);
  });

  const selectedResult = $derived(
    selectedDriveDir === null
      ? null
      : presentation.lastResultFor(selectedDriveDir),
  );

  const lastError = $derived(
    selectedResult !== null && !selectedResult.ok
      ? describe(selectedResult.error)
      : null,
  );
  const unavailableDetail = $derived(
    selectedResult !== null &&
      !selectedResult.ok &&
      selectedResult.error.kind === "unavailable"
      ? selectedResult.error.detail
      : null,
  );
  const busy = $derived(presentation.pendingRequests > 0);

  /**
   * One owner read against one drive: settle the taxonomy, and
   * mark that drive available only on a fresh terminal answer. A
   * transport throw (the backend itself unreachable) is not an
   * owner answer — it settles the dispatch and surfaces as a
   * notice, never as taxonomy. One drive's outcome never changes
   * another drive's availability.
   */
  async function readOwner<T>(
    driveDir: string,
    run: () => Promise<IpcResult<T>>,
  ): Promise<T | null> {
    presentation.trackRequest();
    try {
      const result = await run();
      presentation.settleRequest(driveDir, result);
      if (!result.ok) return null;
      presentation.markAvailable(driveDir);
      return result.value;
    } catch (error: unknown) {
      presentation.finishRequest();
      presentation.noteTransportFailure(
        error instanceof IpcTransportError
          ? "The shell backend did not answer (transport failure, not an owner answer)."
          : `Unexpected owner-read failure: ${String(error)}`,
      );
      return null;
    }
  }

  async function refreshStatus(driveDir: string): Promise<void> {
    const [observed, live, fresh] = await Promise.all([
      readOwner(driveDir, () => observe(driveDir)),
      readOwner(driveDir, () => liveness(driveDir)),
      readOwner(driveDir, () => freshness(driveDir)),
    ]);
    // A partial status would mix generations: store only the whole
    // terminal answer, keep the stamped one otherwise.
    if (observed !== null && live !== null && fresh !== null) {
      presentation.storeStatus(driveDir, {
        observe: observed,
        liveness: live,
        freshness: fresh,
      });
    }
  }

  async function refreshRoster(driveDir: string): Promise<WireRoster | null> {
    const answer = await readOwner(driveDir, () => roster(driveDir));
    if (answer !== null) {
      presentation.storeRoster(driveDir, answer);
    }
    return answer;
  }

  /** One local query: no taxonomy, no availability derivation — unknown states ride in the payload. */
  async function readLocal<T>(run: () => Promise<T>, store: (value: T) => void): Promise<void> {
    presentation.trackRequest();
    try {
      const value = await run();
      presentation.clearTransportNotice();
      store(value);
    } catch (error: unknown) {
      const detail =
        error instanceof IpcTransportError
          ? "The shell backend did not answer (transport failure, not an owner answer)."
          : `Unexpected local-query failure: ${String(error)}`;
      presentation.noteTransportFailure(detail);
    } finally {
      presentation.finishRequest();
    }
  }

  async function refreshLifecycle(): Promise<void> {
    await readLocal(
      () => listDrives(),
      (value) => presentation.storeLifecycle(value),
    );
    const listed = registryDrives();
    const beforeSelected = presentation.selectedDriveDir;
    const beforeView = presentation.selectedView;
    // First run: nothing selected yet. The sole drive opens
    // directly on Status (as if picked); two or more park on
    // the overview; an empty registry stays driveless. The add
    // page keeps the screen where it owns it — the selection
    // still repairs behind it, but the view never yanks off an
    // in-progress report.
    if (beforeSelected === null) {
      const target = autoOpenTarget(listed, null, beforeView);
      if (target !== null) {
        presentation.selectDrive(target.driveDir);
        if (target.advanceToStatus) {
          presentation.selectView("status");
          void refreshStatus(target.driveDir);
        }
        return;
      }
      if (listed.length > 0 && listed[0] !== undefined) {
        presentation.selectDrive(listed[0].drive_dir);
      }
      if (beforeView !== "provision") {
        presentation.selectView("lifecycle");
      }
      return;
    }
    // The registry is the device's list of drives. Where a readable
    // registry no longer names the selected drive (it was left), the
    // workspace has nothing to show: the remaining sole drive opens
    // directly, otherwise return to the device home. An unreadable
    // registry proves nothing, so the selection stands.
    const registryStatus = presentation.lifecycleSnapshot?.data.status;
    const readable = registryStatus === "ready" || registryStatus === "nofile";
    const inWorkspace =
      presentation.selectedView === "status" ||
      presentation.selectedView === "devices" ||
      presentation.selectedView === "settings";
    if (
      readable &&
      inWorkspace &&
      !listed.some((drive) => drive.drive_dir === presentation.selectedDriveDir)
    ) {
      const sole = soleDriveDir(listed);
      if (sole !== null) {
        presentation.selectDrive(sole);
        presentation.selectView("status");
        void refreshStatus(sole);
      } else {
        presentation.selectView("lifecycle");
      }
      return;
    }
    // Mid-session collapse: parked on the overview while the
    // registry names a single drive — advance to it. Any other
    // screen keeps its place; the header affordance already
    // follows the count without a reload.
    if (presentation.selectedView === "lifecycle") {
      const target = autoOpenTarget(listed, presentation.selectedDriveDir, "lifecycle");
      if (target !== null) {
        presentation.selectDrive(target.driveDir);
        presentation.selectView("status");
        void refreshStatus(target.driveDir);
      }
    }
  }

  async function refreshSettings(driveDir: string): Promise<void> {
    // Both are local observations: the settings bounds from the
    // per-user file, the credential backend from this drive's
    // deployment config through the installed CLI. Neither opens a
    // keystore; a failed credential query is an explicit unknown in
    // its payload, so the shell keeps the operator choice.
    await readLocal(
      async () => ({
        settings: await driveSettings(driveDir),
        credentials: await driveCredentialReference(driveDir),
      }),
      (value) => {
        presentation.storeSettings(driveDir, value.settings);
        presentation.storeCredentialReference(driveDir, value.credentials);
      },
    );
  }

  /**
   * The persisted app-wide diagnostics level, read locally without an
   * owner. Returns the fresh observation, or null when the read failed:
   * the card must not report an applied level from the write answer
   * when the persisted file did not confirm it.
   */
  async function refreshDiagnostics(): Promise<Diagnostics | null> {
    let observed: Diagnostics | null = null;
    await readLocal(
      () => diagnosticsLevel(),
      (value) => {
        observed = value;
        presentation.storeDiagnostics(value);
      },
    );
    return observed;
  }

  /** Read this build's Finder capability from the bundled appex. */
  async function refreshFinderIntegration(): Promise<FinderIntegration | null> {
    let observed: FinderIntegration | null = null;
    await readLocal(
      () => finderIntegration(),
      (value) => {
        observed = value;
        presentation.storeFinderIntegration(value);
      },
    );
    return observed;
  }

  /**
   * Read the latest structured File Provider socket resolution from
   * the extension's allowlisted sink. No owner connection, no drive
   * identity, no opaque log parse; a missing record is `absent`.
   */
  async function refreshSocketResolution(): Promise<SocketResolution | null> {
    let observed: SocketResolution | null = null;
    await readLocal(
      () => diagnosticsSocketResolution(),
      (value) => {
        observed = value;
        presentation.storeSocketResolution(value);
      },
    );
    return observed;
  }

  /**
   * Deliver one app-wide level change to the selected drive's running
   * owner and read it back there. The result is returned to the card,
   * which re-reads the persisted file before showing a change. A
   * transport throw is reported here and rethrown for the card's
   * inline detail; it is never an applied level.
   */
  async function runDiagnosticsSet(
    level: WireDiagnosticLevel,
  ): Promise<IpcResult<WireDiagnosticLevel>> {
    if (selectedDriveDir === null) {
      return { ok: false, error: { kind: "unavailable", detail: "Select a drive first." } };
    }
    presentation.trackRequest();
    try {
      const result = await diagnosticsSet(selectedDriveDir, level);
      presentation.clearTransportNotice();
      return result;
    } catch (error: unknown) {
      presentation.noteTransportFailure(
        error instanceof IpcTransportError
          ? "The shell backend did not answer (transport failure, not an owner answer)."
          : `Unexpected diagnostics failure: ${String(error)}`,
      );
      throw error;
    } finally {
      presentation.finishRequest();
    }
  }

  /**
   * Explicitly collect a temporary local bundle. A backend transport
   * failure is a local failure state, never an owner answer and never
   * a partial bundle. No upload path exists on this route.
   */
  async function runDiagnosticsExport(): Promise<DiagnosticsExport> {
    presentation.trackRequest();
    try {
      const result = await diagnosticsExport();
      presentation.clearTransportNotice();
      return result;
    } catch (error: unknown) {
      const reason =
        error instanceof Error ? error.message : `Unexpected export failure: ${String(error)}`;
      presentation.noteTransportFailure(reason);
      return { state: "failed", reason };
    } finally {
      presentation.finishRequest();
    }
  }

  /**
   * One lifecycle operation through the CLI adapter: infallible
   * like the other local queries — the report carries the outcome
   * plus the post-run observation, and a transport throw (the
   * backend itself unreachable) surfaces as a notice, never as an
   * outcome. The registry re-read follows every operation.
   *
   * Where `notice` names the operation (e.g. "Removal"), the
   * terminal verdict also lands in the notification center and as
   * a toast — the inline card stays the record, the center carries
   * the verdict. Reads and session/service operations pass no
   * notice and stay inline-only.
   */
  async function runProvision(
    call: () => Promise<ProvisionReport>,
    notice?: { title: string; driveDir: string; view: NotificationView },
  ): Promise<ProvisionReport> {
    presentation.trackRequest();
    try {
      const report = await call();
      presentation.clearTransportNotice();
      if (notice !== undefined) announceProvision(report, notice);
      return report;
    } catch (error: unknown) {
      const detail =
        error instanceof IpcTransportError
          ? "The shell backend did not answer (transport failure, not an owner answer)."
          : `Unexpected provisioning failure: ${String(error)}`;
      presentation.noteTransportFailure(detail);
      throw new Error(detail);
    } finally {
      presentation.finishRequest();
    }
  }

  /**
   * Announce one terminal verdict: a center entry with the full
   * verbatim report text (exit line, registry line, membership
   * line) plus a toast with the truncated display text. The title
   * names the operation the caller labels; nothing here is
   * invented — title aside, every string below already renders
   * inline.
   */
  function announceProvision(
    report: ProvisionReport,
    notice: { title: string; driveDir: string; view: NotificationView },
  ): void {
    const { toast: channel, title, detail, shortDetail, ok } = provisionNotice(report, notice.title);
    const full = `${detail}\n${observedRegistrySummary(report)}\n${membershipSummary(report)}`;
    notifications.notify({
      kind: ok ? "result-ok" : "result-failed",
      title,
      detail: full,
      driveDir: notice.driveDir,
      view: notice.view,
    });
    toast[channel](title, { description: shortDetail });
  }

  /**
   * One Devices-tab lifecycle operation: run the constrained CLI
   * adapter, announce the terminal verdict to the notification
   * center, then re-read the roster so the table follows the
   * operation. Observed state decides the display; the report's
   * outcome never does.
   */
  async function runDeviceProvision(
    driveDir: string,
    title: string,
    call: () => Promise<ProvisionReport>,
  ): Promise<ProvisionReport | null> {
    const report = await runProvision(call, { title, driveDir, view: "devices" });
    await refreshRoster(driveDir);
    return report;
  }

  /**
   * One ledger write through the owner: record or dismiss, then
   * re-read the roster so the "Invited" chip follows. Terminal
   * owner answers settle the taxonomy like any other owner read;
   * a transport throw surfaces as a notice and rethrows for the
   * row's inline detail.
   */
  async function runRecordInvitation(
    driveDir: string,
    device: string,
    outPath: string,
    label: string | null,
  ): Promise<IpcResult<RecordedInvitation>> {
    presentation.trackRequest();
    try {
      const result = await recordInvitation(driveDir, device, outPath, label);
      presentation.settleRequest(driveDir, result);
      if (!result.ok) return result;
      presentation.markAvailable(driveDir);
      await refreshRoster(driveDir);
      return result;
    } catch (error: unknown) {
      presentation.finishRequest();
      presentation.noteTransportFailure(
        error instanceof IpcTransportError
          ? "The shell backend did not answer (transport failure, not an owner answer)."
          : `Unexpected roster failure: ${String(error)}`,
      );
      throw error;
    }
  }

  async function runDismissInvitation(
    driveDir: string,
    device: string,
  ): Promise<IpcResult<boolean>> {
    presentation.trackRequest();
    try {
      const result = await dismissInvitation(driveDir, device);
      presentation.settleRequest(driveDir, result);
      if (!result.ok) return result;
      presentation.markAvailable(driveDir);
      await refreshRoster(driveDir);
      return result;
    } catch (error: unknown) {
      presentation.finishRequest();
      presentation.noteTransportFailure(
        error instanceof IpcTransportError
          ? "The shell backend did not answer (transport failure, not an owner answer)."
          : `Unexpected roster failure: ${String(error)}`,
      );
      throw error;
    }
  }

  /**
   * One settings edit through the CLI adapter: infallible like
   * provisioning — the report carries the outcome plus the
   * post-run observation, and the settings re-read follows every
   * operation so the display always shows observed state.
   */
  async function runSettingsWrite(
    driveDir: string,
    update: SparseUpdateArgs,
  ): Promise<SettingsWriteReport> {
    presentation.trackRequest();
    try {
      const report = await applySettings(driveDir, update);
      presentation.clearTransportNotice();
      await refreshSettings(driveDir);
      return report;
    } catch (error: unknown) {
      const detail =
        error instanceof IpcTransportError
          ? "The shell backend did not answer (transport failure, not an owner answer)."
          : `Unexpected settings failure: ${String(error)}`;
      presentation.noteTransportFailure(detail);
      throw new Error(detail);
    } finally {
      presentation.finishRequest();
    }
  }

  /**
   * One onboarding operation through the CLI adapter: infallible
   * like provisioning — the report carries the outcome plus fresh
   * existence, and a transport throw surfaces as a notice, never as
   * an outcome.
   */
  async function runOnboarding(call: () => Promise<OnboardingReport>): Promise<OnboardingReport> {
    presentation.trackRequest();
    try {
      const report = await call();
      presentation.clearTransportNotice();
      return report;
    } catch (error: unknown) {
      const detail =
        error instanceof IpcTransportError
          ? "The shell backend did not answer (transport failure, not an owner answer)."
          : `Unexpected onboarding failure: ${String(error)}`;
      presentation.noteTransportFailure(detail);
      throw new Error(detail);
    } finally {
      presentation.finishRequest();
    }
  }

  // First-run identity gate: credential paths plus discovered drive
  // presence. No credentials and no drive -> welcome; a drive found
  // outside this shell -> adoption; one credential missing -> repair.
  // Never a silent invitation to generate a second identity, and
  // never past the gate on an unverified state. A verified state
  // auto-unlocks: the remembered passphrase means no typing. An
  // unreadable gate (transport failure, unusable paths, unreadable
  // discovery) is its own state with a retry — it never opens as done.
  type OnboardingGate = "loading" | "welcome" | "adopt" | "repair" | "unknown" | "done";
  let gate = $state<OnboardingGate>("loading");
  let keyDefaults = $state<KeyDefaults | null>(null);
  // A drive found outside this shell: the gate offers adoption, never
  // a fresh-identity invitation. Set only by a successful discovery.
  let externalDrive = $state<ExternalDriveView | null>(null);
  let repairDetail = $state("");
  // Repair has two causes with different fixes: unreadable
  // credentials (the identity-file repair states) versus a broken
  // app pairing (the desktop could not run its `wyrd` helper — never
  // evidence about the credential files). The kind selects the
  // headline; the pairing path renders before any credential state.
  let repairKind = $state<"credentials" | "versionmismatch">("credentials");
  let gateDetail = $state("");
  let onboardedIdentityFile = $state<string | null>(null);
  let onboardedPassphraseFile = $state<string | null>(null);
  let pendingProvisionMode = $state<DrivePath>("create");
  // Fresh keys for the onboarding component (discard resets it).
  let onboardingEpoch = $state(0);
  // The last recovery attempt's refused outcome, keyed by drive so
  // a refusal on one drive never renders on another's screen. Shown
  // on the unavailable screen so a refused Start/Reinstall is never
  // silent. Cleared on every new attempt; a completed report clears
  // it through `refusedDetail` returning null.
  let recovery: { driveDir: string; detail: string } | null = $state(null);
  // The last unlock attempt's refused outcome, keyed by drive like
  // `recovery` so a refusal on one drive never renders on another's
  // screen. Shown on the unlock card; the passphrase that produced
  // it is already cleared by the unlock view.
  let unlockRefused: { driveDir: string; detail: string } | null = $state(null);
  // A confirmed removal navigates back to the overview, but its report
  // still travels there: a leave that authored nothing also exits 0,
  // so the observed outcome stays visible instead of being discarded
  // with the settings view. Cleared at the start of each removal and
  // dismissible on the overview.
  let removalNotice = $state<ProvisionReport | null>(null);

  // Notification center state: the sheet opens from the header
  // bell; entries live in the notifications store for this
  // session. Closing the sheet by navigation skips the
  // focus-back-to-bell (the new view owns focus instead).
  let notificationsOpen = $state(false);
  let bellButton: HTMLElement | null = $state(null);
  let navigatingFromSheet = false;

  /** Live attention states from the selected drive's last status answer. */
  const standing = $derived.by(() => {
    if (selectedDriveDir === null) return [];
    const snapshot = presentation.statusSnapshotFor(selectedDriveDir);
    if (snapshot === null) return [];
    const observe = snapshot.data.observe;
    return standingNotices({
      eligible: observe.head_classes.eligible,
      liveHeads: observe.live_heads,
      pendingHeads: observe.convergence.pending_heads,
      unfetchableHeads: observe.convergence.unfetchable_heads,
    });
  });

  function navigateNotification(view: NotificationView, driveDir: string | null): void {
    navigatingFromSheet = true;
    notificationsOpen = false;
    if (driveDir !== null) presentation.selectDrive(driveDir);
    if (view === "drives") {
      allDrives();
    } else {
      presentation.selectView(view);
    }
  }

  function sheetOpenChange(next: boolean): void {
    notificationsOpen = next;
    // Escape and the close control return focus to the bell, per
    // the slide-in pattern; navigation owns its own focus.
    if (!next && !navigatingFromSheet) bellButton?.focus();
    if (next) navigatingFromSheet = false;
  }

  const selectedServiceState = $derived(selectedDrive?.service_state ?? null);
  const selectedEnablement = $derived(selectedDrive?.enablement ?? null);
  const selectedSession = $derived(selectedDrive?.session ?? null);
  const selectedSessionDetail = $derived(
    selectedSession !== null && selectedSession.state === "locked"
      ? selectedSession.detail
      : null,
  );
  const canUnlock = $derived(onboardedIdentityFile !== null);
  const canReinstall = $derived(
    onboardedIdentityFile !== null && onboardedPassphraseFile !== null,
  );

  /**
   * The refused half of a lifecycle report as display text, or null
   * where the operation completed (observed state decides the
   * display; a completed report carries no verdict of its own).
   */
  function refusedDetail(report: ProvisionReport): string | null {
    switch (report.result.result) {
      case "completed":
        return null;
      case "expectedfailure":
      case "helddrive":
      case "permissionpending":
      case "unknown":
        return report.result.detail;
      case "restartfailed":
        return `The operation ${report.result.operation}, but the owner could not be restarted: ${report.result.detail}`;
      case "versionmismatch":
        return report.result.reason;
      case "busy":
        return "Another operation is already running on this drive. Wait for it to finish and try again.";
    }
  }

  async function checkIdentityGate(): Promise<void> {
    gate = "loading";
    try {
      const defaults = await onboardingDefaults();
      keyDefaults = defaults;
      // Discovery is the second gate input: a drive set up with
      // explicit credential files is still a drive on this device.
      // Both queries are local and infallible; a transport throw is
      // caught below and stays `unknown`.
      const discovery = await externalDrives();
      const classified = classifyFirstRun(defaults, discovery);
      switch (classified.state) {
        case "unknown":
          gateDetail = classified.detail;
          gate = "unknown";
          return;
        case "welcome":
          externalDrive = null;
          gate = "welcome";
          return;
        case "adopt":
          externalDrive = classified.drive;
          gate = "adopt";
          return;
        case "repair":
          externalDrive = null;
          repairDetail =
            "Missing credentials: one of the two files is missing — expected both the identity file and the passphrase file.";
          repairKind = "credentials";
          gate = "repair";
          return;
        case "verify":
          externalDrive = null;
          break;
      }
      const report = await runOnboarding(() =>
        onboardingVerify({ identityFile: defaults.identity_file, passphraseFile: defaults.passphrase_file }),
      );
      if (report.result.result === "completed") {
        onboardedIdentityFile = defaults.identity_file;
        onboardedPassphraseFile = defaults.passphrase_file;
        gate = "done";
      } else {
        if (report.result.result === "versionmismatch") {
          // A broken pairing is never a credential verdict: the
          // version gate names the pair, so the repair screen must
          // not present the identity-file states.
          repairDetail = `Version mismatch (reinstall the matched pair): ${withDevCliHint(report.result.reason)}`;
          repairKind = "versionmismatch";
        } else {
          repairDetail = report.result.detail;
          repairKind = "credentials";
        }
        gate = "repair";
      }
    } catch (error: unknown) {
      // Transport failure: the backend did not answer, so nothing is
      // verified. Stay explicit — retry, never open as done.
      gateDetail = error instanceof Error ? error.message : String(error);
      gate = "unknown";
    }
  }

  function identityReady(identityFile: string, passphraseFile: string): void {
    // The pair is adopted (the commit and restore paths record it
    // before reporting success); the gate resolves it on the next
    // check. This only carries the session forward into the drive
    // form's seeds — no navigation, the drive form stays mounted.
    onboardedIdentityFile = identityFile;
    onboardedPassphraseFile = passphraseFile;
  }

  /**
   * Adoption lands on the drive list, never on the add page: the
   * drive already exists and the credential pair is now remembered
   * through the existing adopt command. No identity is generated and
   * the registry is not rewritten.
   */
  function adoptionDone(identityFile: string, passphraseFile: string): void {
    onboardedIdentityFile = identityFile;
    onboardedPassphraseFile = passphraseFile;
    gate = "done";
    void refreshLifecycle().then(() => {
      allDrives();
    });
  }

  function repairCreateNew(): void {
    // Old files stay where they are (never overwritten, never
    // deleted): the fresh identity commits to `-new` siblings, shown
    // as the intended locations until the identity step commits and
    // adopts them.
    if (keyDefaults !== null) {
      keyDefaults = {
        identity_file: `${keyDefaults.identity_file}-new`,
        passphrase_file: `${keyDefaults.passphrase_file}-new`,
        identity_exists: false,
        passphrase_exists: false,
        usable: keyDefaults.usable,
      };
    }
    onboardingEpoch += 1;
    externalDrive = null;
    gate = "welcome";
  }

  async function reveal(path: string): Promise<boolean> {
    try {
      return await revealInFolder(path);
    } catch {
      return false;
    }
  }

  function refreshCurrent(): Promise<void> {
    switch (presentation.selectedView) {
      case "status":
        return selectedDriveDir === null
          ? Promise.resolve()
          : refreshStatus(selectedDriveDir);
      case "devices":
        return selectedDriveDir === null
          ? Promise.resolve()
          : refreshRoster(selectedDriveDir).then(() => undefined);
      case "provision":
        // The add page owns its own form and re-reads the registry
        // after each operation; selecting it fetches nothing.
        return Promise.resolve();
      case "lifecycle":
        return refreshLifecycle();
      case "settings":
        // The diagnostics level is app-wide: read it alongside the
        // drive's bounds, independent of any owner connection.
        return Promise.all([
          selectedDriveDir === null ? Promise.resolve() : refreshSettings(selectedDriveDir),
          refreshDiagnostics(),
          refreshFinderIntegration(),
          refreshSocketResolution(),
        ]).then(() => undefined);
    }
  }

  function selectView(view: ShellView): void {
    presentation.selectView(view);
    void refreshCurrent();
  }

  /**
   * Open one drive's workspace: select it and land on Status. The
   * selection is presentation state only — every drive-scoped
   * command still carries the directory explicitly.
   */
  function openDrive(driveDir: string): void {
    presentation.selectDrive(driveDir);
    presentation.selectView("status");
    void refreshStatus(driveDir);
  }

  /** Back to the device-level home: the registry of drives —
   * or the sole drive's workspace directly where only one drive
   * is configured (the overview earns no keep without a choice).
   */
  function allDrives(): void {
    const sole = soleDriveDir(registryDrives());
    if (sole !== null) {
      openDrive(sole);
      return;
    }
    selectView("lifecycle");
  }

  /**
   * Open the dedicated add page. The mode only seeds the tab; the
   * page still runs through the constrained CLI adapter.
   */
  function openProvisioning(mode: DrivePath): void {
    pendingProvisionMode = mode;
    presentation.selectView("provision");
  }

  /**
   * Run one add-drive provision, then leave the form where the run
   * both reported no error and the post-run observation proves the
   * drive registered: re-read the registry first so the landing
   * view is current, then follow the existing all-drives routing
   * (list, or the sole workspace). Resolves null where navigation
   * took over — the form unmounts, so no report renders and its
   * `onDone` stays silent. Resolves the report otherwise, so the
   * form keeps its values and shows why — the form's own `onDone`
   * re-reads there, keeping one registry read per submission on
   * each path. A transport or unexpected throw propagates to the
   * caller, which reports it in its own surface.
   */
  async function provisionAndAdvance(
    driveDir: string,
    path: DrivePath,
    call: () => Promise<ProvisionReport>,
  ): Promise<ProvisionReport | null> {
    const notice = {
      title: path === "join" ? "Join drive" : "Create drive",
      driveDir,
      view: "drives" as const,
    };
    const report = await observeAfterCreate(await runProvision(call, notice), driveDir);
    if (!driveAdvanceVerified(path, report, driveDir)) return report;
    await refreshLifecycle();
    if (gate === "welcome" || gate === "repair") gate = "done";
    allDrives();
    return null;
  }

  /**
   * One removal — leave (keep local data) or delete (take it too) —
   * through the same advance path as create/join. The inverse rule
   * decides: a confirmed removal leaves the settings view, refreshes
   * the registry so the drive is gone from the list, and carries its
   * report to a banner on the overview so a no-op leave is never
   * silently presented as complete. A refused or uncertain outcome
   * returns the report for the card to keep inline, with a Back to
   * drives action beside it. A transport throw propagates to the
   * caller as before.
   */
  async function removalAndAdvance(
    driveDir: string,
    keepLocalData: boolean,
    call: () => Promise<ProvisionReport>,
  ): Promise<ProvisionReport | null> {
    removalNotice = null;
    const report = await runProvision(call, {
      title: keepLocalData ? "Leave drive" : "Delete drive",
      driveDir,
      view: "drives",
    });
    if (!shouldAdvanceAfterRemoval(report, driveDir, keepLocalData)) return report;
    removalNotice = report;
    await refreshLifecycle();
    allDrives();
    return null;
  }

  /** Explicit retry for one drive: reconnect, then re-read. Recovery proves nothing by itself. */
  async function retryConnection(driveDir: string): Promise<void> {
    recovery = null;
    unlockRefused = null;
    presentation.trackRequest();
    try {
      const result = await reconnect(driveDir);
      presentation.settleRequest(driveDir, result);
      if (!result.ok) return;
    } catch (error: unknown) {
      presentation.finishRequest();
      presentation.noteTransportFailure(
        error instanceof IpcTransportError
          ? "The shell backend did not answer (transport failure, not an owner answer)."
          : `Unexpected reconnect failure: ${String(error)}`,
      );
      return;
    }
    // Re-derive availability from a live outcome regardless of the
    // selected view: a settings-only re-read never touches the
    // taxonomy, so without this probe the overlay would persist
    // after a successful reconnect on the Settings view. The probe
    // marks available on a terminal answer and unavailable where no
    // transport answers — it proves nothing about prior work.
    await readOwner(driveDir, () => liveness(driveDir));
    await refreshCurrent();
  }

  /**
   * Start one drive's installed service (the "installed but
   * stopped" / "wedged" recovery): start the existing definition
   * now without touching its login-start preference, through the
   * the registry and re-derive availability like `retryConnection`
   * does — a settings-scoped re-read never touches the taxonomy,
   * so without the explicit probe the overlay would persist after
   * a successful start on the Settings tab. Explicit, never
   * automatic — a stopped drive stays stopped until this runs. A
   * refused outcome surfaces on the screen; a transport throw
   * surfaces as the recovery detail instead of an unhandled
   * rejection. Observed state decides the display; the report's
   * outcome never does.
   */
  async function startService(driveDir: string): Promise<void> {
    recovery = null;
    unlockRefused = null;
    const args: ProvisionServiceStartArgs = { driveDir };
    try {
      const report = await runProvision(() => provisionServiceStart(args));
      const detail = refusedDetail(report);
      recovery = detail === null ? null : { driveDir, detail };
    } catch (error: unknown) {
      recovery = {
        driveDir,
        detail:
          error instanceof Error ? error.message : `Unexpected start failure: ${String(error)}`,
      };
      return;
    }
    await refreshLifecycle();
    await readOwner(driveDir, () => liveness(driveDir));
    await refreshCurrent();
  }

  /**
   * Flip one drive's login-start preference and report the
   * refusal detail, or null where the toggle completed and the
   * post-toggle probe answered — the verdict consults the
   * observation, never toggle acceptance alone. Shared by the
   * unavailable-overlay toggle (which surfaces the detail as
   * recovery) and the settings toggle (which renders it beside
   * the switch).
   */
  async function toggleEnablementReport(driveDir: string, enable: boolean): Promise<string | null> {
    const args = { driveDir };
    try {
      const report = await runProvision(() =>
        enable ? provisionServiceEnable(args) : provisionServiceDisable(args),
      );
      return refusedDetail(report);
    } catch (error: unknown) {
      return error instanceof Error ? error.message : `Unexpected toggle failure: ${String(error)}`;
    }
  }

  /**
   * Flip one drive's login-start preference from Settings: record
   * through the adapter, then re-read the registry, the drive
   * settings, and availability — the fresh enablement probe
   * updates the card, and the detail (if any) renders beside the
   * switch.
   */
  async function toggleEnablementFromSettings(
    driveDir: string,
    enable: boolean,
  ): Promise<string | null> {
    const detail = await toggleEnablementReport(driveDir, enable);
    await refreshLifecycle();
    await refreshSettings(driveDir);
    await refreshCurrent();
    return detail;
  }

  /**
   * One in-place reconfigure with unchanged supervision: empty
   * relays keep the registered set, mode and mountpoint ride from
   * the registry observation, and the service is reinstalled —
   * which restarts the owner where one is managed. Shared by the
   * unavailable-overlay reinstall and the settings restart-to-apply
   * so the two can never drift into different argv. The store
   * reference derives from the registry entry name (one item per
   * drive); the file branch reads the gate-verified pair for
   * operator deployments, refusing before any spawn where it is
   * absent. Null where the registry no longer names the drive;
   * transport and unexpected throws propagate to the caller, which
   * reports them in its own surface.
   */
  async function reconfigureSame(driveDir: string, useStore: boolean): Promise<ProvisionReport | null> {
    const target = registryDrives().find((drive) => drive.drive_dir === driveDir) ?? null;
    if (target === null) return null;
    const args = buildReconfigureArgs({
      driveDir,
      relays: [],
      credentialMode: useStore ? "store" : "file",
      storeAccount: storeAccountFor(target.name),
      identityFile: onboardedIdentityFile,
      passphraseFile: onboardedPassphraseFile,
      mode: selectedDrive?.mode ?? "vault",
      mountpoint: selectedDrive?.mountpoint ?? undefined,
      noService: false,
    });
    if (args === null) return null;
    return await runProvision(() => provisionReconfigure(args));
  }

  /**
   * Reinstall one drive's service definition (the "no definition
   * installed" recovery): stop and clear, rewrite the entry, and
   * reinstall/restart through the constrained CLI adapter with the
   * backend the overlay toggle names (store reference derived from
   * the registry name, or the verified pair for operator file-backed
   * drives), keeping the registered relays and mode. Then re-read
   * the registry and re-derive availability like `retryConnection`
   * does. The same no-silent-refusal rule as `startService`
   * applies. The gate below keeps the recovery honest where no
   * verified identity exists at all: the file branch reads the
   * pair, and the button is already gated by the same condition
   * (`canReinstall`).
   */
  async function reinstallService(driveDir: string, useStore: boolean): Promise<void> {
    if (onboardedIdentityFile === null || onboardedPassphraseFile === null) return;
    recovery = null;
    unlockRefused = null;
    try {
      const report = await reconfigureSame(driveDir, useStore);
      if (report === null) return;
      const detail = refusedDetail(report);
      recovery = detail === null ? null : { driveDir, detail };
    } catch (error: unknown) {
      recovery = {
        driveDir,
        detail:
          error instanceof Error
            ? error.message
            : `Unexpected reinstall failure: ${String(error)}`,
      };
      return;
    }
    await refreshLifecycle();
    await readOwner(driveDir, () => liveness(driveDir));
    await refreshCurrent();
  }

  /**
   * Restart one managed drive's service so saved bounds apply: the
   * same stop-and-reinstall reconfigure the recovery path uses,
   * with unchanged supervision (relays kept, mode and mountpoint
   * as registered). Returns the refusal detail, or null where the
   * restart completed *and* the post-restart liveness probe
   * answered — the verdict consults the observation, never restart
   * acceptance alone. A refused reconfigure, a silent owner after a
   * clean restart, and a backend transport throw all return as
   * details; the caller renders saved-but-restart-failed itself.
   */
  async function restartServiceForApply(driveDir: string, useStore: boolean): Promise<string | null> {
    if (
      !useStore &&
      (onboardedIdentityFile === null || onboardedPassphraseFile === null)
    ) {
      return "This device's identity is not verified yet — finish the identity check first.";
    }
    try {
      const report = await reconfigureSame(driveDir, useStore);
      if (report === null) {
        return "This drive is no longer registered — refresh the drive list.";
      }
      const refused = refusedDetail(report);
      if (refused !== null) return refused;
    } catch (error: unknown) {
      return error instanceof Error ? error.message : `Unexpected restart failure: ${String(error)}`;
    }
    await refreshLifecycle();
    await readOwner(driveDir, () => liveness(driveDir));
    await refreshCurrent();
    return presentation.availabilityFor(driveDir) === "available"
      ? null
      : "The drive is not answering after the restart — the saved values wait for it to come back.";
  }

  /**
   * Lock one drive for the session and land on Status, where unlock
   * lives: the first half of a settings restart, and the header
   * Lock button. A session unlock needs the passphrase typed, so
   * locking never restarts anything by itself. Refusals surface on
   * the unlock card there, like every other lock.
   */
  async function lockAndShowStatus(driveDir: string): Promise<void> {
    await lockDrive(driveDir);
    selectView("status");
  }

  /**
   * Unlock one drive for the session: spawn the persistent owner
   * through the version-matched CLI with the passphrase on the
   * stdin pipe, verify the socket answers, then re-read the
   * registry and re-derive availability like `startService` does.
   * Explicit, never automatic — a locked drive stays locked until
   * this runs. Store-backed drives load their identity from the
   * drive's store item (one label per drive, never a secret);
   * operator file-backed drives load it from the verified identity
   * file. A refused outcome surfaces on the unlock card;
   * the passphrase that produced it is already cleared by the
   * unlock view and never re-renders.
   */
  async function unlockDrive(driveDir: string, passphrase: string, useStore: boolean): Promise<void> {
    if (useStore) {
      const target = registryDrives().find((drive) => drive.drive_dir === driveDir) ?? null;
      if (target === null) {
        unlockRefused = {
          driveDir,
          detail: "This drive is no longer registered — refresh the drive list.",
        };
        return;
      }
      unlockRefused = null;
      try {
        const report = await runProvision(() =>
          driveUnlock({
            driveDir,
            credentialBackend: "os-store",
            credentialAccount: storeAccountFor(target.name),
            passphrase,
          }),
        );
        const detail = refusedDetail(report);
        unlockRefused = detail === null ? null : { driveDir, detail };
      } catch (error: unknown) {
        unlockRefused = {
          driveDir,
          detail:
            error instanceof Error ? error.message : `Unexpected unlock failure: ${String(error)}`,
        };
        return;
      }
      await refreshLifecycle();
      await readOwner(driveDir, () => liveness(driveDir));
      await refreshCurrent();
      return;
    }
    const identityFile = onboardedIdentityFile;
    if (identityFile === null) {
      unlockRefused = {
        driveDir,
        detail: "This device's identity is not verified yet — finish the identity check first.",
      };
      return;
    }
    unlockRefused = null;
    try {
      const report = await runProvision(() =>
        driveUnlock({ driveDir, identityFile, passphrase }),
      );
      const detail = refusedDetail(report);
      unlockRefused = detail === null ? null : { driveDir, detail };
    } catch (error: unknown) {
      unlockRefused = {
        driveDir,
        detail:
          error instanceof Error ? error.message : `Unexpected unlock failure: ${String(error)}`,
      };
      return;
    }
    await refreshLifecycle();
    await readOwner(driveDir, () => liveness(driveDir));
    await refreshCurrent();
  }

  /**
   * Lock one drive for the session: kill the app-held unlock child
   * and scrub the session secret, then re-read and re-derive
   * availability. Refuses where this app holds no unlock session —
   * a reattached owner the app did not start is never killed.
   */
  async function lockDrive(driveDir: string): Promise<void> {
    unlockRefused = null;
    try {
      const report = await runProvision(() => driveLock({ driveDir }));
      const detail = refusedDetail(report);
      unlockRefused = detail === null ? null : { driveDir, detail };
    } catch (error: unknown) {
      unlockRefused = {
        driveDir,
        detail:
          error instanceof Error ? error.message : `Unexpected lock failure: ${String(error)}`,
      };
      return;
    }
    await refreshLifecycle();
    await readOwner(driveDir, () => liveness(driveDir));
    await refreshCurrent();
  }

  // The header affordance off the overview follows the drive
  // count: the way back earns its keep at two or more drives,
  // while at or below one drive it becomes the Add drive route.
  // The add page always keeps its way back.
  const headerAction = $derived<HeaderAffordance>(
    gate === "done" ? headerAffordance(presentation.selectedView, drives.length) : "none",
  );

  onMount(() => {
    // Startup lands through the registry read — the sole drive
    // opens directly on Status, otherwise the drive list — never
    // an implied active drive past that. The in-window Add button
    // reaches the provision view through `openProvisioning` below;
    // no backend route exists (the tray's select-provision event is
    // gone with the tray).
    void refreshLifecycle().then(() => {
      void checkIdentityGate();
    });
  });
</script>

{#snippet unavailableOverlay(driveDir: string)}
  <UnavailableView
    driveLabel={driveDir}
    detail={unavailableDetail}
    pending={busy}
    onRetry={() => void retryConnection(driveDir)}
    serviceState={selectedServiceState}
    canReinstall={canReinstall}
    recoveryDetail={recovery !== null && recovery.driveDir === driveDir ? recovery.detail : null}
    onStart={() => void startService(driveDir)}
    onReinstall={(useStore) => void reinstallService(driveDir, useStore)}
    onUnlock={() => presentation.selectView("status")}
    diagnosticsSnapshot={presentation.diagnosticsSnapshot}
    finderIntegration={presentation.finderIntegration}
    socketResolution={presentation.socketResolution}
    onRefreshDiagnostics={() => refreshDiagnostics()}
    onDiagnosticsSet={(level: WireDiagnosticLevel) => runDiagnosticsSet(level)}
    onExport={() => runDiagnosticsExport()}
  />
{/snippet}

<div class="flex min-h-screen flex-col bg-background font-sans text-foreground">
  <header
    data-tauri-drag-region="deep"
    class="sticky top-0 z-40 flex h-12 shrink-0 items-center gap-3 border-b border-bone/10 bg-ink px-4 text-bone {trafficLightInset
      ? 'pl-20'
      : ''}"
  >
    <Brand
      onHome={headerAction === "back" ? allDrives : undefined}
    />
    <div class="ml-auto flex items-center gap-2">
      {#if busy}
        <span class="hidden items-center gap-1.5 text-xs text-bone/60 sm:flex">
          <Spinner class="size-3" />
          {presentation.pendingRequests} in flight
        </span>
      {/if}
      {#if gate === "done"}
        <Button
          variant="ghost"
          size="icon-sm"
          class="relative text-bone hover:bg-bone/10 hover:text-bone"
          aria-label={notifications.unreadCount > 0
            ? `Notifications, ${notifications.unreadCount} unread`
            : "Notifications"}
          aria-expanded={notificationsOpen}
          aria-controls="notification-center"
          onclick={() => (notificationsOpen = true)}
          bind:ref={bellButton}
        >
          <BellIcon data-icon="inline-start" />
          {#if notifications.unreadCount > 0}
            <Badge variant="secondary" class="absolute -top-1 -right-1">
              {notifications.unreadCount}
            </Badge>
          {/if}
        </Button>
      {/if}
      {#if headerAction === "back"}
        <Button
          variant="ghost"
          size="sm"
          class="text-bone hover:bg-bone/10 hover:text-bone"
          onclick={allDrives}
        >
          <LayoutGridIcon data-icon="inline-start" />
          Back to drives
        </Button>
      {:else if headerAction === "add"}
        <Button
          variant="ghost"
          size="sm"
          class="text-bone hover:bg-bone/10 hover:text-bone"
          onclick={() => openProvisioning("create")}
        >
          <PlusIcon data-icon="inline-start" />
          Add drive
        </Button>
      {/if}
    </div>
  </header>

  <main class="mx-auto w-full max-w-5xl flex-1 px-6 pt-8 pb-16" aria-live="polite">
    {#if gate === "done" && removalNotice !== null}
      <Alert.Root class="mb-6">
        <Alert.Title>Removal result</Alert.Title>
        <Alert.Description class="flex flex-col gap-1 text-foreground/80">
          <p>{describeProvisionResult(removalNotice)}</p>
          <p>{observedRegistrySummary(removalNotice)}</p>
          <p>{membershipSummary(removalNotice)}</p>
        </Alert.Description>
        <div class="mt-3">
          <Button variant="outline" size="sm" onclick={() => (removalNotice = null)}>
            Dismiss
          </Button>
        </div>
      </Alert.Root>
    {/if}
    {#if gate === "loading"}
      <div class="flex min-h-[45vh] flex-col items-center justify-center gap-3 text-center">
        <Spinner class="size-5 text-muted-foreground" />
        <p class="text-sm text-muted-foreground">Checking this device's identity…</p>
      </div>
    {:else if gate === "welcome" && keyDefaults !== null}
      {#key onboardingEpoch}
      <ProvisioningView
        pending={busy}
        initialIdentityFile={onboardedIdentityFile}
        initialPassphraseFile={onboardedPassphraseFile}
        initialMode="create"
        identityStep={{
          defaults: keyDefaults,
          verified:
            onboardedIdentityFile !== null && onboardedPassphraseFile !== null
              ? { identityFile: onboardedIdentityFile, passphraseFile: onboardedPassphraseFile }
              : null,
          fixMode: false,
          onNewPassphrase: () => runOnboarding(() => onboardingNewPassphrase()),
          onCommit: (args: OnboardingCommitArgs) => runOnboarding(() => onboardingCommit(args)),
          onVerify: (args: OnboardingVerifyArgs) => runOnboarding(() => onboardingVerify(args)),
          onAdopt: (args: OnboardingAdoptArgs) => runOnboarding(() => onboardingAdopt(args)),
          onReveal: reveal,
          onIdentityReady: (identityFile, passphraseFile) => identityReady(identityFile, passphraseFile),
          onCreateNew: repairCreateNew,
        }}
        onCreate={(args: ProvisionCreateArgs) => provisionAndAdvance(args.driveDir, "create", () => provisionCreate(args))}
        onJoin={(args: ProvisionJoinArgs) => provisionAndAdvance(args.driveDir, "join", () => provisionJoin(args))}
        onDone={() => void refreshLifecycle()}
        onBack={null}
      />
      {/key}
    {:else if gate === "adopt" && keyDefaults !== null && externalDrive !== null}
      {#key onboardingEpoch}
        <AdoptDriveView
          defaults={keyDefaults}
          externalDrive={externalDrive}
          pending={busy}
          onVerify={(args: OnboardingVerifyArgs) => runOnboarding(() => onboardingVerify(args))}
          onAdopt={(args: OnboardingAdoptArgs) => runOnboarding(() => onboardingAdopt(args))}
          onDone={(identityFile, passphraseFile) => adoptionDone(identityFile, passphraseFile)}
        />
      {/key}
    {:else if gate === "repair" && keyDefaults !== null}
      {#if repairKind === "versionmismatch"}
        <RepairView
          defaults={keyDefaults}
          kind={repairKind}
          detail={repairDetail}
          pending={busy}
          onVerify={(args: OnboardingVerifyArgs) => runOnboarding(() => onboardingVerify(args))}
          onAdopt={(args: OnboardingAdoptArgs) => runOnboarding(() => onboardingAdopt(args))}
          onAdopted={(identityFile, passphraseFile) => identityReady(identityFile, passphraseFile)}
          onCreateNew={repairCreateNew}
        />
      {:else}
        <!-- Half-present or unreadable pair at first run: the
          identity step handles it inline (adopt-a-pair or
          create-new); the full repair screen lives on the device
          settings surface for post-setup breakage. Keyed like the
          entry branches: a create-new retarget remounts with
          empty secrets, never the previous pair's leftovers. -->
        {#key onboardingEpoch}
        <ProvisioningView
          pending={busy}
          initialIdentityFile={onboardedIdentityFile}
          initialPassphraseFile={onboardedPassphraseFile}
          initialMode="create"
          identityStep={{
            defaults: keyDefaults,
            verified: null,
            fixMode: true,
            onNewPassphrase: () => runOnboarding(() => onboardingNewPassphrase()),
            onCommit: (args: OnboardingCommitArgs) => runOnboarding(() => onboardingCommit(args)),
            onVerify: (args: OnboardingVerifyArgs) => runOnboarding(() => onboardingVerify(args)),
            onAdopt: (args: OnboardingAdoptArgs) => runOnboarding(() => onboardingAdopt(args)),
            onReveal: reveal,
            onIdentityReady: (identityFile, passphraseFile) => identityReady(identityFile, passphraseFile),
            onCreateNew: repairCreateNew,
          }}
          onCreate={(args: ProvisionCreateArgs) => provisionAndAdvance(args.driveDir, "create", () => provisionCreate(args))}
          onJoin={(args: ProvisionJoinArgs) => provisionAndAdvance(args.driveDir, "join", () => provisionJoin(args))}
          onDone={() => void refreshLifecycle()}
          onBack={null}
        />
        {/key}
      {/if}
    {:else if gate === "unknown"}
      <Card.Root class="mx-auto mt-10 max-w-xl">
        <Card.Header>
          <Card.Title>This device's identity could not be checked</Card.Title>
          <Card.Description>
            Wyrd cannot read this device's identity state, so it cannot open any drive yet.
          </Card.Description>
        </Card.Header>
        <Card.Content>
          <Alert.Root variant="destructive">
            <p>{gateDetail}</p>
          </Alert.Root>
        </Card.Content>
        <Card.Footer class="justify-end">
          <Button variant="outline" size="sm" disabled={busy} onclick={() => void checkIdentityGate()}>
            <RefreshCwIcon data-icon="inline-start" />
            Retry
          </Button>
        </Card.Footer>
      </Card.Root>
    {:else if presentation.selectedView === "provision"}
      <ProvisioningView
        pending={busy}
        initialIdentityFile={onboardedIdentityFile}
        initialPassphraseFile={onboardedPassphraseFile}
        initialMode={pendingProvisionMode}
        identityStep={null}
        onCreate={(args: ProvisionCreateArgs) => provisionAndAdvance(args.driveDir, "create", () => provisionCreate(args))}
        onJoin={(args: ProvisionJoinArgs) => provisionAndAdvance(args.driveDir, "join", () => provisionJoin(args))}
        onDone={() => void refreshLifecycle()}
        onBack={allDrives}
      />
    {:else if presentation.selectedView === "lifecycle" || selectedDriveDir === null}
      <LifecycleView
        snapshot={presentation.lifecycleSnapshot}
        pending={busy}
        transportNotice={presentation.transportNotice}
        statusFor={(driveDir) => presentation.statusSnapshotFor(driveDir)}
        onReveal={reveal}
        onRefresh={() => void refreshLifecycle()}
        onAdd={() => openProvisioning("create")}
        onOpen={(driveDir) => openDrive(driveDir)}
      />
    {:else}
      <Tabs.Root
        value={presentation.selectedView}
        onValueChange={(value) => selectView(value as ShellView)}
        class="gap-6"
      >
        <div class="flex flex-wrap items-start justify-between gap-x-6 gap-y-4">
          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-2.5">
              <h1 class="truncate text-2xl font-semibold tracking-tight">{selectedDriveName}</h1>
              {#if finderReadyToPresent}
                <span
                  class="inline-flex items-center gap-1.5 rounded-full border border-primary/40 bg-primary/10 px-2.5 py-0.5 text-xs font-medium text-foreground"
                >
                  <span class="size-1.5 rounded-full bg-current" aria-hidden="true"></span>
                  Pending — enable in Finder
                </span>
              {:else}
                <AvailabilityBadge state={selectedAvailability} />
                {#if selectedSession !== null}
                  <span
                    class="inline-flex items-center rounded-full border px-2.5 py-0.5 text-xs font-medium {selectedSession.state === 'unlocked'
                      ? 'border-ok/30 bg-ok/10 text-ok'
                      : 'border-primary/40 bg-primary/10 text-foreground'}"
                  >
                    {selectedSession.state === "unlocked" ? "Unlocked for this session" : "Locked — needs passphrase"}
                  </span>
                {/if}
              {/if}
            </div>
            <div class="mt-1 flex min-w-0 items-center gap-1">
              <span class="truncate font-mono text-xs text-muted-foreground">{selectedDriveDir}</span>
              <CopyButton text={selectedDriveDir} label="drive path" />
            </div>
          </div>
          <div class="flex flex-wrap items-center gap-2.5">
            <Tabs.List>
              <Tabs.Trigger value="status">Status</Tabs.Trigger>
              <Tabs.Trigger value="devices">Devices</Tabs.Trigger>
              <Tabs.Trigger value="settings">Settings</Tabs.Trigger>
            </Tabs.List>
            {#if selectedSession !== null && selectedSession.state === "unlocked"}
              <Button
                variant="outline"
                size="sm"
                disabled={busy}
                onclick={() => void lockAndShowStatus(selectedDriveDir)}
              >
                <LockIcon data-icon="inline-start" />
                Lock
              </Button>
            {/if}
          </div>
        </div>

        <Tabs.Content value="status">
          {#if selectedSession !== null && selectedSession.state === "locked"}
            <UnlockView
              driveLabel={selectedDriveDir}
              driveName={selectedDrive?.name ?? null}
              detail={selectedSessionDetail}
              pending={busy}
              identityReady={canUnlock}
              credentialReference={presentation.credentialReferenceFor(selectedDriveDir)}
              unlockError={unlockRefused !== null && unlockRefused.driveDir === selectedDriveDir
                ? unlockRefused.detail
                : null}
              onUnlock={(passphrase, useStore) => unlockDrive(selectedDriveDir, passphrase, useStore)}
              onRefreshCredentials={() => void refreshSettings(selectedDriveDir)}
            />
            {@render unavailableOverlay(selectedDriveDir)}
          {:else if selectedAvailability === "unavailable"}
            {@render unavailableOverlay(selectedDriveDir)}
          {:else}
            {#if finderReadyToPresent}
              <Alert.Root class="mb-4">
                <Alert.Title>Finder has not enabled this drive yet</Alert.Title>
                <Alert.Description class="flex flex-col gap-1 text-foreground/80">
                  <span>{selectedFinderDomain?.detail}</span>
                  <span>The owner is running, but the File Provider domain is not serving. Click Enable in Finder, then this view advances without a refresh.</span>
                </Alert.Description>
              </Alert.Root>
            {:else if selectedSession !== null && selectedSession.state === "unlocked"}
              <div class="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-ok/30 bg-ok/10 px-4 py-3 text-sm">
                <span class="text-foreground">Unlocked for this session — the drive is answering. Lock from the header to end the session; unlocking needs the passphrase to open it again, and rebooting this device or locking the drive also ends the session. Quitting the app leaves the drive running.</span>
              </div>
            {/if}
            <StatusView
              snapshot={presentation.statusSnapshotFor(selectedDriveDir)}
              roster={presentation.rosterSnapshotFor(selectedDriveDir)}
              availability={selectedAvailability}
              pending={busy}
              error={lastError}
              transportNotice={presentation.transportNotice}
              onRefresh={() => void refreshStatus(selectedDriveDir)}
              onAddDevice={() => {
                presentation.selectView("devices");
                void refreshRoster(selectedDriveDir);
              }}
              onPolicyStatus={(path: string) => policyStatus(selectedDriveDir, path)}
              onPause={() => pauseDrive(selectedDriveDir)}
              onResume={() => resumeDrive(selectedDriveDir)}
            />
            {#if unlockRefused !== null && unlockRefused.driveDir === selectedDriveDir}
              <Alert.Root variant="destructive" class="mt-4">
                <p>{unlockRefused.detail}</p>
              </Alert.Root>
            {/if}
          {/if}
        </Tabs.Content>

        <Tabs.Content value="devices">
          {#if selectedSession !== null && selectedSession.state === "locked"}
            <UnlockView
              driveLabel={selectedDriveDir}
              driveName={selectedDrive?.name ?? null}
              detail={selectedSessionDetail}
              pending={busy}
              identityReady={canUnlock}
              credentialReference={presentation.credentialReferenceFor(selectedDriveDir)}
              unlockError={unlockRefused !== null && unlockRefused.driveDir === selectedDriveDir
                ? unlockRefused.detail
                : null}
              onUnlock={(passphrase, useStore) => unlockDrive(selectedDriveDir, passphrase, useStore)}
              onRefreshCredentials={() => void refreshSettings(selectedDriveDir)}
            />
            {@render unavailableOverlay(selectedDriveDir)}
          {:else if selectedAvailability === "unavailable"}
            {@render unavailableOverlay(selectedDriveDir)}
          {:else}
            <!-- The roster is an owner answer: locked drives show the
                 unlock card, managed-down drives keep the overlay with
                 its Start/Reinstall recovery. -->
            <DevicesView
              driveDir={selectedDriveDir}
              driveName={selectedDrive?.name ?? null}
              snapshot={presentation.rosterSnapshotFor(selectedDriveDir)}
              availability={selectedAvailability}
              pending={busy}
              error={lastError}
              transportNotice={presentation.transportNotice}
              credentialReference={presentation.credentialReferenceFor(selectedDriveDir)}
              identityFile={onboardedIdentityFile}
              passphraseFile={onboardedPassphraseFile}
              onRefresh={() => void refreshRoster(selectedDriveDir)}
              onInvite={(args: ProvisionInviteArgs) =>
                runDeviceProvision(args.driveDir, "Invite device", () => provisionInvite(args))
              }
              onRecord={(device, outPath, label) =>
                runRecordInvitation(selectedDriveDir, device, outPath, label)
              }
              onReissue={(args: ProvisionReissueArgs) =>
                runDeviceProvision(args.driveDir, "Reissue invitation", () => provisionReissue(args))
              }
              onDismiss={(device) => runDismissInvitation(selectedDriveDir, device)}
              onRemove={(args: ProvisionRemoveArgs) =>
                runDeviceProvision(args.driveDir, "Remove device", () => provisionRemove(args))
              }
              onRotate={(args: ProvisionRotateArgs) =>
                runDeviceProvision(args.driveDir, "Rotate epoch secret", () => provisionRotate(args))
              }
              onSetOwner={(args: ProvisionSetOwnerArgs) =>
                runDeviceProvision(args.driveDir, "Hand over ownership", () => provisionSetOwner(args))
              }
              onPairingExport={(args: PairingExportArgs) =>
                runDeviceProvision(args.driveDir, "Write pairing material", () => pairingExport(args))
              }
              // A local read, not a provision: no membership
              // changes, so no roster refresh and no report —
              // the dialog renders the text itself.
              onPairingMaterial={(args: PairingMaterialArgs) => pairingMaterial(args)}
              onOpenSettings={() => presentation.selectView("settings")}
            />
            {#if unlockRefused !== null && unlockRefused.driveDir === selectedDriveDir}
              <Alert.Root variant="destructive" class="mt-4">
                <p>{unlockRefused.detail}</p>
              </Alert.Root>
            {/if}
          {/if}
        </Tabs.Content>

        <Tabs.Content value="settings">
          {#if selectedAvailability === "unavailable" && !settingsSurviveLock(selectedSession)}
            {@render unavailableOverlay(selectedDriveDir)}
          {:else}
            <!-- Locked drives keep their local surfaces here:
                 configured bounds read from the settings file and
                 the credential-backed removal card need no owner.
                 Status stays gated on unlock; managed-down drives
                 keep the overlay with its Start/Reinstall recovery. -->
            <SettingsView
              driveDir={selectedDriveDir}
              driveName={selectedDrive?.name ?? null}
              snapshot={presentation.settingsSnapshotFor(selectedDriveDir)}
              soleOwner={presentation.statusSnapshotFor(selectedDriveDir)?.data.observe.sole_owner ?? null}
              credentialReference={presentation.credentialReferenceFor(selectedDriveDir)}
              pending={busy}
              transportNotice={presentation.transportNotice}
              identityFile={onboardedIdentityFile}
              passphraseFile={onboardedPassphraseFile}
              session={selectedSession}
              onRefresh={() => void refreshSettings(selectedDriveDir)}
              onLeave={(args: ProvisionLeaveArgs) =>
                removalAndAdvance(args.driveDir, true, () => provisionLeave(args))
              }
              onDelete={(args: ProvisionDeleteArgs) =>
                removalAndAdvance(args.driveDir, false, () => provisionDelete(args))
              }
              onDriveExport={(args: DriveExportArgs) =>
                runProvision(() => driveExport(args), {
                  title: "Export drive",
                  driveDir: args.driveDir,
                  view: "settings",
                })
              }
              onApply={(update: SparseUpdateArgs) =>
                runSettingsWrite(selectedDriveDir, update)
              }
              onRestartService={(useStore) => restartServiceForApply(selectedDriveDir, useStore)}
              serviceState={selectedServiceState}
              enablement={selectedEnablement}
              onToggleEnablement={(enable: boolean) =>
                toggleEnablementFromSettings(selectedDriveDir, enable)
              }
              onRefreshDrives={allDrives}
              identityDefaults={keyDefaults}
              identityDetail={repairDetail !== "" ? repairDetail : "No check has reported a problem."}
              onIdentityVerify={(args: OnboardingVerifyArgs) => runOnboarding(() => onboardingVerify(args))}
              onIdentityAdopt={(args: OnboardingAdoptArgs) => runOnboarding(() => onboardingAdopt(args))}
              onIdentityAdopted={(identityFile, passphraseFile) => identityReady(identityFile, passphraseFile)}
              onIdentityCreateNew={repairCreateNew}
            />
          {/if}
        </Tabs.Content>
      </Tabs.Root>
    {/if}
  </main>
  <Toaster position="bottom-right" richColors closeButton />
  <NotificationsSheet
    open={notificationsOpen}
    entries={notifications.entries}
    unreadCount={notifications.unreadCount}
    clearedCount={notifications.clearedCount}
    standing={standing}
    observedAtMs={selectedDriveDir === null
      ? null
      : (presentation.statusSnapshotFor(selectedDriveDir)?.observedAtMs ?? null)}
    onMarkRead={(id) => notifications.markRead(id)}
    onMarkAllRead={() => notifications.markAllRead()}
    onClearAll={() => notifications.clearAll()}
    onUndoClear={() => notifications.undoClear()}
    onNavigate={(view, driveDir) => navigateNotification(view, driveDir)}
    onOpenChange={sheetOpenChange}
  />
</div>
