/** Global app state (Svelte 5 runes) fed by backend events. */
import {
  api,
  downloadErrorMessage,
  events,
  invokeError,
  userFacingError,
  type AppUpdate,
  type DocumentMeta,
  type FileSelection,
  type IngestEvent,
  type Approval,
  type ChatEvent,
  type DownloadEvent,
  type EngineStatus,
  type ChatImage,
  type MenuAction,
  type SettingsView,
  type ShelfView,
  type TextSize,
  type StoredMessage,
  type ThinkLevel,
  type ThreadMeta,
} from "./api";
import {
  isOutboundPlaceholder,
  NEW_THREAD,
  outboundPlaceholderId,
  pendingForThread,
  reduceChatEvent,
  type ChatPendingMap,
} from "./chat-reducer";
import { confirmDanger } from "./native-dialog";
import {
  loadPreferredShelf,
  savePreferredShelf,
  shelfForNewConversation,
  type ShelfPreference,
} from "./shelf-preference";
import { clipChars, PROMPT_MAX_CHARS } from "./text-cap";
import { applyTextSize, parseTextSize, persistTextSize, stepTextSize } from "./text-size";
import { applyLocale, parseAppLocale, parseLocalePref, t, type LocalePref } from "./i18n.svelte";
import { whatsNewItems } from "./whats-new";

export type View = "chat" | "shelves" | "recipes" | "settings";

export const app = $state({
  ready: false,
  bootstrapError: false,
  rulesDraft: null as string | null,
  documents: {} as Record<string, DocumentMeta[]>,
  view: "chat" as View,
  onboarding: false,
  shelves: [] as ShelfView[],
  threads: [] as ThreadMeta[],
  engine: { state: "no-model" } as EngineStatus,
  settings: null as SettingsView | null,
  downloads: {} as Record<string, DownloadEvent>,
  countingFiles: 0,
  /** Shelf open on the Shelves view. */
  openShelfId: null as string | null,
  /** Open the new-shelf form when the Shelves view next mounts. */
  createShelf: false,
  /** Set only when a newer GitHub release is confirmed. Never set on a failed check. */
  update: null as AppUpdate | null,
  /** What's new is open. */
  whatsNew: false,
  /** "Turn on voice" is open. */
  voiceOffer: null as { audio: boolean; finish: (ok: boolean) => void } | null,
  /** Minutes transcribed (`done` of `count`), by document id, while an audio file is read. */
  audioProgress: {} as Record<string, { done: number; count: number }>,
});

export const chatState = $state({
  activeThreadId: null as string | null,
  navigation: 0,
  drafts: {} as Record<string, string>,
  selections: {} as Record<string, FileSelection>,
  imports: {} as Record<string, number>,
  imageImports: {} as Record<string, number>,
  approvals: {} as Record<string, Approval>,
  messages: [] as StoredMessage[],
  /** Composer draft — lives here so Recipes can pre-fill it. */
  draft: "",
  /** Bumped when a Recipe lands a prompt, so the composer grabs focus. */
  draftFocus: 0,
  /** Set by the search shortcut; Chat opens the conversation list and focuses its search. */
  searchFocusPending: false,
  /** Set by the dictation shortcut; the composer starts or stops listening. */
  dictatePending: false,
  /** Shelf the composer shows; synced from the open thread when there is one. */
  selectedShelfId: null as string | null,
  /** Hidden upload Shelf for the open conversation, if files were attached. */
  uploadShelf: null as ShelfView | null,
  /** In-flight assistant message per conversation. */
  pending: {} as ChatPendingMap,
  /** Threads that have sent but not yet received `queued`. */
  outbound: {} as Record<string, boolean>,
  sentDrafts: {} as Record<string, string>,
  imageDrafts: {} as Record<string, ChatImage[]>,
  sentImages: {} as Record<string, ChatImage[]>,
  /** Stop pressed before the backend had a message id to cancel. */
  cancelWhenQueued: {} as Record<string, boolean>,
  /** Older messages exist above the open window. */
  hasOlder: false,
  loadingOlder: false,
});

const shelfWrites = new Map<string, Promise<void>>();
let preferredShelfId: ShelfPreference = loadPreferredShelf();

/** Remember a manual composer pick, including No Shelf. */
function rememberPreferredShelf(shelfId: string | null) {
  preferredShelfId = shelfId;
  savePreferredShelf(shelfId);
}

