<script lang="ts">
  import type { Snippet } from "svelte";

  // `id` names the row's texts `{id}-title` and `{id}-help` for its control.
  let {
    id,
    title,
    help,
    children,
  }: { id: string; title: string; help?: string; children: Snippet } = $props();
</script>

<div class="flex flex-wrap items-center justify-between gap-x-6 gap-y-2 px-4 py-3">
  <div class="min-w-0 flex-1 basis-56">
    <p id="{id}-title" class="text-[13px] font-medium text-ink">{title}</p>
    {#if help}
      <p id="{id}-help" class="mt-0.5 text-[12px] leading-snug text-ink-soft">{help}</p>
    {/if}
  </div>
  <div class="flex shrink-0 items-center">
    {@render children()}
  </div>
</div>
