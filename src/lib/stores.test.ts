/** @vitest-environment jsdom */
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DocumentMeta, EngineStatus, ThreadPage } from "./api";
import { NEW_THREAD } from "./chat-reducer";

const mock = vi.hoisted(() => ({
  handlers: new Map<string, (event: unknown) => void>(),
  failListener: false,
  removed: 0,
  api: {
    shelvesList: vi.fn(),
    threadsList: vi.fn(),
    settingsGet: vi.fn(),
    engineStatus: vi.fn(),
    updateInfo: vi.fn(),
    threadMessages: vi.fn(),
    shelfGet: vi.fn(),
    shelfDocuments: vi.fn(),
    pickFiles: vi.fn(),
    importHasAudio: vi.fn(),
    discardImport: vi.fn(),
    voiceTurnOn: vi.fn(),
    chatCancel: vi.fn(),
    chatSend: vi.fn(),
    threadEnsureUploadShelf: vi.fn(),
    threadSetShelf: vi.fn(),
    threadCreate: vi.fn(),
    shelfImportPaths: vi.fn(),
    whatsNewSeen: vi.fn(),
  },
}));
vi.mock("./api", async (importOriginal) => {
  const original = await importOriginal<typeof import("./api")>();
  const events = Object.fromEntries(
    [
      "engine",
      "download",
      "ingest",
      "approval",
      "shelfStats",
      "shelves",
      "chat",
      "update",
      "audioProgress",
    ].map((name) => [
      name,
      (handler: (event: unknown) => void) => {
        if (mock.failListener && name === "ingest")
          return Promise.reject(new Error("listen failed"));
        mock.handlers.set(name, handler);
        return Promise.resolve(() => {
          mock.removed++;
          if (mock.handlers.get(name) === handler) mock.handlers.delete(name);
        });
      },
    ]),
  );
  return { ...original, api: { ...original.api, ...mock.api }, events };
});
function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((r, fail) => {
    resolve = r;
    reject = fail;
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  vi.resetModules();
  vi.clearAllMocks();
  localStorage.clear();
  mock.handlers.clear();
  mock.failListener = false;
  mock.removed = 0;
  mock.api.importHasAudio.mockResolvedValue(false);
  mock.api.shelvesList.mockResolvedValue([]);
  mock.api.threadsList.mockResolvedValue([]);
  mock.api.threadSetShelf.mockResolvedValue(undefined);
  mock.api.settingsGet.mockResolvedValue({
    onboardingDone: true,
    activeModel: null,
    houseRules: "",
    textSize: "default",
    uiLocale: "en",
    resolvedLocale: "en",
  });
  mock.api.engineStatus.mockResolvedValue({ state: "no-model" });
  mock.api.updateInfo.mockResolvedValue(null);
  mock.api.threadMessages.mockResolvedValue({ messages: [], hasOlder: false });
  mock.api.whatsNewSeen.mockResolvedValue(undefined);
});

