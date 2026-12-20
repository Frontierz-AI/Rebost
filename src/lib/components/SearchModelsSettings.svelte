<script lang="ts">
  import { api, formatBytes, type SearchView } from "$lib/api";
  import { t } from "$lib/i18n.svelte";
  import { app, invalidateSettingsLoads, notifyInvokeError } from "$lib/stores.svelte";
  import DownloadProgress from "./DownloadProgress.svelte";
  import SettingsGroup from "./SettingsGroup.svelte";
  import SettingsRow from "./SettingsRow.svelte";

  let { search }: { search: SearchView } = $props();

  // The two files download one after the other.
  const downloads = $derived([app.downloads["search-embedder"], app.downloads["search-reranker"]]);
  const download = $derived(downloads.find((d) => d && !d.done && !d.error));
  let busy = $state(false);

  async function change(install: boolean) {
    busy = true;
    try {
      invalidateSettingsLoads();
      app.settings = await (install ? api.searchModelsInstall() : api.searchModelsRemove());
    } catch (error) {
      // A failed or cancelled download already has its own toast.
      if (!downloads.some((d) => d?.error)) notifyInvokeError(error);
    } finally {
      busy = false;
    }
  }
</script>

{#if app.settings?.policy?.modelsFolder}
  <SettingsGroup>
    <p class="px-4 py-3 text-[12.5px] leading-snug text-ink-soft">
      {t("policy.searchUnavailable")}
    </p>
  </SettingsGroup>
{:else}
  <SettingsGroup>
    <SettingsRow
      id="search-models"
      title={t("search.title")}
      help={t("search.help", { size: formatBytes(search.sizeBytes) })}
    >
      <button
        type="button"
        class="btn-outline"
        onclick={() => change(!search.installed)}
        disabled={busy || !!download}
      >
        {t(search.installed ? "search.remove" : "search.download")}
      </button>
    </SettingsRow>
    {#if download}
      <div class="px-4 py-3"><DownloadProgress {download} cancelable /></div>
    {/if}
    <p class="px-4 py-3 text-[12px] leading-snug text-ink-soft">
      EmbeddingGemma 300M · Google · Gemma Terms of Use<br />
      Qwen3 Reranker 0.6B · Qwen · Apache 2.0<br />
      {t(search.installed ? "search.installed" : "search.pending")}
    </p>
  </SettingsGroup>
{/if}
