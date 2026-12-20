<script lang="ts">
  import { api, formatBytes, type OcrLanguage, type OcrView } from "$lib/api";
  import { i18n, t } from "$lib/i18n.svelte";
  import { app, invalidateSettingsLoads, notify, notifyInvokeError } from "$lib/stores.svelte";
  import DownloadProgress from "./DownloadProgress.svelte";
  import SettingsGroup from "./SettingsGroup.svelte";
  import SettingsRow from "./SettingsRow.svelte";

  let { ocr }: { ocr: OcrView } = $props();

  let busy = $state(false);
  // Scans read before a language was added may read better with it.
  let added = $state(false);

  const name = (tag: string) => t(`locale.name_${tag}`);
  const languages = $derived(
    [...ocr.languages].sort((a, b) => name(a.tag).localeCompare(name(b.tag), i18n.locale)),
  );
  const addable = $derived(languages.filter((language) => !language.installed));
  const download = $derived(
    Object.values(app.downloads).find((d) => d.kind === "ocr" && !d.done && !d.error),
  );

  async function run(action: () => Promise<void>) {
    busy = true;
    try {
      await action();
    } catch (error) {
      notifyInvokeError(error);
    } finally {
      busy = false;
    }
  }

  async function add(select: HTMLSelectElement) {
    const code = select.value;
    select.value = "";
    busy = true;
    try {
      invalidateSettingsLoads();
      app.settings = await api.ocrAddLanguage(code);
      added = true;
    } catch (error) {
      // A failed or cancelled download already has its own toast.
      if (!app.downloads[`ocr:${code}`]?.error) notifyInvokeError(error);
    } finally {
      busy = false;
    }
  }

  function remove(language: OcrLanguage) {
    void run(async () => {
      invalidateSettingsLoads();
      app.settings = await api.ocrRemoveLanguage(language.code);
    });
  }

  function readAgain() {
    void run(async () => {
      await api.ocrReadScansAgain();
      added = false;
      notify(t("ocr.rereadStarted"));
    });
  }
</script>

<SettingsGroup title={t("ocr.heading")}>
  {#each languages.filter((language) => language.installed) as language (language.code)}
    <SettingsRow
      id="ocr-{language.code}"
      title={name(language.tag)}
      help={language.bundled ? t("ocr.included") : formatBytes(language.sizeBytes)}
    >
      {#if !language.bundled}
        <button
          type="button"
          class="btn-outline"
          aria-describedby="ocr-{language.code}-title"
          onclick={() => remove(language)}
          disabled={busy}
        >
          {t("ocr.remove")}
        </button>
      {/if}
    </SettingsRow>
  {/each}
  {#if addable.length}
    <SettingsRow id="ocr-add" title={t("ocr.add")} help={t("ocr.addHelp")}>
      <span class="select-wrap w-auto min-w-[12rem]">
        <select
          name="ocr-add"
          class="input select h-9 cursor-default py-0"
          aria-labelledby="ocr-add-title"
          aria-describedby="ocr-add-help"
          disabled={busy}
          onchange={(event) => void add(event.currentTarget)}
        >
          <option value="">{t("ocr.choose")}</option>
          {#each addable as language (language.code)}
            <option value={language.code}>
              {name(language.tag)} · {formatBytes(language.sizeBytes)}
            </option>
          {/each}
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
  {/if}
  {#if download}
    <div class="px-4 py-3">
      <DownloadProgress download={{ ...download, name: name(download.name) }} cancelable />
    </div>
  {/if}
  {#if added && ocr.scans > 0}
    <SettingsRow id="ocr-reread" title={t("ocr.reread")} help={t("ocr.rereadHelp")}>
      <button type="button" class="btn-outline" onclick={readAgain} disabled={busy}>
        {t("ocr.rereadButton")}
      </button>
    </SettingsRow>
  {/if}
</SettingsGroup>
