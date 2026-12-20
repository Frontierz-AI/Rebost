/** @vitest-environment jsdom */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import {
  api,
  events,
  type DocumentMeta,
  type ShelfHit,
  type ShelfView,
  type StoredMessage,
  type SavedDocument,
} from "./api";
import { app, chatState, closeConversation, setNotifier } from "./stores.svelte";
import { NEW_THREAD } from "./chat-reducer";
import { applyLocale } from "./i18n.svelte";
import { popupNativeMenu } from "./native-menu";
import ChatComposer from "./components/ChatComposer.svelte";
import ChatEmptyState from "./components/ChatEmptyState.svelte";
import SourcePanel from "./components/SourcePanel.svelte";
import ShelfMatches from "./components/ShelfMatches.svelte";
import RecordingActions from "./components/RecordingActions.svelte";
import ShelfDocumentTable from "./components/ShelfDocumentTable.svelte";
import OpenFiles from "./components/OpenFiles.svelte";
import ChatFile from "./components/ChatFile.svelte";
import AnonymizeModal from "./components/AnonymizeModal.svelte";
import ShelvesView from "./views/ShelvesView.svelte";
import * as files from "./files";

vi.mock("./platform", () => ({
  isMac: () => true,
  isWindows: () => false,
  osFamily: () => "macos",
}));
vi.mock("./native-menu", () => ({ popupNativeMenu: vi.fn(async () => {}) }));
vi.mock("./motion", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./motion")>()),
  overlay: () => ({ duration: 0 }),
  dialogPanel: () => ({ duration: 0 }),
  sheetPanel: () => ({ duration: 0 }),
}));

