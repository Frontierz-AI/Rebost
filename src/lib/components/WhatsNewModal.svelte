<script lang="ts">
  import { dialogPanel, overlay } from "$lib/motion";
  import { focusTrap } from "$lib/focus-trap";
  import { i18n, t } from "$lib/i18n.svelte";
  import { whatsNewItems } from "$lib/whats-new";

  let { line, onClose }: { line: string; onClose: () => void } = $props();

  const items = $derived(whatsNewItems(i18n.locale, line));
</script>

<div
  class="fixed inset-0 z-40 flex items-center justify-center bg-navy-950/25 p-6 dark:bg-black/50"
  role="dialog"
  aria-modal="true"
  aria-labelledby="whats-new-title"
  tabindex="-1"
  use:focusTrap
  transition:overlay
  onclick={(e) => e.target === e.currentTarget && onClose()}
  onkeydown={(e) => e.key === "Escape" && onClose()}
>
  <div class="card w-full max-w-[440px] shadow-pop dark:shadow-none" in:dialogPanel>
    <div class="px-5 pt-5 pb-4">
      <h2 id="whats-new-title" class="text-[16px] font-semibold text-ink">
        {t("whatsNew.title", { version: line })}
      </h2>
      <ul class="mt-3 space-y-2.5">
        {#each items as item (item.lead)}
          <li class="text-[13px] leading-relaxed text-ink-soft">
            <strong class="font-semibold text-ink">{item.lead}</strong>
            {item.body}
          </li>
        {/each}
      </ul>
    </div>
    <div class="flex justify-end border-t border-paper-line px-5 py-3">
      <button type="button" class="btn-primary" onclick={onClose}>
        {t("whatsNew.continue")}
      </button>
    </div>
  </div>
</div>