describe("asynchronous app state", () => {
  it("subscribes before snapshots and replays a newer engine event", async () => {
    const state = await import("./stores.svelte");
    const snapshot = deferred<EngineStatus>();
    mock.api.engineStatus.mockReturnValue(snapshot.promise);
    const starting = state.bootstrap();
    await vi.waitFor(() => expect(mock.api.engineStatus).toHaveBeenCalled());
    mock.handlers.get("engine")!({ state: "ready" });
    snapshot.resolve({ state: "no-model" });
    await starting;
    expect(state.app.engine.state).toBe("ready");
    expect(state.app.ready).toBe(true);
  });
  it("forgets the AI in use when its first start fails", async () => {
    const state = await import("./stores.svelte");
    await state.bootstrap();
    const model = { file: "a.gguf", name: "Gemma", source: "huggingface", reference: "a" };
    const base = await mock.api.settingsGet();
    mock.api.settingsGet.mockResolvedValue({ ...base, activeModel: model });
    mock.handlers.get("engine")!({ state: "starting", modelName: "Gemma" });
    await vi.waitFor(() => expect(state.app.settings?.activeModel?.name).toBe("Gemma"));
    mock.api.settingsGet.mockResolvedValue({ ...base, activeModel: null, otherModels: [model] });
    mock.handlers.get("engine")!({ state: "no-model", detail: "ai-didnt-start" });
    mock.handlers.get("download")!({ id: "model:a", kind: "model", error: "errors.warmupFailed" });
    await vi.waitFor(() => expect(state.app.settings?.activeModel).toBeNull());
    expect(state.app.settings?.otherModels).toEqual([model]);
    expect(state.aiDidntStart()).toBe(true);
  });
  it("cleans failed subscriptions and permits a complete retry", async () => {
    const state = await import("./stores.svelte");
    mock.failListener = true;
    await expect(state.bootstrap()).rejects.toThrow();
    expect(state.app.bootstrapError).toBe(true);
    expect(mock.removed).toBe(8);
    expect(mock.api.engineStatus).not.toHaveBeenCalled();
    mock.failListener = false;
    await state.bootstrap();
    expect(state.app.ready).toBe(true);
    expect(mock.handlers.size).toBe(9);
  });
  it("rejects a stale A-to-B-to-A conversation load", async () => {
    const state = await import("./stores.svelte");
    const old = deferred<ThreadPage>();
    mock.api.threadMessages.mockReturnValueOnce(old.promise);
    const first = state.openThread("a");
    await state.openThread("b");
    await state.openThread("a");
    old.resolve({
      messages: [
        { id: "stale", role: "user", text: "Wrong view", ts: "", sources: [], status: "done" },
      ],
      hasOlder: true,
    });
    await first;
    expect(state.chatState.messages).toEqual([]);
    expect(state.chatState.hasOlder).toBe(false);
  });
  it("merges document changes received during a snapshot load", async () => {
    const state = await import("./stores.svelte");
    await state.bootstrap();
    const snapshot = deferred<DocumentMeta[]>();
    mock.api.shelfDocuments.mockReturnValue(snapshot.promise);
    const loading = state.loadShelfDocuments("s");
    const doc = { id: "fresh", shelfId: "s", fileName: "new.md", status: "ready" } as DocumentMeta;
    mock.handlers.get("ingest")!({ shelfId: "s", documentId: "old", status: "removed" });
    mock.handlers.get("ingest")!({
      shelfId: "s",
      documentId: "fresh",
      status: "ready",
      document: doc,
    });
    snapshot.resolve([{ ...doc, id: "old" }]);
    await loading;
    expect(state.app.documents.s).toEqual([doc]);
    await state.loadShelfDocuments("s");
    expect(mock.api.shelfDocuments).toHaveBeenCalledTimes(1);
  });
  it("publishes one sorted snapshot per burst and discards late results for deleted shelves", async () => {
    const state = await import("./stores.svelte");
    await state.bootstrap();
    mock.api.shelfDocuments.mockResolvedValue([]);
    await state.loadShelfDocuments("s");
    vi.useFakeTimers();
    try {
      const emit = mock.handlers.get("ingest")!;
      for (let i = 0; i < 1_000; i++) {
        const document = { id: String(i), updatedAt: String(i).padStart(4, "0") };
        for (const status of ["reading", "ready"])
          emit({
            shelfId: "s",
            documentId: document.id,
            status,
            document: { ...document, status },
          });
      }
      emit({ shelfId: "s", documentId: "998", status: "removed" });
      expect(state.app.documents.s).toHaveLength(0);
      vi.advanceTimersByTime(45);
      expect(state.app.documents.s).toHaveLength(999);
      expect(state.app.documents.s?.[0]).toMatchObject({ id: "999", status: "ready" });
      expect(state.app.documents.s?.[1]?.id).toBe("997");
      const loading = state.loadShelfDocuments("s", true);
      state.forgetShelfDocuments("s");
      await loading;
      expect(state.app.documents.s).toBeUndefined();
    } finally {
      vi.useRealTimers();
    }
  });

  it.each(["picker", "drop"])(
    "does not copy or start a chat after declining Voice from a %s",
    async (via) => {
      const state = await import("./stores.svelte");
      await state.bootstrap();
      const settings = await mock.api.settingsGet();
      state.app.settings = {
        ...settings,
        voice: { enabled: false, installed: false, supported: true },
      };
      const paths = ["/test/meeting.MP3"];
      mock.api.pickFiles.mockResolvedValue(paths);
      mock.api.importHasAudio.mockResolvedValue(true);
      const { importIntoChat } = await import("./file-import");
      const result = importIntoChat(via === "drop" ? paths : undefined);
      await vi.waitFor(() => expect(state.app.voiceOffer?.audio).toBe(true));
      state.app.voiceOffer!.finish(false);
      expect(await result).toBe("cancelled");
      expect(mock.api.discardImport).toHaveBeenCalledWith(paths);
      expect(mock.api.threadCreate).not.toHaveBeenCalled();
      expect(mock.api.shelfImportPaths).not.toHaveBeenCalled();
      expect(mock.api.voiceTurnOn).not.toHaveBeenCalled();
    },
  );

  it.each(["picker", "drop"])(
    "uses the same MP3 with downloaded or enabled Voice from a %s",
    async (via) => {
      const state = await import("./stores.svelte");
      await state.bootstrap();
      const settings = await mock.api.settingsGet();
      state.app.settings = {
        ...settings,
        voice: { enabled: false, installed: true, supported: true },
      };
      mock.api.voiceTurnOn.mockResolvedValue({
        ...settings,
        voice: { enabled: true, installed: true, supported: true },
      });
      const paths = ["/test/meeting.mp3"];
      mock.api.pickFiles.mockResolvedValue(paths);
      mock.api.importHasAudio.mockResolvedValue(true);
      mock.api.threadCreate.mockResolvedValue({ id: "audio" });
      mock.api.threadEnsureUploadShelf.mockResolvedValue({ id: "uploads-audio" });
      mock.api.shelfImportPaths.mockResolvedValue({
        queued: 1,
        names: ["meeting.mp3"],
        atLimit: false,
      });
      const { importIntoChat } = await import("./file-import");
      const add = () => importIntoChat(via === "drop" ? paths : undefined);
      const result = add();
      await vi.waitFor(() => expect(state.app.voiceOffer?.audio).toBe(true));
      expect(mock.api.shelfImportPaths).not.toHaveBeenCalled();
      await state.turnOnVoice();
      state.app.voiceOffer!.finish(true);
      expect(await result).toBe("done");
      expect(state.chatState.draft).toBe("meeting.mp3");
      await add();
      expect(mock.api.voiceTurnOn).toHaveBeenCalledTimes(1);
      expect(mock.api.shelfImportPaths).toHaveBeenCalledTimes(2);
      expect(mock.api.shelfImportPaths).toHaveBeenCalledWith("uploads-audio", paths);
      expect(state.app.voiceOffer).toBeNull();
      expect(state.chatState.imports[NEW_THREAD]).toBe(0);
    },
  );

  it("copies into the requested new chat without replacing a later navigation", async () => {
    const state = await import("./stores.svelte");
    const { importIntoChat } = await import("./file-import");
    await state.openThread("a");
    const here = state.trackNavigation();
    const paths = ["/test/Contrato.pdf"];
    mock.api.threadCreate.mockResolvedValue({ id: "c" });
    mock.api.threadEnsureUploadShelf.mockResolvedValue({ id: "uploads-c" });
    mock.api.shelfImportPaths.mockResolvedValue({
      queued: 1,
      names: ["Contrato.pdf"],
      atLimit: false,
    });
    await state.openThread("b");
    state.chatState.draft = "B draft";
    await importIntoChat(paths, "new", here);
    expect(mock.api.threadCreate).toHaveBeenCalledWith(null);
    expect(mock.api.shelfImportPaths).toHaveBeenCalledWith("uploads-c", paths);
    expect(state.chatState.activeThreadId).toBe("b");
    expect(state.chatState.draft).toBe("B draft");
    expect(state.chatState.uploadShelf).toBeNull();
  });

  it("keeps a file-picker import on its original conversation", async () => {
    const state = await import("./stores.svelte");
    await state.openThread("a");
    const picker = deferred<string[] | null>();
    mock.api.pickFiles.mockReturnValue(picker.promise);
    mock.api.threadEnsureUploadShelf.mockResolvedValue({ id: "uploads-a" });
    mock.api.shelfImportPaths.mockResolvedValue({ queued: 1, names: ["notes.md"], atLimit: false });
    const { importIntoChat } = await import("./file-import");
    const importing = importIntoChat();
    await state.openThread("b");
    state.chatState.draft = "B draft";
    picker.resolve(["/synthetic/notes.md"]);
    await importing;
    expect(mock.api.threadEnsureUploadShelf).toHaveBeenCalledWith("a");
    expect(state.chatState.activeThreadId).toBe("b");
    expect(state.chatState.draft).toBe("B draft");
    expect(state.chatState.uploadShelf).toBeNull();
    expect(state.chatState.drafts.a).toBe("notes.md");
  });
});

