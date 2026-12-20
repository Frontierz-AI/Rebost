/** Typed surface over the Tauri commands and events. */
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { i18n, t, type AppLocale, type LocalePref } from "./i18n.svelte";

/** Types mirroring the Rust structs. */

interface PiiSummaryView {
  total: number;
  categories: Record<string, number>;
}

export interface ShelfStats {
  files: number;
  searchable: number;
  reading: number;
  errors: number;
  waiting: number;
  filesWithPii: number;
  pii: PiiSummaryView;
}

export interface LinkedView {
  sourceId: string;
  path: string;
  label: string;
  available?: boolean;
}

export type ThinkLevel = "off" | "light" | "deep";

export interface ShelfView {
  id: string;
  name: string;
  managedPath: string;
  linkedFolders: LinkedView[];
  stats: ShelfStats;
  threadId?: string | null;
  thinkLevel: ThinkLevel;
  /** Scan budget for imported and synced files. Chat outputs do not use it. */
  fileLimit: number;
}

export interface DocumentMeta {
  id: string;
  shelfId: string;
  sourceId: string;
  sourceType: "imported" | "linked";
  path: string;
  relPath: string;
  fileName: string;
  format: string;
  sizeBytes: number;
  hash: string;
  status: "reading" | "ready" | "error";
  error?: string;
  passageCount: number;
  pages?: number;
  piiTotal: number;
  piiCategories?: Record<string, number>;
  ocr: boolean;
  updatedAt: string;
  sourceLabel: string;
  /** Rebost wrote this file: a Chat answer or an anonymized copy. */
  writtenByRebost?: boolean;
  /** Ids from before Chat moved the file, which older citations use. */
  formerIds?: string[];
}

interface OutlineEntry {
  title: string;
  page?: number;
}

export interface Card {
  schema: string;
  id: string;
  source: "imported" | "linked";
  path: string;
  hash: string;
  title: string;
  format: string;
  language?: string;
  summary: string;
  keywords: string[];
  outline: OutlineEntry[];
  quality: "full" | "ocr";
  privacy: { total: number; categories?: Record<string, number> };
}

export interface SourcePassage {
  anchor?: { hash: string; startChar?: number; endChar?: number; quote: string };
  sid: string;
  documentId: string;
  shelfId: string;
  title: string;
  section?: string;
  pageStart?: number;
  pageEnd?: number;
  body?: string;
  path: string;
  score: number;
  /** The file was written by Rebost, not by a person. */
  writtenByRebost?: boolean;
}

export interface ShelfHit {
  source: SourcePassage;
  snippet: SnippetSegment[];
}

export interface FileSelection {
  shelfId: string;
  query?: string;
  minutes?: boolean;
  files: { id: string; hash: string; name: string }[];
}

export interface DocumentTextWindow {
  path?: string;
  versionChanged?: boolean;
  text: string;
  startChar: number;
  endChar: number;
  totalChars: number;
  windowChars: number;
}

/** A document cut at every place a personal value appears. */
export interface AnonymizePreview {
  /** The version of the file this preview was made from. */
  hash: string;
  items: { category: string; value: string; placeholder: string; count: number }[];
  /** `item` indexes `items` where a value appears. */
  pieces: { text: string; item?: number }[];
}

export interface ThreadMeta {
  id: string;
  title: string;
  shelfId?: string | null;
  uploadShelfId?: string | null;
  createdAt: string;
  updatedAt: string;
  messageCount: number;
  avatarId: string;
}

/** Snippet text with matched words marked. Render as text, never as HTML. */
interface SnippetSegment {
  text: string;
  mark: boolean;
}

/** One conversation whose saved messages match a sidebar search. */
export interface ThreadSearchHit {
  threadId: string;
  messageId: string;
  role: string;
  snippet: SnippetSegment[];
  createdAt: string;
  /** Matching messages in this conversation, within the search window. */
  matches: number;
  /** The search window filled up, so `matches` may be higher in reality. */
  matchesCapped: boolean;
}

export interface ChatActivityStep {
  stage: ChatPrepareStage;
  file?: string | null;
}

export const SAVE_FORMATS = ["docx", "md", "txt", "html", "csv", "tsv"] as const;
export type SaveFormat = (typeof SAVE_FORMATS)[number];

