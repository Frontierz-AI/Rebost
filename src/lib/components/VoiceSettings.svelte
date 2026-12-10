<script lang="ts">
  import { api, formatBytes, type VoiceView } from "$lib/api";
  import { APP_LOCALES, t } from "$lib/i18n.svelte";
  import { app, invalidateSettingsLoads, notifyInvokeError, turnOnVoice } from "$lib/stores.svelte";
  import DownloadProgress from "./DownloadProgress.svelte";

  let { voice }: { voice: VoiceView } = $props();

  let busy = $state(false);
  const size = $derived(formatBytes(voice.sizeBytes));
  const download = $derived(app.downloads.voice);
  const downloading = $derived(!!download && !download.done && !download.error);
  // Whisper calls Norwegian "no".
  const language = $derived(voice.language === "no" ? "nb" : (voice.language ?? ""));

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

  function toggle(box: HTMLInputElement) {
    const on = box.checked;
    // The box shows what is true; the download asks first.
    box.checked = voice.enabled;
    if (on && !voice.installed) {
      app.voiceOffer = true;
      return;
    }
    void run(async () => {
      if (on) await turnOnVoice();
      else app.settings = await api.voiceTurnOff();
    });
  }

  function remove() {
    void run(async () => {
      invalidateSettingsLoads();
      app.settings = await api.voiceRemove();
    });
  }

  function setLanguage(code: string) {
    const whisper = code === "nb" ? "no" : code || null;
    void run(async () => {
      await api.voiceSetLanguage(whisper);
      if (app.settings) app.settings.voice.language = whisper;
    });
  }
</script>

<section class="card mb-6 px-4 py-5 min-[900px]:px-6">
  <h2 class="mb-2 text-[15px] font-semibold text-ink">{t("voice.heading")}</h2>
  {#if !voice.supported}
    <p class="text-[12.5px] leading-snug text-ink-soft">{t("voice.cpuUnsupported")}</p>
  {:else}
    <label class="flex cursor-default items-start gap-3" for="voice-enabled">
      <input
        id="voice-enabled"
        name="voice-enabled"
        type="checkbox"
        aria-describedby="voice-help"
        class="mt-1 size-4 shrink-0 rounded border-paper-line accent-navy-500 focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-navy-800"
        checked={voice.enabled}
        disabled={busy || downloading}
        onchange={(event) => toggle(event.currentTarget)}
      />
      <span>
        <span class="text-[13.5px] font-medium text-ink">{t("voice.enable")}</span>
        <p id="voice-help" class="mt-1 text-[12.5px] leading-snug text-ink-soft">
          {t("voice.help", { size })}
        </p>
      </span>
    </label>
    {#if downloading && download}
      <div class="mt-4"><DownloadProgress {download} cancelable /></div>
    {/if}
    {#if voice.installed}
      <div class="mt-4 flex flex-wrap items-center justify-between gap-3">
        <p class="min-w-0 flex-1 text-[12.5px] text-ink-soft">
          {t("voice.ready", { name: voice.modelName, size })}
        </p>
        <button
          type="button"
          class="btn-outline !py-1.5 !text-[12.5px]"
          onclick={remove}
          disabled={busy}
        >
          {t("voice.remove")}
        </button>
      </div>
    {/if}
    {#if voice.enabled}
      <div class="mt-4 flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
        <div class="min-w-0 flex-1 basis-64">
          <label for="voice-language" class="text-[13.5px] font-medium text-ink">
            {t("voice.language")}
          </label>
          <p id="voice-language-help" class="mt-0.5 text-[12.5px] leading-snug text-ink-soft">
            {t("voice.languageHelp")}
          </p>
        </div>
        <span class="select-wrap w-auto min-w-[12rem] shrink-0">
          <select
            id="voice-language"
            name="voice-language"
            class="input select h-9 cursor-default py-0"
            aria-describedby="voice-language-help"
            value={language}
            disabled={busy}
            onchange={(event) => setLanguage(event.currentTarget.value)}
          >
            <option value="">{t("voice.languageAuto")}</option>
            {#each APP_LOCALES as code (code)}
              <option value={code}>{t(`locale.${code}`)}</option>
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
      </div>
    {/if}
  {/if}
</section>
