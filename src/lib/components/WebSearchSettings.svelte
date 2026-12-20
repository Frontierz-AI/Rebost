<script lang="ts">
  import { api, type WebSearchChoice, type WebSearchView } from "$lib/api";
  import { t } from "$lib/i18n.svelte";
  import { app, invalidateSettingsLoads, notifyInvokeError } from "$lib/stores.svelte";
  import SettingsRow from "./SettingsRow.svelte";

  let { search }: { search: WebSearchView } = $props();

  // Brave and SearXNG take over once their key or address is saved.
  let provider = $derived(search.provider);
  let busy = $state(false);

  async function save(choice: WebSearchChoice) {
    busy = true;
    try {
      invalidateSettingsLoads();
      app.settings = await api.setWebSearch(choice);
      return true;
    } catch (error) {
      notifyInvokeError(error);
      return false;
    } finally {
      busy = false;
    }
  }

  function choose(next: WebSearchView["provider"]) {
    provider = next;
    if (next === "you") void save({ provider: "you" });
  }

  function submit(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
    event.preventDefault();
    const form = event.currentTarget;
    const value = String(new FormData(form).get("value"));
    if (provider === "searxng") void save({ provider: "searxng", url: value });
    // A saved key shows only as the placeholder.
    else void save({ provider: "brave", key: value }).then((saved) => saved && form.reset());
  }
</script>

<SettingsRow
  id="web-search"
  title={t("settings.searchProvider")}
  help={t("settings.searchProviderHelp")}
>
  <span class="select-wrap w-auto min-w-[12rem]">
    <select
      name="web-search"
      class="input select h-9 cursor-default py-0"
      aria-labelledby="web-search-title"
      aria-describedby="web-search-help"
      value={provider}
      disabled={busy}
      onchange={(event) => choose(event.currentTarget.value as WebSearchView["provider"])}
    >
      <option value="you">You.com</option>
      <option value="brave">Brave Search</option>
      <option value="searxng">SearXNG</option>
    </select>
    <svg
      viewBox="0 0 8 5"
      width="8"
      height="5"
      fill="none"
      class="pointer-events-none col-start-2 row-start-1 place-self-center text-ink-faint"
      aria-hidden="true"
    >
      <path d="M.5.5 4 4 7.5.5" stroke="currentcolor" stroke-linecap="round" />
    </svg>
  </span>
</SettingsRow>
{#if provider === "brave"}
  <SettingsRow id="brave-key" title={t("settings.braveKey")} help={t("settings.braveKeyHelp")}>
    <form class="flex gap-2" onsubmit={submit}>
      <input
        name="value"
        type="password"
        class="input h-9 w-52 py-0"
        autocomplete="off"
        spellcheck="false"
        required
        placeholder={search.provider === "brave" ? "••••••••" : ""}
        aria-labelledby="brave-key-title"
        aria-describedby="brave-key-help"
      />
      <button type="submit" class="btn-outline" disabled={busy}>{t("settings.save")}</button>
    </form>
  </SettingsRow>
{:else if provider === "searxng"}
  <SettingsRow
    id="searxng-url"
    title={t("settings.searxngUrl")}
    help={t("settings.searxngUrlHelp")}
  >
    <form class="flex gap-2" onsubmit={submit}>
      <input
        name="value"
        type="url"
        class="input h-9 w-52 py-0"
        autocomplete="off"
        spellcheck="false"
        required
        placeholder="http://localhost:8888"
        value={search.provider === "searxng" ? search.url : ""}
        aria-labelledby="searxng-url-title"
        aria-describedby="searxng-url-help"
      />
      <button type="submit" class="btn-outline" disabled={busy}>{t("settings.save")}</button>
    </form>
  </SettingsRow>
{/if}
