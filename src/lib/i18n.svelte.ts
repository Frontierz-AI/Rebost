import en from "$locales/en.json";

const REVIEWED_LOCALES = ["en", "es", "ca"] as const;
export const DRAFT_LOCALES = [
  "pt",
  "fr",
  "ja",
  "de",
  "it",
  "sv",
  "nb",
  "nl",
  "cs",
  "el",
  "da",
  "fi",
] as const;
export const APP_LOCALES = [...REVIEWED_LOCALES, ...DRAFT_LOCALES] as const;
export type AppLocale = (typeof APP_LOCALES)[number];
export type LocalePref = "system" | AppLocale;

const catalogs = import.meta.glob<typeof en>(["../../locales/*.json", "!../../locales/en.json"], {
  import: "default",
});
let current = en;
let plurals = new Intl.PluralRules("en");
let numbers = new Intl.NumberFormat("en");
let request = 0;

export const i18n = $state({
  locale: "en" as AppLocale,
});

type Vars = Record<string, string | number>;

/** A message with one text per CLDR plural category of its language. */
type PluralForms = { other: string };

type KeysTo<T, Leaf> = {
  [K in keyof T & string]: T[K] extends Leaf
    ? K
    : T[K] extends string | PluralForms
      ? never
      : `${K}.${KeysTo<T[K], Leaf>}`;
}[keyof T & string];

type MessageKey = KeysTo<typeof en, string>;
type PluralKey = KeysTo<typeof en, PluralForms>;

function lookup(source: unknown, key: string, count: unknown): string | undefined {
  let cur: unknown = source;
  for (const part of key.split(".")) {
    if (!cur || typeof cur !== "object") return undefined;
    cur = (cur as Record<string, unknown>)[part];
  }
  if (cur && typeof cur === "object" && typeof count === "number") {
    const forms = cur as Record<string, unknown>;
    cur = forms[plurals.select(count)] ?? forms.other;
  }
  return typeof cur === "string" ? cur : undefined;
}

function interpolate(template: string, vars?: Vars): string {
  if (!vars) return template;
  return template.replace(/%\{(\w+)\}/g, (_, name: string) => {
    const value = vars[name];
    if (value == null) return `%{${name}}`;
    return typeof value === "number" ? numbers.format(value) : value;
  });
}

/**
 * Look up a catalog message. Plural messages pick the form for `count` with the
 * language's CLDR rules. Falls back to English, then to the key.
 */
export function t(key: MessageKey, vars?: Vars): string;
export function t(key: PluralKey, vars: Vars & { count: number }): string;
export function t<K extends string>(key: K extends PluralKey ? never : K, vars?: Vars): string;
export function t(key: string, vars?: Vars): string {
  void i18n.locale;
  const count = vars?.count;
  return interpolate(lookup(current, key, count) ?? lookup(en, key, count) ?? key, vars);
}

export async function applyLocale(locale: AppLocale) {
  const id = ++request;
  const catalog = locale === "en" ? en : await catalogs["../../locales/" + locale + ".json"]!();
  if (id !== request) return;
  current = catalog;
  plurals = new Intl.PluralRules(locale);
  numbers = new Intl.NumberFormat(locale);
  i18n.locale = locale;
  if (typeof document !== "undefined") {
    document.documentElement.lang = locale;
  }
}

export function isAppLocale(value: string): value is AppLocale {
  return (APP_LOCALES as readonly string[]).includes(value);
}

export function parseLocalePref(value: unknown): LocalePref {
  if (value === "system") return "system";
  if (typeof value === "string" && isAppLocale(value)) return value;
  return "system";
}

export function parseAppLocale(value: unknown): AppLocale {
  return typeof value === "string" && isAppLocale(value) ? value : "en";
}
