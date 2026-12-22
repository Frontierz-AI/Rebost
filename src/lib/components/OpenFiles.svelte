<script lang="ts">
  import { FileText } from "@lucide/svelte";
  import { onMount } from "svelte";
  import { api, events } from "$lib/api";
  import { app, notifyInvokeError, trackNavigation } from "$lib/stores.svelte";
  import { fileNameFromPath } from "$lib/files";
  import { importIntoChat, importIntoShelf } from "$lib/file-import";
  import { t } from "$lib/i18n.svelte";
  import { dialogPanel } from "$lib/motion";
  import Modal from "./Modal.svelte";

  let files = $state<string[]>([]);
  let destination = $state("");
  let busy = $state(false);
  let request = 0;

  async function refresh() {
    const id = ++request;
    try {
      const paths = await api.openFilesPending();
      if (id === request) files = paths;
    } catch (error) {
      notifyInvokeError(error);
    }
  }
  onMount(() => {
    const listener = events.openFiles(refresh);
    void listener.then(refresh).catch(notifyInvokeError);
    return () => {
      void listener.then((stop) => stop());
    };
  });

  async function resolve(accept: boolean) {
    if (busy) return;
    const target = app.shelves.find((s) => s.id === destination);
    if (accept && destination && !target) return;
    busy = true;
    const paths = files;
    const stillHere = trackNavigation();
    try {
      const picked = await api.openFilesResolve(paths, accept);
      if (!accept || picked.length === 0) return;
      if (target) {
        if ((await importIntoShelf(target, picked)) && stillHere()) {
          app.openShelfId = target.id;
          app.view = "shelves";
        }
      } else {
        await importIntoChat(picked, "new", stillHere);
      }
    } catch (error) {
      notifyInvokeError(error);
    } finally {
      destination = "";
      await refresh();
      busy = false;
    }
  }
</script>

{#if files.length && !busy && !app.whatsNew && !app.voiceOffer}
  <Modal
    class="items-center justify-center p-6"
    aria-labelledby="open-title"
    closeOnBackdrop={false}
    onClose={() => void resolve(false)}
  >
    <div class="card max-h-full w-full max-w-[460px] overflow-auto p-5 shadow-pop" in:dialogPanel>
      <h2 id="open-title" class="text-[16px] font-semibold text-ink">{t("imports.openTitle")}</h2>
      <ul class="my-3 max-h-[35vh] space-y-2 overflow-auto text-[13px]">
        {#each files as file}
          {const name = $derived(fileNameFromPath(file))}
          <li class="flex items-center gap-2" title={file}>
            <FileText size={15} class="shrink-0 text-ink-soft" aria-hidden="true" />
            <span class="min-w-0 flex-1 truncate font-medium">{name}</span>
            <span class="max-w-[40%] truncate text-xs text-ink-soft">
              {fileNameFromPath(file.slice(0, -name.length))}
            </span>
          </li>
        {/each}
      </ul>
      <label class="block text-[13px]">
        {t("imports.destination")}
        <select
          class="mt-1 block w-full rounded-md border border-paper-line bg-paper p-2"
          bind:value={destination}
        >
          <option value="">{t("chat.newConversation")}</option>
          {#each app.shelves as shelf (shelf.id)}
            <option value={shelf.id}>{shelf.name}</option>
          {/each}
        </select>
      </label>
      <div class="mt-4 flex justify-end gap-2">
        <button type="button" class="btn-ghost" onclick={() => resolve(false)}>
          {t("dialog.cancel")}
        </button>
        <button type="button" class="btn-primary" onclick={() => resolve(true)}>
          {t("copy.copy")}
        </button>
      </div>
    </div>
  </Modal>
{/if}
