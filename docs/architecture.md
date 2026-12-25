# Architecture

Rebost is a desktop app: a Svelte 5 UI in a Tauri 2 webview, and a Rust core that owns documents, search, and the language-model process. The shell uses the OS for the title bar, menus, dialogs, context menus, and light/dark appearance.

```
Chat / Shelves / Recipes / Settings
            │  invoke + events (rebost://…)
            ▼
     Tauri commands (thin adapters)
            │
    ┌───────┼────────┬──────────┬─────────┬──────────────┐
    ▼       ▼        ▼          ▼         ▼              ▼
  shelf   ingest   search     chat     engine         semantic
  watcher extract  tantivy   prompts   llama-server   embed + rerank
          PII      vectors              download       llama-servers
                   gate
```

## Product pieces

**Chat.** Where questions go. The AI answers locally. Choose a Shelf when the answer should come from those files. Creating a Shelf, adding files, or linking a folder points the open conversation at that Shelf when Chat has no library Shelf yet. Retrieve from the selected Shelf and any files attached in the conversation, gate, local `llama-server`, streamed answer with `[S1]` citations. First excerpts are appended to the user turn; later look-throughs still use tools. The standing file list never names the hidden upload Shelf. Files attached in Chat live on a hidden per-conversation Shelf. Attached and named files take the local-context budget first; the library Shelf gets what is left. Short files are sent whole; longer ones are searched. A summarize-this-file ask samples the start, middle, and end. Hits include a little text before and after the match. When excerpts are not enough, the AI can search the Shelf again, read more around a citation, or open a named file one window at a time (calling open again continues; other excerpts from that file stay). Light and Deep extra queries run against a named attachment; they skip the library Shelf when the question names an upload. Card outline and summary for a named file go in the system prompt. Earlier turns of this conversation, and other conversations on the same Shelf, are searched when the AI asks and there is something older than the recent window. A No Shelf turn still searches this conversation when it is long enough, and skips the look-through step when there is nothing to retrieve. If Settings allows it, Chat can also search the public web from that machine and open a page as markdown; those notes are not `[S1]` citations and name the source that answered. A search asks Wikipedia in the question's language (detected from the message, else the interface language; hosts come only from the 15 interface languages), English Wikipedia too when that language is not English, and the service chosen in Settings: You.com's free search, the Brave Search API with the person's key, or the person's own SearXNG server, whose origin alone may be on a loopback or private address. Any source that does not answer is skipped. A library Shelf's Off / Light / Deep setting (Deep on new shelves; missing yaml is Off) applies to the whole turn, including attachments, and sets extra queries, neighbor radius, and gate caps. Deep allows more look-throughs when a window was truncated. Light and Deep add three fused search queries. Deep also stuffs the top matching files when they fit the budget (named attachments first), and turns on the loaded AI's cheapest native thinking when the chat template supports it. Generations are serialized (one answer at a time); a second send waits, including from another conversation. Conversation JSONL keeps the citation IDs, titles, versioned quotes, selected files and look-through steps. Thinking is clipped. Clicking a citation opens a window of that file around the cited spot. The open thread loads a window of recent messages. The search field above the conversation list filters titles on the client and asks `threads_search` for message matches: the same message index the AI's conversation memory uses, grouped to one row per conversation with a plain-text snippet. Messages only get stemmed matches when a language was detected for them at save time (three or more words, two of them stopwords of one language); shorter messages match on case- and accent-folded words. The last query word, from three letters, also matches indexed words that start with it (at most 128 expansions from the term dictionary, ranked below whole-word matches), so a word still being typed finds results; the AI's memory search keeps whole-word matching. Query stems come from the folded query word, so in Catalan "vacances" finds "vacança" but "vacança" does not find "vacances".

