import { expect, it } from "vitest";
import { cueMillis, isRecording, transcriptLines } from "./recording";

it("parses minute and hour cues without turning prose into timestamps", () => {
  expect(isRecording("a/meeting.M4A")).toBe(true);
  expect(isRecording("a/meeting.mp3.md")).toBe(false);
  expect(cueMillis("0:07")).toBe(7000);
  expect(cueMillis("1:02:03")).toBe(3723000);
  expect(cueMillis("1:84")).toBe(null);
  expect(cueMillis("00:00 more")).toBe(null);
  expect(
    transcriptLines(
      "primera página\n\n## 0:14\n\nNos vemos a las 9:45.\n\n## 1:02:03\n\nÚltima frase.",
    ),
  ).toEqual([
    { time: "", words: "primera página" },
    { time: "0:14", words: "Nos vemos a las 9:45." },
    { time: "1:02:03", words: "Última frase." },
  ]);
});
