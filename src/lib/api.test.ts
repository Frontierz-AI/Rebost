import { afterEach, describe, expect, it } from "vitest";
import { applyLocale } from "./i18n.svelte";
import {
  catalogHostLabel,
  downloadErrorMessage,
  formatCount,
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
  it("compacts Hugging Face download totals", () => {
    expect(formatCount(0)).toBe("0");
    expect(formatCount(999)).toBe("999");
    expect(formatCount(1200)).toBe("1.2k");
    expect(formatCount(12_000)).toBe("12k");
    expect(formatCount(1_200_000)).toBe("1.2M");
    expect(formatCount(12_000_000)).toBe("12M");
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