function conversationHasLibraryShelf(): boolean {
  const current = chatState.selectedShelfId;
  const uploadId =
    chatState.uploadShelf?.id ??
    app.threads.find((thread) => thread.id === chatState.activeThreadId)?.uploadShelfId ??
    null;
  return Boolean(current && current !== uploadId);
}

/** Serialize writes to one conversation, without holding up a different one. */
export async function chooseShelf(shelfId: string | null) {
  const navigation = chatState.navigation;
  const threadId = chatState.activeThreadId;
  if (!threadId) {
    if (creatingThread?.navigation === navigation) {
      try {
        await creatingThread.promise;
      } catch {
        return; // The operation that created the conversation reports its error.
      }
      if (navigation === chatState.navigation) await chooseShelf(shelfId);
      return;
    }
    delete chatState.selections[NEW_THREAD];
    chatState.selectedShelfId = shelfId;
    rememberPreferredShelf(shelfId);
    return;
  }
  const previous = shelfWrites.get(threadId);
  const write = async () => {
    if (previous) await previous;
    try {
      await api.threadSetShelf(threadId, shelfId);
      ++threadsLoad;
      delete chatState.selections[threadId];
      const thread = app.threads.find((item) => item.id === threadId);
      if (thread) thread.shelfId = shelfId;
      if (chatState.activeThreadId === threadId) {
        chatState.selectedShelfId = shelfId;
        if (navigation === chatState.navigation) rememberPreferredShelf(shelfId);
      }
    } catch (error) {
      notifyInvokeError(error);
    }
  };
  const pending = write();
  shelfWrites.set(threadId, pending);
  await pending;
  if (shelfWrites.get(threadId) === pending) shelfWrites.delete(threadId);
}

export async function bindLibraryShelfIfUnset(shelfId: string) {
  if (conversationHasLibraryShelf() || shelfWrites.has(chatState.activeThreadId ?? "")) return;
  await chooseShelf(shelfId);
}

/** Shelf for a new conversation: last manual pick, else the only Shelf. */
export function preferredShelfForNew(): string | null {
  return shelfForNewConversation(
    preferredShelfId,
    app.shelves.map((shelf) => shelf.id),
  );
}

export function fillDraft(text: string) {
  chatState.draft = clipChars(text, PROMPT_MAX_CHARS);
  chatState.draftFocus += 1;
}

function clearConversation() {
  rememberDraft();
  chatState.navigation += 1;
  delete chatState.selections[NEW_THREAD];
  chatState.activeThreadId = null;
  chatState.messages = [];
  chatState.uploadShelf = null;
  chatState.hasOlder = false;
  chatState.loadingOlder = false;
}

/** Empty Chat (screenshot runner, or leaving a thread). */
export function closeConversation() {
  clearConversation();
  chatState.draft = "";
  chatState.selectedShelfId = preferredShelfForNew();
}

/** Start a fresh conversation with a Recipe prompt already in the composer. */
export function startRecipe(prompt: string, selection?: FileSelection) {
  clearConversation();
  chatState.selectedShelfId = selection?.shelfId ?? preferredShelfForNew();
  if (selection) chatState.selections[NEW_THREAD] = selection;
  fillDraft(prompt);
  app.view = "chat";
}

/** Same as the Chat sidebar +: a new empty conversation. */
export async function newConversation() {
  if (!app.ready || app.onboarding || chatState.outbound[NEW_THREAD]) return;
  if (creatingThread?.navigation === chatState.navigation) return;
  app.view = "chat";
  closeConversation();
  await ensureActiveThread().catch(notifyInvokeError);
}

function goView(view: View) {
  if (!app.ready || app.onboarding) return;
  app.view = view;
  if (view === "shelves") app.openShelfId = null;
}

/** A file operation may finish after the user has left its view, Shelf or chat. */
export function trackNavigation() {
  const { view, openShelfId } = app;
  const { navigation } = chatState;
  return () =>
    view === app.view && openShelfId === app.openShelfId && navigation === chatState.navigation;
}

export function handleMenuAction(action: MenuAction) {
  switch (action) {
    case "new-conversation":
      void newConversation();
      return;
    case "search-conversations":
      if (!app.ready || app.onboarding) return;
      goView("chat");
      chatState.searchFocusPending = true;
      return;
    case "view-chat":
      goView("chat");
      return;
    case "view-shelves":
      goView("shelves");
      return;
    case "view-recipes":
      goView("recipes");
      return;
    case "view-settings":
      goView("settings");
      return;
    case "text-larger":
      bumpTextSize(1);
      return;
    case "text-smaller":
      bumpTextSize(-1);
      return;
    case "whats-new":
      if (app.ready && !app.onboarding) app.whatsNew = true;
      return;
    case "dictate":
      if (!app.ready || app.onboarding) return;
      goView("chat");
      chatState.dictatePending = true;
      return;
    default: {
      const _exhaustive: never = action;
      return _exhaustive;
    }
  }
}