it("cancels the queued response once when Stop preceded its message ID", async () => {
  const { bootstrap, chatState } = await import("./stores.svelte");
  await bootstrap();
  chatState.cancelWhenQueued.t = true;
  chatState.outbound.t = true;
  mock.api.chatCancel.mockResolvedValue(undefined);
  for (const threadId of ["other", "t", "t"]) {
    mock.handlers.get("chat")!({
      kind: "queued",
      threadId,
      messageId: threadId + "-reply",
    });
  }
  expect(mock.api.chatCancel).toHaveBeenCalledExactlyOnceWith("t-reply");
  expect(chatState.cancelWhenQueued.t).toBeUndefined();
  expect(chatState.outbound.t).toBeUndefined();
});

it("reconciles optimistic user messages and restores an unacknowledged failed draft", async () => {
  const state = await import("./stores.svelte");
  await state.bootstrap();
  state.chatState.activeThreadId = "t";
  const user = {
    id: "local-1",
    role: "user" as const,
    text: "Question",
    ts: "",
    status: "done" as const,
    sources: [],
  };
  state.chatState.messages = [user, { ...user, id: "saved-user" }];
  mock.handlers.get("chat")!({
    kind: "queued",
    threadId: "t",
    messageId: "assistant",
    userMessageId: "saved-user",
  });
  expect(state.chatState.messages.map((m) => m.id)).toEqual(["saved-user"]);
  state.chatState.messages = [user];
  state.chatState.sentDrafts.t = "Question";
  state.chatState.draft = "";
  mock.handlers.get("chat")!({
    kind: "error",
    threadId: "t",
    messageId: "",
    error: "Save failed.",
  });
  expect(state.chatState.draft).toBe("Question");
  expect(state.chatState.messages).toEqual([]);
});