const doc = {
  id: "d_1",
  shelfId: "s",
  relPath: "Calls/meeting.mp3",
  path: "/test/meeting.mp3",
  fileName: "meeting.mp3",
  hash: "v1",
  format: "mp3",
  status: "ready",
  updatedAt: "2026-03-10T12:00:00Z",
  sourceType: "imported",
  piiTotal: 0,
} as DocumentMeta;
const hit: ShelfHit = {
  source: {
    shelfId: doc.shelfId,
    documentId: doc.id,
    sid: "",
    title: doc.fileName,
    path: doc.path,
    score: 1,
    section: "0:05",
    anchor: { hash: doc.hash, quote: "El presupuesto se envía el martes." },
  },
  snippet: [
    { text: "El ", mark: false },
    { text: "presupuesto", mark: true },
    { text: " se envía el martes.", mark: false },
  ],
};
const target = document.body;
let mounted: Record<string, unknown>;
beforeEach(async () => {
  await applyLocale("es");
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
  vi.stubGlobal("matchMedia", () => ({ matches: true }));
  closeConversation();
  app.whatsNew = false;
  app.voiceOffer = null;
});
afterEach(async () => {
  if (mounted) await unmount(mounted);
  setNotifier(() => {});
  app.shelves = [];
  app.openShelfId = null;
  app.view = "chat";
  delete app.documents.s;
  target.replaceChildren();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it("highlights literal local results and pins only those files to an editable Chat", async () => {
  const search = vi.spyOn(api, "shelfSearch").mockResolvedValue({ hits: [hit], more: true });
  mounted = mount(ShelfMatches, {
    target,
    props: {
      shelfId: doc.shelfId,
      documents: [doc],
      filtered: true,
      hasFileNames: false,
      query: "presupuesto",
      onClear: vi.fn(),
    },
  });
  flushSync();
  await vi.waitFor(() => expect(target.querySelector("mark")?.textContent).toBe("presupuesto"));
  expect(search).toHaveBeenCalledWith("s", "presupuesto", ["d_1"]);
  expect(target.textContent).toContain("0:05");
  expect(target.textContent).toContain("Hay más coincidencias");
  target.querySelector<HTMLButtonElement>("section .btn-outline")!.click();
  expect(chatState.selections[NEW_THREAD]).toMatchObject({
    shelfId: "s",
    query: "presupuesto",
    files: [{ id: "d_1", hash: "v1" }],
  });
  expect(app.view).toBe("chat");
  expect(chatState.draft).toContain("presupuesto");
});

it("keeps the scope while rewriting and applies the same send rules to Enter and click", () => {
  const onSend = vi.fn();
  const scope = { shelfId: "s", files: [{ id: doc.id, hash: doc.hash, name: doc.fileName }] };
  chatState.selections[NEW_THREAD] = scope;
  chatState.draft = "Primera pregunta";
  mounted = mount(ChatComposer, {
    target,
    props: {
      composerEl: null,
      hasModel: true,
      showUploads: true,
      generating: false,
      onSend,
      onStop: vi.fn(),
      onChooseShelf: vi.fn(),
    },
  });
  flushSync();
  const box = target.querySelector("textarea")!;
  const send = target.querySelector<HTMLButtonElement>('[aria-label="Enviar mensaje"]')!;
  function write(text: string) {
    box.value = text;
    box.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
  }
  function enter() {
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  }
  write("");
  expect(send.disabled).toBe(true);
  enter();
  chatState.imports[NEW_THREAD] = 1;
  write("¿Quién confirma los plazos?");
  expect(send.disabled).toBe(true);
  enter();
  expect(onSend).not.toHaveBeenCalled();
  chatState.imports[NEW_THREAD] = 0;
  flushSync();
  expect(chatState.selections[NEW_THREAD]).toEqual(scope);
  expect(send.disabled).toBe(false);
  enter();
  expect(onSend).toHaveBeenCalledOnce();
});

it("shows progress and then the two recording actions on an empty chat", async () => {
  app.documents.s = [{ ...doc, status: "reading" }];
  const recording = app.documents.s[0]!;
  mounted = mount(ChatEmptyState, { target, props: { recording } });
  flushSync();
  expect(target.textContent).toContain("Transcribiendo la grabación");
  expect(target.querySelectorAll("button")).toHaveLength(0);
  recording.status = "ready";
  flushSync();
  expect([...target.querySelectorAll("button")].map((el) => el.textContent?.trim())).toEqual([
    "Ver transcripción",
    "Preparar acta",
  ]);
});

it("opens the matched page without repeating the quote", async () => {
  const quote = "El presupuesto se envía el martes.";
  vi.spyOn(api, "documentText").mockResolvedValue({
    text: quote + "\n\nLlamar a Marta.",
    path: "/test/acta.pdf",
    startChar: 0,
    endChar: 50,
    totalChars: 50,
    versionChanged: false,
    windowChars: 8000,
  });
  const source = { ...hit.source, title: "acta.pdf", path: "/test/acta.pdf", pageStart: 2 };
  mounted = mount(SourcePanel, { target, props: { source, onClose: vi.fn() } });
  await vi.waitFor(() => expect(target.textContent).toContain("Llamar a Marta."));
  expect(target.textContent?.split(quote)).toHaveLength(2);
  expect(target.querySelector("blockquote")?.textContent?.trim()).toBe(quote);
});

it("opens a transcript at the beginning, plays one time mark and keeps the recording in its chat", async () => {
  const text = vi.spyOn(api, "documentText").mockResolvedValue({
    text: "## 0:05\n\nEl presupuesto.",
    path: doc.path,
    startChar: 0,
    endChar: 25,
    totalChars: 25,
    versionChanged: false,
    windowChars: 8000,
  });
  const play = vi.spyOn(api, "recordingClip").mockResolvedValue(new ArrayBuffer(32));
  const revoke = vi.fn();
  vi.stubGlobal("URL", { createObjectURL: () => "blob:clip", revokeObjectURL: revoke });
  vi.spyOn(HTMLMediaElement.prototype, "play").mockResolvedValue();
  vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});
  chatState.activeThreadId = "t";
  chatState.uploadShelf = { id: "s" } as NonNullable<typeof chatState.uploadShelf>;
  chatState.draft = doc.fileName;
  mounted = mount(RecordingActions, { target, props: { doc, upload: true } });
  flushSync();
  const [read, minutes] = target.querySelectorAll("button");
  read!.click();
  await vi.waitFor(() => expect(target.querySelector("button[aria-label*='0:05']")).toBeTruthy());
  expect(text).toHaveBeenCalledWith(
    "s",
    "d_1",
    expect.objectContaining({ sourceHash: "v1", startChar: 0 }),
  );
  target.querySelector<HTMLButtonElement>("button[aria-label*='0:05']")!.click();
  await vi.waitFor(() => expect(target.querySelector("audio")?.src).toBe("blob:clip"));
  expect(play).toHaveBeenCalledWith("s", "d_1", "v1", 5000);
  target.querySelector("dialog")!.dispatchEvent(new Event("cancel", { cancelable: true }));
  await vi.waitFor(() => expect(revoke).toHaveBeenCalledWith("blob:clip"));
  minutes!.click();
  expect(chatState.activeThreadId).toBe("t");
  expect(chatState.draft).toContain("acta");
  expect(chatState.selections.t?.files[0]?.id).toBe("d_1");
});

