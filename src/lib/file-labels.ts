import type { DocumentMeta } from "./api";

type FileRef = Pick<DocumentMeta, "id" | "fileName" | "relPath" | "path">;

function key(path: string) {
  return path.replaceAll("\\", "/").trim().replace(/\s+/g, " ").toLowerCase();
}

/** Use the shortest unambiguous spelling accepted by open_shelf_file. */
export function fileLabels(files: FileRef[]): Map<string, string> {
  const aliases = new Map<string, string | null>();
  for (const doc of files) {
    for (const path of [doc.fileName, doc.relPath, doc.path]) {
      const alias = key(path);
      aliases.set(alias, !aliases.has(alias) || aliases.get(alias) === doc.id ? doc.id : null);
    }
  }
  return new Map(
    files.map((doc) => {
      const label = [doc.fileName, doc.relPath].find((path) => aliases.get(key(path)) === doc.id);
      return [doc.id, (label ?? doc.path).replaceAll("\\", "/")];
    }),
  );
}