let shelvesLoad = 0;
export async function refreshShelves() {
  const load = ++shelvesLoad;
  const shelves = await api.shelvesList();
  if (load === shelvesLoad) app.shelves = shelves;
}

export async function setShelfThinkLevel(shelfId: string, level: ThinkLevel) {
  const previous = app.shelves.find((shelf) => shelf.id === shelfId)?.thinkLevel ?? "off";
  if (previous === level) return;
  app.shelves = app.shelves.map((shelf) =>
    shelf.id === shelfId ? { ...shelf, thinkLevel: level } : shelf,
  );
  try {
    const updated = await api.shelfSetThinkLevel(shelfId, level);
    app.shelves = app.shelves.map((shelf) => (shelf.id === shelfId ? updated : shelf));
  } catch (error) {
    app.shelves = app.shelves.map((shelf) =>
      shelf.id === shelfId ? { ...shelf, thinkLevel: previous } : shelf,
    );
    notifyInvokeError(error);
  }
}

export async function setShelfFileLimit(shelfId: string, limit: number) {
  const previous = app.shelves.find((shelf) => shelf.id === shelfId)?.fileLimit;
  if (previous === undefined || previous === limit) return;
  app.shelves = app.shelves.map((shelf) =>
    shelf.id === shelfId ? { ...shelf, fileLimit: limit } : shelf,
  );
  try {
    const updated = await api.shelfSetFileLimit(shelfId, limit);
    app.shelves = app.shelves.map((shelf) => (shelf.id === shelfId ? updated : shelf));
  } catch (error) {
    app.shelves = app.shelves.map((shelf) =>
      shelf.id === shelfId ? { ...shelf, fileLimit: previous } : shelf,
    );
    notifyInvokeError(error);
  }
}

let threadsLoad = 0;
export async function refreshThreads() {
  const load = ++threadsLoad;
  const threads = await api.threadsList();
  if (load === threadsLoad) app.threads = threads;
}

let settingsLoad = 0;
export function invalidateSettingsLoads() {
  settingsLoad += 1;
}

/** The last AI downloaded but did not start; it waits under Also installed. */
export function aiDidntStart(): boolean {
  return app.engine.state === "no-model" && app.engine.detail === "ai-didnt-start";
}

/** The organization chose the AI, and it isn't where its policy says. */
export function organizationAiMissing(): boolean {
  const settings = app.settings;
  return (
    !!settings?.policy?.ai &&
    (!settings.activeModel || !!settings.activeModelMissing || !!settings.modelsFolder?.missing)
  );
}

/** Why Chat has no AI to answer with: catalog keys for a title, a line, and the button to Settings. */
export function needsAiCopy(): { title: string; body: string; action: string } {
  if (organizationAiMissing())
    return { title: "policy.aiMissingTitle", body: "policy.aiMissing", action: "nav.settings" };
  if (aiDidntStart())
    return { title: "chat.aiDidntStartTitle", body: "chat.aiDidntStart", action: "nav.settings" };
  return { title: "chat.installFirstTitle", body: "chat.installFirstBody", action: "chat.install" };
}

export async function refreshSettings() {
  const load = ++settingsLoad;
  const settings = await api.settingsGet();
  if (load !== settingsLoad) return;
  app.settings = settings;
  paintTextSize(parseTextSize(app.settings.textSize));
  await applyLocale(parseAppLocale(app.settings.resolvedLocale));
}

export async function countingFiles<T>(work: Promise<T>): Promise<T> {
  app.countingFiles++;
  try {
    return await work;
  } finally {
    app.countingFiles--;
  }
}

export function offerVoice(audio = false): Promise<boolean> {
  if (app.voiceOffer || !app.settings) return Promise.resolve(false);
  return new Promise((resolve) => {
    const finish = (ok: boolean) => {
      if (app.voiceOffer?.finish !== finish) return;
      app.voiceOffer = null;
      resolve(ok);
    };
    app.voiceOffer = { audio, finish };
  });
}