/** A file kept with the conversation or saved to a Shelf. */
export interface SavedDocument {
  status: "saved" | "failed" | "undone";
  fileName: string;
  format: SaveFormat;
  shelfId?: string;
  documentId?: string;
  path?: string;
  hash?: string;
  error?: string;
}

export interface StoredMessage {
  selection?: FileSelection;
  images?: ChatImage[];
  id: string;
  role: "user" | "assistant";
  text: string;
  thinking?: string | null;
  activity?: ChatActivityStep[];
  ts: string;
  shelfId?: string | null;
  sources: SourcePassage[];
  status: "done" | "stopped" | "error" | "interrupted";
  saved?: SavedDocument | null;
  moved?: MoveBatch | null;
}

/** Files one answer moved on its Shelf, kept for Undo. Paths are absolute. */
export interface MoveBatch {
  shelfId: string;
  moves: { from: string; to: string; keptBoth?: boolean; left?: boolean }[];
  undone?: boolean;
}

export interface ThreadPage {
  messages: StoredMessage[];
  hasOlder: boolean;
}

/** Local OpenAI-compatible address and key for other apps. */
export interface ApiAccess {
  /** Null while the AI is not running; the port changes on each start. */
  url: string | null;
  key: string;
}

export interface EngineStatus {
  vision?: VisionLimits | null;
  state: "no-model" | "downloading" | "stopped" | "starting" | "ready" | "error";
  detail?: string;
  modelName?: string;
}

export interface VisionLimits {
  maxImages: number;
  maxEdge: number;
  tokensPerImage: number;
}

export interface ChatImage {
  id: string;
  name: string;
  width: number;
  height: number;
  bytes: number;
}

interface MachineProfile {
  totalRamBytes: number;
  cpu: string;
  accelerator: string;
  freeDiskBytes: number;
  processArch: string;
  osArch: string;
}

export interface Recommendation {
  name: string;
  reference: string;
  provider: string;
  approxBytes: number;
  license: string;
  released: string;
  blurb: string;
}

export interface MachineView {
  profile: MachineProfile;
  recommendation: Recommendation;
  alternatives: Recommendation[];
  suggestions: Recommendation[];
}

export interface InstalledModel {
  projector?: { file: string; sizeBytes: number };
  file: string;
  name: string;
  source: string;
  reference: string;
  license?: string;
  sizeBytes: number;
}

export interface ModelSearchResult {
  id: string;
  name: string;
  source: string;
  reference: string;
  file?: string;
  sizeBytes?: number;
  license?: string;
  released?: string;
  downloads?: number;
  publisher?: string;
  official?: boolean;
  fits?: boolean;
}

export type TextSize = "default" | "large" | "larger";

export interface SettingsView {
  houseRules: string;
  onboardingDone: boolean;
  activeModel?: InstalledModel | null;
  activeModelMissing?: boolean;
  /** Installed AIs that are not in use, most recently used first. */
  otherModels?: InstalledModel[];
  allowOnlineResearch: boolean;
  webSearch: WebSearchView;
  textSize: TextSize;
  uiLocale: LocalePref;
  resolvedLocale: AppLocale;
  modelsFolder: ModelsFolderView;
  /** Release line of this build ("1.4"), which What's new describes. */
  releaseLine: string;
  /** First launch of a new release line after an update. */
  whatsNewUnseen: boolean;
  voice: VoiceView;
  ocr: OcrView;
  policy: PolicyView;
  search: SearchView;
}

/** What the organization set; Settings shows it can't be changed here. */
export interface PolicyView {
  online: boolean;
  /** The AI, or the folder it is read from. */
  ai: boolean;
  modelsFolder: boolean;
  updatesOff: boolean;
  /** A policy file that couldn't be read: Online and updates are off. */
  unreadable: string | null;
}

/** Where web searches go besides Wikipedia. The Brave key never comes back. */
export type WebSearchView =
  { provider: "you" } | { provider: "brave" } | { provider: "searxng"; url: string };

/** A web search choice to save. */
export type WebSearchChoice =
  { provider: "you" } | { provider: "brave"; key: string } | { provider: "searxng"; url: string };

/** OCR languages in Settings. */
export interface OcrView {
  languages: OcrLanguage[];
  /** Documents read with OCR, which a new language may read better. */
  scans: number;
}