**Files created in Chat.** The `save_document` tool takes a name and a format. Rebost writes one file after a completed answer. A stopped, interrupted or failed turn writes nothing. The format the user requests takes precedence over the default Word document. Word, Markdown and text convert citations to a Sources list. `docx.rs` converts Markdown to OOXML. HTML, CSV and TSV preserve literal file contents, including code and values like `[S1]`. The save button (`chat_save_message`) uses the same writer.

Rebost creates a new file under the selected Shelf’s managed folder or, without a Shelf, in `conversations/<thread>/files/`. Names are compared case-insensitively and numbered on collision. Shelf files enter the index with `writtenByRebost` set, so prompts and citations identify their origin. The scan limit counts other registered files and queued new paths. Conversation files stay outside the Shelf index and are removed with the thread. Open, Save as and Undo resolve an answer by thread and message ID. Undo checks the original content hash before removal. Exported copies are independent.

**Organizing files.** When the message asks to move, rename or sort files and the library Shelf has a linked folder, the system prompt lists the read files in its linked folders by path (at most 200) and the AI can call `organize_files` once with `moves: [{ file, to }]`. Paths must stay inside the file's linked folder by plain names (no absolute path, `..`, or symbolic link), the file keeps its extension, and nothing moves until the user approves the exact list on a `rebost://approval` card (the same mechanism as online requests). A taken name gets " 2", " 3"… so nothing is overwritten. The registry entry, Card, cached text and index records follow the file under its new id without reading it again, and the old ID goes to `formerIds`. Citation lookups resolve a unique current or former ID and retain the saved quote when the location is ambiguous. The batch is stored on the answer (`StoredMessage.moved`); `chat_undo_moves` moves files back newest first, skips any file that is gone or whose old place is taken, and removes folders the batch created if they are empty.

