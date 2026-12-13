import { describe, expect, it } from "vitest";
import { emptyManifest, whatsNewManifest } from "../../scripts/latest-json.mjs";
import en from "$locales/en.json";
import { APP_LOCALES, applyLocale } from "./i18n.svelte";
import changelog from "../../CHANGELOG.md?raw";
import { lineVersion, publishedOn, releaseKey, updateItems, whatsNewItems } from "./whats-new";

describe("What's new", () => {
  it.each(["1.4", "1.5"])("dates the %s line as the changelog does", (line) => {
    expect(lineVersion(line)).toBe(line + ".0");
    expect(changelog).toContain("## [" + lineVersion(line) + "] - " + publishedOn(line));
    expect(publishedOn("0.1")).toBeUndefined();
  });

  it.each(["1.4", "1.5"])(
    "lists the %s items in every catalog with a bold lead and a body",
    async (line) => {
      expect(releaseKey("1.4")).toBe("v1_4");
      for (const locale of APP_LOCALES) {
        await applyLocale(locale);
        const items = whatsNewItems(line);
        expect(items, locale).toHaveLength(3);
        for (const item of items) {
          expect(item.lead, locale).toMatch(/\S/);
          expect(item.body, locale).toMatch(/\S/);
        }
      }
      await applyLocale("en");
      expect(whatsNewItems("1.4")[0]).toEqual({
        lead: "Talk to Rebost.",
        body: "Press the microphone in Chat and say it instead of typing. Speech is turned into text on this computer.",
      });
      expect(whatsNewItems("0.1")).toEqual([]);
    },
  );

  it("writes the same items into latest.json, with plain English notes", async () => {
    const manifest = await whatsNewManifest("1.5.0");
    for (const locale of APP_LOCALES) {
      await applyLocale(locale);
      expect(manifest[locale], locale).toEqual(whatsNewItems("1.5"));
    }
    const { notes } = await emptyManifest("1.5.0", "");
    expect(notes.split("\n")[0]).toBe(
      `${en.whatsNew.releases.v1_5.find.lead} ${en.whatsNew.releases.v1_5.find.body}`,
    );
    expect(notes).not.toMatch(/[*<]/);
    expect((await emptyManifest("1.4.0", "Custom notes")).notes).toBe("Custom notes");
    expect(await whatsNewManifest("0.1.0")).toEqual({});
  });

  it("shows this patch's changes in the updater, keeping the release line for earlier versions", async () => {
    const manifest = await whatsNewManifest("1.5.1");
    for (const locale of APP_LOCALES) {
      await applyLocale(locale);
      expect(manifest[locale], locale).toEqual(whatsNewItems("1.5.1"));
      expect(manifest[locale]?.[0]?.body).toContain("HTML");
    }
    expect(await whatsNewManifest("1.4.1")).toEqual(await whatsNewManifest("1.4.0"));
  });

  it("shows the update's items in the UI locale, then English, then nothing", () => {
    const update = {
      version: "1.4.0",
      currentVersion: "1.3.3",
      notes: "Plain notes",
      whatsNew: {
        en: [{ lead: "Talk.", body: "Say it." }],
        ca: [{ lead: "Parla.", body: "Digues-ho." }],
      },
    };
    expect(updateItems(update, "ca")).toEqual([{ lead: "Parla.", body: "Digues-ho." }]);
    expect(updateItems(update, "ja")).toEqual([{ lead: "Talk.", body: "Say it." }]);
    expect(updateItems({ ...update, whatsNew: null }, "ca")).toEqual([]);
    expect(
      updateItems({ ...update, whatsNew: { en: [{ lead: 1, body: "x" }] } } as never, "en"),
    ).toEqual([]);
  });
});