/** Turn voice on (downloading its model the first time). Throws on failure. */
export async function turnOnVoice() {
  invalidateSettingsLoads();
  app.settings = await api.voiceTurnOn();
}

function paintTextSize(size: TextSize) {
  applyTextSize(size);
  persistTextSize(size);
}

let textSizeBump = 0;

function bumpTextSize(delta: 1 | -1) {
  const generation = ++textSizeBump;
  queueMicrotask(() => {
    if (generation !== textSizeBump) return;
    const next = stepTextSize(parseTextSize(app.settings?.textSize), delta);
    if (next === parseTextSize(app.settings?.textSize)) return;
    void setTextSize(next);
  });
}

export async function setTextSize(next: TextSize) {
  const previous = parseTextSize(app.settings?.textSize);
  if (next === previous && app.settings) return;
  paintTextSize(next);
  if (app.settings) app.settings = { ...app.settings, textSize: next };
  try {
    invalidateSettingsLoads();
    await api.setTextSize(next);
    invalidateSettingsLoads();
    await refreshSettings();
  } catch (error) {
    paintTextSize(previous);
    if (app.settings) app.settings = { ...app.settings, textSize: previous };
    notifyInvokeError(error);
  }
}

export async function setUiLocale(next: LocalePref) {
  const previousPref = parseLocalePref(app.settings?.uiLocale);
  const previousResolved = parseAppLocale(app.settings?.resolvedLocale);
  if (next === previousPref && app.settings) return;
  const load = ++settingsLoad;
  if (app.settings) app.settings = { ...app.settings, uiLocale: next };
  try {
    const view = await api.setUiLocale(next);
    if (load !== settingsLoad) return;
    await applyLocale(parseAppLocale(view.resolvedLocale));
    if (load === settingsLoad) app.settings = view;
  } catch (error) {
    if (load !== settingsLoad) return;
    if (app.settings) app.settings = { ...app.settings, uiLocale: previousPref };
    await applyLocale(previousResolved);
    notifyInvokeError(error);
  }
}

/** Show the progress UI on the same click as Install, before the backend resolves the file. */
export async function beginModelInstall(
  source: string,
  reference: string,
  name: string,
  license?: string,
  total?: number | null,
) {
  const id = `model:${reference}`;
  app.downloads = {
    ...app.downloads,
    [id]: {
      kind: "model",
      id,
      name,
      received: 0,
      total: total ?? null,
      done: false,
      phase: "downloading",
    },
  };
  try {
    return await api.modelInstall(source, reference, name, license);
  } finally {
    if (app.downloads[id]) app.downloads[id].done = true;
  }
}

function rememberDraft() {
  chatState.drafts[chatState.activeThreadId ?? NEW_THREAD] = chatState.draft;
}

export async function ensureActiveThread(): Promise<string> {
  if (chatState.activeThreadId) return chatState.activeThreadId;
  const navigation = chatState.navigation;
  if (creatingThread?.navigation === navigation) return creatingThread.promise;
  const shelfId = chatState.selectedShelfId;
  const promise = api
    .threadCreate(shelfId)
    .then(async (thread) => {
      if (chatState.navigation === navigation && !chatState.activeThreadId) {
        chatState.activeThreadId = thread.id;
        const selection = chatState.selections[NEW_THREAD];
        if (selection) {
          chatState.selections[thread.id] = selection;
          delete chatState.selections[NEW_THREAD];
        }
        chatState.messages = [];
        chatState.hasOlder = false;
        chatState.uploadShelf = null;
      }
      await refreshThreads();
      return thread.id;
    })
    .finally(() => {
      if (creatingThread?.navigation === navigation) creatingThread = null;
    });
  creatingThread = { navigation, promise };
  return promise;
}
let creatingThread: { navigation: number; promise: Promise<string> } | null = null;

export async function openThread(threadId: string) {
  rememberDraft();
  const navigation = ++chatState.navigation;
  chatState.activeThreadId = threadId;
  chatState.messages = [];
  chatState.draft = chatState.drafts[threadId] ?? "";
  chatState.uploadShelf = null;
  chatState.hasOlder = false;
  chatState.loadingOlder = false;
  const thread = app.threads.find((item) => item.id === threadId);
  chatState.selectedShelfId = thread?.shelfId ?? null;
  const page = await api.threadMessages(threadId);
  if (chatState.navigation !== navigation) return;
  // A completion can arrive while the saved window is loading.
  const live = chatState.messages.filter((m) => !page.messages.some((saved) => saved.id === m.id));
  chatState.messages = [...page.messages, ...live];
  chatState.hasOlder = page.hasOlder;
  if (thread?.uploadShelfId) {
    try {
      const shelf = await api.shelfGet(thread.uploadShelfId);
      if (chatState.navigation === navigation) chatState.uploadShelf = shelf;
    } catch (error) {
      logInvokeError(error, "load uploaded files");
    }
  }
}

