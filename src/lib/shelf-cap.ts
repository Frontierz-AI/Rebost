import { dateLocale, t } from "./i18n.svelte";

/** Files to scan unless the Shelf has a different setting. */
export const DEFAULT_FILE_LIMIT = 1_000;

/** The limits a Shelf can pick. Matches `FILE_LIMIT_CHOICES` in Rust. */
export const FILE_LIMIT_CHOICES = [1_000, 2_500, 5_000, 10_000] as const;

export const MAX_FILE_LIMIT = 10_000;

/** A file count in the app's language, like 2,500 or 2.500. */
export function formatCount(n: number): string {
  return n.toLocaleString(dateLocale());
}

/** Only library Shelves have an adjustable scan limit. */
export function shelfCapMessage(
  queued: number,
  limit = DEFAULT_FILE_LIMIT,
  adjustable = true,
): string {
  const vars = { count: formatCount(queued), limit: formatCount(limit) };
  if (!adjustable) {
    if (queued <= 0) return t("imports.capFull", vars);
    const added = t(queued === 1 ? "imports.addedOne" : "imports.addedMany", vars);
    return `${added} ${t("imports.capRest", vars)}`;
  }
  const added = queued ? t(queued === 1 ? "shelves.addedOne" : "shelves.addedMany", vars) : "";
  const next =
    limit < MAX_FILE_LIMIT
      ? t("shelves.capRaise", { setting: t("shelves.fileLimit") })
      : t("shelves.fileLimitHint");
  return [added, t("shelves.scanLimit", vars), next].filter(Boolean).join(" ");
}

/** A chat confirms successful attachments. A Shelf already shows the added files. */
export function importFeedback(
  queued: number,
  atLimit: boolean,
  skippedLong = 0,
  limit = DEFAULT_FILE_LIMIT,
  chat = false,
): string | null {
  const skipped = skippedLong ? t("imports.pathTooLong", { count: formatCount(skippedLong) }) : "";
  let message = "";
  if (atLimit) message = shelfCapMessage(queued, limit, !chat);
  else if (!queued) return skipped || t("imports.unsupported");
  else if (chat || skipped) {
    const scope = chat ? "imports" : "shelves";
    message = t(scope + (queued === 1 ? ".addedOne" : ".addedMany"), {
      count: formatCount(queued),
    });
  }
  return [message, skipped].filter(Boolean).join(" ") || null;
}
