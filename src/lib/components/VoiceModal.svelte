<script lang="ts">
  import { formatBytes, userFacingError } from "$lib/api";
  import { dialogPanel } from "$lib/motion";
  import { t } from "$lib/i18n.svelte";
  import { app, turnOnVoice } from "$lib/stores.svelte";
  import DownloadProgress from "./DownloadProgress.svelte";
  import Modal from "./Modal.svelte";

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

<Modal
  class="items-center justify-center p-6"
  aria-labelledby="voice-offer-title"
  onClose={() => finish(false)}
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
</Modal>