/** Prepend the next older window of the open conversation. */
export async function loadOlderMessages() {
  const threadId = chatState.activeThreadId;
  const first = chatState.messages[0];
  if (!threadId || !first || !chatState.hasOlder || chatState.loadingOlder) return;
  chatState.loadingOlder = true;
  const navigation = chatState.navigation;
  try {
    const page = await api.threadMessages(threadId, first.id);
    if (chatState.navigation !== navigation) return;
    chatState.messages = [...page.messages, ...chatState.messages];
    chatState.hasOlder = page.hasOlder;
  } finally {
    if (chatState.navigation === navigation) {
      chatState.loadingOlder = false;
    }
  }
}

export function openCreateShelf() {
  app.openShelfId = null;
  app.createShelf = true;
  app.view = "shelves";
}

/** Send the composer's draft, images and file selection, creating the conversation first if needed. */
export async function sendMessage() {
  const navigation = chatState.navigation;
  const draft = chatState.draft;
  const text = draft.trim();
  const shelfId = chatState.selectedShelfId;
  let key = chatState.activeThreadId ?? NEW_THREAD;
  const images = [...(chatState.imageDrafts[key] ?? [])];
  const selection = chatState.selections[key];
  const optimisticId = `local-${crypto.randomUUID()}`;
  chatState.outbound[key] = true;
  try {
    if (key === NEW_THREAD) {
      const threadId = await ensureActiveThread();
      for (const flags of [chatState.outbound, chatState.cancelWhenQueued]) {
        if (!flags[NEW_THREAD]) continue;
        delete flags[NEW_THREAD];
        flags[threadId] = true;
      }
      key = threadId;
    }
    chatState.pending[key] = {
      messageId: outboundPlaceholderId(key),
      threadId: key,
      text: "",
      thinking: "",
      phase: "queued",
    };
    if (chatState.navigation === navigation) {
      chatState.messages.push({
        selection,
        images,
        id: optimisticId,
        role: "user",
        text: text || t("images.defaultPrompt"),
        ts: new Date().toISOString(),
        shelfId,
        sources: [],
        status: "done",
      });
      chatState.draft = "";
    }
    chatState.sentDrafts[key] = draft;
    chatState.sentImages[key] = images;
    chatState.imageDrafts[key] = [];
    await api.chatSend(
      key,
      text,
      shelfId,
      images.map((image) => image.id),
      selection,
    );
  } catch (error) {
    chatState.imageDrafts[key] = images;
    delete chatState.sentImages[key];
    delete chatState.sentDrafts[key];
    delete chatState.outbound[key];
    delete chatState.pending[key];
    delete chatState.cancelWhenQueued[key];
    delete chatState.cancelWhenQueued[NEW_THREAD];
    if (chatState.navigation === navigation) {
      chatState.messages = chatState.messages.filter((m) => m.id !== optimisticId);
      if (!chatState.draft) fillDraft(draft);
    } else chatState.drafts[key] = draft;
    notifyInvokeError(error);
  }
}

/** Put the question behind a stopped or failed answer back in the composer. */
export function retryAnswer(message: StoredMessage) {
  const index = chatState.messages.findIndex((m) => m.id === message.id);
  const question = chatState.messages
    .slice(0, index)
    .reverse()
    .find((m) => m.role === "user");
  if (!question) {
    chatState.draftFocus += 1;
    return;
  }
  fillDraft(question.text);
  const thread = chatState.activeThreadId;
  if (!thread) return;
  chatState.imageDrafts[thread] = [...(question.images ?? [])];
  if (question.selection) chatState.selections[thread] = question.selection;
  else delete chatState.selections[thread];
}

/** Stop the open conversation's answer, or cancel it once the backend has queued it. */
export function stopAnswer() {
  const inFlight = pendingForThread(chatState.pending, chatState.activeThreadId);
  if (inFlight && !isOutboundPlaceholder(inFlight.messageId)) {
    api.chatCancel(inFlight.messageId).catch(notifyInvokeError);
    return;
  }
  chatState.cancelWhenQueued[chatState.activeThreadId ?? NEW_THREAD] = true;
}