export interface OcrLanguage {
  /** Tesseract's code. */
  code: string;
  /** The catalog code that names the language. */
  tag: string;
  sizeBytes: number;
  bundled: boolean;
  installed: boolean;
}

/** Search by meaning in Settings. */
export interface SearchView {
  /** Both search models are downloaded and checked. */
  installed: boolean;
  sizeBytes: number;
}

/** The Voice row in Settings. */
export interface VoiceView {
  enabled: boolean;
  /** The model is downloaded and checked. */
  installed: boolean;
  /** Whisper language code; null works it out from the speech. */
  language: string | null;
  modelName: string;
  sizeBytes: number;
  /** This processor can run the voice model. */
  supported: boolean;
}

/** Minutes of an audio file transcribed so far. */
interface AudioProgress {
  shelfId: string;
  documentId: string;
  done: number;
  total: number;
}

/** Where AIs are kept. */
export interface ModelsFolderView {
  path: string;
  /** A folder the person or the organization chose, not Rebost's own. */
  custom: boolean;
  /** The chosen folder can't be found (an unplugged drive). */
  missing: boolean;
  /** The latest folder change kept some old copies. */
  keptOldCopies: boolean;
}

/** A folder picked for AIs, and what using it would involve. */
export interface ModelsFolderChoice {
  path: string;
  isDefault: boolean;
  /** Already the folder in use. */
  unchanged: boolean;
  freeBytes: number | null;
  /** Bytes of installed AIs that would move there. */
  moveBytes: number;
  /** Error code when the folder can't be used. */
  problem: string | null;
}

/** `kept-copies`: moved, but some old copies stayed (never removed unless provably redundant). */
export type ModelsMoveOutcome = "done" | "cancelled" | "kept-copies";

export interface ModelsMoveEvent {
  done: number;
  total: number;
}

interface ImportResult {
  queued: number;
  names: string[];
  atLimit: boolean;
  skippedLong?: number;
}

interface AddLinkedResult {
  shelf: ShelfView;
  queued: number;
  atLimit: boolean;
}

export interface Recipe {
  id: string;
  name: string;
  prompt: string;
  builtin: boolean;
  needsShelf: boolean;
}

/** Shipped Recipes for one line of work, by Recipe id. */
export interface RecipePack {
  id: string;
  recipes: string[];
}

export type ExternalLink = "repository" | "releases";

export interface AboutInfo {
  version: string;
  repositoryUrl: string;
  /** Who installs updates: Rebost itself, a Flatpak software centre, a package manager, or the organization. */
  updates: "app" | "softwareCentre" | "packageManager" | "organization";
}

/** One marketing frame for the debug screenshot runner. */
export interface ShotJob {
  id: string;
  path: string;
  locale?: string;
  theme?: "light" | "dark";
  /** Scroll the main pane before the snapshot: pixels, or "end". */
  scroll?: number | "end";
  onboarding?: boolean;
  onboard?: "promise" | "model";
  onboardMore?: boolean;
  view?: "chat" | "shelves" | "recipes" | "settings";
  thread?: number;
  source?: boolean;
  thinking?: boolean;
  shelf?: string;
  doc?: string;
  recipe?: string;
  explore?: boolean;
  about?: boolean;
  label?: string;
  settleMs?: number;
}

export interface AppUpdate {
  version: string;
  currentVersion: string;
  notes?: string | null;
  /** What's new in that version, per UI locale, from `latest.json`. */
  whatsNew?: Record<string, WhatsNewItem[]> | null;
  /** Replaces the x64 copy on an ARM PC with the ARM build. */
  switchesToArm?: boolean;
}

export interface WhatsNewItem {
  lead: string;
  body: string;
}

export type UpdateProgress =
  | { event: "started"; data: { contentLength?: number | null } }
  | { event: "progress"; data: { chunkLength: number } }
  | { event: "finished"; data?: null };

export interface Diagnostics {
  version: string;
  dataDir: string;
  engineBuild: string;
  engineState: EngineStatus;
  activeAccelerator?: string | null;
  lastEngineFallback?: string | null;
  model?: InstalledModel | null;
  indexRecords: number;
  contextBudgetChars: number;
  benchmark?: {
    promptTokensPerSecond: number;
    generationTokensPerSecond: number;
    measuredAt: string;
    modelFile: string;
    runtime?: {
      engineBuild: string;
      accelerator: string;
      contextTokens: number;
      batch: number;
      ubatch: number;
      gpuLayers: number;
    } | null;
  } | null;
  machine: MachineProfile;
  engineLogPath: string;
  engineLogPresent: boolean;
  supportedFormats: string[];
  visionError?: string | null;
}

