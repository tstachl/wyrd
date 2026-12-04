<!-- App-wide local diagnostics. Opt-in, local-only, and never sent.
The control shows the level persisted in settings.json — never an
owner's in-memory override — and only reports success after the
owner reads the level back. A failed or unconfirmed update stays
unapplied in this view. The level governs verbosity only: default
error reporting keeps working with diagnostics off, and enabling
them never suppresses a default-visible error. -->
<script lang="ts">
  import * as Card from "$lib/components/ui/card/index.js";
  import * as Alert from "$lib/components/ui/alert/index.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Field from "$lib/components/ui/field/index.js";
  import { Checkbox } from "$lib/components/ui/checkbox/index.js";
  import { Spinner } from "$lib/components/ui/spinner/index.js";
  import InfoHint from "$lib/components/info-hint.svelte";
  import ObservedNote from "./ObservedNote.svelte";
  import { describe } from "$lib/ipc/errors.js";
  import type { IpcResult } from "$lib/ipc/types.js";
  import type {
    Diagnostics,
    DiagnosticsExport,
    FinderIntegration,
    SocketResolution,
    WireDiagnosticLevel,
  } from "$lib/ipc/results.js";
  import type { Stamped } from "$lib/state/presentation.svelte.js";

  interface Props {
    /** The persisted level, stamped at the last read. Null before the first read. */
    snapshot: Stamped<Diagnostics> | null;
    /** This build's Finder capability. Null until first observed. */
    finderIntegration: FinderIntegration | null;
    /** Latest structured socket resolution. Null until first observed. */
    socketResolution: SocketResolution | null;
    /** The drive whose owner receives the live update. Null until one is selected. */
    driveDir: string | null;
    pending: boolean;
    /** Re-read the persisted level; null when the read failed. */
    onRefresh: () => Promise<Diagnostics | null>;
    /** Set the level on this drive's owner and read it back. */
    onSet: (level: WireDiagnosticLevel) => Promise<IpcResult<WireDiagnosticLevel>>;
    /** Explicitly collect a temporary local bundle. */
    onExport: () => Promise<DiagnosticsExport>;
  }

  let { snapshot, finderIntegration, socketResolution = null, driveDir, pending, onRefresh, onSet, onExport }: Props = $props();

  const persisted = $derived(snapshot?.data ?? null);
  const level = $derived<WireDiagnosticLevel | null>(
    persisted === null
      ? null
      : persisted.state === "configured"
        ? persisted.level
        : persisted.state === "nofile"
          ? "default"
          : null,
  );
  const explicit = $derived(persisted?.state === "configured" && persisted.explicit);
  const readable = $derived(level !== null);

  let working = $state(false);
  let outcome = $state<{ ok: boolean; detail: string } | null>(null);
  let exporting = $state(false);
  let exported = $state<DiagnosticsExport | null>(null);

  async function exportBundle(): Promise<void> {
    exporting = true;
    exported = null;
    try {
      exported = await onExport();
    } finally {
      exporting = false;
    }
  }
  // The checkbox is bound to local state so an unconfirmed click can
  // be rolled back. The persisted observation is the only authority
  // for what it shows; bits-ui otherwise keeps its own checked state.
  let controlChecked = $state(false);
  $effect(() => {
    controlChecked = level === "detailed";
  });
  // A toggle is only offered when the persisted level was read and a
  // drive is selected to carry the live owner update.
  const canToggle = $derived(readable && driveDir !== null && !pending && !working);

  /** The level saved in settings.json, or null when it was unreadable. */
  function savedLevel(observed: Diagnostics | null): WireDiagnosticLevel | null {
    if (observed === null || observed.state === "unreadable") return null;
    return observed.state === "configured" ? observed.level : "default";
  }

  async function changeLevel(next: WireDiagnosticLevel): Promise<void> {
    if (!canToggle) return;
    working = true;
    outcome = null;
    try {
      const result = await onSet(next);
      if (!result.ok) {
        // A refusal or an unconfirmed answer is not an applied
        // change. Roll the control back to the persisted level.
        controlChecked = level === "detailed";
        outcome = { ok: false, detail: describe(result.error) };
        return;
      }
      // The owner's read-back confirms delivery; the persisted
      // re-read is the only authority for what this view shows.
      if (result.value !== next) {
        controlChecked = level === "detailed";
        outcome = {
          ok: false,
          detail: `The owner read back "${result.value}" after being asked for "${next}" — the level was not applied as requested.`,
        };
        return;
      }
      const observed = await onRefresh();
      if (savedLevel(observed) !== next) {
        controlChecked = level === "detailed";
        outcome = {
          ok: false,
          detail: "The owner accepted the change, but the saved level does not show it — refresh to re-check.",
        };
        return;
      }
      // No optimistic assignment here: the bound control and the
      // snapshot now agree on the level the file actually holds.
      outcome = {
        ok: true,
        detail:
          "Saved. This drive's owner uses the new level for events emitted from now on. Other drives use it when they next start.",
      };
    } catch (failure: unknown) {
      controlChecked = level === "detailed";
      outcome = {
        ok: false,
        detail:
          failure instanceof Error ? failure.message : `Unexpected diagnostics failure: ${String(failure)}`,
      };
    } finally {
      working = false;
    }
  }