it("keeps Enter for the drawer and returns focus to the file selected in Quick Look", async () => {
  const preview = vi.spyOn(api, "quickLook").mockResolvedValue("d_2");
  const second = { ...doc, id: "d_2", fileName: "two.pdf" };
  const onOpen = vi.fn();
  mounted = mount(ShelfDocumentTable, {
    target,
    props: { visibleDocs: [doc, second], onOpen, onClear: vi.fn(), onRetry: vi.fn() },
  });
  flushSync();
  const first = target.querySelector<HTMLButtonElement>("button[data-row='0']")!;
  first.focus();
  first.dispatchEvent(new KeyboardEvent("keydown", { key: " ", bubbles: true }));
  await vi.waitFor(() =>
    expect(document.activeElement).toBe(target.querySelector("button[data-row='1']")),
  );
  expect(preview).toHaveBeenCalledWith("s", ["d_1", "d_2"], 0);
  expect(onOpen).not.toHaveBeenCalled();
  first.click();
  expect(onOpen).toHaveBeenCalledWith(doc);
  first.dispatchEvent(new KeyboardEvent("keydown", { key: "F10", shiftKey: true, bubbles: true }));
  expect(popupNativeMenu).toHaveBeenCalledWith(
    expect.arrayContaining([expect.objectContaining({ text: "Preguntar sobre este archivo" })]),
    first,
  );
});

it("does not copy files on startup or on dismissal of an Open With request", async () => {
  const close = vi.fn();
  vi.spyOn(events, "openFiles").mockResolvedValue(close);
  vi.spyOn(api, "openFilesPending")
    .mockResolvedValueOnce(["/test/one file.pdf", "/test/otra.txt"])
    .mockResolvedValue([]);
  const resolve = vi.spyOn(api, "openFilesResolve").mockResolvedValue([]);
  const copy = vi.spyOn(api, "shelfImportPaths");
  mounted = mount(OpenFiles, { target });
  await tick();
  await vi.waitFor(() => expect(target.textContent).toContain("one file.pdf"));
  expect(resolve).not.toHaveBeenCalled();
  target.querySelector<HTMLButtonElement>("button")!.click();
  await vi.waitFor(() =>
    expect(resolve).toHaveBeenCalledWith(["/test/one file.pdf", "/test/otra.txt"], false),
  );
  expect(copy).not.toHaveBeenCalled();
});

it("keeps the Shelf opened while an Open With copy finishes in the background", async () => {
  const paths = ["/test/Contrato.pdf"];
  app.view = "shelves";
  app.openShelfId = null;
  app.shelves = ["contracts", "clients"].map((id) => ({ id, name: id }) as ShelfView);
  vi.spyOn(events, "openFiles").mockResolvedValue(vi.fn());
  const pending = vi
    .spyOn(api, "openFilesPending")
    .mockResolvedValueOnce(paths)
    .mockResolvedValue([]);
  vi.spyOn(api, "openFilesResolve").mockResolvedValue(paths);
  vi.spyOn(api, "importHasAudio").mockResolvedValue(false);
  const copy = vi.spyOn(api, "shelfImportPaths").mockImplementation(async () => {
    app.openShelfId = "clients";
    return { queued: 1, names: ["Contrato.pdf"], atLimit: false };
  });
  mounted = mount(OpenFiles, { target });
  await vi.waitFor(() => expect(target.querySelector("select")).toBeTruthy());
  const select = target.querySelector("select")!;
  select.value = "contracts";
  select.dispatchEvent(new Event("change", { bubbles: true }));
  target.querySelectorAll("button")[1]!.click();
  await vi.waitFor(() => expect(pending).toHaveBeenCalledTimes(2));
  expect(copy).toHaveBeenCalledWith("contracts", paths);
  expect(app.openShelfId).toBe("clients");
});

