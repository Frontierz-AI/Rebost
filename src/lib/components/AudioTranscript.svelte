<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { Play } from "@lucide/svelte";
  import { api, type SourcePassage } from "$lib/api";
  import { t } from "$lib/i18n.svelte";
  import { cueMillis, transcriptLines } from "$lib/recording";
  import { notifyInvokeError } from "$lib/stores.svelte";

  let { source, text, playable }: { source: SourcePassage; text: string; playable: boolean } =
    $props();
  const lines = $derived(transcriptLines(text));
  const cue = $derived(source.section && cueMillis(source.section) !== null ? source.section : "");
  let clip = $state("");
  let playing = $state("");
  let player = $state<HTMLAudioElement>();
  let transcript: HTMLDivElement;
  let request = 0;

  onMount(() => {
    transcript.querySelector('[aria-current="time"]')?.scrollIntoView?.({ block: "nearest" });
  });

  function stop() {
    ++request;
    player?.pause();
    if (clip) URL.revokeObjectURL(clip);
    clip = "";
  }
  onDestroy(stop);

  async function listen(time: string) {
    const at = cueMillis(time);
    if (!playable || !source.anchor?.hash || at === null) return;
    stop();
    const id = request;
    playing = time;
    try {
      const wav = await api.recordingClip(
        source.shelfId,
        source.documentId,
        source.anchor.hash,
        at,
      );
      if (id !== request) return;
      clip = URL.createObjectURL(new Blob([wav], { type: "audio/wav" }));
      await tick();
      if (id === request) await player?.play();
    } catch (error) {
      // If the webview requires another gesture, its own play control is available.
      if (id === request && !clip) {
        playing = "";
        notifyInvokeError(error);
      }
    }
  }
</script>

{#if playable && (cue || playing)}
  <div class="sticky top-0 mb-2 flex flex-wrap items-center gap-2 bg-paper py-1">
    {#if cue}
      <button type="button" class="btn-outline !text-xs" onclick={() => listen(cue)}>
        <Play size={13} aria-hidden="true" />{t("recording.listen")} · {cue}
      </button>
    {/if}
    {#if clip}
      <span class="text-xs text-ink-soft tabular-nums">{playing}</span>
      <audio
        bind:this={player}
        src={clip}
        class="h-9 min-w-48 flex-1"
        controls
        aria-label={t("recording.listen") + " " + playing}
      ></audio>
    {/if}
  </div>
{/if}
<div bind:this={transcript} class="space-y-2 text-[13px] leading-relaxed select-text">
  {#each lines as line}
    {const current = $derived(!!line.time && line.time === (playing || cue))}
    <p
      aria-current={current ? "time" : undefined}
      class="flex items-start gap-2 rounded-md p-1.5 {current
        ? 'bg-navy-50 text-ink dark:bg-white/10'
        : ''}"
    >
      {#if line.time && playable}
        <button
          type="button"
          class="btn-ghost w-[4.75rem] shrink-0 !px-1 !py-0.5 !text-xs tabular-nums"
          aria-label={t("recording.listen") + " " + line.time}
          title={t("recording.listen")}
          onclick={() => listen(line.time)}
        >
          <Play size={11} aria-hidden="true" />{line.time}
        </button>
      {:else if line.time}
        <span class="mr-1 text-ink-soft tabular-nums">{line.time}</span>
      {/if}
      <span class="min-w-0 break-words whitespace-pre-wrap">{line.words}</span>
    </p>
  {/each}
</div>
