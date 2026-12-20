import { afterEach, describe, expect, it, vi } from "vitest";
import { applyLocale } from "./i18n.svelte";
import {
  catalogHostLabel,
  downloadErrorMessage,
  formatCount,
  formatReleased,
  formatWhen,
  piiEmptyHint,
  piiLabel,
  runsEmulatedOnArm,
  userFacingError,
} from "./api";

describe("runsEmulatedOnArm", () => {
  it("flags only the x64 copy on an ARM PC", () => {
    expect(runsEmulatedOnArm({ processArch: "x86_64", osArch: "aarch64" })).toBe(true);
    expect(runsEmulatedOnArm({ processArch: "aarch64", osArch: "aarch64" })).toBe(false);
    expect(runsEmulatedOnArm({ processArch: "x86_64", osArch: "x86_64" })).toBe(false);
  });
});

describe("formatCount", () => {
  it("compacts Hugging Face download totals in the app's language", async () => {
    expect(formatCount(999)).toBe("999");
    expect(formatCount(1200)).toBe("1.2K");
    expect(formatCount(12_000_000)).toBe("12M");
    await applyLocale("es");
    expect(formatCount(1200)).toBe("1,2\u00a0mil");
    await applyLocale("en");
  });
});

describe("catalogHostLabel", () => {
  it("names Hugging Face when both catalogs list the AI", () => {
    expect(catalogHostLabel("huggingface")).toBe("Hugging Face");
    expect(catalogHostLabel("huggingface+ollama")).toBe("Hugging Face");
    expect(catalogHostLabel("ollama")).toBe("Ollama");
  });
});

describe("public errors", () => {
  it("uses the same translated cause for a failed command or download", async () => {
    expect(downloadErrorMessage("cancelled")).toBeNull();
    expect(downloadErrorMessage("errors.switchFailed")).toContain("previous");
    expect(userFacingError("errors.warmupFailed")).toContain("smaller");
    expect(userFacingError("errors.warmupFailed")).toBe(
      downloadErrorMessage("errors.warmupFailed"),
    );
    expect(userFacingError("errors.shelfExists:Notes: 2026")).toContain("Notes: 2026");
    try {
      await applyLocale("es");
      expect(userFacingError("errors.warmupFailed")).toBe(
        downloadErrorMessage("errors.warmupFailed"),
      );
      expect(userFacingError("errors.warmupFailed")).not.toContain("smaller");
    } finally {
      await applyLocale("en");
    }
  });

  it("distinguishes absence of image input from a failed start", () => {
    expect(userFacingError("images.startFailed")).toContain("Chat still works");
    expect(userFacingError("images.unavailable")).toContain("Choose another AI");
  });

  it("keeps paths, technical details and unknown codes out of toasts", () => {
    for (const raw of [
      "Read /tmp/private.txt.",
      "panic src/engine/ready.rs:120",
      "errors.unknown",
    ]) {
      expect(userFacingError(raw)).toBe("Something went wrong. Try again.");
    }
  });
});

describe("dates", () => {
  afterEach(async () => {
    vi.useRealTimers();
    await applyLocale("en");
  });

  it("names the last week's days and dates in the interface language", async () => {
    vi.useFakeTimers({ now: new Date(2026, 2, 20, 15) });
    const day = (date: number, hour = 9) => new Date(2026, 2, date, hour).toISOString();
    expect(formatWhen(day(20))).toBe("Today");
    expect(formatWhen(day(19, 23))).toBe("Yesterday");
    expect(formatWhen(day(17))).toBe("3 days ago");
    expect(formatWhen(day(10))).toBe("Mar 10, 2026");
    expect(formatWhen("not a date")).toBe("—");
    await applyLocale("es");
    expect(formatWhen(day(19))).toBe("Ayer");
    expect(formatWhen(day(17))).toBe("Hace 3 días");
    expect(formatWhen(day(10))).toBe("10 mar 2026");
  });

  it("names the release month in the interface language", async () => {
    expect(formatReleased("2025-01")).toBe("January 2025");
    expect(formatReleased("2025-01-15T10:00:00Z")).toBe("January 2025");
    expect(formatReleased("2025")).toBe("2025");
    await applyLocale("de");
    expect(formatReleased("2025-03")).toBe("März 2025");
  });
});

describe("Privacy Lens labels", () => {
  afterEach(() => applyLocale("en"));

  it("limits the empty-state claim to information Rebost recognizes", () => {
    expect(piiEmptyHint()).toContain("it recognizes");
  });

  it("identifies the country of Social Security numbers", async () => {
    expect(piiLabel("ssn", 1)).toBe("US Social Security number");
    expect(piiLabel("ssn", 2)).toBe("US Social Security numbers");
    await applyLocale("nl");
    expect(piiLabel("ssn", 1)).toBe("Amerikaans socialezekerheidsnummer");
  });

  it("uses Czech count forms for one, two to four, and other totals", async () => {
    await applyLocale("cs");
    expect(piiLabel("email", 1)).toBe("e-mailová adresa");
    for (const count of [2, 3, 4]) {
      expect(piiLabel("email", count)).toBe("e-mailové adresy");
    }
    for (const count of [0, 5, 11, 21, 22, 104]) {
      expect(piiLabel("email", count)).toBe("e-mailových adres");
    }
    expect(piiLabel("phone", 2)).toBe("telefonní čísla");
    expect(piiLabel("phone", 5)).toBe("telefonních čísel");
  });

  it("keeps Finnish count forms and Japanese invariant labels", async () => {
    await applyLocale("fi");
    expect(piiLabel("name", 1)).toBe("nimi");
    expect(piiLabel("name", 2)).toBe("nimeä");
    await applyLocale("ja");
    expect(piiLabel("name", 1)).toBe("氏名");
    expect(piiLabel("name", 5)).toBe("氏名");
    expect(piiLabel("unknown_category", 5)).toBe("unknown_category");
  });
});
