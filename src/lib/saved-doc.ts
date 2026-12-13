import { marked } from "marked";
import type { SavedDocument, SaveFormat, StoredMessage } from "./api";

export const SAVE_FORMAT_LABEL_KEYS: Record<SaveFormat, string> = {
  docx: "chat.saveFormatDocx",
  md: "chat.saveFormatMd",
  txt: "chat.saveFormatTxt",
  html: "chat.saveFormatHtml",
  csv: "chat.saveFormatCsv",
  tsv: "chat.saveFormatTsv",
};

export function canSave(message: StoredMessage, busy = false): boolean {
  return (
    !busy &&
    message.role === "assistant" &&
    message.status === "done" &&
    message.text.trim().length > 0 &&
    message.saved?.status !== "saved"
  );
}

const htmlPage = /(?:<!doctype\s+html[^>]*>\s*)?<html\b[^>]*>[\s\S]*<\/html\s*>/i;

/** View code and Copy use the file contents, without the surrounding reply. */
export function answerText({ saved, text }: StoredMessage): string {
  if (saved?.status !== "saved" || !["html", "csv", "tsv"].includes(saved.format)) return text;
  for (const token of marked.lexer(text)) {
    if (token.type !== "code") continue;
    const lang = token.lang?.toLowerCase().split(/\s/)[0];
    if (!lang || lang === saved.format || (lang === "htm" && saved.format === "html"))
      return token.text;
  }
  return saved.format === "html" ? (text.match(htmlPage)?.[0] ?? text) : text;
}

/** Answers already in the conversation can contain a complete file too. */
export function suggestedFormat(message: StoredMessage): SaveFormat {
  const block = message.text.match(/^\s*(?:```|~~~)(html?|csv|tsv)\s*$/im)?.[1]?.toLowerCase();
  if (block === "csv" || block === "tsv") return block;
  if (block || htmlPage.test(message.text)) return "html";
  return message.saved?.format ?? "docx";
}

/** Messages with one answer's saved file replaced. */
export function withSaved(
  messages: StoredMessage[],
  messageId: string,
  saved: SavedDocument,
): StoredMessage[] {
  return messages.map((message) => (message.id === messageId ? { ...message, saved } : message));
}