**Voice.** whisper.cpp (`src-tauri/whisper`) in the Rebost process, with the pinned Whisper small model in the models folder; see [engine.md](engine.md#voice-engine). Dictation records with `cpal` on its own thread, keeps samples in memory, and returns text for the composer. Audio files are decoded with Symphonia and transcribed on their own ingest worker; see [ingest-formats.md](ingest-formats.md#audio).

**Shelves.** A Shelf is a folder Chat answers from. Attach a folder already on disk, or drop files in. Each has a managed folder for imports plus optional linked folders that `notify` watches. A linked folder that is missing (unmounted volume) is paused: files stay on the Shelf and in the index until the folder is back or the user unlinks it. Conversation upload shelves do not appear here. Drop and Add files copy into a dated `Imports/` folder. On Windows, copy is long-path aware (`longPathAware` and `\\?\`); a destination that still cannot fit is skipped (`skippedLong` on `ImportResult`).

**Ingest.** Workers stage index changes and publish up to 32 files together. The first result after idle is published immediately. During a burst the publisher waits up to 80 ms for the next group. It reloads the reader before marking a file ready, rechecks whether the file still belongs to the Shelf and saves the document registry once per affected Shelf. Startup rescans interrupted work.

Xberg extraction for documents (PDF, Office, email, text, and web pages, but not JSON, XML, or code), a skip list for hidden files and package folders (`node_modules`, caches, and similar; not `Library`), a per-Shelf scan limit (1,000 by default, configurable to 2,500, 5,000 or 10,000 via `file_limit` in `shelf.yml`), OCR in every `*.traineddata` pack in app data (the Catalan, English, and Spanish packs from `resources/tessdata` are copied there when missing; Settings adds other `tessdata_fast` languages, pinned by SHA-256, and can read files done with OCR again), Card YAML, passages, Tantivy. Linked folders are watched even when empty. Linking visits up to 30 entries per scan slot (30,000 by default) so a home directory cannot stall Add folder. Startup skips the content hash when size and mtime match; Error files stay until Try again. Opening Shelves (list or a Shelf) marks Reading files older than five minutes as Error so a stuck file becomes Sync error with Resume. There is no background timer. A new folder in a watched source is scanned on its own; extra files wait in the ingest queue instead of being dropped. Deleting a Shelf or unlinking a folder drops waiting work; an in-flight read does not persist if that Shelf or folder is gone. Word/Excel lock files (`~$…`) and `*.tmp` are skipped. Web pages (`.html`, `.htm`, `.xhtml`) are read from the local file only, nothing they link to is loaded: menus, page headers and footers, sidebars, forms, cookie banners, scripts, styles, images, and frames are dropped, the YAML block Xberg writes for `<head>` metadata and link targets are stripped (link text stays), the title is `<title>`, then the first `<h1>`, then the file name, and `<html lang>` beats language detection. A page inside the `Page_files/` folder a browser saves next to `Page.html` is not read (frames and embeds); other files in that folder are unaffected. If a file's size changes during the content hash, ingest waits and retries once; a file still changing is left for a later pass.

**Search recovery.** The Tantivy index is derived data. A schema or tokenizer change rebuilds it during startup from cached Cards, extracted text and saved conversation JSONL, including files on disconnected linked drives. Restoration commits in a batch and keeps a pending marker until it succeeds, so an interrupted or incomplete rebuild retries on the next launch. Original files, caches and conversation records are preserved. Passage vectors live inside the index folder, so a rebuild embeds them again.

**Search by meaning.** Optional, from Settings → Answers: two small pinned AIs, EmbeddingGemma 300M and Qwen3 Reranker 0.6B (about 1 GB together), kept in the models folder. After ingest publishes files, a background pass (`semantic/backfill.rs`) embeds the passages of every ready file whose vectors are missing, from older content, or in an older format, one file at a time, so new Shelves and existing ones fill in the same way. A Shelf question also finds the passages nearest to each query's vector; those lists and the word lists are fused with RRF, the reranker scores the top 20 against the question, and a passage stays when the reranker finds it relevant or the word checks of the gate pass it, best first, before the per-file caps (`search/hybrid.rs`). Word matches beyond the reranked 20 follow. Each model runs in its own `llama-server` on `127.0.0.1`, started on first use and stopped after five idle minutes; see [engine.md](engine.md#search-engines). Without the models, or when a search server fails, retrieval is the word search above. See [ADR 0004](adr/0004-search-by-meaning.md).

**Privacy Lens.** Counts of emails, phones, IBANs, Spanish tax ids, US Social Security numbers, labeled names, and similar. Counts only on the Card. Full text still lives in `extracted/*.md`, the index, and conversation JSONL. Redact-on-copy is a display action, not encryption at rest. An anonymized copy reads the document's full extracted text, replaces each value with a placeholder numbered per category (a name is the same value regardless of case and accents, and a value recognized once is replaced wherever it appears), and is saved through the same path as a file created in Chat, so it is marked `writtenByRebost` and read again like any file.

**Recipes.** A saved question may require a Shelf. In a prompt, `«@ label»` is a file slot, `«@query»` opens the file picker with a filter, and `«label»` is free text. Exact built-in prompts migrate to typed fields. Personal edits stay intact. A new library starts with the default Recipes; packs add the shipped Recipes for one line of work. Restoring the defaults or adding a pack only adds what is missing, in the current language.

**File search and selected questions.** The Shelf search reads the local index directly. It ranks body matches within the current filters. Chat verifies the file IDs and hashes, retrieves the evidence again and answers from that selection. Long meetings use consecutive, time-stamped sections. Each section cites its own excerpts.

**Opening files.** The primary process holds the library lock and watches `open-requests/` for new launches. macOS also delivers file URLs directly. Files wait in memory for a destination or cancellation before entering the import allowlist.

**House rules.** How the AI should answer. Set once; injected into the system prompt on every message. Never mixed into retrieved excerpts.

**Languages.** Shared JSON catalogs under `locales/` feed rust-i18n and a thin Svelte `t()`. The OS language is the default; Settings can pin a shipped catalog. English, Spanish, and Catalan are maintained; the others are drafts marked for review. See [i18n.md](i18n.md).

**Engine.** A pinned llama.cpp `llama-server` archive is bundled in the installer, unpacked into app data, and spawned on `127.0.0.1`. Not a Tauri `externalBin` sidecar. GitHub downloads are SHA-256 verified. Signed Mac copies are re-signed for notarization, so they skip the GitHub pin SHA; see [engine.md](engine.md). Switching AIs keeps the previous file until the new process is Ready; Chat can use the current AI while the next file downloads. Context and answer length follow the loaded AI and the host machine (about 768 tokens out on a 4k window, 1,536–2,048 on a wider one; the window stays 4k–16k). Short replies still stop when the AI is done.

## Data on disk

The OS app-data directory (see `src-tauri/src/paths.rs`): macOS `~/Library/Application Support/io.rebost.desktop/`, Windows `%APPDATA%\io.rebost.desktop\`, Linux `~/.local/share/io.rebost.desktop/` (`$XDG_DATA_HOME`).

```
library/                managed Shelf folders (user files; kept on Reset)
shelves/<id>/{cards,extracted,documents.json}
search/tantivy/         the index; vectors/<shelf>/<document>.vec with search by meaning
conversations/          threads.json + one JSONL per thread
  <thread>/             uploads, images and files created in Chat
models/                 GGUF files (previous file stays until the new AI is Ready);
                        Settings can keep them in another folder instead
engine/<release>-<accel>/ llama-server (other releases' folders are deleted at startup)
recipes.json
settings.json
data-version            how many one-time rewrites of older data have run
instance.lock           exclusive while Rebost is open
logs/                   engine.log; search-embed.log and search-rerank.log
```

Readers know only the current format. Data from an older Rebost is rewritten once at startup, before anything reads it (`src-tauri/src/migrate.rs`).

AI models are the large item, so they can live in a folder the person chooses (`modelsFolder` in `settings.json`, see `src-tauri/src/models_folder.rs` and [models.md](models.md#where-ais-are-kept)). Everything else stays in app data.

New library Shelves are created under `library/`. Existing Shelves keep the folder already stored in the registry (including older `Documents/Rebost` paths). Settings → Reset Rebost (or `scripts/reset.sh`) returns to first-run without deleting `library/` or Shelf folders outside app data. Replacing the app does not touch this directory.

## Module map (`src-tauri/src/`)

| Module                                             | Job                                                                               |
| -------------------------------------------------- | --------------------------------------------------------------------------------- |
| `commands`                                         | IPC only                                                                          |
| `shelf`                                            | library + linked folders + watcher + scan skip list                               |
| `ingest`                                           | queue, extract, card, passages; per-Shelf scan limit                              |
| `search`                                           | Tantivy + multilingual stem + passage vectors + hybrid retrieval + relevance gate |
| `semantic`                                         | search models: pinned files, embed and rerank servers, background embedding       |
| `chat`                                             | orchestration + prompts + conversations                                           |
| `engine`                                           | process, download, catalog (standing, first document row that fits), stream split |
| `models_folder`                                    | where AIs are kept; free space per drive; staged copy-check-delete moves          |
| `voice`                                            | Whisper model, microphone, audio decoding and transcripts                         |
| `pii`                                              | Privacy Lens                                                                      |
| `updater`                                          | Silent GitHub `latest.json` check; in-app install                                 |
| `policy`                                           | The organization's settings, read once at launch; they win over `settings.json`   |
| `instance`                                         | Exclusive lock in app data; a second copy focuses the first window                |
| `recipes` / `settings` / `reset` / `paths` / `ids` | support                                                                           |

The frontend contract is `src/lib/api.ts`. Event names are `rebost://engine|download|drop|open-files|ingest|shelf-stats|shelves|chat|approval|voice-level|audio-progress|menu|models-move|update|update-progress`.
