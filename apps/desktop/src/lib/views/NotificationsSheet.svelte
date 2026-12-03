<!-- Notification center: a right-side sheet listing terminal
  provisioning verdicts (stored events) and live attention states
  (derived at render, never stored). Rows press to mark read and
  navigate to the surface that owns the full picture; Clear all
  empties into a receipt with Undo in the same slot. Read and clear
  state resets on reload — nothing here is saved or deleted
  anywhere. Title stays visible and the list scrolls, so the footer
  is always reachable. -->
<script lang="ts">
  import * as Sheet from "$lib/components/ui/sheet/index.js";
  import * as Tabs from "$lib/components/ui/tabs/index.js";
  import * as Empty from "$lib/components/ui/empty/index.js";
  import { Badge } from "$lib/components/ui/badge/index.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { cn } from "$lib/utils.js";
  import BellIcon from "@lucide/svelte/icons/bell";
  import type {
    NotificationEntry,
    NotificationView,
  } from "$lib/state/notifications.svelte.js";
  import type { StandingNotice } from "./format.js";
  import { formatObservedAge } from "./format.js";
  import ObservedNote from "./ObservedNote.svelte";

  interface Props {
    open: boolean;
    entries: NotificationEntry[];
    unreadCount: number;
    clearedCount: number | null;
    standing: StandingNotice[];
    observedAtMs: number | null;
    onMarkRead: (id: string) => void;
    onMarkAllRead: () => void;
    onClearAll: () => number;
    onUndoClear: () => void;
    onNavigate: (view: NotificationView, driveDir: string | null) => void;
    onOpenChange: (next: boolean) => void;
  }

  let {
    open,
    entries,
    unreadCount,
    clearedCount,
    standing,
    observedAtMs,
    onMarkRead,
    onMarkAllRead,
    onClearAll,
    onUndoClear,
    onNavigate,
    onOpenChange,
  }: Props = $props();

  type Tab = "all" | "results" | "attention";
  let tab = $state<Tab>("all");

  const results = $derived(entries.filter((entry) => entry.kind !== "attention"));
  const attentionCount = $derived(standing.length);

  // Polite status announcements: what each press did. The block
  // answers "Nothing to clear" where there is nothing to clear.
  // Entry ages render at open (and on every re-render): a
  // long-open sheet goes stale until the store changes. Accepted
  // for v0.4 — the stamp beside each row is the observation time,
  // never a live age claim.
  let announcement = $state<string | null>(null);

  function openEntry(entry: NotificationEntry): void {
    const wasRead = entry.read;
    onMarkRead(entry.id);
    announcement = wasRead ? `Opened: ${entry.title}.` : `Marked read and opened: ${entry.title}.`;
    onNavigate(entry.view, entry.driveDir);
  }

  function openStanding(): void {
    announcement = "Opened Status for the live state.";
    onNavigate("status", null);
  }

  function clear(): void {
    const count = onClearAll();
    announcement =
      count === 0 ? "Nothing to clear." : `Cleared ${count}.`;
  }

  function undo(): void {
    onUndoClear();
    announcement = "Restored the cleared notifications.";
  }
</script>