/** The x64 Windows build running under emulation on an ARM PC. */
export function runsEmulatedOnArm(profile: Pick<MachineProfile, "processArch" | "osArch">) {
  return profile.processArch === "x86_64" && profile.osArch === "aarch64";
}

/** Turn a Tauri or JS failure into a string the UI can show or log. */
export function invokeError(error: unknown): string {
  if (typeof error === "string" && error.trim()) return error;
  if (error instanceof Error && error.message.trim()) return error.message;
  return String(error);
}

/** Only catalog keys cross the command boundary. Unknown details stay out of toasts. */
export function userFacingError(error: unknown): string {
  const code = invokeError(error);
  if (code.startsWith("errors.shelfExists:")) {
    return t("errors.shelfExists", { name: code.slice("errors.shelfExists:".length) });
  }
  if (code === "explore.couldntReach" || /^(errors|images|voice|documents)\.\w+$/.test(code)) {
    const message = t(code);
    if (message !== code) return message;
  }
  return t("errors.fallback");
}

// Commands

export const api = {
  shelvesList: () => invoke<ShelfView[]>("shelves_list"),
  shelfGet: (shelfId: string) => invoke<ShelfView>("shelf_get", { shelfId }),
  shelfCreate: (name: string) => invoke<ShelfView>("shelf_create", { name }),
  shelfRename: (shelfId: string, name: string) =>
    invoke<ShelfView>("shelf_rename", { shelfId, name }),
  shelfRemove: (shelfId: string) => invoke<void>("shelf_remove", { shelfId }),
  shelfSetThinkLevel: (shelfId: string, thinkLevel: ThinkLevel) =>
    invoke<ShelfView>("shelf_set_think_level", { shelfId, thinkLevel }),
  shelfSetFileLimit: (shelfId: string, fileLimit: number) =>
    invoke<ShelfView>("shelf_set_file_limit", { shelfId, fileLimit }),
  shelfAddLinked: (shelfId: string) =>
    invoke<AddLinkedResult | null>("shelf_add_linked", { shelfId }),
  shelfRemoveSource: (shelfId: string, sourceId: string) =>
    invoke<void>("shelf_remove_source", { shelfId, sourceId }),
  quickLook: (shelfId: string, ids: string[], index: number) =>
    invoke<string>("quick_look", { shelfId, ids, index }),
  openFilesPending: () => invoke<string[]>("open_files_pending"),
  openFilesResolve: (paths: string[], accept: boolean) =>
    invoke<string[]>("open_files_resolve", { paths, accept }),
  shelfImportPaths: (shelfId: string, paths: string[]) =>
    invoke<ImportResult>("shelf_import_paths", { shelfId, paths }),
  pickFiles: (imagesOnly = false, documentsOnly = false) =>
    invoke<string[] | null>("pick_files", { imagesOnly, documentsOnly }),
  importHasAudio: (paths: string[]) => invoke<boolean>("import_has_audio", { paths }),
  discardImport: (paths: string[]) => invoke<void>("discard_import", { paths }),
  recordingClip: (shelfId: string, docId: string, hash: string, atMs: number) =>
    invoke<ArrayBuffer>("recording_clip", { shelfId, docId, hash, atMs }),
  shelfSearch: (shelfId: string, query: string, documents: string[] | null) =>
    invoke<{ hits: ShelfHit[]; more: boolean }>("shelf_search", { shelfId, query, documents }),
  shelfDocuments: (shelfId: string) => invoke<DocumentMeta[]>("shelf_documents", { shelfId }),
  documentCard: (shelfId: string, docId: string) =>
    invoke<Card>("document_card", { shelfId, docId }),
  documentText: (
    shelfId: string,
    docId: string,
    opts?: {
      startChar?: number;
      page?: number;
      section?: string;
      around?: string;
      sourceHash?: string;
    },
  ) =>
    invoke<DocumentTextWindow>("document_text", {
      shelfId,
      docId,
      startChar: opts?.startChar ?? null,
      page: opts?.page ?? null,
      section: opts?.section ?? null,
      around: opts?.around ?? null,
      sourceHash: opts?.sourceHash ?? null,
    }),
  documentAnonymizePreview: (shelfId: string, docId: string) =>
    invoke<AnonymizePreview>("document_anonymize_preview", { shelfId, docId }),
  /** Saves the copy with every item replaced except those in `off`. Returns its file name. */
  documentAnonymizeSave: (
    shelfId: string,
    docId: string,
    hash: string,
    off: number[],
    format: "docx" | "md",
  ) => invoke<string>("document_anonymize_save", { shelfId, docId, hash, off, format }),
  documentReprocess: (shelfId: string, docId: string) =>
    invoke<void>("document_reprocess", { shelfId, docId }),
  shelfRetryFailed: (shelfId: string) => invoke<number>("shelf_retry_failed", { shelfId }),
  openOriginal: (path: string) => invoke<void>("open_original", { path }),
  revealItem: (path: string) => invoke<void>("reveal_item", { path }),

  threadsList: () => invoke<ThreadMeta[]>("threads_list"),
  threadsSearch: (query: string, limit?: number) =>
    invoke<ThreadSearchHit[]>("threads_search", { query, limit: limit ?? null }),
  threadCreate: (shelfId?: string | null) => invoke<ThreadMeta>("thread_create", { shelfId }),
  threadMessages: (threadId: string, beforeId?: string | null) =>
    invoke<ThreadPage>("thread_messages", { threadId, beforeId: beforeId ?? null }),
  threadSetShelf: (threadId: string, shelfId?: string | null) =>
    invoke<void>("thread_set_shelf", { threadId, shelfId }),
  threadRename: (threadId: string, title: string) =>
    invoke<void>("thread_rename", { threadId, title }),
  threadExport: (threadId: string) => invoke<boolean>("thread_export", { threadId }),
  threadEnsureUploadShelf: (threadId: string) =>
    invoke<ShelfView>("thread_ensure_upload_shelf", { threadId }),
  threadDelete: (threadId: string) => invoke<void>("thread_delete", { threadId }),
  chatSend: (
    threadId: string,
    text: string,
    shelfId?: string | null,
    imageIds: string[] = [],
    selection?: FileSelection,
  ) =>
    invoke<void>("chat_send", { threadId, text, shelfId, imageIds, selection: selection ?? null }),
  chatImageAdd: (threadId: string, name: string, input: { data?: string; path?: string }) =>
    invoke<ChatImage>("chat_image_add", { threadId, name, ...input }),
  chatImageRead: (threadId: string, imageId: string, thumbnail = true) =>
    invoke<string>("chat_image_read", { threadId, imageId, thumbnail }),
  chatImageRemove: (threadId: string, imageId: string) =>
    invoke<void>("chat_image_remove", { threadId, imageId }),
  chatApprove: (requestId: string, allowed: boolean) =>
    invoke<void>("chat_approve", { requestId, allowed }),
  chatUndoMoves: (threadId: string, messageId: string) =>
    invoke<MoveBatch>("chat_undo_moves", { threadId, messageId }),
  chatCancel: (messageId: string) => invoke<void>("chat_cancel", { messageId }),
  chatSaveMessage: (threadId: string, messageId: string, format: SaveFormat) =>
    invoke<SavedDocument>("chat_save_message", { threadId, messageId, format }),
  chatOpenSaved: (threadId: string, messageId: string) =>
    invoke<void>("chat_open_saved", { threadId, messageId }),
  chatExportSaved: (threadId: string, messageId: string) =>
    invoke<boolean>("chat_export_saved", { threadId, messageId }),
  chatUndoSave: (threadId: string, messageId: string) =>
    invoke<SavedDocument>("chat_undo_save", { threadId, messageId }),
  warmEngine: () => invoke<void>("warm_engine"),

  engineStatus: () => invoke<EngineStatus>("engine_status"),
  engineApiAccess: () => invoke<ApiAccess>("engine_api_access"),
  modelVisionOffer: () => invoke<number | null>("model_vision_offer"),
  modelEnableVision: () => invoke<void>("model_enable_vision"),
  engineRemeasure: () => invoke<void>("engine_remeasure"),
  machineProfile: () => invoke<MachineView>("machine_profile"),
  modelsSearch: (query: string) => invoke<ModelSearchResult[]>("models_search", { query }),
  modelInstall: (source: string, reference: string, name: string, license?: string) =>
    invoke<void>("model_install", { source, reference, name, license }),
  modelUse: (file: string) => invoke<void>("model_use", { file }),
  modelRemove: (file: string) => invoke<void>("model_remove", { file }),
  modelReveal: (file?: string) => invoke<void>("model_reveal", { file: file ?? null }),
  openModelPage: (source: string, reference: string) =>
    invoke<void>("open_model_page", { source, reference }),
  downloadCancel: (id: string) => invoke<void>("download_cancel", { id }),
  modelsFolderPick: () => invoke<ModelsFolderChoice | null>("models_folder_pick"),
  modelsFolderApply: () => invoke<ModelsMoveOutcome>("models_folder_apply"),
  modelsFolderUseDefault: () => invoke<ModelsMoveOutcome>("models_folder_use_default"),
  modelsFolderRecheck: () => invoke<boolean>("models_folder_recheck"),
  downloadSkipVerify: (id: string) => invoke<void>("download_skip_verify", { id }),

  settingsGet: () => invoke<SettingsView>("settings_get"),
  setHouseRules: (text: string) => invoke<void>("settings_set_house_rules", { text }),
  setAllowOnlineResearch: (enabled: boolean) =>
    invoke<void>("settings_set_allow_online_research", { enabled }),
  setWebSearch: (search: WebSearchChoice) =>
    invoke<SettingsView>("settings_set_web_search", { search }),
  setTextSize: (size: TextSize) => invoke<void>("settings_set_text_size", { size }),
  setUiLocale: (locale: LocalePref) => invoke<SettingsView>("settings_set_ui_locale", { locale }),
  finishOnboarding: () => invoke<void>("settings_finish_onboarding"),
  whatsNewSeen: () => invoke<void>("settings_whats_new_seen"),
  resetWorkspace: (confirmation: string) =>
    invoke<void>("settings_reset_workspace", { confirmation }),
  redactText: (text: string) => invoke<string>("redact_text", { text }),
  textHasPii: (text: string) => invoke<boolean>("text_has_pii", { text }),
  diagnostics: () => invoke<Diagnostics>("diagnostics"),
  openEngineLog: () => invoke<void>("open_engine_log"),

  showAboutWindow: () => invoke<void>("show_about_window"),
  showWhatsNew: () => invoke<void>("show_whats_new"),
  voiceTurnOn: () => invoke<SettingsView>("voice_turn_on"),
  voiceTurnOff: () => invoke<SettingsView>("voice_turn_off"),
  voiceRemove: () => invoke<SettingsView>("voice_remove"),
  voiceSetLanguage: (language: string | null) => invoke<void>("voice_set_language", { language }),
  searchModelsInstall: () => invoke<SettingsView>("search_models_install"),
  searchModelsRemove: () => invoke<SettingsView>("search_models_remove"),
  voiceDictateStart: () => invoke<void>("voice_dictate_start"),
  voiceDictateStop: () => invoke<string>("voice_dictate_stop"),
  voiceDictateCancel: () => invoke<void>("voice_dictate_cancel"),
  ocrAddLanguage: (code: string) => invoke<SettingsView>("ocr_add_language", { code }),
  ocrRemoveLanguage: (code: string) => invoke<SettingsView>("ocr_remove_language", { code }),
  ocrReadScansAgain: () => invoke<number>("ocr_read_scans_again"),
  closeAboutWindow: () => invoke<void>("close_about_window"),
  devSnapshot: (path: string, label?: string, settleMs?: number) =>
    invoke<void>("dev_snapshot", {
      path,
      label: label ?? null,
      settleMs: settleMs ?? null,
    }),
  devShotReady: () => invoke<void>("dev_shot_ready"),
  devShotFail: (message: string) => invoke<void>("dev_shot_fail", { message }),
  aboutInfo: () => invoke<AboutInfo>("about_info"),
  openExternal: (link: ExternalLink) => invoke<void>("open_external", { link }),

  updateInfo: () => invoke<AppUpdate | null>("update_info"),
  installUpdate: () => invoke<void>("install_update"),
  showUpdateWindow: () => invoke<void>("show_update_window"),

  recipesList: () => invoke<Recipe[]>("recipes_list"),
  recipeCreate: (name: string, prompt: string, needsShelf: boolean) =>
    invoke<Recipe>("recipe_create", { name, prompt, needsShelf }),
  recipeUpdate: (id: string, name: string, prompt: string, needsShelf: boolean) =>
    invoke<Recipe>("recipe_update", { id, name, prompt, needsShelf }),
  recipeDelete: (id: string) => invoke<void>("recipe_delete", { id }),
  recipesRestoreDefaults: () => invoke<Recipe[]>("recipes_restore_defaults"),
  recipePacks: () => invoke<RecipePack[]>("recipe_packs"),
  recipesAddPack: (id: string) => invoke<Recipe[]>("recipes_add_pack", { id }),
  recipeResetDefault: (id: string) => invoke<Recipe>("recipe_reset_default", { id }),
};

