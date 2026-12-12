import { describe, expect, it } from "vitest";
import {
  findPlaceholders,
  fileListQuery,
  pinFileNames,
  placeholderAt,
  previewParts,
  replacePlaceholder,
} from "./placeholders";

describe("findPlaceholders", () => {
  it("finds each «slot»", () => {
    const slots = findPlaceholders("Compare «document A» and «document B»");
    expect(slots.map((slot) => slot.inner)).toEqual(["document A", "document B"]);
  });
});

describe("placeholderAt", () => {
  it("returns the slot under the cursor", () => {
    const text = "Brief of «document name» please";
    expect(placeholderAt(text, 0)).toBeNull();
    expect(placeholderAt(text, 9)?.inner).toBe("document name");
    expect(placeholderAt(text, 24)).toBeNull();
  });
});

describe("fileListQuery", () => {
  it("only lists files in explicitly typed file slots", () => {
    expect(fileListQuery("@ documento A")).toBe("");
    expect(fileListQuery("@")).toBe("");
    expect(fileListQuery("@Q3 plan")).toBe("q3 plan");
    for (const text of [
      "",
      "file title",
      "document",
      "language",
      "idioma",
      "paste the notes here",
    ]) {
      expect(fileListQuery(text)).toBeNull();
      expect(pinFileNames("«" + text + "»", ["a.pdf"])).toBe("«" + text + "»");
    }
  });
});

describe("replacePlaceholder", () => {
  it("swaps one slot for a file name", () => {
    const text = "Brief of «document name» please";
    const slot = findPlaceholders(text)[0]!;
    expect(replacePlaceholder(text, slot, "plan.pdf")).toBe("Brief of plan.pdf please");
  });
});

describe("pinFileNames", () => {
  it("fills file-name slots in order and leaves extras out", () => {
    expect(
      pinFileNames("Compare «@ document A» and «@ document B»", [
        "one.pdf",
        "two.pdf",
        "three.pdf",
      ]),
    ).toBe("Compare one.pdf and two.pdf");
  });

  it("does not fill paste or other free-text slots", () => {
    const paste = "Draft a reply.\n\n«paste the message here»";
    expect(pinFileNames(paste, ["notes.pdf"])).toBe(paste);
    expect(pinFileNames("Translate into «language».\n\n«paste the text here»", ["a.pdf"])).toBe(
      "Translate into «language».\n\n«paste the text here»",
    );
    expect(pinFileNames("What does this Shelf say about «topic»?", ["a.pdf"])).toBe(
      "What does this Shelf say about «topic»?",
    );
  });

  it("fills a document slot and leaves a paste slot", () => {
    expect(
      pinFileNames("Brief of «@ document name». Notes:\n«paste the notes here»", ["lease.pdf"]),
    ).toBe("Brief of lease.pdf. Notes:\n«paste the notes here»");
  });

  it("puts up to three names in an empty draft", () => {
    expect(pinFileNames("", ["a.pdf", "b.pdf"])).toBe("a.pdf, b.pdf");
    expect(pinFileNames("  ", ["a.pdf", "b.pdf", "c.pdf", "d.pdf"])).toBe("a.pdf, b.pdf, c.pdf");
  });

  it("appends a few names onto an existing draft", () => {
    expect(pinFileNames("Look at", ["a.pdf"])).toBe("Look at a.pdf");
    expect(pinFileNames("Look at ", ["a.pdf"])).toBe("Look at a.pdf");
    expect(pinFileNames("Look at", ["a.pdf", "b.pdf", "c.pdf", "d.pdf"])).toBe("Look at");
  });

  it("does nothing with an empty name list", () => {
    expect(pinFileNames("Hello «x»", [])).toBe("Hello «x»");
  });
});

describe("previewParts", () => {
  it("marks «placeholders» for highlight", () => {
    const parts = previewParts("Draft a reply.\n\n«paste the message here»");
    expect(parts.some((part) => part.ph && part.text.includes("paste"))).toBe(true);
    expect(parts.some((part) => !part.ph && part.text.includes("Draft"))).toBe(true);
  });
});