</script>

<Card.Root class="mt-6">
  <Card.Header>
    <Card.Title class="flex items-center gap-1.5">
      Diagnostics on this app
      <InfoHint label="About diagnostics">
        <p>
          This setting is opt-in and local-only. Wyrd does not send diagnostic records anywhere and
          does not upload them. Detailed records may be sensitive, so export needs a deliberate
          action by you.
        </p>
      </InfoHint>
    </Card.Title>
    <Card.Description>
      Detailed records help explain a failed operation. On this app's workers they apply to events
      emitted from the moment the level is applied, including work that started earlier. Default
      error reporting keeps working when this is off.
    </Card.Description>
  </Card.Header>
  <Card.Content class="flex flex-col gap-3">
    {#if finderIntegration === "unprovisioned"}
      <Alert.Root>
        <p class="font-medium">Finder integration needs an App Group container</p>
        <p class="text-xs leading-relaxed">
          This build has no appex provisioning profile. An ad-hoc extension cannot resolve the
          group container, so Finder can show a server or network error for a drive whose owner
          is running; the drive still works in Wyrd. The packaging README lists the signed-build
          options, with and without a profile. Reinstalling also restarts the drive agents for
          you.
        </p>
      </Alert.Root>
    {:else if finderIntegration === "team-signed"}
      <p class="text-xs leading-relaxed text-muted-foreground">
        The File Provider extension is team-signed without a provisioning profile. It can resolve
        its App Group container; the packaging README records the current Finder status.
      </p>
    {/if}
    {#if persisted === null}
      <p class="text-sm text-muted-foreground">No persisted level read yet — refresh to read it.</p>
    {:else if persisted.state === "unreadable"}
      <Alert.Root variant="destructive">
        <p>Diagnostics level unreadable: {persisted.reason} — showing nothing rather than a guessed level.</p>
      </Alert.Root>
    {:else}
      <Field.Group>
        <Field.Field orientation="horizontal">
          <Checkbox
            id="app-diagnostics-detailed"
            bind:checked={controlChecked}
            disabled={!canToggle}
            onCheckedChange={(next) => {
              if (typeof next === "boolean") void changeLevel(next ? "detailed" : "default");
            }}
          />
          <Field.Label for="app-diagnostics-detailed" class="font-normal">
            Detailed diagnostics for this app
          </Field.Label>
        </Field.Field>
      </Field.Group>
      <p class="text-xs leading-relaxed text-muted-foreground">
        {#if level === "detailed"}
          Detailed is on. Only the fields the diagnostics contract allows are recorded.
        {:else if explicit}
          Default is on. This level was saved explicitly; no detailed records are kept.
        {:else}
          Default is on. Default is the genuine absence state — no detailed records are kept.
        {/if}
      </p>
      {#if driveDir === null}
        <p class="text-xs text-muted-foreground">
          Select a drive whose owner is answering to change this setting.
        </p>
      {/if}
    {/if}

    {#if outcome !== null}
      {#if outcome.ok}
        <Alert.Root>
          <p>{outcome.detail}</p>
        </Alert.Root>
      {:else}
        <Alert.Root variant="destructive">
          <p>{outcome.detail}</p>
        </Alert.Root>
      {/if}
    {/if}
    {#if working}
      <p class="flex items-center gap-1.5 text-xs text-muted-foreground">
        <Spinner class="size-3" />
        Saving…
      </p>
    {/if}

    <section aria-label="Export a local bundle">
      <h3 class="text-sm font-medium">Export a local bundle</h3>
      <p class="mt-1 text-sm leading-relaxed text-muted-foreground">
        Collect the current local diagnostic records into one temporary file. Wyrd does not send it
        anywhere. Sharing the file is a separate action you take yourself.
      </p>
      {#if exported !== null}
        {#if exported.state === "written"}
          <Alert.Root class="mt-2">
            <p>Temporary bundle written with {exported.records} records.</p>
            <p class="break-all font-mono text-xs">{exported.path}</p>
          </Alert.Root>
        {:else}
          <Alert.Root variant="destructive" class="mt-2">
            <p>{exported.reason}</p>
          </Alert.Root>
        {/if}
      {/if}
      <div class="mt-2">
        <Button variant="outline" size="sm" disabled={exporting} onclick={() => void exportBundle()}>
          {#if exporting}
            <Spinner data-icon="inline-start" />
            Collecting…
          {:else}
            Export bundle
          {/if}
        </Button>
      </div>
    </section>

    <section aria-label="File Provider socket resolution" class="mt-2">
      <h3 class="text-sm font-medium">File Provider socket resolution</h3>
      <p class="mt-1 text-xs leading-relaxed text-muted-foreground">
        Structured facts the extension recorded when it last resolved its owner socket: the effective
        App Group, its container, the socket path and the domain's registry drive id. These are
        deployment facts. No identity, passphrase, ciphertext or file content is included.
      </p>
      <div class="mt-2">
        {#if socketResolution === null}
          <p class="text-sm text-muted-foreground">No resolution observed yet — refresh to read it.</p>
        {:else if socketResolution.state === "absent"}
          <p class="text-xs leading-relaxed text-muted-foreground">
            No structured resolution recorded. Enable detailed diagnostics, then let Finder open a drive
            to record one.
          </p>
        {:else}
          {#if socketResolution.state === "unresolvable"}
            <Alert.Root variant="destructive">
              <p class="font-medium">Socket resolution failed: {socketResolution.failure_class}</p>
              <p class="text-xs leading-relaxed">Finder cannot reach this drive's owner socket.</p>
            </Alert.Root>
          {:else}
            <p class="text-xs leading-relaxed">The socket resolved and the probe connected.</p>
          {/if}
          <dl class="text-xs">
            <div class="flex gap-2">
              <dt class="w-28 shrink-0 text-muted-foreground">App Group</dt>
              <dd class="break-all font-mono">{socketResolution.group}</dd>
            </div>
            {#if socketResolution.container}
              <div class="flex gap-2">
                <dt class="w-28 shrink-0 text-muted-foreground">Container</dt>
                <dd class="break-all font-mono">{socketResolution.container}</dd>
              </div>
            {/if}
            {#if socketResolution.socket_path}
              <div class="flex gap-2">
                <dt class="w-28 shrink-0 text-muted-foreground">
                  {socketResolution.state === "resolved" ? "Socket" : "Expected socket"}
                </dt>
                <dd class="break-all font-mono">{socketResolution.socket_path}</dd>
              </div>
            {/if}
            <div class="flex gap-2">
              <dt class="w-28 shrink-0 text-muted-foreground">Drive id</dt>
              <dd class="break-all font-mono">{socketResolution.drive_id}</dd>
            </div>
          </dl>
        {/if}
      </div>
    </section>
  </Card.Content>
</Card.Root>
