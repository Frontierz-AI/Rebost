import { expect, it } from "vitest";
import { taskbarProgress } from "./taskbar";
import type { DownloadEvent } from "./api";
import type { ProgressBarState } from "@tauri-apps/api/window";

it("clears scans, resumes an import after downloading, and hides progress on every terminal state", () => {
  const states: ProgressBarState[] = [];
  const set = taskbarProgress(async (state) => {
    states.push(state);
  });
  const model: DownloadEvent = { kind: "model", id: "m", name: "Chat", received: 5, done: false };
  set([], 0, true);
  set([], 0, false);
  set([], 10, true);
  set([], 10, false);
  set([], 8, false);
  set([model], 8, false);
  set([{ ...model, total: 10 }], 7, false);
  set([{ ...model, total: 10 }], 7, false);
  set([{ ...model, done: true }], 6, false);
  set([], 0, false);
  set([model], 0, false);
  set([{ ...model, error: "cancelled" }], 0, false);
  set([{ ...model, phase: "verifying" }], 0, false);
  set([{ ...model, error: "errors.fallback" }], 0, false);
  expect(states.map((s) => s.progress ?? s.status)).toEqual([
    "indeterminate",
    "none",
    "indeterminate",
    20,
    "indeterminate",
    50,
    40,
    "none",
    "indeterminate",
    "none",
    "indeterminate",
    "none",
  ]);
});
