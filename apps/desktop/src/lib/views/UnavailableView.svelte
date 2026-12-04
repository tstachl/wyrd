<!-- The unavailable state as a first-class view, not a toast:
the owner is down, the shell never opens the store itself, and
reconnecting resumes without restart. Recovery proves nothing
about operations that were in flight — those stay unconfirmed
until re-read through the owner.

This screen always means "something changed since ready": the
first-run ordering guarantees a completed create ends at a verified
socket, so an unavailable drive was verified before and its owner
stopped answering — never that the drive itself is broken. The
service fact beside the transport verdict names which cause holds
(definition missing, installed but stopped, running but
socket-absent), and the recovery buttons offer only the matching
move — start the installed agent, or reinstall the definition —
through the constrained CLI adapter. Never auto-start: a stopped
drive is a stable state until the person starts it. A refused
recovery reports its outcome on this screen instead of failing
silently. -->
<script lang="ts">
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Alert from "$lib/components/ui/alert/index.js";
  import * as Empty from "$lib/components/ui/empty/index.js";
  import { Spinner } from "$lib/components/ui/spinner/index.js";
  import CloudOffIcon from "@lucide/svelte/icons/cloud-off";
  import LockKeyholeIcon from "@lucide/svelte/icons/lock-keyhole";
  import PlayIcon from "@lucide/svelte/icons/play";
  import RefreshCwIcon from "@lucide/svelte/icons/refresh-cw";
  import WrenchIcon from "@lucide/svelte/icons/wrench";
  import CredentialStorageToggle from "./credential-storage-toggle.svelte";
  import { previewOpenAll } from "../preview-open.js";
  import DiagnosticsCard from "./DiagnosticsCard.svelte";
  import type { Stamped } from "$lib/state/presentation.svelte.js";
  import type { IpcResult } from "$lib/ipc/types.js";
  import type {
    Diagnostics,
    DiagnosticsExport,
    FinderIntegration,
    ServiceState,
    SocketResolution,
    WireDiagnosticLevel,
  } from "$lib/ipc/results.js";

  interface Props {
    driveLabel: string;
    detail: string | null;
    pending: boolean;
    onRetry: () => void;
    /** The service-manager fact beside the transport verdict, if the registry named it. */
    serviceState?: ServiceState | null;
    /** Whether the reinstall recovery can run (credential paths verified at the gate). */
    canReinstall?: boolean;
    /** The last recovery attempt's outcome, where it refused — never lifecycle state. */
    recoveryDetail?: string | null;
    onStart?: () => void;
    /** Reinstall with the toggle-named backend: store reference or verified pair. */
    onReinstall?: (useStore: boolean) => void;
    /**
     * Leave for the Status tab's Unlock card, where the session
     * unlock lives. Rendered instead of the disabled Reinstall
     * button where the identity check never verified — the locked
     * session renders its Unlock card directly above this overlay.
     */
    onUnlock?: () => void;
    /**
     * App-wide diagnostics behind the contextual Troubleshoot
     * disclosure: the level toggle, socket resolution, and bundle
     * export left the drive Settings page for here. All three
     * callbacks present renders the disclosure; any missing hides
     * it entirely rather than a partial card.
     */
    diagnosticsSnapshot?: Stamped<Diagnostics> | null;
    /** This build's Finder capability. Null until first observed. */
    finderIntegration?: FinderIntegration | null;
    /** Latest structured socket resolution. Null until first observed. */
    socketResolution?: SocketResolution | null;
    /** Re-read the persisted level; null when the read failed. */
    onRefreshDiagnostics?: () => Promise<Diagnostics | null>;
    /** Set the app-wide level on this drive's owner and read it back. */
    onDiagnosticsSet?: (level: WireDiagnosticLevel) => Promise<IpcResult<WireDiagnosticLevel>>;
    /** Explicitly collect a temporary local diagnostics bundle. */
    onExport?: () => Promise<DiagnosticsExport>;
  }

  let {
    driveLabel,
    detail,
    pending,
    onRetry,
    serviceState = null,
    canReinstall = false,
    recoveryDetail = null,
    onStart,
    onReinstall,
    onUnlock,
    diagnosticsSnapshot = null,
    finderIntegration = null,
    socketResolution = null,
    onRefreshDiagnostics,
    onDiagnosticsSet,
    onExport,
  }: Props = $props();

  const serviceDetail = $derived(
    serviceState !== null && serviceState.state !== "running" ? serviceState.detail : null,
  );
  const showStart = $derived(
    serviceState !== null &&
      (serviceState.state === "stopped" || serviceState.state === "wedged") &&
      onStart !== undefined,
  );
  const showReinstall = $derived(
    serviceState !== null && serviceState.state === "notinstalled" && onReinstall !== undefined,
  );
  // Reinstall backend toggle: store-backed by default (the derived
  // item), operator file-backed beside it. Local display state only;
  // the caller decides the IPC args. A child component, not inline
  // buttons: sibling interactive templates inline here break the
  // happy-dom re-registration the mounted tests rely on.
  let reinstallUseStore = $state(true);
  // Troubleshoot disclosure: closed until asked. Diagnostics left
  // the drive Settings page for this contextual surface — the card
  // renders only where the full callback set arrived.
  let showTroubleshoot = $state(previewOpenAll);
  // Dev-only honesty: no manager tool exists in this build, so no
  // managed-service verdict is possible. Shipped builds always
  // supervise the owner; their timeouts read `unknown` instead and
  // carry no manual-start wording. The state detail alert above
  // already carries the wording — no second paragraph.
