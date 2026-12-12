<script lang="ts">
  import type { DocumentMeta } from "$lib/api";
  import { t } from "$lib/i18n.svelte";
  import { startRecipe, chatState, fillDraft } from "$lib/stores.svelte";
  import { FileText, NotebookPen } from "@lucide/svelte";
  import SourcePanel from "./SourcePanel.svelte";

  let {
    doc,
    upload = false,
    primary = false,
  }: { doc: DocumentMeta; upload?: boolean; primary?: boolean } = $props();
  let open = $state(false);

  function minutes() {
    const prompt = t("recording.prompt", { name: doc.fileName });
    const selection = {
      minutes: true,
      shelfId: doc.shelfId,
      files: [{ id: doc.id, hash: doc.hash, name: doc.fileName }],
    };
    if (!upload) {
      startRecipe(prompt, selection);
      return;
    }
    const thread = chatState.activeThreadId;
    if (!thread || chatState.uploadShelf?.id !== doc.shelfId) return;
    const draft = chatState.draft.trim();
    chatState.selections[thread] = selection;
    if (draft.startsWith(prompt)) return;
    fillDraft(draft && draft !== doc.fileName ? prompt + "\n" + draft : prompt);
  }
</script>

<button
  type="button"
  class="btn-outline {primary ? '' : '!px-2 !py-1 !text-xs'}"
  onclick={() => (open = true)}
>
  <FileText size={13} aria-hidden="true" />{t("recording.read")}
</button>
<button
  type="button"
  class={primary ? "btn-primary" : "btn-outline !px-2 !py-1 !text-xs"}
  onclick={minutes}
>
  <NotebookPen size={13} aria-hidden="true" />{t("recording.minutes")}
</button>
{#if open}
  <SourcePanel
    source={{
      sid: "",
      shelfId: doc.shelfId,
      documentId: doc.id,
      path: doc.path,
      title: doc.fileName,
      score: 0,
      anchor: { hash: doc.hash, quote: "", startChar: 0 },
    }}
    onClose={() => (open = false)}
  />
{/if}
