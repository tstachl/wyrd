<!-- Row-level ⋯ menu: one trigger per row instead of three
button styles. Inline (no portal), so the mounted behavior tests
can open it — bits-ui dropdown and dialog content stays in comment
anchors under happy-dom. -->
<script lang="ts">
  import { Button } from "$lib/components/ui/button/index.js";
  import EllipsisIcon from "@lucide/svelte/icons/ellipsis";

  export interface RowMenuItem {
    label: string;
    danger?: boolean;
    disabled?: boolean;
    onclick: () => void;
  }

  interface Props {
    /** Accessible name, e.g. "Row actions for a1b2c3d4". */
    label: string;
    items: RowMenuItem[];
    disabled?: boolean;
    /** Open upward where the card edge would clip a downward menu (last table rows). */
    dropUp?: boolean;
  }

  let { label, items, disabled = false, dropUp = false }: Props = $props();
  let open = $state(false);

  function choose(item: RowMenuItem): void {
    if (item.disabled) return;
    open = false;
    item.onclick();
  }
</script>

<div class="relative inline-block">
  <Button
    variant="ghost"
    size="sm"
    aria-label={label}
    aria-haspopup="menu"
    aria-expanded={open}
    disabled={disabled}
    onclick={() => (open = !open)}
  >
    <EllipsisIcon />
  </Button>
  {#if open}
    <div
      role="menu"
      aria-label={label}
      tabindex={-1}
      class="absolute right-0 z-30 min-w-44 overflow-hidden rounded-md border border-border bg-card py-1 shadow-md {dropUp
        ? 'bottom-full mb-1'
        : 'top-full mt-1'}"
      onkeydown={(event) => {
        if (event.key === "Escape") open = false;
      }}
    >
      {#each items as item (item.label)}
        <button
          role="menuitem"
          disabled={item.disabled}
          onclick={() => choose(item)}
          class="flex w-full items-center px-3 py-1.5 text-left text-sm hover:bg-muted focus-visible:bg-muted focus-visible:outline-none disabled:opacity-50 {item.danger
            ? "text-destructive"
            : ""}"
        >
          {item.label}
        </button>
      {/each}
    </div>
  {/if}
</div>
