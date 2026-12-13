<script lang="ts">
  import { Download, ExternalLink, FileCode, FilePlus, FileText, Undo2 } from "@lucide/svelte";
  import { api, SAVE_FORMATS, type StoredMessage, userFacingError } from "$lib/api";
  import { t } from "$lib/i18n.svelte";
  import { canSave, SAVE_FORMAT_LABEL_KEYS, suggestedFormat, withSaved } from "$lib/saved-doc";
  import { chatState, notify, notifyInvokeError } from "$lib/stores.svelte";

  let {
    threadId,
    message,
    shelfId,
    busy = false,
  }: {
    threadId: string;
    message: StoredMessage;
    shelfId: string | null;
    busy?: boolean;
  } = $props();

  let format = $derived(suggestedFormat(message));
  let working = $state(false);
  const saved = $derived(message.saved);
  const formatId = $derived("save-format-" + message.id);

  async function act(action: "create" | "open" | "export" | "undo") {
    if (working) return;
    const thread = threadId;
    const id = message.id;
    const exportNew = action === "create" && !shelfId;
    working = true;
    try {
      if (action === "open") return await api.chatOpenSaved(thread, id);
      if (action === "create" || action === "undo") {
        const updated =
          action === "create"
            ? await api.chatSaveMessage(thread, id, format)
            : await api.chatUndoSave(thread, id);
        if (chatState.activeThreadId === thread) {
          chatState.messages = withSaved(chatState.messages, id, updated);
        }
        if (updated.status !== "saved") return;
      }
      if ((action === "export" || exportNew) && (await api.chatExportSaved(thread, id))) {
        notify(t("chat.copySaved"));
      }
    } catch (error) {
      notifyInvokeError(error);
    } finally {
      working = false;
    }
  }
</script>

{#if saved?.status === "saved"}
  <div
    class="order-first flex w-full min-w-0 flex-wrap items-center gap-x-3 gap-y-1 rounded-xl border border-paper-line bg-paper-soft/60 p-2"
  >
    <button
      type="button"
      class="flex min-w-0 flex-1 basis-44 cursor-pointer items-center gap-2 rounded-lg px-1.5 py-1 text-left hover:bg-navy-100/60 dark:hover:bg-white/8"
      disabled={working}
      title={t("chat.doubleClickOpen")}
      aria-label={t("chat.saveOpen") + " " + saved.fileName}
      onclick={(event) => {
        if (event.detail === 0) void act("open");
      }}
      ondblclick={() => act("open")}
    >
      <span
        class="grid size-9 shrink-0 place-items-center rounded-lg border border-paper-line bg-surface text-navy-600 dark:text-navy-200"
      >
        {#if saved.format === "html"}
          <FileCode size={20} aria-hidden="true" />
        {:else}
          <FileText size={20} aria-hidden="true" />
        {/if}
      </span>
      <span class="min-w-0 select-none">
        <span class="block truncate text-[13px] font-medium text-ink" title={saved.fileName}>
          {saved.fileName}
        </span>
        <span class="block text-[11.5px] text-ink-soft">
          {saved.shelfId ? t("chat.onShelf") : t("chat.inConversation")}
          {#if saved.format === "html"}
            · {t("chat.doubleClickOpen")}{/if}
        </span>
      </span>
    </button>
    <div class="flex flex-wrap items-center gap-1">
      <button
        type="button"
        class="btn-outline !px-2.5 !py-1.5 !text-[12px]"
        onclick={() => act("open")}
        disabled={working}
      >
        <ExternalLink size={13} aria-hidden="true" />{t("chat.saveOpen")}
      </button>
      <button
        type="button"
        class="btn-ghost !px-2 !py-1.5 !text-[12px]"
        onclick={() => act("export")}
        disabled={working}
      >
        <Download size={14} aria-hidden="true" />{t("chat.saveAs")}
      </button>
      <button
        type="button"
        class="btn-ghost !p-2"
        title={t("chat.saveUndo")}
        aria-label={t("chat.saveUndo")}
        onclick={() => act("undo")}
        disabled={working}
      >
        <Undo2 size={14} aria-hidden="true" />
      </button>
    </div>
    <span class="sr-only" role="status">{t("chat.savedTo", { file: saved.fileName })}</span>
  </div>
{:else}
  {#if saved?.status === "failed"}
    <span role="status" class="text-[12px] text-rose-700 dark:text-rose-300">
      {userFacingError(saved.error?.startsWith("errors.") ? saved.error : "errors.saveFailed")}
    </span>
  {:else if saved?.status === "undone"}
    <span role="status" class="text-[12px] text-ink-soft">
      {t("chat.saveUndone", { file: saved.fileName })}
    </span>
  {/if}
  {#if canSave(message, busy)}
    <div class="flex min-w-0 flex-wrap items-center gap-1 text-ink-faint">
      <button
        type="button"
        class="btn-ghost shrink-0 !px-2 !py-1 !text-[11.5px] whitespace-nowrap"
        disabled={working}
        title={shelfId ? t("chat.saveToShelfTitle") : t("chat.saveAs")}
        onclick={() => act("create")}
      >
        <FilePlus size={13} aria-hidden="true" />
        {working ? t("chat.saving") : shelfId ? t("chat.saveToShelf") : t("chat.saveAs")}
      </button>
      <label class="sr-only" for={formatId}>{t("chat.saveFormat")}</label>
      <span class="select-wrap w-fit">
        <select
          id={formatId}
          class="input select !w-auto !py-0.5 !text-[11.5px]"
          bind:value={format}
          disabled={working}
        >
          {#each SAVE_FORMATS as choice (choice)}
            <option value={choice}>{t(SAVE_FORMAT_LABEL_KEYS[choice])}</option>
          {/each}
        </select>
      </span>
    </div>
  {/if}
{/if}