describe("bindLibraryShelfIfUnset", () => {
  const thread = {
    id: "t1",
    title: "T",
    shelfId: null as string | null,
    createdAt: "",
    updatedAt: "",
    messageCount: 1,
    avatarId: "a",
  };

  it("points Chat at a library Shelf when the conversation has none", async () => {
    mock.api.threadsList.mockResolvedValue([thread]);
    const state = await import("./stores.svelte");
    await state.bootstrap();
    await state.openThread("t1");
    expect(state.chatState.selectedShelfId).toBeNull();
    mock.api.threadsList.mockResolvedValue([{ ...thread, shelfId: "s1" }]);
    await state.bindLibraryShelfIfUnset("s1");
    expect(mock.api.threadSetShelf).toHaveBeenCalledWith("t1", "s1");
    expect(state.chatState.selectedShelfId).toBe("s1");
  });

  it("keeps B and its draft intact when A fails after navigation", async () => {
    const state = await import("./stores.svelte");
    const waiting = deferred<void>();
    mock.api.threadsList.mockResolvedValue([thread, { ...thread, id: "B", shelfId: "clients" }]);
    mock.api.threadSetShelf.mockReturnValueOnce(waiting.promise);
    await state.bootstrap();
    const linking = state.bindLibraryShelfIfUnset("purchasing");
    await state.openThread("B");
    state.fillDraft("draft B");
    state.app.threads[1]!.title = "Renamed";
    const quiet = vi.spyOn(console, "error").mockImplementation(() => {});
    try {
      waiting.reject(new Error("late failure"));
      await linking;
    } finally {
      quiet.mockRestore();
    }
    expect(state.chatState.activeThreadId).toBe("B");
    expect(state.chatState.draft).toBe("draft B");
    expect(state.chatState.selectedShelfId).toBe("clients");
    expect(state.app.threads[1]!.title).toBe("Renamed");
  });

  it("discards a thread list read before a confirmed Shelf change", async () => {
    const state = await import("./stores.svelte");
    mock.api.threadsList.mockResolvedValue([{ ...thread }]);
    await state.bootstrap();
    const waiting = deferred<(typeof thread)[]>();
    mock.api.threadsList.mockReturnValueOnce(waiting.promise);
    const stale = state.refreshThreads();
    await state.chooseShelf("s1");
    waiting.resolve([{ ...thread }]);
    await stale;
    await state.openThread(thread.id);
    expect(state.chatState.selectedShelfId).toBe("s1");
  });

  it("keeps the last confirmed choice after two consecutive picks", async () => {
    const state = await import("./stores.svelte");
    mock.api.threadsList.mockResolvedValue([{ ...thread }]);
    mock.api.shelvesList.mockResolvedValue([{ id: "first" }, { id: "second" }]);
    await state.bootstrap();
    const waiting = deferred<void>();
    mock.api.threadSetShelf
      .mockReturnValueOnce(waiting.promise)
      .mockRejectedValueOnce(new Error("second failed"));
    const quiet = vi.spyOn(console, "error").mockImplementation(() => {});
    try {
      const first = state.chooseShelf("first");
      const second = state.chooseShelf("second");
      expect(mock.api.threadSetShelf).toHaveBeenCalledTimes(1);
      waiting.resolve();
      await Promise.all([first, second]);
    } finally {
      quiet.mockRestore();
    }
    expect(state.preferredShelfForNew()).toBe("first");
    expect(state.chatState.selectedShelfId).toBe("first");
    expect(state.app.threads[0]!.shelfId).toBe("first");
  });

  it("lets a later navigation win over creating a conversation", async () => {
    const state = await import("./stores.svelte");
    mock.api.threadsList.mockResolvedValue([thread, { ...thread, id: "B", shelfId: "clients" }]);
    const creating = deferred<{ id: string }>();
    mock.api.threadCreate.mockReturnValueOnce(creating.promise);
    await state.bootstrap();
    const pending = state.newConversation();
    await state.openThread("B");
    state.fillDraft("draft B");
    creating.resolve({ id: "C" });
    await pending;
    expect(state.chatState.activeThreadId).toBe("B");
    expect(state.chatState.draft).toBe("draft B");
    expect(state.chatState.selectedShelfId).toBe("clients");
  });

  it("keeps an already selected library Shelf", async () => {
    mock.api.threadsList.mockResolvedValue([{ ...thread, shelfId: "s-keep" }]);
    const state = await import("./stores.svelte");
    await state.bootstrap();
    await state.openThread("t1");
    await state.bindLibraryShelfIfUnset("s-other");
    expect(mock.api.threadSetShelf).not.toHaveBeenCalled();
    expect(state.chatState.selectedShelfId).toBe("s-keep");
  });

  it("sets the composer Shelf when there is no open conversation", async () => {
    const state = await import("./stores.svelte");
    await state.bootstrap();
    state.chatState.selectedShelfId = null;
    await state.bindLibraryShelfIfUnset("s1");
    expect(mock.api.threadSetShelf).not.toHaveBeenCalled();
    expect(state.chatState.selectedShelfId).toBe("s1");
  });
});

