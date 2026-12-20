import { api, type ShelfView } from "./api";
import { t } from "./i18n.svelte";
import { pinFileNames } from "./placeholders";
import { importFeedback } from "./shelf-cap";
import {
  chatState,
  ensureActiveThread,
  fillDraft,
  app,
  offerVoice,
  closeConversation,
  countingFiles,
  notify,
  notifyInvokeError,
  refreshThreads,
  trackNavigation,
} from "./stores.svelte";
import { addChatImages, isImagePath } from "./chat-images";
import { NEW_THREAD } from "./chat-reducer";

/** Choose or drop the files first. Cancelling leaves no conversation or copies behind. */
async function filesToImport(paths?: string[], mode: "chat" | "shelf" | "images" = "chat") {
  const files = paths ?? (await api.pickFiles(mode === "images", mode === "shelf"));
  if (!files?.length) return null;
  const voice = app.settings?.voice;
  if (
    mode !== "images" &&
    !(voice?.enabled && voice.installed) &&
    (await api.importHasAudio(files))
  ) {
    if (!voice?.supported) notify(t("voice.cpuUnsupported"));
    else if (await offerVoice(true)) return files;
    await api.discardImport(files);
    return null;
  }
  return files;
}

export async function importIntoShelf(target: ShelfView, paths?: string[]) {
  const files = await filesToImport(paths, "shelf");
  if (!files) return false;
  const result = await countingFiles(api.shelfImportPaths(target.id, files));
  const message = importFeedback(
    result.queued,
    result.atLimit,
    result.skippedLong ?? 0,
    target.fileLimit,
  );
  if (message) notify(message);
  return result.queued > 0;
}

type ChatImportResult = "done" | "cancelled";

/** Capture the destination before showing a native picker; navigation cannot retarget an import. */
export async function importIntoChat(
  paths?: string[],
  mode: "chat" | "images" | "new" = "chat",
  stillHere = trackNavigation(),
): Promise<ChatImportResult> {
  let navigation = chatState.navigation;
  let threadId = mode === "new" ? null : chatState.activeThreadId;
  const key = threadId ?? NEW_THREAD;
  chatState.imports[key] = (chatState.imports[key] ?? 0) + 1;
  try {
    const picked = await filesToImport(paths, mode === "images" ? "images" : "chat");
    if (!picked?.length) return "cancelled";
    if (mode === "new") {
      if (stillHere()) {
        closeConversation();
        navigation = chatState.navigation;
        chatState.selectedShelfId = null;
        app.view = "chat";
      } else {
        threadId = (await api.threadCreate(null)).id;
      }
    } else if (!threadId && !stillHere()) {
      await api.discardImport(picked);
      return "cancelled";
    }
    threadId ??= await ensureActiveThread();
    await addChatImages(picked.filter(isImagePath), threadId);
    const documents = picked.filter((path) => !isImagePath(path));
    if (!documents.length) return "done";
    const shelf = await api.threadEnsureUploadShelf(threadId);
    if (chatState.activeThreadId === threadId && chatState.navigation === navigation)
      chatState.uploadShelf = shelf;
    await refreshThreads();
    const result = await countingFiles(api.shelfImportPaths(shelf.id, documents));
    if (result.queued > 0) {
      if (chatState.activeThreadId === threadId && chatState.navigation === navigation)
        fillDraft(pinFileNames(chatState.draft, result.names));
      else
        chatState.drafts[threadId] = pinFileNames(chatState.drafts[threadId] ?? "", result.names);
    }
    const message = importFeedback(
      result.queued,
      result.atLimit,
      result.skippedLong,
      undefined,
      true,
    );
    if (message) notify(message);
    return "done";
  } catch (error) {
    notifyInvokeError(error);
    return "done";
  } finally {
    chatState.imports[key] = Math.max(0, (chatState.imports[key] ?? 1) - 1);
  }
}