{#snippet entryRow(entry: NotificationEntry)}
  <button
    type="button"
    onclick={() => openEntry(entry)}
    class="flex w-full items-start gap-2.5 rounded-xl border border-border bg-card px-3 py-2.5 text-left hover:border-foreground/40 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
  >
    {#if !entry.read}
      <span class="mt-1.5 size-1.5 shrink-0 rounded-full bg-current" aria-hidden="true"></span>
    {:else}
      <span class="mt-1.5 size-1.5 shrink-0" aria-hidden="true"></span>
    {/if}
    <span class="min-w-0 flex-1">
      <span class="flex items-center gap-2">
        <span class={cn("truncate text-sm", !entry.read && "font-semibold")}>
          {entry.title}
        </span>
        {#if !entry.read}
          <span class="sr-only">Unread</span>
        {/if}
      </span>
      <span class="mt-0.5 block text-xs leading-relaxed break-words text-muted-foreground">
        {entry.detail}
      </span>
      <span class="mt-1 block text-xs text-muted-foreground">
        {formatObservedAge(entry.observedAtMs, Date.now())}
      </span>
    </span>
  </button>
{/snippet}

{#snippet standingRow(notice: StandingNotice)}
  <div class="flex w-full items-start gap-2.5 rounded-xl border border-primary/40 bg-primary/10 px-3 py-2.5">
    <span class="min-w-0 flex-1">
      <span class="flex items-center gap-2">
        <span class="truncate text-sm font-semibold">{notice.title}</span>
        <Badge variant="outline">Live state</Badge>
      </span>
      <span class="mt-0.5 block text-xs leading-relaxed break-words text-muted-foreground">
        {notice.detail}
      </span>
      <Button variant="link" size="sm" class="mt-1 h-auto p-0 text-xs" onclick={openStanding}>
        View in Status
      </Button>
    </span>
  </div>
{/snippet}

<Sheet.Root {open} onOpenChange={onOpenChange}>
  <Sheet.Content side="right" id="notification-center">
    <Sheet.Header>
      <Sheet.Title>Notifications</Sheet.Title>
      <Sheet.Description>
        Terminal verdicts and live states from this device's drives. Inline cards stay the
        record; this panel carries the verdict.
      </Sheet.Description>
    </Sheet.Header>
    <div class="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-4">
      <Tabs.Root value={tab} onValueChange={(value) => (tab = value as Tab)}>
        <Tabs.List aria-label="Filter notifications">
          <Tabs.Trigger value="all">All ({entries.length + attentionCount})</Tabs.Trigger>
          <Tabs.Trigger value="results">Results ({results.length})</Tabs.Trigger>
          <Tabs.Trigger value="attention">Attention ({attentionCount})</Tabs.Trigger>
        </Tabs.List>


        <Tabs.Content value="all" class="flex flex-col gap-2">
          {#if entries.length === 0 && standing.length === 0}
            <Empty.Root class="border border-dashed border-border bg-card/50 px-6 py-10">
              <Empty.Header>
                <Empty.Media variant="icon" class="size-10"><BellIcon class="size-5" /></Empty.Media>
                <Empty.Title>You are all caught up</Empty.Title>
                <Empty.Description>
                  Provisioning verdicts and states needing attention land here.
                </Empty.Description>
              </Empty.Header>
            </Empty.Root>
          {:else}
            {#each entries as entry (entry.id)}
              {@render entryRow(entry)}
            {/each}
            {#each standing as notice (notice.key)}
              {@render standingRow(notice)}
            {/each}
          {/if}
        </Tabs.Content>
        <Tabs.Content value="results" class="flex flex-col gap-2">
          {#if results.length === 0}
            <Empty.Root class="border border-dashed border-border bg-card/50 px-6 py-10">
              <Empty.Header>
                <Empty.Media variant="icon" class="size-10"><BellIcon class="size-5" /></Empty.Media>
                <Empty.Title>No verdicts yet</Empty.Title>
                <Empty.Description>
                  Completed and refused operations land here with their observation.
                </Empty.Description>
              </Empty.Header>
            </Empty.Root>
          {:else}
            {#each results as entry (entry.id)}
              {@render entryRow(entry)}
            {/each}
          {/if}
        </Tabs.Content>
        <Tabs.Content value="attention" class="flex flex-col gap-2">
          {#if standing.length === 0}
            <Empty.Root class="border border-dashed border-border bg-card/50 px-6 py-10">
              <Empty.Header>
                <Empty.Media variant="icon" class="size-10"><BellIcon class="size-5" /></Empty.Media>
                <Empty.Title>No live states</Empty.Title>
                <Empty.Description>
                  Divergence and other states needing attention land here, live from the last
                  Status read.
                </Empty.Description>
              </Empty.Header>
            </Empty.Root>
          {:else}
            {#each standing as notice (notice.key)}
              {@render standingRow(notice)}
            {/each}
          {/if}
        </Tabs.Content>
      </Tabs.Root>
      <div aria-live="polite" class="sr-only">{announcement ?? ""}</div>
      <ObservedNote observedAtMs={observedAtMs} />
    </div>
    <Sheet.Footer class="flex-row flex-wrap items-center gap-2">
      {#if clearedCount !== null}
        <p class="text-sm text-muted-foreground">Cleared {clearedCount}.</p>
        <Button
          variant="outline"
          size="sm"
          onclick={() => {
            undo();
          }}
        >
          Undo
        </Button>
      {:else}
        <Button
          variant="outline"
          size="sm"
          disabled={entries.length === 0}
          onclick={() => {
            if (unreadCount > 0) onMarkAllRead();
            announcement = unreadCount > 0 ? "Marked all read." : "Nothing to mark.";
          }}
        >
          Mark all read
        </Button>
        <Button variant="outline" size="sm" onclick={clear}>Clear all</Button>
      {/if}
    </Sheet.Footer>
  </Sheet.Content>
</Sheet.Root>
