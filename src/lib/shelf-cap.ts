import { t } from "./i18n.svelte";

/** Files to scan unless the Shelf has a different setting. */
const DEFAULT_FILE_LIMIT = 1_000;

/** The limits a Shelf can pick. Matches `FILE_LIMIT_CHOICES` in Rust. */
export const FILE_LIMIT_CHOICES = [1_000, 2_500, 5_000, 10_000] as const;

const MAX_FILE_LIMIT = 10_000;

/** Only library Shelves have an adjustable scan limit. */
export function shelfCapMessage(
  queued: number,
  limit = DEFAULT_FILE_LIMIT,
  adjustable = true,
): string {
  const vars = { count: queued, limit };
  if (!adjustable) {
    if (queued <= 0) return t("imports.capFull", vars);
    return `${t("imports.added", vars)} ${t("imports.capRest", vars)}`;
  }
  const added = queued ? t("shelves.added", vars) : "";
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
  const skipped = skippedLong ? t("imports.pathTooLong", { count: skippedLong }) : "";
  let message = "";
  if (atLimit) message = shelfCapMessage(queued, limit, !chat);
  else if (!queued) return skipped || t("imports.unsupported");
  else if (chat || skipped) {
    message = t(chat ? "imports.added" : "shelves.added", { count: queued });
  }
  return [message, skipped].filter(Boolean).join(" ") || null;
}
