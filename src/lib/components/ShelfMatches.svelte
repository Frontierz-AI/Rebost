<script lang="ts">
  import { api, type DocumentMeta, type ShelfHit, type SourcePassage } from "$lib/api";
  import { t } from "$lib/i18n.svelte";
  import { fileLabels } from "$lib/file-labels";
  import { isRecording } from "$lib/recording";
  import { sourceLocation } from "$lib/source-chips";
  import { startRecipe } from "$lib/stores.svelte";
  import { FileSearch, MessageCircle } from "@lucide/svelte";
  import SourcePanel from "./SourcePanel.svelte";

  let {
    shelfId,
    query,
    documents,
    filtered,
    hasFileNames,
    onClear,
  }: {
    shelfId: string;
    query: string;
    documents: DocumentMeta[];
    filtered: boolean;
    hasFileNames: boolean;
    onClear: () => void;
  } = $props();

  let hits = $state<ShelfHit[]>([]);
  let more = $state(false);
  let pending = $state(true);
  let failed = $state(false);
  let opened = $state<SourcePassage | null>(null);
  const names = $derived(fileLabels(documents));

  $effect(() => {
    const id = shelfId;
    const search = query;
    const restrict = filtered;
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout>;
    let queued = false;
    let busy = false;
    pending = true;
    failed = false;
    hits = [];
    opened = null;
    // Keep an active search responsive while an import keeps publishing batches.
    function schedule() {
      queued = true;
      if (busy) return;
      busy = true;
      timer = setTimeout(async () => {
        queued = false;
        try {
          const results = await api.shelfSearch(
            id,
            search,
            restrict ? documents.map((doc) => doc.id) : null,
          );
          if (!cancelled) {
            ({ hits, more } = results);
            failed = false;
          }
        } catch {
          if (!cancelled) failed = true;
        } finally {
          busy = false;
          if (!cancelled) {
            pending = false;
            if (queued) schedule();
          }
        }
      }, 160);
    }
    $effect(() => {
      void documents;
      schedule();
    });
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  });

  function ask() {
    const files = new Map(
      hits.map(({ source }) => [
        source.documentId,
        {
          id: source.documentId,
          hash: source.anchor!.hash,
          name: names.get(source.documentId) ?? source.title,
        },
      ]),
    );
    startRecipe(t("lookup.prompt", { query }), { shelfId, query, files: [...files.values()] });
  }
</script>

<section
  class="border-b border-paper-line px-4 py-3 min-[900px]:px-8"
  aria-busy={pending}
  aria-label={t("lookup.inFiles")}
>
  <div class="flex flex-wrap items-center justify-between gap-2">
    <h2 class="flex items-center gap-2 text-[13px] font-semibold text-ink">
      <FileSearch size={14} aria-hidden="true" />{t("lookup.inFiles")}
      {#if hits.length && !failed}<span class="font-normal text-ink-soft tabular-nums">
          · {hits.length}{more ? "+" : ""}
        </span>{/if}
    </h2>
    {#if hits.length && !failed}
      <button type="button" class="btn-outline !text-xs" onclick={ask}>
        <MessageCircle size={14} aria-hidden="true" />{t("lookup.ask")}
      </button>
    {/if}
  </div>
  {#if pending || failed || !hits.length}
    <p role="status" class="mt-2 text-[13px] text-ink-soft">
      {t(pending ? "chat.searching" : failed ? "errors.fallback" : "lookup.empty")}
    </p>
    {#if !pending && !filtered && !hasFileNames}
      <button type="button" class="btn-ghost mt-2" onclick={onClear}>
        {t("shelves.clearFilters")}
      </button>
    {/if}
  {:else}
    <ul class="mt-1 divide-y divide-paper-line">
      {#each hits as { source, snippet }}
        {const location = $derived(sourceLocation(source))}
        <li>
          <button
            type="button"
            class="block w-full rounded-md px-2 py-2 text-left hover:bg-paper-soft"
            onclick={() => (opened = source)}
          >
            <span class="block truncate text-[13px] font-medium text-ink" title={source.path}>
              {names.get(source.documentId) ?? source.title}
              {#if location}<span class="font-normal text-ink-soft"> · {location}</span>{/if}
            </span>
            <span class="block text-[13px] leading-relaxed break-words text-ink-soft">
              {#each snippet as part}{#if part.mark}<mark
                    class="rounded-sm bg-amber-100 text-amber-950 dark:bg-amber-300/25 dark:text-amber-100"
                  >
                    {part.text}
                  </mark>{:else}{isRecording(source.path)
                    ? part.text.replace(/## \d+(?::\d\d){1,2}\s*/g, " ")
                    : part.text}{/if}{/each}
            </span>
          </button>
        </li>
      {/each}
    </ul>
    {#if more}
      <p class="mt-1 px-2 text-xs text-ink-soft">{t("lookup.more")}</p>
    {/if}
  {/if}
</section>
{#if opened}
  <SourcePanel source={opened} onClose={() => (opened = null)} />
{/if}
