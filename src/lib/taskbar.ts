import { ProgressBarStatus, type ProgressBarState } from "@tauri-apps/api/window";
import type { DownloadEvent } from "./api";

/** Windows has one indicator per window. Resume the import when a download ends. */
export function taskbarProgress(update: (state: ProgressBarState) => Promise<void>) {
  let peak = 0;
  let previous: ProgressBarState = { status: ProgressBarStatus.None };
  return (downloads: DownloadEvent[], remaining: number, scanning: boolean) => {
    peak = remaining ? Math.max(peak, remaining) : 0;
    const active = downloads.filter((d) => !d.done && !d.error);
    let status = ProgressBarStatus.None;
    let progress: number | undefined;
    if (active.length) {
      if (active.some((d) => !d.total || (d.phase && d.phase !== "downloading"))) {
        status = ProgressBarStatus.Indeterminate;
      } else {
        const bytes = active.reduce((sum, d) => sum + (d.received ?? 0), 0);
        const total = active.reduce((sum, d) => sum + d.total!, 0);
        status = ProgressBarStatus.Normal;
        progress = Math.min(99, Math.floor((100 * bytes) / total));
      }
    } else if (scanning || (remaining === peak && remaining > 0)) {
      status = ProgressBarStatus.Indeterminate;
    } else if (remaining > 0) {
      status = ProgressBarStatus.Normal;
      progress = Math.floor((100 * (peak - remaining)) / peak);
    }
    if (previous.status === status && previous.progress === progress) return;
    previous = { status, progress };
    void update(previous).catch((error) => console.warn("Taskbar progress", error));
  };
}
