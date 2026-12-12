<script lang="ts">
  import { formatBytes, userFacingError } from "$lib/api";
  import { dialogPanel, overlay } from "$lib/motion";
  import { focusTrap } from "$lib/focus-trap";
  import { t } from "$lib/i18n.svelte";
  import { app, turnOnVoice } from "$lib/stores.svelte";
  import DownloadProgress from "./DownloadProgress.svelte";

  let { audio, finish }: { audio: boolean; finish: (ok: boolean) => void } = $props();
  const installed = $derived(!!app.settings?.voice.installed);
  let busy = $state(false);

  let error = $state("");
  const size = $derived(formatBytes(app.settings?.voice.sizeBytes));
  const download = $derived(app.downloads.voice);
  const downloading = $derived(!!download && !download.done && !download.error);

  async function start() {
    if (busy) return;
    busy = true;
    error = "";
    try {
      await turnOnVoice();
      finish(true);
    } catch (failure) {
      // A failed or cancelled download already has its own toast.
      if (!app.downloads.voice?.error) error = userFacingError(failure);
    } finally {
      busy = false;
    }
  }
</script>

<div
  class="fixed inset-0 z-40 flex items-center justify-center bg-navy-950/25 p-6 dark:bg-black/50"
  role="dialog"
  aria-modal="true"
  aria-labelledby="voice-offer-title"
  tabindex="-1"
  use:focusTrap
  transition:overlay
  onclick={(e) => e.target === e.currentTarget && finish(false)}
  onkeydown={(e) => e.key === "Escape" && finish(false)}
>
  <div
    class="card max-h-full w-full max-w-[440px] overflow-auto shadow-pop dark:shadow-none"
    in:dialogPanel
  >
    <div class="space-y-2.5 px-5 pt-5 pb-4 text-[13px] leading-relaxed text-ink-soft">
      <h2 id="voice-offer-title" class="text-[16px] font-semibold text-ink">
        {t(audio ? "recording.title" : "voice.offerTitle")}
      </h2>
      {#if audio}
        <p>{t("recording.privacy")}</p>
        {#if !installed}<p>{t("recording.download", { size })}</p>{/if}
      {:else}
        <p>{t("voice.offerDownload", { size })}</p>
        <p>{t("voice.offerPrivacy")}</p>
        <p>{t("voice.offerLanguages")}</p>
        <p>{t("voice.offerMic")}</p>
      {/if}
      {#if downloading && download}
        <div class="pt-1"><DownloadProgress {download} cancelable /></div>
      {/if}
      {#if error}<p role="alert" class="text-danger dark:text-red-400">{error}</p>{/if}
    </div>
    <div class="flex justify-end gap-2 border-t border-paper-line px-5 py-3">
      <button type="button" class="btn-ghost" onclick={() => finish(false)}>
        {t("voice.offerLater")}
      </button>
      <button type="button" class="btn-primary" onclick={start} disabled={downloading || busy}>
        {t(installed ? "voice.enable" : "voice.offerConfirm")}
      </button>
    </div>
  </div>
</div>