// Events

export interface IngestEvent {
  document?: DocumentMeta;
  shelfId: string;
  documentId: string;
  fileName?: string;
  status: "reading" | "ready" | "error" | "removed";
  error?: string;
  piiTotal?: number;
  passages?: number;
}

type DownloadPhase = "downloading" | "verifying" | "preparing";

export interface DownloadEvent {
  kind: "engine" | "model" | "ocr";
  id: string;
  name: string;
  received?: number;
  total?: number | null;
  done: boolean;
  error?: string | null;
  phase?: DownloadPhase;
}

export type ChatPrepareStage =
  | "waiting"
  | "looking"
  | "reading"
  | "opening"
  | "around"
  | "chats"
  | "web"
  | "page"
  | "writing"
  | "thinking";

export interface ChatEvent {
  threadId: string;
  messageId: string;
  kind:
    "queued" | "started" | "delta" | "thinking" | "promote" | "done" | "error" | "status" | "clear";
  userMessageId?: string;
  text?: string;
  message?: StoredMessage;
  status?: string;
  error?: string;
  stage?: ChatPrepareStage;
  file?: string;
}

interface ShelfStatsEvent {
  shelfId: string;
  stats: ShelfStats;
}

function onEvent<T>(name: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(name, (event) => handler(event.payload));
}

