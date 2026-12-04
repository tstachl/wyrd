<!-- Status in hero plus tiles plus cards: the hero names one
  per-state headline ("Ready to share", "Paused", "Diverged",
  "Stale copy", "Needs attention", "Up to date") with the
  publication age and Refresh beside it; the three tiles state
  membership, relay connectivity and sync progress as separate
  facts — never variations of a single verdict. Below them the
  attention area, the divergence, drive-activity, drive-data and
  device-storage cards answer the user's questions, and the
  technical disclosure diagnoses. Every value is the last terminal
  answer plus the shell's observation stamp; the stamp is never
  presented as a synchronization time. The hero and tiles stack
  vertically on narrow windows instead of clipping. -->
<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as Alert from "$lib/components/ui/alert/index.js";
  import * as Collapsible from "$lib/components/ui/collapsible/index.js";
  import * as Empty from "$lib/components/ui/empty/index.js";
  import * as Field from "$lib/components/ui/field/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Badge } from "$lib/components/ui/badge/index.js";
  import { Spinner } from "$lib/components/ui/spinner/index.js";
  import { cn } from "$lib/utils.js";
  import DetailRow from "$lib/components/detail-row.svelte";
  import InfoHint from "$lib/components/info-hint.svelte";
  import type { OwnerAvailability, Stamped, StatusSnapshot } from "$lib/state/presentation.svelte.js";
  import type { IpcResult } from "$lib/ipc/types.js";
  import type { Served, WirePolicyStatus, WireRoster } from "$lib/ipc/results.js";
  import {
    connectionTile,
    devicesTile,
    divergenceVerdict,
    formatObservedAge,
    formatPublicationAge,
    formatRetentionLine,
    freshnessLabel,
    isFirstRun,
    policyRefusalNote,
    rosterLabelFor,
    shortId,
    statusAttention,
    statusHero,
    syncTile,
    plural,
    type DivergenceBranch,
    type DivergenceInput,
    type StatusFacts,
  } from "./format.js";
  import ObservedNote from "./ObservedNote.svelte";
  import { previewOpenAll } from "../preview-open.js";
  import ActivityIcon from "@lucide/svelte/icons/activity";
  import CircleCheckIcon from "@lucide/svelte/icons/circle-check";
  import LoaderCircleIcon from "@lucide/svelte/icons/loader-circle";
  import PauseIcon from "@lucide/svelte/icons/pause";
  import TriangleAlertIcon from "@lucide/svelte/icons/triangle-alert";
  import RefreshCwIcon from "@lucide/svelte/icons/refresh-cw";
  import CircleAlertIcon from "@lucide/svelte/icons/circle-alert";
  import CheckIcon from "@lucide/svelte/icons/check";
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";
  import XIcon from "@lucide/svelte/icons/x";

  interface Props {
    snapshot: Stamped<StatusSnapshot> | null;
    /** The joined membership projection, where observed — branch rows show roster labels. */
    roster: Stamped<WireRoster> | null;
    availability: OwnerAvailability;
    pending: boolean;
    error: string | null;
    transportNotice: string | null;
    onRefresh: () => void;
    /** Leave Status for the Devices tab, where the invite form lives. */
    onAddDevice: () => void;
    onPolicyStatus: (path: string) => Promise<IpcResult<Served<WirePolicyStatus>>>;
    onPause: () => Promise<IpcResult<boolean>>;
    onResume: () => Promise<IpcResult<boolean>>;
  }

  let { snapshot, roster, availability, pending, error, transportNotice, onRefresh, onAddDevice, onPolicyStatus, onPause, onResume }: Props = $props();

  /** Technical detail (R-D6): protocol terms live behind this. Closed by default. */
  let showTechnical = $state(previewOpenAll);

  // The publication age is relative and ages in place; the owner's
  // stamp is a local publication time, not a sync time. The shell's
  // own clock is used only to compute the age.
  let nowMs = $state(Date.now());
  let ageTimer: ReturnType<typeof setInterval> | undefined;
  onMount(() => {
    ageTimer = setInterval(() => {
      nowMs = Date.now();
    }, 10_000);
  });
  onDestroy(() => {
    if (ageTimer !== undefined) clearInterval(ageTimer);
  });

  const status = $derived(snapshot?.data ?? null);
  const freshStale = $derived(
    status !== null && typeof status.freshness.state === "object" ? status.freshness.state : null,
  );
  const facts = $derived<StatusFacts>({
    availability,
    paused: status?.liveness.paused ?? false,
    connectedRelays: status?.liveness.health.connected_relays ?? 0,
    totalRelays: status?.liveness.health.total_relays ?? 0,
    knownMembers: status?.observe.known_members ?? 0,
    peers: status?.observe.peers.length ?? 0,
    staleDetail: freshStale?.RetainedLastGood.detail ?? null,
    freshEmpty: status?.freshness.state === "FreshEmpty",
    localObjects: status?.observe.materialization.local_objects ?? 0,
    retention: status?.observe.retention,
  });
  const divergenceInput = $derived<DivergenceInput>({
    eligible: status?.observe.head_classes.eligible ?? 0,
    liveHeads: status?.observe.live_heads ?? [],
    pendingHeads: status?.observe.convergence.pending_heads ?? 0,
    unfetchableHeads: status?.observe.convergence.unfetchable_heads ?? 0,
  });
  const divergence = $derived(divergenceVerdict(divergenceInput));
  /** Branch rows mark this device's own branch, where the roster names it. */
  const selfDeviceId = $derived(roster?.data?.viewer?.device_id ?? null);
  const rawAttention = $derived(statusAttention(facts));

  // Device storage: one bounded path surface over the owner's
  // policy reader. Read-only: checking reads status and changes
  // nothing; keeping and releasing live in the file manager's
  // context menu, not on this page.
  let policyPath = $state("");
  let policyWorking = $state(false);
  let policyError = $state<string | null>(null);
  let policyRead = $state<Served<WirePolicyStatus> | null>(null);

  const policyPathClean = $derived(policyPath.trim());

  function policyFailure(error: { kind: string; code?: string; message?: string; detail?: string }): string {
    if (error.kind === "refused") {
      const note = policyRefusalNote(error.code ?? "");
      const base = `Refused (${error.code ?? "unknown"}): ${error.message ?? "no detail"}.`;
      return note === null ? base : `${base} ${note}`;
    }
    if (error.kind === "unavailable") return `The drive is not answering: ${error.detail ?? "no detail"}.`;
    if (error.kind === "unconfirmed") return "No confirmed answer — the outcome is unknown. Nothing is shown as done.";
    return `Incompatible owner: ${error.detail ?? "no detail"}.`;
  }

  async function checkPolicy(): Promise<void> {
    if (policyWorking) return;
    policyWorking = true;
    policyError = null;
    try {
      const result = await onPolicyStatus(policyPathClean);
      if (result.ok) {
        policyRead = result.value;
      } else {
        policyError = policyFailure(result.error);
      }
    } catch (failure: unknown) {
      policyError = failure instanceof Error ? failure.message : String(failure);
    } finally {
      policyWorking = false;
    }
  }
  // Pass-loop switch: one control over the owner's pause flag. The
  // wire op is idempotent and answers with the switch as it reads
  // back; success re-reads the whole status (the paused row above
  // renders the fresh read, never the returned boolean). Refusals
  // keep their code; an unconfirmed outcome changes nothing shown.
  let switchWorking = $state(false);
  let switchError = $state<string | null>(null);
  let switchOutcome = $state<string | null>(null);

  function switchFailure(error: { kind: string; code?: string; message?: string; detail?: string }): string {
    if (error.kind === "refused") return `Refused (${error.code ?? "unknown"}): ${error.message ?? "no detail"}. The switch is unchanged.`;
    if (error.kind === "unavailable") return `The drive is not answering: ${error.detail ?? "no detail"}.`;
    if (error.kind === "unconfirmed") return "No confirmed answer — the outcome is unknown. The switch is unchanged.";
    return `Incompatible owner: ${error.detail ?? "no detail"}.`;
  }

  async function runSwitchOp(call: () => Promise<IpcResult<boolean>>): Promise<void> {
    if (switchWorking) return;
    switchWorking = true;
    switchError = null;
    switchOutcome = null;
    try {
      const result = await call();
      if (result.ok) {
        switchOutcome = result.value
          ? "Synchronization is now paused — network work defers from the next pass."
          : "Synchronization is now running — the next pass proceeds ordinarily.";
        // Re-read before rendering: the paused row above shows the
        // fresh read, never this answer.
        onRefresh();
      } else {
        switchError = switchFailure(result.error);
      }
    } catch (failure: unknown) {
      switchError = failure instanceof Error ? failure.message : String(failure);
    } finally {
      switchWorking = false;
    }
  }
  const firstRun = $derived(isFirstRun(facts));
  const queueWaiting = $derived(
    (status?.observe.queue.outbox ?? 0) +
      (status?.observe.queue.carries ?? 0) +
      (status?.observe.queue.fetch ?? 0),
  );
  const hero = $derived(
    statusHero({
      firstRun,
      diverged: divergence.kind === "diverged",
      incomplete: divergence.kind === "incomplete",
      paused: facts.paused,
      staleDetail: facts.staleDetail,
      waiting: queueWaiting,
      attentionCount: rawAttention.length,
    }),
  );
  // The hero already names Paused — repeating the same sentence in
  // the attention list reads as an echo. Filter it only there; every
  // other state keeps the full list.
  const attention = $derived(
    hero.headline === "Paused"
      ? rawAttention.filter((item) => !item.startsWith("Synchronization is paused"))
      : rawAttention,
  );
  const tiles = $derived([
    devicesTile(facts.knownMembers, facts.peers),
    connectionTile(facts.connectedRelays, facts.totalRelays),
    syncTile({
      paused: facts.paused,
      stale: facts.staleDetail !== null,
      diverged: divergence.kind === "diverged",
      waiting: queueWaiting,
      converged: status?.observe.convergence.converged ?? false,
    }),
  ]);
  const freshnessTone = $derived(
    cn(
      status === null
        ? undefined
        : freshStale !== null
          ? "border-primary/40 bg-primary/10 text-foreground"
          : "border-ok/30 bg-ok/10 text-ok",
    ),
  );
  const relayPercent = $derived(
    facts.totalRelays === 0 ? 0 : Math.round((facts.connectedRelays / facts.totalRelays) * 100),
  );
  // Full health reads quiet: the bar goes amber only where relays
  // are degraded, never at 1/1.
  const relayBarTone = $derived(
    facts.totalRelays > 0 && facts.connectedRelays === facts.totalRelays
      ? "bg-ok"
      : "bg-primary",
  );