/** Delete a conversation, asking first when it holds five messages or more. */
export async function deleteThread(threadId: string) {
  const thread = app.threads.find((item) => item.id === threadId);
  const count =
    threadId === chatState.activeThreadId
      ? Math.max(thread?.messageCount ?? 0, chatState.messages.length)
      : (thread?.messageCount ?? 0);
  if (count >= 5 && !(await confirmDanger(t("chat.deleteConversation"), t("chat.delete")))) return;
  try {
    await api.threadDelete(threadId);
    delete chatState.selections[threadId];
    if (thread?.uploadShelfId) forgetShelfDocuments(thread.uploadShelfId);
    if (chatState.activeThreadId === threadId) {
      chatState.activeThreadId = null;
      chatState.messages = [];
      chatState.uploadShelf = null;
      chatState.hasOlder = false;
    }
    const inFlight = chatState.pending[threadId];
    if (inFlight && !isOutboundPlaceholder(inFlight.messageId)) {
      api.chatCancel(inFlight.messageId).catch(notifyInvokeError);
    } else if (chatState.outbound[threadId]) {
      chatState.cancelWhenQueued[threadId] = true;
    }
    delete chatState.pending[threadId];
    delete chatState.outbound[threadId];
    await refreshThreads();
  } catch (error) {
    notifyInvokeError(error);
  }
}

export async function renameThread(threadId: string, title: string) {
  try {
    await api.threadRename(threadId, title);
    await refreshThreads();
  } catch (error) {
    notifyInvokeError(error);
  }
}

export async function exportThread(threadId: string) {
  try {
    await api.threadExport(threadId);
  } catch (error) {
    notifyInvokeError(error);
  }
}

function handleChatEvent(event: ChatEvent) {
  if (event.kind === "queued" && event.userMessageId) {
    if (chatState.activeThreadId === event.threadId) {
      const local = [...chatState.messages]
        .reverse()
        .find((m) => m.role === "user" && m.id.startsWith("local-"));
      if (local) {
        const messages = chatState.messages.map((m) =>
          m.id === local.id ? { ...m, id: event.userMessageId! } : m,
        );
        chatState.messages = messages.filter(
          (m, index) => messages.findIndex((other) => other.id === m.id) === index,
        );
      }
    }
    delete chatState.sentDrafts[event.threadId];
    delete chatState.sentImages[event.threadId];
    delete chatState.selections[event.threadId];
  }
  if (event.kind === "error" && !event.messageId) {
    const images = chatState.sentImages[event.threadId];
    if (images?.length) {
      chatState.imageDrafts[event.threadId] = [
        ...images,
        ...(chatState.imageDrafts[event.threadId] ?? []),
      ];
      delete chatState.sentImages[event.threadId];
    }
    const draft = chatState.sentDrafts[event.threadId];
    if (draft !== undefined || images?.length) {
      if (chatState.activeThreadId === event.threadId) {
        if (!chatState.draft) chatState.draft = draft ?? "";
        chatState.messages = chatState.messages.filter((m) => !m.id.startsWith("local-"));
      } else if (chatState.activeThreadId !== event.threadId)
        chatState.drafts[event.threadId] = draft ?? "";
      delete chatState.sentDrafts[event.threadId];
    }
  }
  if (event.kind === "queued" && chatState.cancelWhenQueued[event.threadId]) {
    api.chatCancel(event.messageId).catch((error) => logInvokeError(error, "cancel queued"));
  }
  if (event.kind === "queued" || event.kind === "done" || event.kind === "error") {
    delete chatState.outbound[event.threadId];
    delete chatState.cancelWhenQueued[event.threadId];
  }
  const result = reduceChatEvent(chatState.pending, event);
  chatState.pending = result.pending;
  if (result.append && chatState.activeThreadId === event.threadId) {
    if (!chatState.messages.some((m) => m.id === result.append?.id))
      chatState.messages = [...chatState.messages, result.append];
  }
  if (result.refreshThreads) {
    void refreshThreads().catch(notifyInvokeError);
  }
  if (result.error) {
    notify(userFacingError(result.error));
  }
}

let notifier: (message: string) => void = () => {};
export function setNotifier(fn: (message: string) => void) {
  notifier = fn;
}
export function notify(message: string) {
  notifier(message);
}

