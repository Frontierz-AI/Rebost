/** @vitest-environment jsdom */
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { api, events, type DocumentMeta, type ShelfHit, type ShelfView } from "./api";
import { app, chatState, closeConversation } from "./stores.svelte";
import { applyLocale } from "./i18n.svelte";
import { popupNativeMenu } from "./native-menu";
import ChatComposer from "./components/ChatComposer.svelte";
import ChatEmptyState from "./components/ChatEmptyState.svelte";
import SourcePanel from "./components/SourcePanel.svelte";
import ShelfMatches from "./components/ShelfMatches.svelte";
import RecordingActions from "./components/RecordingActions.svelte";
import ShelfDocumentTable from "./components/ShelfDocumentTable.svelte";
import OpenFiles from "./components/OpenFiles.svelte";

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
  expect(chatState.selections.new).toMatchObject({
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
  chatState.selections.new = scope;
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
      onAutoResize: vi.fn(),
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
  chatState.imports.new = 1;
  write("¿Quién confirma los plazos?");
  expect(send.disabled).toBe(true);
  enter();
  expect(onSend).not.toHaveBeenCalled();
  chatState.imports.new = 0;
  flushSync();
  expect(chatState.selections.new).toEqual(scope);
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
  target
    .querySelector("[role=dialog]")!
    .dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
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