const page: SavedDocument = {
  status: "saved",
  fileName: "Juego.html",
  format: "html",
  path: "/test/Juego.html",
};
const reply: StoredMessage = {
  id: "m_page",
  role: "assistant",
  status: "done",
  ts: "2026-01-01T00:00:00Z",
  text: "Aquí tienes el código.\n```html\n<html>Juego</html>\n```",
  sources: [],
};

it("keeps an empty linked folder visible and ready for the first file", async () => {
  const toast = vi.fn();
  setNotifier(toast);
  const empty: ShelfView = {
    id: "s",
    name: "Desde cero",
    managedPath: "/test/s",
    thinkLevel: "off",
    fileLimit: 1000,
    linkedFolders: [],
    stats: {
      files: 0,
      waiting: 0,
      searchable: 0,
      reading: 0,
      errors: 0,
      filesWithPii: 0,
      pii: { total: 0, categories: {} },
    },
  };
  const linked = {
    ...empty,
    linkedFolders: [{ sourceId: "l_1", path: "/test/Nueva", label: "Nueva" }],
  };
  vi.spyOn(files, "listenFileDrop").mockReturnValue(() => {});
  vi.spyOn(api, "shelfAddLinked").mockResolvedValue({ shelf: linked, queued: 0, atLimit: false });
  vi.spyOn(api, "shelvesList").mockResolvedValue([linked]);
  vi.spyOn(api, "shelfDocuments").mockResolvedValue([]);
  app.view = "shelves";
  app.openShelfId = "s";
  app.shelves = [empty];
  chatState.selectedShelfId = null;
  mounted = mount(ShelvesView, { target });
  flushSync();
  const button = [...target.querySelectorAll("button")].find((b) =>
    b.textContent?.includes("Sincronizar carpeta"),
  );
  expect(button).toBeTruthy();
  button!.click();
  await vi.waitFor(() => expect(target.textContent).toContain("Nueva"));
  expect(target.textContent).toContain("aparecerán aquí");
  expect(chatState.selectedShelfId).toBe("s");
  expect(toast).not.toHaveBeenCalled();
  app.documents.s = [{ ...doc, sourceId: "l_1", sourceType: "linked", sourceLabel: "Nueva" }];
  await tick();
  expect(target.textContent).toContain("meeting.mp3");
  expect(target.textContent).toContain("Nueva");
  app.documents.s = [
    ...app.documents.s,
    {
      ...doc,
      id: "d_game",
      fileName: "Juego.html",
      sourceId: "imported",
      format: "html",
      writtenByRebost: true,
    },
  ];
  await tick();
  const filter = target.querySelector<HTMLSelectElement>("#shelf-filter-source")!;
  expect(filter.textContent).toContain("Rebost");
  filter.value = "chat";
  filter.dispatchEvent(new Event("change"));
  await tick();
  expect(target.textContent).toContain("Juego.html");
  expect(target.textContent).not.toContain("meeting.mp3");
  target.querySelector<HTMLButtonElement>("[data-synced-chip] button")!.click();
  await tick();
  expect(target.textContent).toContain("meeting.mp3");
  expect(target.textContent).not.toContain("Juego.html");
});

it("opens a saved HTML file only on double-click or explicit Open", async () => {
  const open = vi.spyOn(api, "chatOpenSaved").mockResolvedValue(undefined);
  const copy = vi.spyOn(api, "chatExportSaved").mockResolvedValue(false);
  mounted = mount(ChatFile, {
    target,
    props: { message: { ...reply, saved: page }, threadId: "t_a", shelfId: null },
  });
  flushSync();
  expect(target.textContent).toContain("Guardado en esta conversación");
  const file = target.querySelector('button[aria-label="Abrir Juego.html"]')!;
  file.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 }));
  expect(open).not.toHaveBeenCalled();
  file.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, detail: 2 }));
  await tick();
  expect(open).toHaveBeenCalledExactlyOnceWith("t_a", "m_page");
  const button = (text: string) =>
    [...target.querySelectorAll("button")].find((b) => b.textContent?.trim() === text)!;
  await vi.waitFor(() => expect(button("Abrir").disabled).toBe(false));
  button("Abrir").click();
  await tick();
  expect(open).toHaveBeenCalledTimes(2);
  await vi.waitFor(() => expect(button("Guardar como…").disabled).toBe(false));
  button("Guardar como…").click();
  await tick();
  expect(copy).toHaveBeenCalledExactlyOnceWith("t_a", "m_page");
  expect(target.textContent).toContain("Juego.html");
});