/** Log a failed invoke and show it in the toast. */
export function notifyInvokeError(error: unknown) {
  const raw = invokeError(error);
  console.error(raw);
  notify(userFacingError(error));
}

/** Log a failed invoke that should not interrupt the user (warmup, update check). */
export function logInvokeError(error: unknown, context: string) {
  console.error(`${context}: ${invokeError(error)}`);
}

interface ShelfDocuments {
  byId: Map<string, DocumentMeta>;
  changes: Map<string, DocumentMeta | null>;
  loading?: Promise<DocumentMeta[]>;
  timer?: ReturnType<typeof setTimeout>;
}
const documentCache = new Map<string, ShelfDocuments>();

export function forgetShelfDocuments(id: string) {
  clearTimeout(documentCache.get(id)?.timer);
  documentCache.delete(id);
  delete app.documents[id];
}

function publishDocuments(id: string, cache: ShelfDocuments) {
  clearTimeout(cache.timer);
  cache.timer = undefined;
  for (const [key, document] of cache.changes) {
    if (document) cache.byId.set(key, document);
    else cache.byId.delete(key);
  }
  cache.changes.clear();
  const sorted = [...cache.byId.values()].sort((a, b) =>
    a.updatedAt < b.updatedAt ? 1 : a.updatedAt > b.updatedAt ? -1 : 0,
  );
  app.documents[id] = sorted;
  return sorted;
}

function applyDocumentDelta(event: IngestEvent) {
  const cache = documentCache.get(event.shelfId);
  if (!cache || (event.status !== "removed" && !event.document)) return;
  cache.changes.set(event.documentId, event.status === "removed" ? null : event.document!);
  if (!cache.loading) {
    cache.timer ??= setTimeout(() => publishDocuments(event.shelfId, cache), 40);
  }
}

export async function loadShelfDocuments(
  shelfId: string,
  refresh = false,
): Promise<DocumentMeta[]> {
  const cache: ShelfDocuments = documentCache.get(shelfId) ?? {
    byId: new Map(),
    changes: new Map(),
  };
  if (cache.loading) return cache.loading;
  if (!refresh && app.documents[shelfId]) return app.documents[shelfId]!;
  clearTimeout(cache.timer);
  documentCache.set(shelfId, cache);
  cache.loading = api
    .shelfDocuments(shelfId)
    .then((docs) => {
      if (documentCache.get(shelfId) !== cache) return [];
      cache.byId = new Map(docs.map((doc) => [doc.id, doc]));
      return publishDocuments(shelfId, cache);
    })
    .catch((error) => {
      if (documentCache.get(shelfId) === cache) {
        if (app.documents[shelfId]) publishDocuments(shelfId, cache);
        else forgetShelfDocuments(shelfId);
      }
      throw error;
    })
    .finally(() => {
      cache.loading = undefined;
    });
  return cache.loading;
}

let bufferedChat: ChatEvent[] = [];
let chatTimer: ReturnType<typeof setTimeout> | undefined;
function flushChatEvents() {
  clearTimeout(chatTimer);
  chatTimer = undefined;
  const batch = bufferedChat;
  bufferedChat = [];
  for (const event of batch) handleChatEvent(event);
}
function enqueueChatEvent(event: ChatEvent) {
  if (event.kind !== "delta" && event.kind !== "thinking") {
    flushChatEvents();
    handleChatEvent(event);
    return;
  }
  const last = bufferedChat[bufferedChat.length - 1];
  if (
    last?.kind === event.kind &&
    last.messageId === event.messageId &&
    last.threadId === event.threadId
  )
    last.text = (last.text ?? "") + (event.text ?? "");
  else bufferedChat.push({ ...event });
  chatTimer ??= setTimeout(flushChatEvents, 40);
}

/** First launch of a new release line after an update: show What's new, then remember it. */
function showWhatsNewOnce() {
  const settings = app.settings;
  if (!settings?.whatsNewUnseen) return;
  if (whatsNewItems(settings.releaseLine).length === 0) return;
  app.whatsNew = true;
  api.whatsNewSeen().catch((error) => logInvokeError(error, "remember What's new"));
}

