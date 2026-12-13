# HTTP / event contract

Canonical types live in Rust. The TypeScript mirror is `src/lib/api.ts`. Prefer `camelCase` on the wire. On-disk JSON that used `snake_case` is still accepted via serde aliases.

Handlers live under `src-tauri/src/commands/`, plus `instance.rs`, `about.rs`, `menu.rs`, and `updater.rs`. New commands need a handler, a registration in `lib.rs` `generate_handler!`, and an `api.ts` wrapper in the same PR.

Failures return stable keys for translation in the UI. Diagnostics stay in native logs. For a question about specific results, `selection` carries `shelfId`, the file IDs and hashes, and the original `query`. A minutes request sets `minutes` and selects one recording. The native side retrieves the evidence again and rejects changed selections.

## Events

| Name | Payload |
|------|---------|
| `rebost://engine` | `EngineStatus` |
| `rebost://download` | `DownloadEvent` |
| `rebost://models-move` | `{ done, total }` bytes while installed AIs move to another folder |
| `rebost://drop` | File paths after native admission |
| `rebost://open-files` | Refresh the pending Open With list |
| `rebost://ingest` | per-document status |
| `rebost://shelf-stats` | `{ shelfId, stats }` (`waiting` is files accepted but not yet being read) |
| `rebost://shelves` | empty object (reload list) |
| `rebost://chat` | stream machine (`queued` … `done` / `error`) |
| `rebost://approval` | `Approval` while Chat waits for the user (`kind: web` with `action`, `value`; `kind: move` with `shelf`, `moves[] { from, to }` relative to the linked folder), then `{ id, threadId, resolved: true }` |
| `rebost://voice-level` | `{ level }` (0–1) about every 60 ms while dictation records |
| `rebost://audio-progress` | `{ shelfId, documentId, done, total }` minutes of an audio file transcribed |
| `rebost://menu` | `{ action }` (`new-conversation` \| `search-conversations` \| `view-chat` \| `view-shelves` \| `view-recipes` \| `view-settings` \| `text-larger` \| `text-smaller` \| `whats-new` \| `dictate`) |
| `rebost://update` | `{ version, currentVersion, notes?, whatsNew? }` when a newer release exists (`whatsNew`: `{ locale: [{ lead, body }] }` from `latest.json`) |
| `rebost://update-progress` | `{ event: started \| progress \| finished }` while installing |

## Commands

