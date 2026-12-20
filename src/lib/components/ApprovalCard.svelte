<script module lang="ts">
  /** What the card and the live region say Chat is waiting for. */
  export function approvalTitle(request: Approval): string {
    return request.kind === "move"
      ? t("chat.reviewMoves", { count: request.moves.length, shelf: request.shelf })
      : t("chat.reviewOnline");
  }
</script>

<script lang="ts">
  import { api, type Approval } from "$lib/api";
  import { i18n, t } from "$lib/i18n.svelte";
  import { notifyInvokeError } from "$lib/stores.svelte";

  let { request }: { request: Approval } = $props();

  const title = $derived(approvalTitle(request));

  function answer(allowed: boolean) {
    api.chatApprove(request.id, allowed).catch(notifyInvokeError);
  }
</script>

<div
  class="mx-3 rounded-xl border border-paper-line bg-paper-soft p-3 min-[900px]:mx-6"
  role="region"
  aria-label={title}
>
  <p class="font-medium text-ink">{title}</p>
  {#if request.kind === "move"}
    <p class="mt-1 text-sm text-ink-soft">{t("chat.movesSafe")}</p>
    <ul class="my-2 max-h-40 space-y-0.5 overflow-auto text-sm break-all select-text">
      {#each request.moves as move (move.from)}
        <li>{move.from} → {move.to}</li>
      {/each}
    </ul>
    <div class="flex flex-wrap gap-2">
      <button class="btn-primary" onclick={() => answer(true)}>{t("chat.moveFiles")}</button>
      <button class="btn-ghost" onclick={() => answer(false)}>{t("chat.dontMove")}</button>
    </div>
  {:else}
    <p class="mt-1 text-sm text-ink-soft">
      {request.action === "search_web"
        ? t("chat.queryLeaves", { to: new Intl.ListFormat(i18n.locale).format(request.to ?? []) })
        : t("chat.urlLeaves")}
    </p>
    <pre
      class="my-2 max-h-40 overflow-auto text-sm break-all whitespace-pre-wrap select-text">{request.value}</pre>
    <div class="flex flex-wrap gap-2">
      <button class="btn-primary" onclick={() => answer(true)}>{t("chat.allowOnce")}</button>
      <button class="btn-ghost" onclick={() => answer(false)}>{t("chat.keepLocal")}</button>
    </div>
  {/if}
</div>