describe("sendMessage", () => {
  it("creates the conversation, shows the question at once and keeps an early Stop", async () => {
    const state = await import("./stores.svelte");
    const sent = deferred<void>();
    mock.api.threadCreate.mockResolvedValue({ id: "t" });
    mock.api.chatSend.mockReturnValue(sent.promise);
    state.chatState.draft = " Question ";
    const sending = state.sendMessage();
    state.stopAnswer();
    expect(state.chatState.cancelWhenQueued).toEqual({ [NEW_THREAD]: true });
    await vi.waitFor(() =>
      expect(mock.api.chatSend).toHaveBeenCalledWith("t", "Question", null, [], undefined),
    );
    expect(state.chatState.messages.map((m) => m.text)).toEqual(["Question"]);
    expect(state.chatState.draft).toBe("");
    expect(state.chatState.outbound).toEqual({ t: true });
    expect(state.chatState.cancelWhenQueued).toEqual({ t: true });
    sent.resolve();
    await sending;
  });

  it("puts the question back in the composer when the send fails", async () => {
    const state = await import("./stores.svelte");
    state.chatState.activeThreadId = "t";
    state.chatState.draft = "Question";
    mock.api.chatSend.mockRejectedValue(new Error("errors.fallback"));
    await state.sendMessage();
    expect(state.chatState.draft).toBe("Question");
    expect(state.chatState.messages).toEqual([]);
    expect(state.chatState.outbound).toEqual({});
    expect(state.chatState.pending).toEqual({});
  });
});