export type MenuAction =
  | "new-conversation"
  | "search-conversations"
  | "view-chat"
  | "view-shelves"
  | "view-recipes"
  | "view-settings"
  | "text-larger"
  | "text-smaller"
  | "whats-new"
  | "dictate";

interface MenuEvent {
  action: MenuAction;
}

/** A request Chat needs the user to allow: an online lookup or file moves. */
export type Approval = { id: string; threadId: string } & (
  | { kind: "web"; action: string; value: string; to?: string[] }
  | { kind: "move"; shelf: string; moves: { from: string; to: string }[] }
);

type ApprovalEvent = Approval | { id: string; threadId: string; resolved: true };

export const events = {
  openFiles: (h: () => void) => onEvent("rebost://open-files", h),
  approval: (h: (event: ApprovalEvent) => void) => onEvent("rebost://approval", h),
  engine: (h: (s: EngineStatus) => void) => onEvent("rebost://engine", h),
  download: (h: (d: DownloadEvent) => void) => onEvent("rebost://download", h),
  modelsMove: (h: (m: ModelsMoveEvent) => void) => onEvent("rebost://models-move", h),
  ingest: (h: (i: IngestEvent) => void) => onEvent("rebost://ingest", h),
  shelfStats: (h: (s: ShelfStatsEvent) => void) => onEvent("rebost://shelf-stats", h),
  shelves: (h: () => void) => onEvent("rebost://shelves", h),
  chat: (h: (c: ChatEvent) => void) => onEvent("rebost://chat", h),
  menu: (h: (m: MenuEvent) => void) => onEvent("rebost://menu", h),
  update: (h: (u: AppUpdate) => void) => onEvent("rebost://update", h),
  updateProgress: (h: (p: UpdateProgress) => void) => onEvent("rebost://update-progress", h),
  shotJob: (h: (job: ShotJob) => void) => onEvent("rebost://shot-job", h),
  voiceLevel: (h: (l: { level: number }) => void) => onEvent("rebost://voice-level", h),
  audioProgress: (h: (p: AudioProgress) => void) => onEvent("rebost://audio-progress", h),
};