</script>

<Empty.Root class="mt-6 border border-border bg-card/50 py-12">
  <Empty.Header class="max-w-xl">
    <Empty.Media variant="icon" class="size-11">
      <CloudOffIcon class="size-5" />
    </Empty.Media>
    <Empty.Title class="text-base">Owner unavailable</Empty.Title>
    <Empty.Description class="leading-relaxed">
      <span class="font-mono text-xs">{driveLabel}</span> — other drives are unaffected.
    </Empty.Description>
    <Empty.Description class="leading-relaxed">
      {#if showStart}
        The drive's service is installed but stopped. Start it to reconnect — a stopped drive
        stays stopped until you start it.
      {:else if showReinstall}
        No service definition is installed for this drive. Reinstall it to reconnect.
      {:else}
        This drive was answering and has gone quiet. Nothing is broken about the drive
        itself — there is just no answer right now.
      {/if}
    </Empty.Description>
  </Empty.Header>
  <Empty.Content class="max-w-xl">
    {#if detail !== null || serviceDetail !== null}
      <details class="text-left text-xs">
        <summary class="cursor-pointer text-muted-foreground underline-offset-4 hover:underline">
          Details
        </summary>
        {#if serviceDetail !== null}
          <p class="mt-1 break-words text-muted-foreground">{serviceDetail}</p>
        {/if}
        {#if detail !== null}
          <Alert.Root variant="destructive" class="mt-1 text-left">
            <p>{detail}</p>
          </Alert.Root>
        {/if}
      </details>
    {/if}
    {#if recoveryDetail !== null}
      <Alert.Root variant="destructive" class="text-left">
        <p>{recoveryDetail}</p>
      </Alert.Root>
    {/if}
    <div class="flex flex-wrap gap-2">
      {#if showStart}
        <Button disabled={pending} onclick={onStart}>
          <PlayIcon data-icon="inline-start" />
          Start service
        </Button>
      {/if}
      <Button variant={showStart ? "outline" : "default"} disabled={pending} onclick={onRetry}>
        {#if pending}
          <Spinner data-icon="inline-start" />
          Retrying…
        {:else}
          <RefreshCwIcon data-icon="inline-start" />
          Retry connection
        {/if}
      </Button>
      {#if showReinstall}
        {#if canReinstall}
          <Button
            variant="outline"
            disabled={pending}
            onclick={() => onReinstall?.(reinstallUseStore)}
          >
            <WrenchIcon data-icon="inline-start" />
            Reinstall service
          </Button>
        {:else if onUnlock !== undefined}
          <Button variant="outline" disabled={pending} onclick={onUnlock}>
            <LockKeyholeIcon data-icon="inline-start" />
            Unlock to reinstall
          </Button>
        {/if}
      {/if}
    </div>
    {#if showReinstall}
      <details class="mt-3 text-left">
        <summary class="cursor-pointer text-xs text-muted-foreground underline-offset-4 hover:underline">
          Credential storage
        </summary>
        <div class="mt-2">
          <CredentialStorageToggle
            useStore={reinstallUseStore}
            onSelect={(next) => (reinstallUseStore = next)}
          />
        </div>
        {#if reinstallUseStore}
          <p class="mt-2 text-xs leading-relaxed text-muted-foreground">
            Reinstalls the drive service against this drive's store item — one item
            per drive, never a secret.
          </p>
        {:else}
          <p class="mt-2 text-xs leading-relaxed text-muted-foreground">
            Operator deployments only: reinstalls against the verified identity pair.
          </p>
        {/if}
      </details>
    {/if}
    {#if showReinstall && !canReinstall}
      <p class="text-xs leading-relaxed text-muted-foreground">
        Reinstall needs this device's verified identity — unlock first, then the
        reinstall can use the verified credential paths.
      </p>
    {/if}
    <p class="text-xs leading-relaxed text-muted-foreground">
      Retry reconnects and re-reads this drive. Anything unconfirmed stays unconfirmed
      until the owner answers it — recovery never marks it done.
    </p>
    {#if onRefreshDiagnostics !== undefined && onDiagnosticsSet !== undefined && onExport !== undefined}
      <div class="mt-1 text-center">
        <Button
          variant="ghost"
          size="sm"
          class="px-2 text-muted-foreground"
          aria-expanded={showTroubleshoot}
          onclick={() => (showTroubleshoot = !showTroubleshoot)}
        >
          {showTroubleshoot ? "Hide troubleshoot" : "Troubleshoot"}
        </Button>
        {#if showTroubleshoot}
          <DiagnosticsCard
            snapshot={diagnosticsSnapshot}
            {finderIntegration}
            {socketResolution}
            driveDir={driveLabel}
            {pending}
            onRefresh={onRefreshDiagnostics}
            onSet={onDiagnosticsSet}
            onExport={onExport}
          />
        {/if}
      </div>
    {/if}
  </Empty.Content>
</Empty.Root>
