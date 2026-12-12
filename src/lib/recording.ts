/** Audio formats accepted by the local reader. */
export function isRecording(path: string) {
  return /\.(mp3|m4a|aac|wav|flac|ogg|oga)$/i.test(path);
}

export function cueMillis(mark: string) {
  if (!/^(?:\d+:[0-5]\d|[0-5]?\d):[0-5]\d$/.test(mark)) return null;
  const seconds = mark.split(":").reduce((n, part) => n * 60 + Number(part), 0);
  return Number.isSafeInteger(seconds * 1000) ? seconds * 1000 : null;
}

/** A window may start or end inside a cue. Keep that prose in the reader. */
export function transcriptLines(text: string) {
  const lines: { time: string; words: string }[] = [];
  let time = "";
  let start = 0;
  function add(end: number) {
    const words = text.slice(start, end).trim();
    if (words) lines.push({ time, words });
  }
  for (const cue of text.matchAll(/^## (\d+(?::\d\d){1,2})\r?$/gm)) {
    if (cueMillis(cue[1]!) === null) continue;
    add(cue.index);
    start = cue.index + cue[0].length;
    time = cue[1]!;
  }
  add(text.length);
  return lines;
}
