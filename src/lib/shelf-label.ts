import type { DocumentMeta } from "./api";
import { t } from "./i18n.svelte";

/** Chat files share the managed folder with imports but have a distinct origin. */
export function sourceKey(doc: DocumentMeta): string {
  return doc.writtenByRebost ? "chat" : doc.sourceId;
}

export function documentOrigin(doc: DocumentMeta): string {
  if (doc.writtenByRebost) return t("appName");
  return doc.sourceType === "imported"
    ? t("shelves.imported")
    : t("documents.linked", { label: doc.sourceLabel });
}

/** Visible name for a conversation-only upload Shelf. */
export function uploadedFilesLabel(): string {
  return t("shelves.uploadedFiles");
}

export function isUploadShelf(shelf: { threadId?: string | null } | null | undefined): boolean {
  return Boolean(shelf?.threadId);
}

export function shelfDisplayName(shelf: { name: string; threadId?: string | null }): string {
  return isUploadShelf(shelf) ? uploadedFilesLabel() : shelf.name;
}

export function threadShelfSubtitle(
  thread: { shelfId?: string | null; uploadShelfId?: string | null },
  shelves: { id: string; name: string }[],
): string | null {
  const libraryId =
    thread.shelfId && thread.shelfId !== thread.uploadShelfId ? thread.shelfId : null;
  if (libraryId) {
    return shelves.find((shelf) => shelf.id === libraryId)?.name ?? null;
  }
  if (thread.uploadShelfId) return uploadedFilesLabel();
  return null;
}
