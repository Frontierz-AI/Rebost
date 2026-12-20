<script lang="ts">
  import { api, type DocumentTextWindow } from "$lib/api";
  import { t } from "$lib/i18n.svelte";

  let {
    shelfId,
    documentId,
    sourceHash,
    excerpt,
    onLoad,
    onError,
  }: {
    shelfId: string;
    documentId: string;
    /** The indexed version of the file a cited passage came from. */
    sourceHash?: string;
    /** The window of the file's text on screen. */
    excerpt: DocumentTextWindow;
    onLoad: (excerpt: DocumentTextWindow) => void;
    onError: (error: unknown) => void;
  } = $props();

  const hasBefore = $derived(excerpt.startChar > 0);
  const hasAfter = $derived(excerpt.endChar < excerpt.totalChars);
  let paging = $state(false);
  // The panel closes the text, or turns to another file, by unmounting the
  // pager; a page that lands afterwards is dropped.
  let gone = false;
  $effect(() => () => {
    gone = true;
  });

  async function load(startChar: number) {
    paging = true;
    try {
      const next = await api.documentText(shelfId, documentId, { startChar, sourceHash });
      if (!gone) onLoad(next);
    } catch (error) {
      if (!gone) onError(error);
    } finally {
      paging = false;
    }
  }
</script>

{#if hasBefore || hasAfter}
  <div class="flex items-center justify-between gap-2">
    <p class="text-[12px] text-ink-soft">{t("documents.partOfFile")}</p>
    <div class="flex gap-1">
      <button
        type="button"
        class="btn-ghost !py-1 !text-[11.5px]"
        disabled={!hasBefore || paging}
        onclick={() => load(Math.max(0, excerpt.startChar - excerpt.windowChars))}
      >
        {t("documents.earlier")}
      </button>
      <button
        type="button"
        class="btn-ghost !py-1 !text-[11.5px]"
        disabled={!hasAfter || paging}
        onclick={() => load(excerpt.endChar)}
      >
        {t("documents.later")}
      </button>
    </div>
  </div>
{/if}
