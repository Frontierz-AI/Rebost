<script lang="ts">
  import { api, invokeError, type DocumentTextWindow, type SourcePassage } from "$lib/api";
  import { sourceLocation } from "$lib/source-chips";
  import { t } from "$lib/i18n.svelte";
  import { notifyInvokeError } from "$lib/stores.svelte";
  import { isRecording, transcriptLines } from "$lib/recording";
  import AudioTranscript from "./AudioTranscript.svelte";
  import CopyActions from "./CopyActions.svelte";
  import DocumentPager from "./DocumentPager.svelte";
  import Markdown from "./Markdown.svelte";
  import Modal from "./Modal.svelte";
  import { sheetPanel } from "$lib/motion";
  import { X, ExternalLink, FileText, FolderOpen, FileAudio } from "@lucide/svelte";

  let { source, onClose }: { source: SourcePassage; onClose: () => void } = $props();

  let excerpt = $state<DocumentTextWindow | null>(null);
  let missing = $state<string | null>(null);
  let scrollEl = $state<HTMLDivElement | null>(null);

  function missingKey(error: unknown) {
    return invokeError(error) === "source-ambiguous"
      ? "documents.ambiguous"
      : "documents.unavailable";
  }

  $effect(() => {
    const passage = source;
    missing = null;
    excerpt = null;
    if (!passage.shelfId || !passage.documentId) {
      missing = "documents.unavailable";
      return;
    }
    let cancelled = false;
    api
      .documentText(passage.shelfId, passage.documentId, {
        page: passage.pageStart,
        section: passage.section,
        around: passage.anchor?.quote ?? passage.body,
        startChar: passage.anchor?.startChar,
        sourceHash: passage.anchor?.hash ?? "",
      })
      .then((window) => {
        if (!cancelled) excerpt = window;
      })
      .catch((error) => {
        if (!cancelled) missing = missingKey(error);
      });
    return () => {
      cancelled = true;
    };
  });

  const quote = $derived.by(() => {
    const text = source.anchor?.quote ?? "";
    if (!isRecording(source.path)) return text;
    return transcriptLines(text)
      .map((line) => line.words)
      .join(" ");
  });
  const audio = $derived(isRecording(excerpt?.path ?? source.path));
  const beginsWithQuote = $derived(
    !!quote &&
      !!excerpt &&
      !excerpt.versionChanged &&
      excerpt.text.startsWith(source.anchor?.quote ?? ""),
  );
  const context = $derived(
    beginsWithQuote && !audio
      ? excerpt!.text.slice(quote.length).trimStart()
      : (excerpt?.text ?? ""),
  );
  const location = $derived(sourceLocation(source));
</script>

<Modal class="items-end justify-end p-3 min-[900px]:p-5" aria-label={source.title} {onClose}>
  <div
    class="card flex max-h-full w-full max-w-[520px] flex-col overflow-hidden shadow-pop min-[900px]:max-h-[75%] dark:shadow-none"
    in:sheetPanel
  >
    <div class="flex items-start gap-3 border-b border-paper-line bg-paper-soft px-4 py-3">
      <span
        class="mt-0.5 rounded-md bg-navy-100 p-1.5 text-navy-700 dark:bg-white/10 dark:text-navy-200"
      >
        {#if audio}<FileAudio size={15} />{:else}<FileText size={15} />{/if}
      </span>
      <div class="min-w-0 flex-1">
        <p class="truncate text-[13px] font-semibold text-ink">{source.title}</p>
        {#if location}<p class="text-[12px] text-ink-soft">{location}</p>{/if}
        {#if source.writtenByRebost}<p class="text-[12px] text-ink-soft italic">
            {t("chat.writtenByRebostTitle")}
          </p>{/if}
      </div>
      {#if source.sid}<span
          class="rounded-md bg-navy-900 px-1.5 py-0.5 text-[10.5px] font-bold text-white"
        >
          {source.sid}
        </span>{/if}
      <button
        type="button"
        class="btn-ghost !p-1"
        onclick={onClose}
        aria-label={t("documents.close")}
      >
        <X size={15} />
      </button>
    </div>
    <div bind:this={scrollEl} class="min-h-0 flex-1 overflow-y-auto px-4 py-3">
      {#if quote && !(audio && beginsWithQuote)}
        <p class="mb-1 text-xs font-medium text-ink-soft">
          {t(source.sid ? "documents.citedPassage" : "lookup.inFiles")}
        </p>
        <blockquote
          class="mb-4 border-l-2 border-navy-500 bg-navy-50 p-3 text-sm break-words whitespace-pre-wrap select-text dark:bg-white/8"
        >
          <mark class="bg-transparent text-inherit">{quote}</mark>
        </blockquote>
      {/if}
      {#if excerpt}
        {#if excerpt.versionChanged}<p
            role="status"
            class="mb-3 text-sm text-amber-700 dark:text-amber-300"
          >
            {t(
              source.anchor?.hash === "" ? "documents.sourceUnverified" : "documents.sourceChanged",
            )}
          </p>{/if}
        {#if audio}
          {#key excerpt}
            <AudioTranscript
              {source}
              text={excerpt.text}
              playable={!excerpt.versionChanged && !!source.anchor?.hash}
            />
          {/key}
        {:else if context}
          <p class="mb-1 text-xs font-medium text-ink-soft">{t("documents.currentContext")}</p>
          <Markdown text={context} />
        {/if}
      {:else if missing}
        <p class="text-[13px] text-ink-soft">{t(missing)}</p>
      {:else}
        <p class="flex items-center gap-2 text-[13px] text-ink-soft">
          <span class="inline-block h-2 w-2 animate-pulse rounded-full bg-navy-500"></span>
          <span class="sr-only">{t("documents.loading")}</span>
        </p>
      {/if}
    </div>
    <div class="flex flex-col gap-2 border-t border-paper-line px-3 py-2.5">
      {#if excerpt && source.shelfId && source.documentId}
        <DocumentPager
          shelfId={source.shelfId}
          documentId={source.documentId}
          sourceHash={source.anchor?.hash ?? ""}
          {excerpt}
          onLoad={(next) => {
            excerpt = next;
            scrollEl?.scrollTo(0, 0);
          }}
          onError={(error) => {
            excerpt = null;
            missing = missingKey(error);
          }}
        />
      {/if}
      {#if excerpt?.text || source.anchor?.quote}
        <CopyActions text={excerpt?.text ?? source.anchor?.quote ?? ""} />
      {/if}
      {#if excerpt?.path}
        {const path = $derived(excerpt.path)}
        <div class="grid grid-cols-2 gap-1.5">
          <button
            type="button"
            class="btn-outline w-full !px-3 !py-1.5 !text-[12px] whitespace-normal"
            onclick={() => api.revealItem(path).catch(notifyInvokeError)}
          >
            <FolderOpen size={13} class="shrink-0" aria-hidden="true" />
            {t("documents.showInFolder")}
          </button>
          <button
            type="button"
            class="btn-outline w-full !px-3 !py-1.5 !text-[12px] whitespace-normal"
            onclick={() => api.openOriginal(path).catch(notifyInvokeError)}
          >
            <ExternalLink size={13} class="shrink-0" aria-hidden="true" />
            {t("documents.openOriginal")}
          </button>
        </div>
      {/if}
    </div>
  </div>
</Modal>
