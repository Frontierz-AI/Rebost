import { fileListQuery, pinFileNames, findPlaceholders } from "./placeholders";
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
    const en = Object.keys(messages(catalogsByLocale.en)).sort();
    for (const locale of APP_LOCALES) {
      expect(Object.keys(messages(catalogsByLocale[locale])).sort(), locale).toEqual(en);
    }
  });

  it("gives every plural message exactly the plural forms of its language", () => {
    for (const locale of APP_LOCALES) {
      const categories = new Intl.PluralRules(locale).resolvedOptions().pluralCategories;
      for (const [key, message] of Object.entries(messages(catalogsByLocale[locale]))) {
        if (typeof message === "string") continue;
        expect(Object.keys(message).sort(), `${locale} ${key}`).toEqual([...categories].sort());
      }
    }
  });

  it("picks Czech plural forms and formats the count", async () => {
    await applyLocale("cs");
    expect(t("chat.moved", { count: 1 })).toBe("Přesunut 1 soubor.");
    expect(t("chat.moved", { count: 3 })).toBe("Přesunuty 3 soubory.");
    expect(t("chat.moved", { count: 1.5 })).toBe("Přesunuto 1,5 souboru.");
    expect(t("chat.moved", { count: 5 })).toBe("Přesunuto 5 souborů.");
    expect(t("chat.moved", { count: 2500 })).toBe("Přesunuto 2\u00a0500 souborů.");
    await applyLocale("en");
    expect(t("chat.moved", { count: 1 })).toBe("Moved 1 file.");
    expect(t("chat.moved", { count: 2500 })).toBe("Moved 2,500 files.");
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
    const english = catalogsByLocale.en.defaults.recipes;
    const names = ["one.pdf", "two.pdf"];
    const fields = (prompt: string) =>
      findPlaceholders(prompt)
        .map((slot) => (fileListQuery(slot.inner) === null ? "text" : "file"))
        .sort();
    for (const [id, { prompt }] of Object.entries(catalogsByLocale[locale].defaults.recipes)) {
      const kinds = fields(prompt);
      expect(kinds, id).toEqual(fields(english[id as keyof typeof english].prompt));
      if (kinds.length === 0) continue;
      const filled = pinFileNames(prompt, names);
      const text = kinds.filter((kind) => kind === "text");
      expect(fields(filled), id).toEqual(text);
      expect(
        names.filter((name) => filled.includes(name)),
        id,
      ).toEqual(names.slice(0, kinds.length - text.length));
    }
  });

  it("does not leave English Shelf in translated catalogs", () => {
    const englishShelf = /\bShelves?\b/;
    for (const locale of APP_LOCALES) {
      if (locale === "en") continue;
      const texts = Object.values(messages(catalogsByLocale[locale])).flatMap((message) =>
        typeof message === "string" ? message : Object.values(message),
      );
      for (const text of texts) expect(text, locale).not.toMatch(englishShelf);
    }
    expect(catalogsByLocale.es.nav.shelves).toBe("Estantes");
    expect(catalogsByLocale.es.shelves.emptyTitle).toMatch(/estante/i);
    expect(catalogsByLocale.es.shelves.emptyBody).toMatch(/estante/i);
    expect(catalogsByLocale.es.shelves.createFirst).toMatch(/estante/i);
    expect(catalogsByLocale.ca.nav.shelves).toBe("Estants");
    expect(catalogsByLocale.ca.shelves.emptyTitle).toMatch(/estant/i);
  });
});

type Message = string | Record<string, string>;

/** Messages by dotted key: strings, and plural forms by category. Keys starting with `_` are notes. */
function messages(source: object, prefix = ""): Record<string, Message> {
  const out: Record<string, Message> = {};
  for (const [key, value] of Object.entries(source)) {
    if (key.startsWith("_")) continue;
    const path = prefix ? `${prefix}.${key}` : key;
    if (typeof value === "string" || "other" in value) out[path] = value;
    else Object.assign(out, messages(value, path));
  }
  return out;
}
