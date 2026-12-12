import { expect, it } from "vitest";
import { fileLabels } from "./file-labels";

it("distinguishes identical titles and paths across connected folders", () => {
  const docs = ["One/Offer.pdf", "Two/Offer.pdf", "Two\\offer.pdf", "Only.txt", "offer.pdf"].map(
    (relPath, i) => ({
      relPath,
      path: "/root" + i + "/" + relPath,
      fileName: relPath.split(/[\\/]/).at(-1)!,
      id: String(i),
    }),
  );
  expect([...fileLabels(docs).values()]).toEqual([
    "One/Offer.pdf",
    "/root1/Two/Offer.pdf",
    "/root2/Two/offer.pdf",
    "Only.txt",
    "/root4/offer.pdf",
  ]);
});