| Command | Args | Returns |
|---------|------|---------|
| `shelves_list` | — | `ShelfView[]` (`linkedFolders[].available` is false when that folder is not present on the machine) |
| `shelf_create` | `name` | `ShelfView` |
| `shelf_remove` | `shelfId` | `()` |
| `shelf_set_file_limit` | `shelfId`, `fileLimit` (1,000, 2,500, 5,000, or 10,000) | `ShelfView`. Applies to scans and imports on library Shelves. Raising it queues files left unread. Lowering it keeps every file. Chat can keep writing files at any setting. |
| `shelf_add_linked` | `shelfId` | `AddLinkedResult \| null` (`shelf`, `queued`, `atLimit`; null if the folder picker was cancelled) |
| `shelf_remove_source` | `shelfId`, `sourceId` | `()` |
| `pick_files` | `imagesOnly`, `documentsOnly` | `string[] \| null`. The native picker admits the chosen paths. Audio is available before Voice is installed. |
| `open_files_pending` | — | Paths the operating system opened, awaiting a destination |
| `open_files_resolve` | `paths`, `accept` | Remove these pending paths. Admit and return them only on acceptance. |
| `import_has_audio` | `paths` | Check admitted files or folders for a recording before copying |
| `discard_import` | `paths` | Release unused paths after cancelling |
| `shelf_import_paths` | `shelfId`, `paths` | Consume admitted paths. Return `ImportResult` (`queued`, `names`, `atLimit`, `skippedLong`). |
| `shelf_documents` | `shelfId` | `DocumentMeta[]` |
| `shelf_search` | `shelfId`, `query`, `documents?` | Up to eight ready passages in `hits`, with `more` when a narrower search could help. Optional document IDs restrict ranking. A hit includes a source, its versioned quote and text segments marked for highlighting. |
| `document_card` | `shelfId`, `docId` | `Card` for a current document ID |
| `document_text` | `shelfId`, `docId`, `startChar?`, `page?`, `section?`, `around?`, `sourceHash?` | A text window with offsets, length, resolved `path` and `versionChanged`. Supplying a source hash follows moved citations and rejects ambiguous paths. |
| `quick_look` | `shelfId`, `ids`, `index` | macOS only. Return the final selected ID after the preview closes. |
| `recording_clip` | `shelfId`, `docId`, `hash`, `atMs` | Local WAV bytes from a ready, unchanged recording |
| `document_reprocess` | `shelfId`, `docId` | `()` |
| `shelf_retry_failed` | `shelfId` | `u32` (how many failed files were queued again) |
| `open_original` | `path` | `()` (allowlisted Shelf paths only) |
| `reveal_item` | `path` | `()` (allowlisted Shelf paths only) |
| `threads_list` | — | `ThreadMeta[]` |
| `threads_search` | `query`, `limit?` (default 50, max 200) | `ThreadSearchHit[]`: one per live conversation, best first (`threadId`, `messageId`, `role`, `snippet` as `{ text, mark }` segments, `createdAt`, `matches`, `matchesCapped`) |
| `thread_create` | `shelfId?` | `ThreadMeta` |
| `thread_messages` | `threadId`, `beforeId?` | `{ messages, hasOlder }` (latest window, or the window older than `beforeId`) |
| `thread_set_shelf` | `threadId`, `shelfId?` | `()` |
| `thread_rename` | `threadId`, `title` | `()` |
| `thread_export` | `threadId` | `bool` (false if the save dialog was cancelled) |
| `thread_delete` | `threadId` | `()` |
| `chat_send` | `threadId`, `text`, `shelfId?`, `imageIds?`, `selection?` | `()` (answer arrives on `rebost://chat`; `queued` fires immediately, then waits if another answer is in flight) |
| `chat_save_message` | `threadId`, `messageId`, `format` (`docx`, `md`, `txt`, `html`, `csv` or `tsv`) | `SavedDocument` for a completed assistant answer, on the selected Shelf or in the conversation. |
| `chat_open_saved` | `threadId`, `messageId` | `()`. Opens the file associated with that answer in the default app. |
| `chat_export_saved` | `threadId`, `messageId` | `bool`. Saves a copy through the native file picker. Cancelling returns `false` and keeps the original. |
| `chat_undo_save` | `threadId`, `messageId` | `SavedDocument`. Removes an unchanged original and its Shelf entry, preserving exported copies. |
| `chat_cancel` | `messageId` | `()` |
| `chat_approve` | `requestId`, `allowed` | `()` (answers a `rebost://approval` request) |
| `chat_undo_moves` | `threadId`, `messageId` | `MoveBatch` (`undone`; `moves[].left` for files that were no longer at their new place, or whose old place was taken) |
| `voice_turn_on` | — | `SettingsView` (downloads the voice model first if needed, progress on `rebost://download` id `voice`) |
| `voice_turn_off` | — | `SettingsView` |
| `voice_remove` | — | `SettingsView` (deletes the voice model file) |
| `voice_set_language` | `language?` (ISO 639-1; null detects it) | `()` |
| `voice_dictate_start` | — | `()` (opens the microphone; levels on `rebost://voice-level`) |
| `voice_dictate_stop` | — | `string` (the text heard; the recording is dropped) |
| `voice_dictate_cancel` | — | `()` |
| `settings_whats_new_seen` | — | `()` (stores the running version as seen) |
| `show_whats_new` | — | `()` (from About: opens What's New in the main window) |
| `warm_engine` | — | `()` |
| `engine_status` | — | `EngineStatus` |
| `engine_api_access` | — | `ApiAccess` (`url` is the local `/v1` address, or `null` while the AI is not running; `key` is this launch's API key) |
| `engine_remeasure` | — | `()` (recalibrates when Chat is idle) |
| `machine_profile` | — | `MachineView` |
| `active_model` | — | `ActiveModel \| null` (Rust command; the UI reads the model from `settings_get`) |
| `models_search` | `query` | `ModelSearchResult[]` |
| `open_model_page` | `source`, `reference` | `()` (system browser; Hugging Face or Ollama page only) |
| `model_install` | `source`, `reference`, `name`, `license?` | `()` (progress on `rebost://download`) |
| `download_cancel` | `id` | `()` (`move:models` cancels a models-folder move) |
| `models_folder_pick` | — | `ModelsFolderChoice \| null` (OS folder dialog in Rust; the path is kept for `models_folder_apply`) |
| `models_folder_apply` | — | `bool` (`false` when cancelled; moves installed AIs, progress on `rebost://models-move`) |
| `models_folder_use_default` | — | `bool` (back to `<app-data>/models`; forgets AIs it can't reach while the chosen folder is missing) |
| `models_folder_recheck` | — | `bool` (the chosen folder is back; starts the AI) |
| `download_skip_verify` | `id` | `()` (model downloads only; finishes install without hashing) |
| `settings_get` | — | `SettingsView` |
| `settings_set_house_rules` | `text` | `()` |
| `settings_set_allow_online_research` | `enabled` | `()` |
| `settings_set_text_size` | `size` (`default` \| `large` \| `larger`) | `()` |
| `settings_finish_onboarding` | — | `()` |
| `settings_reset_workspace` | `confirmation` (`DELETE`) | `()` (writes a marker, stops the engine, restarts; wipe runs on next launch before the window is created) |
| `redact_text` | `text` | redacted string |
| `text_has_pii` | `text` | `bool` |
| `diagnostics` | — | `Diagnostics` (no engine log body) |
| `open_engine_log` | — | `()` (opens the on-disk engine log; no path from the UI) |
| `recipes_list` | — | `Recipe[]` |
| `recipe_create` | `name`, `prompt`, `needsShelf` | `Recipe` |
| `recipe_update` | `id`, `name`, `prompt`, `needsShelf` | `Recipe` |
| `recipe_delete` | `id` | `()` |
| `recipes_restore_defaults` | — | `Recipe[]` (adds missing defaults; preserves existing Recipes) |
| `recipe_reset_default` | `id` | `Recipe` (resets one existing built-in Recipe) |
| `about_info` | — | `AboutInfo` |
| `show_about_window` | — | `()` |
| `open_external` | `link` | `()` |
| `update_info` | — | `AppUpdate \| null` (null unless a newer GitHub release was confirmed) |
| `show_update_window` | — | `()` |
| `install_update` | — | `()` (progress on `rebost://update-progress`; app restarts) |

## Chat images

`EngineStatus.vision` is null unless the ready local runtime reports `modalities.vision` and the hardware/context budget admits images. Otherwise it contains `{ maxImages, maxEdge, tokensPerImage }`. The composer follows that capability; model names and repository tags alone do not enable image input.

| Command | Args | Returns |
|---------|------|---------|
| `chat_image_add` | `threadId`, `name`, exactly one of `path` or `data` (base64) | `ChatImage` (`id`, `name`, `width`, `height`, `bytes`); native paths must come from the picker/drop allowlist |
| `chat_image_read` | `threadId`, `imageId`, `thumbnail` | local PNG data URL |
| `chat_image_remove` | `threadId`, `imageId` | `()`; referenced images are retained |
| `model_vision_offer` | — | companion download bytes, or null if no suitable upgrade is known |
| `model_enable_vision` | — | `()`; downloads the matching companion and verifies the running engine; failure restores the prior text model |

`StoredMessage.images` is optional metadata, never base64. Old text-only JSONL remains readable. Image-only sends use a localized description prompt. Markdown exports write portable image assets beside the document in `rebost-images/`.