let booting: Promise<void> | null = null;
let unlisteners: (() => void)[] = [];
export function bootstrap(): Promise<void> {
  if (app.ready) return Promise.resolve();
  booting ??= initialize().finally(() => {
    booting = null;
  });
  return booting;
}
async function initialize() {
  app.bootstrapError = false;
  const queued: (() => void)[] = [];
  let live = false;
  const subscriptions: Promise<() => void>[] = [];
  function subscribe<T>(
    listen: (handler: (event: T) => void) => Promise<() => void>,
    handler: (event: T) => void,
  ) {
    subscriptions.push(
      listen((event) => {
        if (live) handler(event);
        else queued.push(() => handler(event));
      }),
    );
  }
  subscribe(events.engine, (status) => {
    const previousName = app.engine.modelName;
    app.engine = status;
    // The AI in use changed, or is gone after a failed start or switch.
    if (status.modelName !== previousName) {
      void refreshSettings().catch(notifyInvokeError);
    }
  });
  subscribe(events.download, (download) => {
    const previous = app.downloads[download.id];
    app.downloads = {
      ...app.downloads,
      [download.id]: {
        ...previous,
        ...download,
        received: download.received ?? previous?.received ?? 0,
        total: download.total ?? previous?.total ?? null,
        phase: download.phase ?? previous?.phase ?? "downloading",
      },
    };
    if (download.done) {
      void refreshSettings().catch(notifyInvokeError);
    }
    if (download.error) {
      const message = downloadErrorMessage(download.error);
      if (message) notify(message);
    }
  });
  subscribe(events.ingest, (event) => {
    applyDocumentDelta(event);
    if (event.status !== "reading") delete app.audioProgress[event.documentId];
  });
  subscribe(events.audioProgress, ({ documentId, done, total }) => {
    app.audioProgress[documentId] = { done, count: total };
  });
  subscribe(events.approval, (event) => {
    if ("resolved" in event) delete chatState.approvals[event.threadId];
    else chatState.approvals[event.threadId] = event;
  });
  subscribe(events.shelfStats, (event) => {
    const shelf = app.shelves.find((s) => s.id === event.shelfId);
    if (shelf) {
      shelf.stats = { ...event.stats, waiting: event.stats.waiting ?? 0 };
    }
    if (chatState.uploadShelf?.id === event.shelfId) {
      chatState.uploadShelf = {
        ...chatState.uploadShelf,
        stats: { ...event.stats, waiting: event.stats.waiting ?? 0 },
      };
    }
  });
  subscribe<void>(
    (handler) => events.shelves(() => handler()),
    () => {
      void refreshShelves().catch(notifyInvokeError);
    },
  );
  subscribe(events.chat, enqueueChatEvent);
  subscribe(events.update, (update) => {
    app.update = update;
  });
  try {
    const results = await Promise.allSettled(subscriptions);
    unlisteners = results.flatMap((r) => (r.status === "fulfilled" ? [r.value] : []));
    if (results.some((r) => r.status === "rejected")) throw new Error("Event subscriptions failed");
    await Promise.all([refreshShelves(), refreshThreads(), refreshSettings()]);
    const engineStatus = await api.engineStatus();
    app.engine = engineStatus;
    // Installing an AI finishes onboarding; the organization's was never installed here.
    app.onboarding = !(
      app.settings?.onboardingDone ||
      (app.settings?.activeModel && !app.settings.policy?.ai)
    );

    // Chat is home: reopen the most recent conversation, or a numbered one
    // for screenshots (`VITE_START_THREAD=1` is the top of the list).
    if (app.threads.length > 0) {
      const startThread = Number(import.meta.env.VITE_START_THREAD ?? "0");
      const index = startThread >= 1 ? startThread - 1 : 0;
      const thread = app.threads[index] ?? app.threads[0];
      if (thread) await openThread(thread.id);
    } else {
      chatState.selectedShelfId = preferredShelfForNew();
    }

    // Dev-only: land on a specific view for UI verification.
    const startView = import.meta.env.VITE_START_VIEW as View | undefined;
    if (startView && ["chat", "shelves", "recipes", "settings"].includes(startView)) {
      app.view = startView;
      if (startView === "shelves" && import.meta.env.VITE_START_SHELF === "first") {
        app.openShelfId = app.shelves[0]?.id ?? null;
      }
    }

    for (const event of queued) event();
    live = true;
    app.ready = true;
    showWhatsNewOnce();
    void api
      .updateInfo()
      .then((update) => {
        if (update) app.update = update;
      })
      .catch((error) => logInvokeError(error, "update check"));
  } catch (error) {
    for (const unlisten of unlisteners) unlisten();
    unlisteners = [];
    app.bootstrapError = true;
    throw error;
  }
}