it("restores an image-only draft when sending fails before acknowledgement", async () => {
  const state = await import("./stores.svelte");
  await state.bootstrap();
  state.chatState.activeThreadId = "t";
  const image = { id: "img_a", name: "screen.png", width: 100, height: 100, bytes: 100 };
  state.chatState.messages = [
    {
      id: "local-1",
      role: "user",
      text: "Describe this image",
      ts: "",
      status: "done",
      sources: [],
      images: [image],
    },
  ];
  state.chatState.sentDrafts.t = "";
  state.chatState.sentImages.t = [image];
  mock.handlers.get("chat")!({
    kind: "error",
    threadId: "t",
    messageId: "",
    error: "Save failed.",
  });
  expect(state.chatState.imageDrafts.t).toEqual([image]);
  expect(state.chatState.messages).toEqual([]);
  expect(state.chatState.sentImages.t).toBeUndefined();
});

describe("What's new", () => {
  it("opens once after an update to a line that has items, and remembers it", async () => {
    mock.api.settingsGet.mockResolvedValue({
      onboardingDone: true,
      textSize: "default",
      uiLocale: "en",
      resolvedLocale: "en",
      releaseLine: "1.4",
      whatsNewUnseen: true,
    });
    const state = await import("./stores.svelte");
    await state.bootstrap();
    expect(state.app.whatsNew).toBe(true);
    expect(mock.api.whatsNewSeen).toHaveBeenCalledTimes(1);
  });

  it("stays closed when there is nothing new to say", async () => {
    mock.api.settingsGet.mockResolvedValue({
      onboardingDone: true,
      textSize: "default",
      uiLocale: "en",
      resolvedLocale: "en",
      releaseLine: "0.1",
      whatsNewUnseen: true,
    });
    const state = await import("./stores.svelte");
    await state.bootstrap();
    expect(state.app.whatsNew).toBe(false);
    state.handleMenuAction("whats-new");
    expect(state.app.whatsNew).toBe(true);
    expect(mock.api.whatsNewSeen).not.toHaveBeenCalled();
  });
});

describe("an organization's AI", () => {
  const model = { file: "org.gguf", name: "Org AI", source: "organization", reference: "org.gguf" };
  const policy = { online: true, ai: true, modelsFolder: true, updatesOff: true, unreadable: null };
  const settings = (overrides: object) => ({
    onboardingDone: false,
    textSize: "default",
    uiLocale: "en",
    resolvedLocale: "en",
    activeModel: model,
    modelsFolder: { path: "/Shared/AIs", custom: true, missing: false },
    policy,
    ...overrides,
  });

  it("still gets a welcome, which has no AI to choose", async () => {
    mock.api.settingsGet.mockResolvedValue(settings({}));
    const state = await import("./stores.svelte");
    await state.bootstrap();
    expect(state.app.onboarding).toBe(true);
    expect(state.organizationAiMissing()).toBe(false);
  });

  it("doesn't welcome people who installed an AI themselves", async () => {
    mock.api.settingsGet.mockResolvedValue(settings({ policy: undefined }));
    const state = await import("./stores.svelte");
    await state.bootstrap();
    expect(state.app.onboarding).toBe(false);
  });

  it("points people to their IT department, not a download, when its file is gone", async () => {
    mock.api.settingsGet.mockResolvedValue(settings({ activeModelMissing: true }));
    const state = await import("./stores.svelte");
    await state.bootstrap();
    expect(state.organizationAiMissing()).toBe(true);
    expect(state.needsAiCopy()).toEqual({
      title: "policy.aiMissingTitle",
      body: "policy.aiMissing",
      action: "nav.settings",
    });
  });
});
