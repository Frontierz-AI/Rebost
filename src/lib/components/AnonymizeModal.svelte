<script lang="ts">
  import { onMount } from "svelte";
  import { api, type AnonymizePreview, type DocumentMeta } from "$lib/api";
  import { t } from "$lib/i18n.svelte";
  import { dialogPanel } from "$lib/motion";
  import { SAVE_FORMAT_LABEL_KEYS } from "$lib/saved-doc";
  import { notify, notifyInvokeError } from "$lib/stores.svelte";
  import { TriangleAlert } from "@lucide/svelte";
  import Modal from "./Modal.svelte";

  let { doc, onClose }: { doc: DocumentMeta; onClose: () => void } = $props();

  const FORMATS = ["docx", "md"] as const;

  let preview = $state<AnonymizePreview | null>(null);
  /** Items that keep their original text in the copy. */
  let off = $state<number[]>([]);
  let format = $state<(typeof FORMATS)[number]>("docx");
  let saving = $state(false);

  onMount(() => {
    api.documentAnonymizePreview(doc.shelfId, doc.id).then(
      (loaded) => (preview = loaded),
      (error) => {
        notifyInvokeError(error);
        onClose();
      },
    );
  });

  function toggle(item: number, replaced: boolean) {
    off = replaced ? off.filter((other) => other !== item) : [...off, item];
  }

  async function save() {
    if (!preview) return;
    saving = true;
    try {
      const file = await api.documentAnonymizeSave(doc.shelfId, doc.id, preview.hash, off, format);
      notify(t("anonymize.saved", { file }));
      onClose();
    } catch (error) {
      notifyInvokeError(error);
      saving = false;
    }
  }
</script>

<Modal
  class="items-center justify-center p-6"
  aria-labelledby="anonymize-title"
  aria-busy={!preview || saving}
  {onClose}
>
  <div
    class="card flex max-h-full w-full max-w-[760px] flex-col overflow-hidden shadow-pop dark:shadow-none"
    in:dialogPanel
  >
    <div class="border-b border-paper-line px-5 pt-5 pb-4">
      <h2 id="anonymize-title" class="text-[16px] font-semibold text-ink">
        {t("anonymize.title")}
      </h2>
      <p class="mt-0.5 truncate text-[12px] text-ink-faint" title={doc.fileName}>
        {doc.fileName}
      </p>
      <p
        class="mt-3 flex items-start gap-2 rounded-lg border border-amber-350/70 bg-amber-350/10 px-3 py-2 text-[12.5px] leading-snug text-ink-soft dark:border-amber-350/30"
      >
        <TriangleAlert
          size={15}
          class="mt-px shrink-0 text-amber-550 dark:text-amber-350"
          aria-hidden="true"
        />
        {t("anonymize.warning")}
      </p>
    </div>

    {#if preview}
      <div class="flex min-h-0 flex-1 flex-col sm:flex-row">
        <fieldset
          class="min-h-0 shrink-0 overflow-y-auto border-b border-paper-line px-5 py-3 sm:w-[260px] sm:border-r sm:border-b-0"
        >
          <legend class="label float-left mb-1.5 w-full">{t("anonymize.replace")}</legend>
          {#each preview.items as entry, index (index)}
            <label class="flex items-start gap-2 py-1 text-[12.5px]">
              <input
                type="checkbox"
                class="mt-0.5"
                checked={!off.includes(index)}
                disabled={saving}
                onchange={(event) => toggle(index, event.currentTarget.checked)}
              />
              <span class="min-w-0">
                <span class="block break-words text-ink">{entry.value}</span>
                <span class="block text-[11.5px] text-ink-faint">
                  {entry.placeholder} · {t("anonymize.times", { count: entry.count })}
                </span>
              </span>
            </label>
          {/each}
        </fieldset>
        <section class="flex min-h-0 flex-1 flex-col px-5 py-3" aria-labelledby="anonymize-preview">
          <h3 id="anonymize-preview" class="label mb-1.5">{t("anonymize.preview")}</h3>
          <pre
            class="min-h-0 flex-1 overflow-y-auto font-sans text-[12.5px] leading-relaxed break-words whitespace-pre-wrap text-ink-soft">{#each preview.pieces as piece, index (index)}{#if piece.item === undefined}{piece.text}{:else if off.includes(piece.item)}<span
                  class="text-ink">{piece.text}</span
                >{:else}<mark class="rounded-[3px] bg-navy-500/25 px-px text-ink"
                  >{preview.items[piece.item]?.placeholder}</mark
                >{/if}{/each}</pre>
        </section>
      </div>
    {:else}
      <p class="px-5 py-6 text-[12.5px] text-ink-faint">{t("documents.loading")}</p>
    {/if}

    <div class="flex flex-wrap items-center justify-end gap-2 border-t border-paper-line px-5 py-3">
      <label class="sr-only" for="anonymize-format">{t("chat.saveFormat")}</label>
      <span class="select-wrap mr-auto w-fit">
        <select
          id="anonymize-format"
          class="input select !w-auto"
          bind:value={format}
          disabled={saving}
        >
          {#each FORMATS as choice (choice)}
            <option value={choice}>{t(SAVE_FORMAT_LABEL_KEYS[choice])}</option>
          {/each}
        </select>
      </span>
      <button type="button" class="btn-outline" onclick={onClose} disabled={saving}>
        {t("dialog.cancel")}
      </button>
      <button type="button" class="btn-primary" onclick={save} disabled={!preview || saving}>
        {saving ? t("chat.saving") : t("anonymize.save")}
      </button>
    </div>
  </div>
</Modal>
