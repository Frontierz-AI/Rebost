<script lang="ts">
  import type { Snippet } from "svelte";

  let { title, children }: { title?: string; children: Snippet } = $props();
</script>

<section class="mb-6">
  {#if title}
    <h3 class="mb-2 px-1 text-[12px] font-semibold text-ink-soft">{title}</h3>
  {/if}
  <div class="card divide-y divide-paper-line">
    {@render children()}
  </div>
</section>
