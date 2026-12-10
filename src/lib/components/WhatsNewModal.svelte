<script lang="ts">
  import { api } from "$lib/api";
  import { dialogPanel, overlay } from "$lib/motion";
  import { focusTrap } from "$lib/focus-trap";
  import { i18n, t } from "$lib/i18n.svelte";
  import { notifyInvokeError } from "$lib/stores.svelte";
  import { lineVersion, publishedOn, whatsNewItems } from "$lib/whats-new";
  import icon from "../../assets/rebost-icon.png";

  let { line, onClose }: { line: string; onClose: () => void } = $props();

  const items = $derived(whatsNewItems(i18n.locale, line));
  const published = $derived.by(() => {
    const day = publishedOn(line);
    // No time zone, so the day is read in this computer's.
    return day
      ? new Intl.DateTimeFormat(i18n.locale, { dateStyle: "long" }).format(new Date(`${day}T00:00`))
      : "";
  });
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
  <div
    class="card flex max-h-full w-full max-w-[520px] flex-col overflow-hidden shadow-pop dark:shadow-none"
    in:dialogPanel
  >
    <header class="flex items-center gap-4 bg-navy-100 px-6 py-5 dark:bg-white/6">
      <img src={icon} alt="" class="size-12 shrink-0 rounded-[22%]" />
      <div class="min-w-0">
        <h2 id="whats-new-title" class="text-[18px] font-semibold text-ink">
          {t("whatsNew.title", { version: lineVersion(line) })}
        </h2>
        {#if published}
          <p class="mt-0.5 text-[12.5px] text-ink-soft">
            {t("whatsNew.published", { date: published })}
          </p>
        {/if}
      </div>
    </header>
    <ol role="list" class="min-h-0 overflow-y-auto px-6 py-5">
      {#each items as item (item.lead)}
        <li class="group relative pb-5 pl-6 last:pb-0">
          <span class="absolute top-1.5 left-0 size-2 rounded-full bg-navy-500" aria-hidden="true"
          ></span>
          <span
            class="absolute top-5 bottom-1 left-[3.5px] w-px bg-paper-line group-last:hidden"
            aria-hidden="true"
          ></span>
          <div class="flex flex-wrap items-center gap-2">
            <h3 class="text-[13.5px] font-semibold text-ink">{item.lead}</h3>
            <p
              class="rounded-full bg-navy-100 px-2 py-0.5 text-[11px] font-medium text-navy-800 dark:bg-white/10 dark:text-navy-200"
            >
              {t("whatsNew.new")}
            </p>
          </div>
          <p class="mt-1 text-[13px] leading-relaxed text-ink-soft">{item.body}</p>
        </li>
      {/each}
    </ol>
    <div class="flex items-center justify-between gap-3 border-t border-paper-line px-6 py-3">
      <button
        type="button"
        class="btn-ghost"
        onclick={() => api.openExternal("releases").catch(notifyInvokeError)}
      >
        {t("whatsNew.allChanges")}
      </button>
      <button type="button" class="btn-primary" onclick={onClose}>
        {t("whatsNew.continue")}
      </button>
    </div>
  </div>
</div>