it("keeps the file in the conversation even if Save As is cancelled", async () => {
  chatState.activeThreadId = "t_a";
  chatState.messages = [reply];
  const create = vi.spyOn(api, "chatSaveMessage").mockResolvedValue(page);
  const copy = vi.spyOn(api, "chatExportSaved").mockResolvedValue(false);
  mounted = mount(ChatFile, { target, props: { message: reply, threadId: "t_a", shelfId: null } });
  flushSync();
  expect(target.querySelector("select")!.value).toBe("html");
  target.querySelector("button")!.click();
  await vi.waitFor(() => expect(copy).toHaveBeenCalledExactlyOnceWith("t_a", "m_page"));
  expect(create).toHaveBeenCalledExactlyOnceWith("t_a", "m_page", "html");
  expect(chatState.messages[0]?.saved).toEqual(page);
});

it("recovers a fenced page on a Shelf without opening a chooser or changing another chat", async () => {
  chatState.activeThreadId = "t_a";
  const failed = {
    ...reply,
    saved: { ...page, fileName: "game.docx", format: "docx", status: "failed" },
  } as StoredMessage;
  const save = vi.spyOn(api, "chatSaveMessage").mockImplementation(async () => {
    chatState.activeThreadId = "t_b";
    chatState.messages = [reply];
    return { ...page, shelfId: "s", documentId: "d_game" };
  });
  const copy = vi.spyOn(api, "chatExportSaved");
  mounted = mount(ChatFile, { target, props: { message: failed, threadId: "t_a", shelfId: "s" } });
  flushSync();
  expect(target.querySelector("select")!.value).toBe("html");
  expect(target.textContent).toContain("Guardar en el estante");
  target.querySelector("button")!.click();
  await tick();
  expect(save).toHaveBeenCalledExactlyOnceWith("t_a", "m_page", "html");
  expect(copy).not.toHaveBeenCalled();
  expect(chatState.messages[0]?.saved).toBeUndefined();
});

it("previews an anonymized copy and saves it with the replacements left on", async () => {
  const toast = vi.fn();
  setNotifier(toast);
  vi.spyOn(api, "documentAnonymizePreview").mockResolvedValue({
    hash: "v1",
    items: [
      { category: "name", value: "Ana García", placeholder: "[Persona 1]", count: 2 },
      { category: "email", value: "ana@example.com", placeholder: "[Correo 1]", count: 1 },
    ],
    pieces: [
      { text: "Nombre: " },
      { text: "Ana García", item: 0 },
      { text: ", " },
      { text: "ana@example.com", item: 1 },
      { text: ". Firma " },
      { text: "ANA GARCÍA", item: 0 },
    ],
  });
  const save = vi.spyOn(api, "documentAnonymizeSave").mockResolvedValue("meeting (anonimizado).md");
  const onClose = vi.fn();
  mounted = mount(AnonymizeModal, { target, props: { doc, onClose } });
  const preview = () => target.querySelector("pre")!.textContent;
  await vi.waitFor(() =>
    expect(preview()).toBe("Nombre: [Persona 1], [Correo 1]. Firma [Persona 1]"),
  );
  expect(target.textContent).toContain("[Persona 1] · 2 veces");
  expect(target.textContent).toContain("[Correo 1] · 1 vez");
  const boxes = target.querySelectorAll<HTMLInputElement>('input[type="checkbox"]');
  expect([...boxes].map((box) => box.checked)).toEqual([true, true]);
  boxes[1]!.click();
  flushSync();
  expect(preview()).toBe("Nombre: [Persona 1], ana@example.com. Firma [Persona 1]");
  const format = target.querySelector("select")!;
  expect(format.value).toBe("docx");
  format.value = "md";
  format.dispatchEvent(new Event("change"));
  [...target.querySelectorAll("button")]
    .find((b) => b.textContent?.trim() === "Guardar copia")!
    .click();
  await vi.waitFor(() => expect(onClose).toHaveBeenCalledOnce());
  expect(save).toHaveBeenCalledExactlyOnceWith("s", "d_1", "v1", [1], "md");
  expect(toast).toHaveBeenCalledWith("meeting (anonimizado).md se ha guardado en el estante.");
});
