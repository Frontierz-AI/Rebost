<script lang="ts">
  import { api, formatBytes, type VoiceView } from "$lib/api";
  import { APP_LOCALES, t } from "$lib/i18n.svelte";
  import {
    app,
    invalidateSettingsLoads,
    notifyInvokeError,
    offerVoice,
    turnOnVoice,
  } from "$lib/stores.svelte";
  import DownloadProgress from "./DownloadProgress.svelte";
  import SettingsGroup from "./SettingsGroup.svelte";
  import SettingsRow from "./SettingsRow.svelte";

  let { voice }: { voice: VoiceView } = $props();

  let busy = $state(false);
  const size = $derived(formatBytes(voice.sizeBytes));
  const download = $derived(app.downloads.voice);
  const downloading = $derived(!!download && !download.done && !download.error);
  // Whisper calls Norwegian "no".
  const language = $derived(voice.language === "no" ? "nb" : (voice.language ?? ""));

  const facts = [
    ["voice.labelLanguages", "voice.offerLanguages"],
    ["voice.labelPrivacy", "voice.offerPrivacy"],
    ["voice.labelMicrophone", "voice.offerMic"],
  ] as const;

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
      void offerVoice();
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

{#if !voice.supported}
  <SettingsGroup>
    <p class="px-4 py-3 text-[12.5px] leading-snug text-ink-soft">{t("voice.cpuUnsupported")}</p>
  </SettingsGroup>
{:else if app.settings?.policy?.modelsFolder}
  <SettingsGroup>
    <p class="px-4 py-3 text-[12.5px] leading-snug text-ink-soft">
      {t("policy.voiceUnavailable")}
    </p>
  </SettingsGroup>
{:else}
  <SettingsGroup>
    <SettingsRow id="voice-enabled" title={t("voice.enable")} help={t("voice.help", { size })}>
      <input
        name="voice-enabled"
        type="checkbox"
        role="switch"
        class="switch"
        aria-labelledby="voice-enabled-title"
        aria-describedby="voice-enabled-help"
        checked={voice.enabled}
        disabled={busy || downloading}
        onchange={(event) => toggle(event.currentTarget)}
      />
    </SettingsRow>
    {#if voice.enabled}
      <SettingsRow id="voice-language" title={t("voice.language")} help={t("voice.languageHelp")}>
        <span class="select-wrap w-auto min-w-[12rem]">
          <select
            name="voice-language"
            class="input select h-9 cursor-default py-0"
            aria-labelledby="voice-language-title"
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
      </SettingsRow>
    {/if}
  </SettingsGroup>

  <SettingsGroup title={t("voice.modelHeading")}>
    <SettingsRow
      id="voice-model"
      title={voice.modelName}
      help="{size} · OpenAI · MIT · {t(
        voice.installed ? 'voice.modelInstalled' : 'voice.modelPending',
      )}"
    >
      {#if voice.installed}
        <button type="button" class="btn-outline" onclick={remove} disabled={busy}>
          {t("voice.remove")}
        </button>
      {/if}
    </SettingsRow>
    {#if downloading && download}
      <div class="px-4 py-3"><DownloadProgress {download} cancelable /></div>
    {/if}
    <dl class="grid gap-3 px-4 py-3 text-[12px] leading-snug">
      {#each facts as [label, text] (label)}
        <div class="grid grid-cols-[7rem_1fr] gap-x-4">
          <dt class="font-medium text-ink">{t(label)}</dt>
          <dd class="text-ink-soft">{t(text)}</dd>
        </div>
      {/each}
    </dl>
  </SettingsGroup>
{/if}