// Formatting helpers

export function formatBytes(bytes?: number | null): string {
  return formatByteAmount(bytes, false);
}

/** One decimal for GB so a transfer cannot look finished while it is still moving. */
export function formatTransferBytes(bytes?: number | null): string {
  return formatByteAmount(bytes, true);
}

function formatByteAmount(bytes: number | null | undefined, transfer: boolean): string {
  if (bytes == null) return "—";
  if (bytes <= 0) return transfer ? "0 GB" : "—";
  const gb = bytes / (1024 * 1024 * 1024);
  if (gb >= 1) {
    const digits = transfer || gb < 10 ? 1 : 0;
    return `${gb.toFixed(digits)} GB`;
  }
  const mb = bytes / (1024 * 1024);
  if (mb >= 1) return `${mb.toFixed(transfer ? 1 : 0)} MB`;
  return `${(bytes / 1024).toFixed(0)} KB`;
}

/** Compact download counts from Hugging Face (`1200` → `1.2k`). */
export function formatCount(n: number): string {
  return new Intl.NumberFormat(i18n.locale, {
    notation: "compact",
    maximumFractionDigits: 1,
  }).format(n);
}

export function downloadHeadline(download: DownloadEvent): string {
  const phase: DownloadPhase = download.phase ?? "downloading";
  switch (phase) {
    case "preparing":
      return t("downloads.preparing");
    case "verifying":
      return t("downloads.checking");
    case "downloading":
      return download.kind === "engine"
        ? t("downloads.preparing")
        : t("downloads.downloading", { name: download.name });
    default: {
      const _exhaustive: never = phase;
      return _exhaustive;
    }
  }
}

