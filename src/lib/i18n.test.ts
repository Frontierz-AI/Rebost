import { pinFileNames, findPlaceholders } from "./placeholders";
import { describe, expect, it } from "vitest";
import { APP_LOCALES, DRAFT_LOCALES, applyLocale, i18n, t } from "./i18n.svelte";

import type english from "$locales/en.json";
const catalogs = import.meta.glob<typeof english>("../../locales/*.json", {
  eager: true,
  import: "default",
});
const catalogsByLocale = Object.fromEntries(
  APP_LOCALES.map((locale) => [locale, catalogs["../../locales/" + locale + ".json"]!]),
) as Record<(typeof APP_LOCALES)[number], typeof english>;

describe("catalogs", () => {
  it("keeps ready-to-send search and meeting drafts free of unfilled Recipe fields", () => {
    for (const [language, catalog] of Object.entries(catalogsByLocale)) {
      expect(findPlaceholders(catalog.recording.prompt), language).toEqual([]);
      expect(findPlaceholders(catalog.lookup.prompt), language).toEqual([]);
    }
  });

  it("uses the last requested locale even if an earlier load is still pending", async () => {
    await Promise.all([applyLocale("es"), applyLocale("en")]);
    expect(i18n.locale).toBe("en");
    expect(t("nav.shelves")).toBe("Shelves");
    await applyLocale("ca");
    expect(t("nav.shelves")).toBe("Estants");
    await applyLocale("en");
  });
  it("keeps the same keys in every shipped catalog", () => {
    const en = catalogKeys(catalogsByLocale.en).sort();
    for (const locale of APP_LOCALES) {
      expect(catalogKeys(catalogsByLocale[locale]).sort(), locale).toEqual(en);
    }
  });

  it("marks draft catalogs for a native-speaker check", () => {
    for (const locale of DRAFT_LOCALES) {
      const review = (catalogsByLocale[locale] as { _review?: string })._review;
      expect(review, locale).toMatch(/AI-generated/);
      expect(review, locale).toContain(`locales/${locale}.json`);
    }
  });

  it("looks up nested keys and interpolates", () => {
    expect(t("errors.shelfExists", { name: "Harbor" })).toBe(
      'A Shelf called "Harbor" already exists.',
    );
  });

  it("translates Chat, Shelves, and Recipes in the sidebar and View menu", () => {
    expect(catalogsByLocale.es.nav.chat).toBe("Chats");
    expect(catalogsByLocale.es.nav.shelves).toBe("Estantes");
    expect(catalogsByLocale.es.nav.recipes).toBe("Recetas");
    expect(catalogsByLocale.ca.nav.chat).toBe("Xat");
    expect(catalogsByLocale.ca.nav.shelves).toBe("Estants");
    expect(catalogsByLocale.ca.nav.recipes).toBe("Receptes");
    expect(catalogsByLocale.es.menu.chat).toBe(catalogsByLocale.es.nav.chat);
    expect(catalogsByLocale.ca.menu.recipes).toBe(catalogsByLocale.ca.nav.recipes);
    for (const locale of APP_LOCALES) {
      const nav = catalogsByLocale[locale].nav;
      const menu = catalogsByLocale[locale].menu;
      expect(menu.chat, locale).toBe(nav.chat);
      expect(menu.shelves, locale).toBe(nav.shelves);
      expect(menu.recipes, locale).toBe(nav.recipes);
    }
  });

  it.each(APP_LOCALES)("fills file fields and preserves free text in %s", (locale) => {
    const recipes = catalogsByLocale[locale].defaults.recipes;
    for (const [id, { prompt }] of Object.entries(recipes)) {
      const expected =
        id === "compare-documents"
          ? 2
          : ["one-page-brief", "document-key-terms"].includes(id)
            ? 1
            : 0;
      const filled = pinFileNames(prompt, ["one.pdf", "two.pdf"]);
      if (expected) {
        expect(filled).toContain("one.pdf");
        expect(filled.includes("two.pdf")).toBe(expected === 2);
        expect(filled).not.toContain("«");
      } else if (prompt.includes("«")) {
        expect(filled).toBe(prompt);
      }
    }
  });

  it("does not leave English Shelf in translated catalogs", () => {
    const englishShelf = /\bShelves?\b/;
    for (const locale of APP_LOCALES) {
      if (locale === "en") continue;
      for (const text of catalogStrings(catalogsByLocale[locale])) {
        expect(text, locale).not.toMatch(englishShelf);
      }
    }
    expect(catalogsByLocale.es.nav.shelves).toBe("Estantes");
    expect(catalogsByLocale.es.shelves.emptyTitle).toMatch(/estante/i);
    expect(catalogsByLocale.es.shelves.emptyBody).toMatch(/estante/i);
    expect(catalogsByLocale.es.shelves.createFirst).toMatch(/estante/i);
    expect(catalogsByLocale.ca.nav.shelves).toBe("Estants");
    expect(catalogsByLocale.ca.shelves.emptyTitle).toMatch(/estant/i);
  });
});

function catalogStrings(source: unknown): string[] {
  if (typeof source === "string") return [source];
  if (!source || typeof source !== "object") return [];
  return Object.entries(source as Record<string, unknown>).flatMap(([key, value]) =>
    key.startsWith("_") ? [] : catalogStrings(value),
  );
}

/** Nested string keys in a catalog, for the parity test. Keys starting with `_` are notes. */
function catalogKeys(source: unknown, prefix = ""): string[] {
  if (typeof source !== "object" || source == null) return [];
  const out: string[] = [];
  for (const [key, value] of Object.entries(source as Record<string, unknown>)) {
    if (key.startsWith("_")) continue;
    const path = prefix ? `${prefix}.${key}` : key;
    if (typeof value === "string") out.push(path);
    else out.push(...catalogKeys(value, path));
  }
  return out;
}
