import { describe, expect, it } from "vitest";
import { emptyManifest, whatsNewManifest } from "../../scripts/latest-json.mjs";
import { APP_LOCALES, catalogsByLocale } from "./i18n.svelte";
import changelog from "../../CHANGELOG.md?raw";
import { lineVersion, publishedOn, releaseKey, updateItems, whatsNewItems } from "./whats-new";

describe("What's new", () => {
  it("dates the 1.4 line as the changelog dates 1.4.0", () => {
    expect(lineVersion("1.4")).toBe("1.4.0");
    expect(changelog).toContain(`## [1.4.0] - ${publishedOn("1.4")}`);
    expect(publishedOn("0.1")).toBeUndefined();
  });

  it("lists the 1.4 items in every catalog with a bold lead and a body", () => {
    expect(releaseKey("1.4")).toBe("v1_4");
    for (const locale of APP_LOCALES) {
      const items = whatsNewItems(locale, "1.4");
      expect(items, locale).toHaveLength(3);
      for (const item of items) {
        expect(item.lead, locale).toMatch(/\S/);
        expect(item.body, locale).toMatch(/\S/);
      }
    }
    expect(whatsNewItems("en", "1.4")[0]).toEqual({
      lead: "Talk to Rebost.",
      body: "Press the microphone in Chat and say it instead of typing. Speech is turned into text on this computer.",
    });
    expect(whatsNewItems("en", "0.1")).toEqual([]);
  });

  it("writes the same items into latest.json, with plain English notes", async () => {
    const manifest = await whatsNewManifest("1.4.2");
    for (const locale of APP_LOCALES) {
      expect(manifest[locale], locale).toEqual(whatsNewItems(locale, "1.4"));
    }
    const { notes } = await emptyManifest("1.4.0", "");
    expect(notes.split("\n")[0]).toBe(
      `${catalogsByLocale.en.whatsNew.releases.v1_4.talk.lead} ${catalogsByLocale.en.whatsNew.releases.v1_4.talk.body}`,
    );
    expect(notes).not.toMatch(/[*<]/);
    expect((await emptyManifest("1.4.0", "Custom notes")).notes).toBe("Custom notes");
    expect(await whatsNewManifest("0.1.0")).toEqual({});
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