/** Toast for a failed model or engine download. Null when the user cancelled. */
export function downloadErrorMessage(error: string): string | null {
  if (error === "cancelled") return null;
  return userFacingError(error);
}

/** Catalog the AI is downloaded from. Hugging Face wins when both list it. */
export function catalogHostLabel(source: string): string {
  switch (source) {
    case "huggingface":
    case "huggingface+ollama":
      return t("explore.huggingface");
    case "ollama":
      return t("explore.ollama");
    default:
      return t("explore.theCatalog");
  }
}

/** Catalog dates are `YYYY-MM`, sometimes with a day. */
export function formatReleased(released: string): string {
  const [year, month] = released.split("-").map(Number);
  if (!year || !month || month > 12) return released;
  return new Intl.DateTimeFormat(i18n.locale, { month: "long", year: "numeric" }).format(
    new Date(year, month - 1),
  );
}

/** Calendar days from `date` to today; negative for dates still ahead. */
export function daysAgo(date: Date): number {
  const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  return Math.round((startOfDay(new Date()) - startOfDay(date)) / 86_400_000);
}

export function formatDate(date: Date): string {
  return date.toLocaleDateString(i18n.locale, { day: "numeric", month: "short", year: "numeric" });
}

/** "Today", "Yesterday" and "3 days ago" for the last week, then the date. */
export function formatWhen(iso: string): string {
  const then = new Date(iso);
  if (Number.isNaN(then.getTime())) return "—";
  const days = daysAgo(then);
  if (days >= 7) return formatDate(then);
  const relative = new Intl.RelativeTimeFormat(i18n.locale, { numeric: "auto" }).format(
    -Math.max(days, 0),
    "day",
  );
  return relative.charAt(0).toLocaleUpperCase(i18n.locale) + relative.slice(1);
}

export const PII_CATEGORY_ORDER = [
  "email",
  "name",
  "ssn",
  "phone",
  "nif",
  "nie",
  "iban",
  "credit_card",
  "ip_address",
] as const;

/** Describe what Rebost detected without promising the file has no personal information. */
export function piiEmptyHint(): string {
  return t("pii.empty");
}

export function piiLabel(category: string, count: number): string {
  const key = `pii.${category}`;
  const label = t(key, { count });
  return label === key ? category : label;
}

export function fileTypeLabel(doc: DocumentMeta): string {
  const format = doc.format.toUpperCase();
  if (
    doc.pages &&
    doc.pages > 0 &&
    ["PDF", "DOCX", "DOC", "PPTX", "PPT", "ODT", "ODP"].includes(format)
  ) {
    return `${format} · ${doc.pages}p`;
  }
  return format;
}
