<!-- Status in three layers: a plain summary sentence to glance at,
  cards that answer the user's questions, and a technical disclosure
  to diagnose. Reachability, relay connectivity, membership, freshness
  and convergence stay separate facts — never one green verdict. Every
  value is the last terminal answer plus the shell's observation stamp;
  the stamp is never presented as a synchronization time. -->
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
  import PageHeader from "$lib/components/page-header.svelte";
  import InfoHint from "$lib/components/info-hint.svelte";
  import type { OwnerAvailability, Stamped, StatusSnapshot } from "$lib/state/presentation.svelte.js";
  import type { IpcResult } from "$lib/ipc/types.js";
  import type { PolicyCounts } from "$lib/ipc/operations.js";
  import type { Served, WirePolicyStatus } from "$lib/ipc/results.js";
  import {
    describePolicyCounts,
    divergenceAttention,
    divergenceVerdict,
    formatPublicationAge,
    formatRetentionLine,
    freshnessLabel,
    isFirstRun,
    policyRefusalNote,
    shortId,
    statusAttention,
    statusSummaryLine,
    type DivergenceInput,
    type StatusFacts,
  } from "./format.js";
  import ObservedNote from "./ObservedNote.svelte";
  import ActivityIcon from "@lucide/svelte/icons/activity";
  import RefreshCwIcon from "@lucide/svelte/icons/refresh-cw";
  import CircleAlertIcon from "@lucide/svelte/icons/circle-alert";
  import CheckIcon from "@lucide/svelte/icons/check";
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";
  import XIcon from "@lucide/svelte/icons/x";

  interface Props {
    snapshot: Stamped<StatusSnapshot> | null;
    availability: OwnerAvailability;
    pending: boolean;
    error: string | null;
    transportNotice: string | null;
    onRefresh: () => void;
    onPolicyPin: (path: string) => Promise<IpcResult<PolicyCounts>>;
    onPolicyUnpin: (path: string) => Promise<IpcResult<PolicyCounts>>;
    onPolicyEvict: (path: string) => Promise<IpcResult<PolicyCounts>>;
    onPolicyStatus: (path: string) => Promise<IpcResult<Served<WirePolicyStatus>>>;
    onPause: () => Promise<IpcResult<boolean>>;
    onResume: () => Promise<IpcResult<boolean>>;
  }

  let { snapshot, availability, pending, error, transportNotice, onRefresh, onPolicyPin, onPolicyUnpin, onPolicyEvict, onPolicyStatus, onPause, onResume }: Props = $props();

  /** Technical detail (R-D6): protocol terms live behind this. Closed by default. */
  let showTechnical = $state(false);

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
  const summary = $derived(statusSummaryLine(facts));
  const divergenceInput = $derived<DivergenceInput>({
    eligible: status?.observe.head_classes.eligible ?? 0,
    liveHeads: status?.observe.live_heads ?? [],
    pendingHeads: status?.observe.convergence.pending_heads ?? 0,
    unfetchableHeads: status?.observe.convergence.unfetchable_heads ?? 0,
  });
  const divergence = $derived(divergenceVerdict(divergenceInput));
  const attention = $derived([...statusAttention(facts), ...divergenceAttention(divergenceInput)]);

  // Device storage: one bounded path surface over the owner's
  // policy executor. Nothing renders optimistically — every number
  // below is a terminal answer, and every pin/unpin/evict success
  // re-reads status before rendering. Refusals (including
  // PinnedPresent) render with their code, never as a generic
  // failure.
  let policyPath = $state("");
  let policyWorking = $state(false);
  let policyError = $state<string | null>(null);
  let policyOutcome = $state<string | null>(null);
  let policyRead = $state<Served<WirePolicyStatus> | null>(null);
  let evictArmed = $state(false);

  const policyPathClean = $derived(policyPath.trim());

  function policyFailure(error: { kind: string; code?: string; message?: string; detail?: string }): string {
    if (error.kind === "refused") {
      const note = policyRefusalNote(error.code ?? "");
      const base = `Refused (${error.code ?? "unknown"}): ${error.message ?? "no detail"}.`;
      return note === null ? base : `${base} ${note}`;
    }
    if (error.kind === "unavailable") return `The drive is not answering: ${error.detail ?? "no detail"}.`;
    if (error.kind === "unconfirmed") return "No terminal answer — the outcome is unknown. Nothing is shown as done.";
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
        policyOutcome = null;
      } else {
        policyError = policyFailure(result.error);
      }
    } catch (failure: unknown) {
      policyError = failure instanceof Error ? failure.message : String(failure);
    } finally {
      policyWorking = false;
    }
  }

  async function runPolicyOp(
    op: "pin" | "unpin" | "evict",
    call: (path: string) => Promise<IpcResult<PolicyCounts>>,
  ): Promise<void> {
    if (policyWorking) return;
    policyWorking = true;
    policyError = null;
    policyOutcome = null;
    evictArmed = false;
    try {
      const result = await call(policyPathClean);
      if (result.ok) {
        policyOutcome = describePolicyCounts(op, result.value);
        // Success re-reads before rendering: the counts above are
        // the terminal answer, and the table below is the fresh
        // read — never the pre-operation picture.
        const reread = await onPolicyStatus(policyPathClean);
        if (reread.ok) {
          policyRead = reread.value;
        } else {
          policyError = policyFailure(reread.error);
        }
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
    if (error.kind === "unconfirmed") return "No terminal answer — the outcome is unknown. The switch is unchanged.";
    return `Incompatible owner: ${error.detail ?? "no detail"}.`;
  }

  async function runSwitchOp(
    op: "pause" | "resume",
    call: () => Promise<IpcResult<boolean>>,
  ): Promise<void> {
    if (switchWorking) return;
    switchWorking = true;
    switchError = null;
    switchOutcome = null;
    try {
      const result = await call();
      if (result.ok) {
        switchOutcome = result.value
          ? "Synchronization is now paused — network work and obligation discharge defer from the next pass."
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

<PageHeader
  title="Status"
  size="section"
  description="What this drive is doing, whether other devices are sharing it, and when something needs attention."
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
  {/snippet}
</PageHeader>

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
  <!-- Glance: one sentence built from separate facts, not a verdict badge. -->
  <div class="mt-5 rounded-xl border border-border bg-card px-4 py-3">
    <p class="text-sm font-medium leading-relaxed">{summary}</p>
  </div>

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

  {#if firstRun}
    <Card.Root class="mt-4">
      <Card.Header>
        <Card.Title>This is a new drive</Card.Title>
        <Card.Description>Only this device is a member and no other devices have joined yet.</Card.Description>
      </Card.Header>
      <Card.Content class="flex flex-col gap-2 text-sm leading-relaxed">
        <p>
          Nothing has been shared with another device yet. When another device joins, its changes
          appear here as they sync.
        </p>
        <p>
          To share it, create an invitation on this device and use it to join from the other device.
          Open Settings for this drive, then Share this drive.
        </p>
      </Card.Content>
    </Card.Root>
  {:else}
    <!-- Understand: the three dimensions that answer the user's questions. -->
    <div class="mt-4 flex flex-col gap-4">
      <Card.Root>
        <Card.Header>
          <Card.Title class="flex items-center gap-1.5">
            Sync activity
            <InfoHint label="About sync activity">
              <p>What Wyrd has recorded or completed — never liveness.</p>
            </InfoHint>
          </Card.Title>
        </Card.Header>
        <Card.Content>
          <dl class="grid gap-x-10 md:grid-cols-2">
            <DetailRow label="Known members">
              <span class="font-mono tabular-nums">{status.observe.known_members}</span>
            </DetailRow>
            <DetailRow label="Peers">
              <span class="font-mono tabular-nums">{status.observe.peers.length}</span>
            </DetailRow>
          </dl>
        </Card.Content>
      </Card.Root>

      <Card.Root>
        <Card.Header>
          <Card.Title class="flex items-center gap-1.5">
            Divergence
            <InfoHint label="About divergence">
              <p>
                Whether this drive has more than one eligible head. More than one means the
                drive has diverged — never a claim about which branch is current.
              </p>
            </InfoHint>
          </Card.Title>
          <Card.Description>
            {#if divergence.kind === "diverged"}
              <Badge variant="destructive">Diverged</Badge>
            {:else if divergence.kind === "incomplete"}
              <Badge variant="outline">Incomplete — no claim</Badge>
            {:else}
              <Badge variant="outline">No divergence observed</Badge>
            {/if}
          </Card.Description>
        </Card.Header>
        <Card.Content class="flex flex-col gap-2 text-sm leading-relaxed">
          {#if divergence.kind === "diverged"}
            <p>
              This drive has diverged ({status.observe.head_classes.eligible} eligible heads).
              Each branch below names the device that authored it.
            </p>
            {#if divergence.branches.length > 0}
              <ul class="flex flex-col gap-1">
                {#each divergence.branches as branch (branch.snapshot)}
                  <li class="font-mono text-xs break-all tabular-nums">{branch.label}</li>
                {/each}
              </ul>
            {:else}
              <p class="text-muted-foreground">
                Branches not observed — the count arrived without rows. Refresh to re-read.
              </p>
            {/if}
            <p class="text-muted-foreground">
              What differs is not compared in this view — the on-demand comparison refreshes
              against the live heads with its own inspection budget.
            </p>
          {:else if divergence.kind === "incomplete"}
            <p>
              Head status is incomplete: {divergenceInput.pendingHeads} pending,
              {divergenceInput.unfetchableHeads} unfetchable. No divergence claim is made
              until every head is fetched.
            </p>
            {#if divergence.branches.length > 0}
              <p class="text-muted-foreground">Observed so far:</p>
              <ul class="flex flex-col gap-1">
                {#each divergence.branches as branch (branch.snapshot)}
                  <li class="font-mono text-xs break-all tabular-nums">{branch.label}</li>
                {/each}
              </ul>
            {/if}
          {:else}
            <p>No divergence observed (zero or one eligible head).</p>
          {/if}
        </Card.Content>
      </Card.Root>

      <div class="grid gap-4 lg:grid-cols-2">
        <Card.Root>
          <Card.Header>
            <Card.Title class="flex items-center gap-1.5">
              Drive activity
              <InfoHint label="About drive activity">
                <p>
                  The last reported loop state — whether it was paused and how many relays were
                  connected. Never "recent activity": pass counts include idle iterations.
                </p>
              </InfoHint>
            </Card.Title>
          </Card.Header>
          <Card.Content>
            <dl>
              <DetailRow label="Paused">
                {status.liveness.paused ? "Yes — the loop is not advancing" : "No"}
              </DetailRow>
              <DetailRow label="Relays">
                <span class="flex items-center gap-2">
                  <span class="h-1.5 w-16 overflow-hidden rounded-full bg-muted">
                    <span
                      class="block h-full rounded-full bg-primary transition-[width]"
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
              {#if status.liveness.paused}
                <Button
                  size="sm"
                  variant="outline"
                  disabled={pending || switchWorking}
                  onclick={() => void runSwitchOp("resume", onResume)}
                >
                  {#if switchWorking}
                    <Spinner data-icon="inline-start" />
                    Resuming…
                  {:else}
                    Resume sync
                  {/if}
                </Button>
              {:else}
                <Button
                  size="sm"
                  variant="outline"
                  disabled={pending || switchWorking}
                  onclick={() => void runSwitchOp("pause", onPause)}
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
            <p class="mt-2 text-xs leading-relaxed text-muted-foreground">
              Pausing defers network work and obligation discharge from the next pass. It never
              deletes drive data and never removes anything remotely — only this drive's loop.
            </p>
            {#if switchOutcome !== null}
              <p class="text-sm leading-relaxed">{switchOutcome}</p>
            {/if}
            {#if switchError !== null}
              <Alert.Root variant="destructive">
                <p>{switchError}</p>
              </Alert.Root>
            {/if}
          </Card.Content>
        </Card.Root>

        <Card.Root>
          <Card.Header>
            <Card.Title class="flex items-center gap-1.5">
              Drive data
              <InfoHint label="About drive data">
                <p>
                  Whether the served data is current for this device.
                  Current does not mean converged with peers: pending
                  heads can coexist with current data.
                </p>
              </InfoHint>
            </Card.Title>
          </Card.Header>
          <Card.Content>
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
      </div>

      <Card.Root>
        <Card.Header>
          <Card.Title class="flex items-center gap-1.5">
            Kept on this device
            <InfoHint label="About device storage">
              <p>
                What this device keeps locally for one path. Keeping holds bytes here; releasing
                returns them to remote-only. Releasing never deletes drive data and never removes
                anything remotely — only this device's copy.
              </p>
            </InfoHint>
          </Card.Title>
          <Card.Description>
            One path at a time. Every number below is the owner's terminal answer, never a
            prediction.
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

          <div class="flex flex-wrap items-center gap-2">
            <Button
              size="sm"
              variant="outline"
              disabled={pending || policyWorking}
              onclick={() => void runPolicyOp("pin", onPolicyPin)}
            >
              Keep here
            </Button>
            <Button
              size="sm"
              variant="outline"
              disabled={pending || policyWorking}
              onclick={() => void runPolicyOp("unpin", onPolicyUnpin)}
            >
              Stop keeping
            </Button>
            {#if !evictArmed}
              <Button
                size="sm"
                variant="outline"
                disabled={pending || policyWorking}
                onclick={() => {
                  evictArmed = true;
                }}
              >
                Release copy…
              </Button>
            {:else}
              <Button
                size="sm"
                variant="destructive"
                disabled={pending || policyWorking}
                onclick={() => void runPolicyOp("evict", onPolicyEvict)}
              >
                {#if policyWorking}
                  <Spinner data-icon="inline-start" />
                  Releasing…
                {:else}
                  Release this device's copy
                {/if}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                disabled={pending || policyWorking}
                onclick={() => {
                  evictArmed = false;
                }}
              >
                Cancel
              </Button>
            {/if}
          </div>
          {#if evictArmed}
            <p class="text-sm leading-relaxed text-muted-foreground">
              Releasing frees this device's bytes only. The drive's data stays replicated
              elsewhere; nothing is deleted and nothing remote is removed.
            </p>
          {/if}

          {#if policyOutcome !== null}
            <p class="text-sm leading-relaxed">{policyOutcome}</p>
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

  <!-- Diagnose: protocol vocabulary and counters stay behind this. -->
  <Collapsible.Root bind:open={showTechnical} class="mt-4">
    <Collapsible.Trigger>
      {#snippet child({ props })}
        <Button
          {...props}
          variant="ghost"
          size="sm"
          class="-ml-2 px-2 text-muted-foreground"
        >
          {showTechnical ? "Hide technical detail" : "Show technical detail"}
          <ChevronDownIcon
            data-icon="inline-end"
            class={cn("transition-transform", showTechnical && "rotate-180")}
          />
        </Button>
      {/snippet}
    </Collapsible.Trigger>
    <Collapsible.Content>
      <Card.Root class="mt-2">
        <Card.Header>
          <Card.Title>Technical detail</Card.Title>
          <Card.Description>Protocol vocabulary and the counters behind the sentence above.</Card.Description>
        </Card.Header>
        <Card.Content>
          <dl class="grid gap-x-10 md:grid-cols-2">
            <DetailRow label="Durability">
              <Badge variant="outline" class="font-mono text-[0.7rem]">{status.observe.durability}</Badge>
            </DetailRow>
            <DetailRow label="Converged">
              {#if status.observe.convergence.converged}
                <span class="text-ok">Yes</span>
              {:else}
                <span class="text-bad">
                  No — {status.observe.convergence.pending_heads} pending, {status.observe.convergence.unfetchable_heads} unfetchable
                </span>
              {/if}
            </DetailRow>
            <DetailRow label="Passes">
              <span class="font-mono tabular-nums">{status.liveness.passes}</span>
            </DetailRow>
            <DetailRow label="Relay stream">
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
            <DetailRow label="Published on last pass">
              {#if status.liveness.report === null}
                <span class="font-normal text-muted-foreground">No pass reported</span>
              {:else}
                {status.liveness.report.published ? "Published" : "Not published"}
              {/if}
            </DetailRow>
            <DetailRow label="Revision / generation">
              <span class="font-mono tabular-nums">
                {status.freshness.revision} / {status.freshness.generation}
              </span>
            </DetailRow>
            <DetailRow label="Tip epoch">
              {#if status.observe.tip === null}
                <span class="font-normal text-muted-foreground">None observed</span>
              {:else}
                <span class="font-mono tabular-nums">{status.observe.tip.epoch}</span>
              {/if}
            </DetailRow>
            <DetailRow label="Tip transition">
              <span class="font-mono text-xs">
                {status.observe.tip === null ? "—" : shortId(status.observe.tip.transition_id)}
              </span>
            </DetailRow>
            <DetailRow label="Held epochs">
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
            <DetailRow label="Pending work" hint={queueHint} hintLabel="About pending work">
              <span class="font-mono tabular-nums">
                {status.observe.queue.outbox} / {status.observe.queue.carries} / {status.observe.queue.fetch}
              </span>
            </DetailRow>
            <DetailRow label="Local files" hint={materializedHint} hintLabel="About local files">
              <span class="font-mono tabular-nums">
                {status.observe.materialization.pinned} / {status.observe.materialization.cached}
              </span>
            </DetailRow>
          </dl>
        </Card.Content>
      </Card.Root>
    </Collapsible.Content>
  </Collapsible.Root>

  <div class="mt-4">
    <ObservedNote observedAtMs={snapshot.observedAtMs} />
  </div>
{/if}
