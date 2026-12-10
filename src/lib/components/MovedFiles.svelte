<script lang="ts">
  import { api, pluralKey, type MoveBatch } from "$lib/api";
  import { t } from "$lib/i18n.svelte";
  import { chatState, notifyInvokeError } from "$lib/stores.svelte";
  import { Check, Undo2 } from "@lucide/svelte";

  let { threadId, messageId, batch }: { threadId: string; messageId: string; batch: MoveBatch } =
    $props();

  let working = $state(false);

  const left = $derived(batch.moves.filter((move) => move.left).length);
  const back = $derived(batch.moves.length - left);
  const count = (n: number) => ({ count: String(n) });

  async function undo() {
    if (working) return;
    working = true;
    try {
      const moved = await api.chatUndoMoves(threadId, messageId);
      chatState.messages = chatState.messages.map((message) =>
        message.id === messageId ? { ...message, moved } : message,
      );
    } catch (error) {
      notifyInvokeError(error);
    } finally {
      working = false;
    }
  }
</script>

<div class="flex flex-wrap items-center gap-x-1 gap-y-0.5 text-[12px] text-ink-soft" role="status">
  {#if batch.undone}
    {#if back > 0}
      <span class="min-w-0 break-words">{t(pluralKey("chat.movesUndone", back), count(back))}</span>
    {/if}
    {#if left > 0}
      <span class="min-w-0 break-words">{t(pluralKey("chat.movesLeft", left), count(left))}</span>
    {/if}
  {:else}
    <Check size={13} class="shrink-0 text-emerald-600 dark:text-emerald-400" aria-hidden="true" />
    <span class="min-w-0 break-words">
      {t(pluralKey("chat.moved", batch.moves.length), count(batch.moves.length))}
      {#if batch.moves.some((move) => move.keptBoth)}
        {t("chat.movesKeptBoth")}
      {/if}
    </span>
    <button
      type="button"
      class="btn-ghost shrink-0 !px-2 !py-1 !text-[11.5px] whitespace-nowrap"
      disabled={working}
      onclick={undo}
    >
      <Undo2 size={13} class="shrink-0" aria-hidden="true" />
      {t("chat.saveUndo")}
    </button>
  {/if}
</div>
