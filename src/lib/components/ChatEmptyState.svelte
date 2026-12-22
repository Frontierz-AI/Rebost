<script lang="ts">
  import { api, type Recipe, type DocumentMeta } from "$lib/api";
  import { t } from "$lib/i18n.svelte";
  import {
    app,
    chatState,
    fillDraft,
    needsAiCopy,
    organizationAiMissing,
  } from "$lib/stores.svelte";
  import { NEW_THREAD } from "$lib/chat-reducer";
  import RecordingActions from "./RecordingActions.svelte";
  import { FileAudio, FileText } from "@lucide/svelte";
  import ConversationFace from "./ConversationFace.svelte";
  import mark from "../../assets/R.webp";

  let {
    avatarId = null,
    recording = null,
  }: { avatarId?: string | null; recording?: DocumentMeta | null } = $props();
  const selection = $derived(chatState.selections[chatState.activeThreadId ?? NEW_THREAD]);

  let recipes = $state<Recipe[]>([]);
  const hasModel = $derived(!!app.settings?.activeModel && !organizationAiMissing());

  $effect(() => {
    if (!hasModel || recording || selection) {
      recipes = [];
      return;
    }
    api
      .recipesList()
      .then((list) => (recipes = list))
      .catch(() => {
        recipes = [];
      });
  });

  const shown = $derived.by(() => {
    const hasShelf = !!chatState.selectedShelfId;
    const withShelf = recipes.filter((recipe) => recipe.needsShelf);
    const without = recipes.filter((recipe) => !recipe.needsShelf);
    const ordered = hasShelf ? [...withShelf, ...without] : without;
    return ordered.slice(0, 6);
  });
</script>

<div class="flex min-h-full flex-col items-center justify-center px-4 py-4 min-[900px]:px-8">
  {#if recording}
    {const progress = $derived(app.audioProgress[recording.id])}
    <span
      class="mb-4 rounded-2xl bg-navy-100 p-4 text-navy-800 dark:bg-white/10 dark:text-navy-200 [@media(max-height:600px)]:hidden"
    >
      <FileAudio size={32} aria-hidden="true" />
    </span>
    <h2 class="text-[19px] font-semibold text-ink" aria-live="polite">
      {t(recording.status === "ready" ? "recording.ready" : "recording.transcribing")}
    </h2>
    <p class="mt-1 mb-5 max-w-full truncate text-[13px] text-ink-soft">{recording.fileName}</p>
    {#if recording.status === "ready"}
      <div class="flex flex-wrap justify-center gap-2">
        <RecordingActions doc={recording} upload primary />
      </div>
      {#if selection?.minutes && hasModel}
        <p class="mt-4 max-w-md text-center text-[13px] text-ink-soft" role="status">
          {t("recording.hint")}
        </p>
      {/if}
    {:else if progress}
      <p class="text-[13px] text-ink-soft" role="status">
        {t("voice.readingAudio", progress)}
      </p>
    {/if}
  {:else if selection && hasModel}
    <h2 class="text-center text-[19px] font-semibold text-ink">
      {t(
        selection.minutes ? "recording.minutes" : selection.query ? "lookup.ask" : "lookup.askFile",
      )}
    </h2>
    <p class="mt-1 mb-4 max-w-md text-center text-[13px] text-ink-soft">
      {t(selection.minutes ? "recording.hint" : "lookup.hint")}
    </p>
    <ul class="max-w-full divide-y divide-paper-line text-[13px] text-ink">
      {#each selection.files as file (file.id)}
        <li title={file.name} class="flex items-center gap-2 py-2">
          {#if selection.minutes}<FileAudio size={15} aria-hidden="true" />{:else}<FileText
              size={15}
              aria-hidden="true"
            />{/if}
          <span class="max-w-[52ch] truncate">{file.name}</span>
        </li>
      {/each}
    </ul>
  {:else}
    {#if avatarId}
      <div class="mb-3">
        <ConversationFace {avatarId} size="hero" />
      </div>
    {:else}
      <img src={mark} alt="Rebost" class="mb-3 w-[100px] rounded-2xl" />
    {/if}
    {#if !hasModel}
      {const copy = $derived(needsAiCopy())}
      <h2 class="text-[19px] font-semibold text-ink">{t(copy.title)}</h2>
      <p id="composer-needs-ai" class="mt-1 mb-6 max-w-md text-center text-[13px] text-ink-soft">
        {t(copy.body)}
      </p>
      <button
        type="button"
        class="btn-amber focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-navy-800"
        onclick={() => (app.view = "settings")}
      >
        {t(copy.action)}
      </button>
    {:else}
      <h2 class="text-[19px] font-semibold text-ink">{t("chat.startTitle")}</h2>
      <p class="mt-1 mb-6 max-w-md text-center text-[13px] text-ink-soft">
        {t("chat.startBody")}
      </p>
    {/if}
    {#if hasModel && shown.length > 0}
      <div class="grid w-full max-w-xl grid-cols-1 gap-2 min-[900px]:grid-cols-2">
        {#each shown as recipe (recipe.id)}
          <button
            type="button"
            class="card px-3.5 py-3 text-left text-[12.5px] text-ink-soft hover:border-navy-300 hover:text-ink"
            onclick={() => fillDraft(recipe.prompt)}
          >
            {recipe.name}
          </button>
        {/each}
      </div>
    {:else if hasModel && recipes.length > 0 && !chatState.selectedShelfId && app.shelves.length > 0}
      <p class="max-w-md text-center text-[12.5px] text-ink-faint">
        {t("chat.chooseShelfForRecipes")}
      </p>
    {/if}
  {/if}
</div>
