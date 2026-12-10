/**
 * What's new in a release line. The UI catalogs are the only source: the main
 * window reads them here, and `scripts/latest-json.mjs` copies them into
 * `latest.json` so the Update window can show them before updating.
 */
import type { AppUpdate, WhatsNewItem } from "./api";
import { catalogsByLocale, type AppLocale } from "./i18n.svelte";

type Releases = Record<string, Record<string, WhatsNewItem>>;

/** The day each release line came out, as CHANGELOG.md dates its first version. */
const PUBLISHED: Record<string, string> = { "1.4": "2026-12-10" };

/** The version that opened a release line: "1.4" came out as 1.4.0. */
export function lineVersion(line: string): string {
  return `${line}.0`;
}

/** The ISO day `line` came out, when Rebost knows it. */
export function publishedOn(line: string): string | undefined {
  return PUBLISHED[line];
}

/** Catalog key of a release line: "1.4" is `whatsNew.releases.v1_4`. */
export function releaseKey(line: string): string {
  return `v${line.replaceAll(".", "_")}`;
}

function releases(locale: AppLocale): Releases | undefined {
  return (catalogsByLocale[locale] as { whatsNew?: { releases?: Releases } }).whatsNew?.releases;
}

/** Items for `line`, in English order, each text in `locale` when translated. */
export function whatsNewItems(locale: AppLocale, line: string): WhatsNewItem[] {
  const key = releaseKey(line);
  const local = releases(locale)?.[key] ?? {};
  return Object.entries(releases("en")?.[key] ?? {}).map(([id, english]) => ({
    lead: local[id]?.lead ?? english.lead,
    body: local[id]?.body ?? english.body,
  }));
}

function isItem(value: unknown): value is WhatsNewItem {
  const item = value as WhatsNewItem | null;
  return typeof item?.lead === "string" && typeof item.body === "string";
}

/**
 * The Update window's list: the UI locale, else English. Empty when
 * `latest.json` has none (releases before 1.4), and the window shows `notes`.
 */
export function updateItems(update: AppUpdate, locale: string): WhatsNewItem[] {
  const list = update.whatsNew?.[locale] ?? update.whatsNew?.en;
  return Array.isArray(list) ? list.filter(isItem) : [];
}