</script>

{#snippet queueHint()}
  <p>
    Wyrd still has work to do for this drive. This can include
    updates to share with other devices and content waiting to be
    transferred.
  </p>
  <p>
    In order: outbox control work, locally staged work and unstarted
    fetches — not files or items.
  </p>
{/snippet}

{#snippet materializedHint()}
  <p>Kept on this device — promised retention; pinning never fetches.</p>
  <p>Stored on this device — bytes recorded locally, reclaimable unless kept.</p>
  <p>Not stored on this device — a residency fact only, never read as available elsewhere.</p>
{/snippet}

{#if error !== null}
  <Alert.Root variant="destructive" class="mt-4">
    <p>{error}</p>
  </Alert.Root>
{/if}
{#if transportNotice !== null}
  <Alert.Root class="mt-4">
    <p>{transportNotice}</p>
  </Alert.Root>
{/if}

{#if snapshot === null || status === null}
  <Empty.Root class="mt-6 border border-dashed border-border bg-card/50 px-6 py-14">
    <Empty.Header>
      <Empty.Media variant="icon" class="size-10"><ActivityIcon class="size-5" /></Empty.Media>
      <Empty.Title>No observation yet</Empty.Title>
      <Empty.Description>
        Refresh to read this drive's latest reported state. Nothing is filled in from memory.
      </Empty.Description>
    </Empty.Header>
  </Empty.Root>
  <div class="mt-3">
    <ObservedNote observedAtMs={null} />
  </div>
{:else}
  <!-- Hero: one per-state headline with the publication age and
    Refresh beside it. Stacks on narrow windows instead of
    clipping. -->
  <Card.Root class="mt-6">
    <Card.Content
      class="flex flex-col gap-4 min-[540px]:flex-row min-[540px]:items-start min-[540px]:justify-between"
    >
      <div class="flex min-w-0 items-start gap-3">
        {#if hero.tone === "ok"}
          <CircleCheckIcon class="mt-0.5 size-6 shrink-0 text-ok" aria-hidden="true" />
        {:else if hero.tone === "busy"}
          <LoaderCircleIcon class="mt-0.5 size-6 shrink-0 animate-spin text-muted-foreground" aria-hidden="true" />
        {:else if hero.tone === "paused"}
          <PauseIcon class="mt-0.5 size-6 shrink-0 text-muted-foreground" aria-hidden="true" />
        {:else}
          <TriangleAlertIcon class="mt-0.5 size-6 shrink-0 text-amber-800 dark:text-amber-300" aria-hidden="true" />
        {/if}
        <div class="min-w-0">
          <h2 class="text-xl font-semibold tracking-tight text-balance">{hero.headline}</h2>
          <p class="mt-2 text-sm leading-relaxed text-foreground/80 text-pretty">
            {hero.body}
          </p>
          {#if hero.showAddDevice}
            <div class="mt-4">
              <Button size="sm" disabled={pending} onclick={onAddDevice}>Add device</Button>
            </div>
          {/if}
          {#if hero.showResumeSync}
            <div class="mt-4">
              <Button size="sm" disabled={pending || switchWorking} onclick={() => void runSwitchOp(onResume)}>
                {#if switchWorking}
                  <Spinner data-icon="inline-start" />
                  Resuming…
                {:else}
                  Resume sync
                {/if}
              </Button>
            </div>
          {/if}
        </div>
      </div>
      <div class="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-2">
        <span class="text-xs text-muted-foreground">
          {formatObservedAge(snapshot.observedAtMs, nowMs)}
        </span>
        <Button variant="outline" size="sm" disabled={pending} onclick={onRefresh}>
          {#if pending}
            <Spinner data-icon="inline-start" />
            Reading…
          {:else}
            <RefreshCwIcon data-icon="inline-start" />
            Refresh
          {/if}
        </Button>
      </div>
    </Card.Content>
  </Card.Root>

  <!-- Attention appears only where the shell observed a problem. -->
  {#if attention.length > 0}
    <div class="mt-4 flex flex-col gap-2">
      {#each attention as item (item)}
        <Alert.Root>
          <CircleAlertIcon />
          <p class="text-sm leading-relaxed">{item}</p>
        </Alert.Root>
      {/each}
    </div>
  {/if}

  <!-- Tiles: membership, relay connectivity and sync progress as
    separate facts. They stack on narrow windows instead of
    clipping. -->
  <div class="mt-4 grid gap-4 min-[560px]:grid-cols-3">
    {#each tiles as tile (tile.label)}
      <Card.Root class="min-w-0">
        <Card.Content>
          <p class="text-sm text-muted-foreground">{tile.label}</p>
          <p class="mt-1 truncate text-2xl font-semibold tracking-tight tabular-nums">
            {tile.headline}
          </p>
          <p class="mt-1 truncate text-sm text-muted-foreground">{tile.subline}</p>
        </Card.Content>
      </Card.Root>
    {/each}
  </div>

  {#if !firstRun}
    <!-- Understand: the dimensions that answer the user's questions.
      The divergence card renders only where there is something to
      decide — diverged or incomplete. Anywhere else it would repeat
      the hero's verdict as an empty verdict. -->
    {#snippet branchRow(branch: DivergenceBranch)}
      <li class="break-all text-sm tabular-nums">{`${rosterLabelFor(branch.author, roster?.data ?? null)} · epoch ${branch.epoch}${selfDeviceId !== null && branch.author === selfDeviceId ? " — this device" : ""}`}</li>
    {/snippet}
    <div class="mt-4 flex flex-col gap-4">
      {#if divergence.kind !== "none-observed"}
      <Card.Root>
        <Card.Header>
          <Card.Title class="flex items-center gap-1.5">
            Divergence
            <InfoHint label="About divergence">
              <p>
                Whether this drive has more than one branch. More than one means the
                drive has diverged — never a claim about which branch is current.
              </p>
            </InfoHint>
          </Card.Title>
          <Card.Description>
            {#if divergence.kind === "diverged"}
              <Badge variant="destructive">Diverged</Badge>
            {:else}
              <Badge variant="outline">Incomplete</Badge>
            {/if}
          </Card.Description>
        </Card.Header>
        <Card.Content class="flex flex-col gap-2 text-sm leading-relaxed">
          {#if divergence.kind === "diverged"}
            <p>
              This drive has more than one branch ({status.observe.head_classes.eligible}).
              Each branch below names the device that authored it.
            </p>
            {#if divergence.branches.length > 0}
              <ul class="flex flex-col gap-1">
                {#each divergence.branches as branch (branch.snapshot)}
                  {@render branchRow(branch)}
                {/each}
              </ul>
            {:else}
              <p class="text-muted-foreground">
                Branches not observed — the count arrived without rows. Refresh to re-read.
              </p>
            {/if}
            <p class="text-muted-foreground">
              Branches differ in content — comparing them is not part of this view.
            </p>
          {:else}
            <p>
              Update status is incomplete: {divergenceInput.pendingHeads} pending,
              {divergenceInput.unfetchableHeads} unfetchable. What is fetched so far
              is shown below; the rest is still unknown.
            </p>
            {#if divergence.branches.length > 0}
              <p class="text-muted-foreground">Observed so far:</p>
              <ul class="flex flex-col gap-1">
                {#each divergence.branches as branch (branch.snapshot)}
                  {@render branchRow(branch)}
                {/each}
              </ul>
            {/if}
          {/if}
        </Card.Content>
      </Card.Root>
      {/if}

      <Card.Root>
        <Card.Header>
          <Card.Title class="flex items-center gap-1.5">
            Drive activity and data
            <InfoHint label="About drive activity and data">
              <p>
                The last reported loop state and whether the served data
                is current for this device. Paused and relay counts are
                loop facts; current data can coexist with pending heads.
                Current does not mean converged with peers.
                Never "recent activity": pass counts include idle iterations.
              </p>
            </InfoHint>
          </Card.Title>
        </Card.Header>
        <Card.Content>
          <dl>
              <DetailRow label="Paused">
                {status.liveness.paused ? "Yes" : "No"}
              </DetailRow>
              <DetailRow label="Relays">
                <span class="flex items-center gap-2">
                  <span class="h-1.5 w-16 overflow-hidden rounded-full bg-muted">
                    <span
                      class="block h-full rounded-full transition-[width] {relayBarTone}"
                      style:width={`${relayPercent}%`}
                    ></span>
                  </span>
                  <span class="font-mono text-xs tabular-nums">
                    {facts.connectedRelays} / {facts.totalRelays}
                  </span>
                </span>
              </DetailRow>
            </dl>
            <div class="mt-3 flex flex-wrap items-center gap-2">
              {#if !status.liveness.paused}
                <Button
                  size="sm"
                  variant="outline"
                  disabled={pending || switchWorking}
                  onclick={() => void runSwitchOp(onPause)}
                >
                  {#if switchWorking}
                    <Spinner data-icon="inline-start" />
                    Pausing…
                  {:else}
                    Pause sync
                  {/if}
                </Button>
              {/if}
            </div>
            {#if status.liveness.paused}
              <p class="mt-2 text-xs leading-relaxed text-muted-foreground">
                Paused by choice — resume syncing from the next pass. Nothing was
                deleted while paused and nothing remote was removed.
              </p>
            {:else}
              <p class="mt-2 text-xs leading-relaxed text-muted-foreground">
                Pausing defers network work from the next pass. It never
                deletes drive data and never removes anything remotely — only this drive's loop.
              </p>
            {/if}
            {#if switchOutcome !== null}
              <p class="text-sm leading-relaxed">{switchOutcome}</p>
            {/if}
            {#if switchError !== null}
              <Alert.Root variant="destructive">
                <p>{switchError}</p>
              </Alert.Root>
            {/if}
            <div class="my-2 border-t border-border/60"></div>
            <dl>
              <DetailRow label="State">
                <Badge variant="outline" class={freshnessTone}>{freshnessLabel(status.freshness.state)}</Badge>
              </DetailRow>
              <DetailRow label="Drive data last updated on this device">
                <span class="text-sm text-foreground/90">
                  {formatPublicationAge(status.freshness.published_unix_secs, nowMs)}
                </span>
              </DetailRow>
              <DetailRow label="Drive data kept on this device">
                <span class="text-sm text-foreground/90">
                  {formatRetentionLine(status.observe.retention)}
                </span>
              </DetailRow>
            </dl>
            <p class="mt-3 text-xs leading-relaxed text-muted-foreground">
              This counts the drive data Wyrd keeps here, not the whole drive folder. Finder may show
              a different size.
            </p>
          </Card.Content>
        </Card.Root>

      <Card.Root>
        <Card.Header>
          <Card.Title class="flex items-center gap-1.5">
            Kept on this device
            <InfoHint label="About device storage">
              <p>
                A read-only list of what this device keeps locally for one
                path. Keeping and releasing live in the file manager, not
                in this app.
              </p>
            </InfoHint>
          </Card.Title>
          <Card.Description>
            One path at a time. Read-only — every number below is the owner's last answer.
          </Card.Description>
        </Card.Header>
        <Card.Content class="flex flex-col gap-3">
          <Field.Field>
            <Field.Label for="storage-path">Path</Field.Label>
            <span class="flex items-center gap-2">
              <Input
                id="storage-path"
                class="font-mono"
                autocomplete="off"
                spellcheck={false}
                disabled={pending || policyWorking}
                placeholder="notes.txt — empty means the drive root"
                bind:value={policyPath}
              />
              <Button
                size="sm"
                variant="outline"
                disabled={pending || policyWorking}
                onclick={() => void checkPolicy()}
              >
                {#if policyWorking}
                  <Spinner data-icon="inline-start" />
                  Reading…
                {:else}
                  Check
                {/if}
              </Button>
            </span>
            <Field.Description>
              Relative to the drive root. Checking reads status; it changes nothing.
            </Field.Description>
          </Field.Field>

          {#if policyRead !== null}
            {@const read = policyRead[0]}
            <dl>
              <DetailRow label="Walk coverage">
                {#if read.complete}
                  <span class="text-sm">{read.files.length} files, {read.dirs} dirs walked.</span>
                {:else}
                  <span class="text-sm">
                    Prefix, not the whole: {read.files.length} files shown of a larger walk —
                    narrow the path or accept this as partial.
                  </span>
                {/if}
              </DetailRow>
              {#if read.conflicts.length > 0}
                <DetailRow label="Skipped conflicts">
                  <span class="font-mono text-xs break-all tabular-nums">{read.conflicts.join(", ")}</span>
                </DetailRow>
              {/if}
            </dl>
            {#if read.files.length > 0}
              <ul class="flex flex-col gap-1">
                {#each read.files.slice(0, 8) as row (row.path)}
                  <li class="flex items-baseline justify-between gap-2 font-mono text-xs tabular-nums">
                    <span class="truncate">{row.path}</span>
                    <span class="shrink-0 text-muted-foreground">{row.policy} · {row.presence}</span>
                  </li>
                {/each}
              </ul>
              {#if read.files.length > 8}
                <p class="text-xs text-muted-foreground">
                  …and {read.files.length - 8} more — narrow the path to see them.
                </p>
              {/if}
            {:else}
              <p class="text-sm text-muted-foreground">No reachable files under this path.</p>
            {/if}
          {/if}

          {#if policyError !== null}
            <Alert.Root variant="destructive">
              <p>{policyError}</p>
            </Alert.Root>
          {/if}
        </Card.Content>
      </Card.Root>
    </div>
  {/if}

  <!-- Diagnose: protocol vocabulary and counters stay behind this.
    One row like the mock: the label plus the value count, with
    Show/Hide on the right. -->
  <Collapsible.Root bind:open={showTechnical} class="mt-4">
    <Card.Root>
      <Card.Content class="flex flex-wrap items-center justify-between gap-x-6 gap-y-2">
        <p class="min-w-0 text-sm">
          <span class="font-medium">Technical detail</span>
          <span class="text-muted-foreground"> · 12 values for support and debugging</span>
        </p>
        <Collapsible.Trigger>
          {#snippet child({ props })}
            <Button
              {...props}
              variant="outline"
              size="sm"
              class="shrink-0"
            >
              {showTechnical ? "Hide" : "Show"}
              <ChevronDownIcon
                data-icon="inline-end"
                class={cn("transition-transform", showTechnical && "rotate-180")}
              />
            </Button>
          {/snippet}
        </Collapsible.Trigger>
      </Card.Content>
      <Collapsible.Content>
        <Card.Content class="flex flex-col gap-5 border-t border-border/60 pt-4">
          <section>
            <h3 class="text-sm font-medium">Sync</h3>
            <dl>
              <DetailRow label="Converged" description="Whether the head picture is complete.">
              {#if status.observe.convergence.converged}
                <span class="text-ok">Yes</span>
              {:else}
                <span class="text-amber-800 dark:text-amber-300">
                  No — {status.observe.convergence.pending_heads} pending, {status.observe.convergence.unfetchable_heads} unfetchable
                </span>
              {/if}
            </DetailRow>
            <DetailRow label="Passes" description="Loop passes run, idle iterations included.">
              <span class="font-mono tabular-nums">{status.liveness.passes}</span>
            </DetailRow>
            <DetailRow label="Relay stream" description="Whether the relay stream is alive.">
              {#if status.liveness.health.stream_alive}
                <Badge variant="outline" class="border-ok/30 bg-ok/10 text-ok">
                  <CheckIcon />
                  Alive
                </Badge>
              {:else}
                <Badge variant="outline" class="border-bad/30 bg-bad/10 text-bad">
                  <XIcon />
                  Not alive
                </Badge>
              {/if}
            </DetailRow>
            <DetailRow label="Published on last pass" description="Whether the last pass published.">
              {#if status.liveness.report === null}
                <span class="font-normal text-muted-foreground">No pass reported</span>
              {:else}
                {status.liveness.report.published ? "Published" : "Not published"}
              {/if}
            </DetailRow>
            <DetailRow label="Pending work" hint={queueHint} hintLabel="About pending work">
              <span class="font-mono tabular-nums">
                {plural(status.observe.queue.outbox, "outbox", "outboxes")} · {plural(status.observe.queue.carries, "carry", "carries")} · {plural(status.observe.queue.fetch, "fetch", "fetches")}
              </span>
            </DetailRow>
            </dl>
          </section>
          <section>
            <h3 class="text-sm font-medium">History</h3>
            <dl>
              <DetailRow label="Durability" description="How durably the tip is stored.">
                <Badge variant="outline" class="font-mono text-[0.7rem]">{status.observe.durability}</Badge>
              </DetailRow>
              <DetailRow label="Revision" description="Durable content revision served with this read.">
                <span class="font-mono tabular-nums">{status.freshness.revision}</span>
              </DetailRow>
              <DetailRow label="Generation" description="Generation served with this read.">
                <span class="font-mono tabular-nums">{status.freshness.generation}</span>
              </DetailRow>
              <DetailRow label="Tip epoch" description="The tip's epoch.">
                {#if status.observe.tip === null}
                  <span class="font-normal text-muted-foreground">None observed</span>
                {:else}
                  <span class="font-mono tabular-nums">{status.observe.tip.epoch}</span>
                {/if}
              </DetailRow>
            <DetailRow label="Tip transition" description="The transition that moved the tip here.">
              <span class="font-mono text-xs">
                {status.observe.tip === null ? "—" : shortId(status.observe.tip.transition_id)}
              </span>
            </DetailRow>
            <DetailRow label="Held epochs" description="Epochs held on this device.">
              {#if status.observe.held_epochs.length === 0}
                <span class="font-normal text-muted-foreground">None</span>
              {:else}
                <span class="flex flex-wrap justify-end gap-1">
                  {#each status.observe.held_epochs as epoch (epoch)}
                    <Badge variant="outline" class="font-mono text-[0.7rem] tabular-nums">{epoch}</Badge>
                  {/each}
                </span>
              {/if}
            </DetailRow>
            </dl>
          </section>
          <section>
            <h3 class="text-sm font-medium">Local</h3>
            <dl>
              <DetailRow label="Local files" hint={materializedHint} hintLabel="About local files">
                <span class="font-mono tabular-nums">
                  {plural(status.observe.materialization.pinned, "kept", "kept")} · {plural(status.observe.materialization.cached, "stored", "stored")}
                </span>
              </DetailRow>
            </dl>
          </section>
        </Card.Content>
      </Collapsible.Content>
    </Card.Root>
  </Collapsible.Root>
{/if}
