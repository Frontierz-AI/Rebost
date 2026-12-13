import { describe, expect, it } from "vitest";
import { SAVE_FORMATS, type SavedDocument, type StoredMessage } from "./api";
import { answerText, canSave, suggestedFormat, withSaved } from "./saved-doc";

function answer(over: Partial<StoredMessage> = {}): StoredMessage {
  return {
    id: "m_1",
    role: "assistant",
    text: "# Plan\n\nStep one.",
    ts: "2026-11-25T10:00:00Z",
    sources: [],
    status: "done",
    ...over,
  };
}

const saved: SavedDocument = {
  status: "saved",
  fileName: "Plan.docx",
  format: "docx",
  shelfId: "s_1",
  documentId: "d_1",
  path: "/Shelves/Docs/Plan.docx",
};

describe("save a Chat answer", () => {
  it("offers a file after a completed answer, including retries", () => {
    expect(canSave(answer())).toBe(true);
    expect(canSave(answer(), true)).toBe(false);
    expect(canSave(answer({ status: "stopped" }))).toBe(false);
    expect(canSave(answer({ text: "  " }))).toBe(false);
    expect(canSave(answer({ role: "user" }))).toBe(false);
    expect(canSave(answer({ saved }))).toBe(false);
    expect(canSave(answer({ saved: { ...saved, status: "undone" } }))).toBe(true);
    expect(canSave(answer({ saved: { ...saved, status: "failed" } }))).toBe(true);
  });

  it("copies the file without the introduction, fences or closing notes", () => {
    const html = "<!doctype html><html><script>cards[S1]</script></html>";
    for (const text of [html, "Page:\n\n" + html, "Page:\n```html\n" + html + "\n```\nEnjoy."]) {
      expect(answerText(answer({ text, saved: { ...saved, format: "html" } }))).toBe(html);
      expect(answerText(answer({ text }))).toBe(text);
    }
    expect(
      answerText(answer({ text: "~~~csv\nx,y\n1,2\n~~~", saved: { ...saved, format: "csv" } })),
    ).toBe("x,y\n1,2");
  });

  it("suggests the page in an earlier answer even after a failed Word save", () => {
    expect(
      suggestedFormat(
        answer({
          text: "Guárdalo como juego.html.\n```html\n<!doctype html><html></html>\n```\nÁbrelo.",
          saved: { ...saved, status: "failed" },
        }),
      ),
    ).toBe("html");
    expect(suggestedFormat(answer({ text: "<HTML lang='es'><body>Hola</body></HTML>" }))).toBe(
      "html",
    );
    expect(suggestedFormat(answer({ text: "```csv\n1,2\n```" }))).toBe("csv");
    expect(suggestedFormat(answer({ text: "~~~TSV\na\tb\n~~~" }))).toBe("tsv");
    expect(suggestedFormat(answer({ text: "What is HTML?" }))).toBe("docx");
  });
});

describe("withSaved", () => {
  it("replaces only that answer", () => {
    const list = [answer({ id: "m_1" }), answer({ id: "m_2" })];
    const next = withSaved(list, "m_2", saved);
    expect(next[0]).toBe(list[0]);
    expect(next[1]?.saved).toEqual(saved);
    expect(list[1]?.saved).toBeUndefined();
  });
});

it("offers .docx first", () => {
  expect(SAVE_FORMATS[0]).toBe("docx");
});
