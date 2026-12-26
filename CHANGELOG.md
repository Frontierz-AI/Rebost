# Changelog

All notable changes to this project are documented in this file.
Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [1.7.2] - 2026-12-26

### Changed

- Updated marked 18.4.4, Lucide 1.96, Vite 8.4.6 and current Rust packages.
- Voice is built on whisper.cpp 1.9.6. Transcriptions read the same, and short recordings finish sooner on a Mac.

### Fixed

- The Flatpak on Intel and AMD computers now builds voice with the AVX2 processor instructions that the other Linux packages use.

## [1.7.1] - 2026-12-22

### Changed

- PCs with 64 GB of memory and graphics acceleration now get Qwen4 35B A3B as the suggested AI. It scores higher than Qwen3.8 27B and answers faster.
- PCs with 16 GB that lend 2 GB to integrated graphics now get Nanbeige4.3 3B, the higher-scoring pick that 8 and 12 GB computers already had.
- Updated Svelte 5.63.0, Vite 8.4.5, DOMPurify 3.5.2, Tokio 1.55.0, .NET 10.0.405 and current Rust packages, including a security fix in rustix.

### Fixed

- Explore no longer lists AIs whose publisher requires an account and permission to download them, such as Google's own Gemma 3 files. They came first and marked Official, and Install failed at once with "The download didn't finish". If a publisher adds that requirement later, the error says so.
- Explore installs the AI itself when its publisher also ships small helper files for faster answers, as with Muse Glimmer 1.5. It could pick one of those files, which can't chat on their own.

## [1.7.0] - 2026-12-20

### Added

- Recipes for your work. The Recipes page offers packs for law firms, tax and accounting advisors, property managers, health and therapy practices, human resources, journalists and researchers, town halls and schools, compliance, and marketing. Each adds three Recipes, such as a contract checklist, a case timeline or owners' meeting minutes. They ask for exact dates and amounts, the document each point comes from, and a plain statement when the files don't cover something. Adding a pack only brings in the Recipes you don't have yet; edited ones stay as they are.
- Read scanned documents in more languages. Settings → General adds Portuguese, French, German, Italian, Dutch, Swedish, Norwegian, Danish, Finnish, Czech, Greek, Japanese, Basque or Galician to Catalan, English and Spanish, downloads each once from the Tesseract project, and offers to read scanned documents again.
- Choose where Chat's web searches go besides Wikipedia: You.com, the Brave Search API with your own key, or your own SearXNG server, even one on your network.
- Make an anonymized copy of a Shelf file. Rebost shows the text with each personal value replaced by a placeholder such as [Person 1], the same one every time that value appears. Untick false positives, then save the copy as Word or Markdown next to the original. Everything happens on your computer. Read the copy before you share it: detection can miss things.
- Search by meaning. Settings → Answers can download two small search AIs once. Shelf questions then also find passages that say the same thing in other words or in another language. Without them, search works as before.
- Deploy Rebost across an organization. A policy file or a macOS configuration profile can turn off Online and update checks and point every computer at a shared, read-only folder holding the organization's AI. [docs/deployment.md](docs/deployment.md) explains it.

### Changed

- New installs no longer start with the "Five campaign ideas" Recipe. It is part of the marketing and communication pack, and existing copies stay.
- Web searches ask Wikipedia in the language of your question, and English Wikipedia too. Approval shows every address a search goes to, and Chat names the source that answered.
- Chat can save a file whenever you ask for one, in any language and wording. Emails and messages are still written in the chat.
- Dialogs and menus all work the same way: Escape closes them, focus goes back to where it was, and error notices stay visible above them.
- Numbers, dates and plurals follow each language's own rules.
- Rebost deletes the AI engine folders that earlier versions left behind.
- Updated pnpm 12.30.1, Node 22.24.0, TypeScript 7.1.2 and current Rust packages.

### Removed

- DuckDuckGo Instant Answers from web searches.

### Fixed

- A file whose text has accents next to a phone number no longer stops every other file from being read.
- Web searches through You.com work again; its address had moved.

## [1.6.0] - 2026-12-18

### Changed

- Updated the AI engine to llama.cpp 1.2.0 (build b13368). Windows PCs with NVIDIA graphics download newly signed CUDA packages for it.
- Updated Svelte 5.61.1, Vite 8.4.4, Lucide 1.94 and current Rust packages.

### Removed

- Intel Macs. Rebost now needs a Mac with an Apple chip, because llama.cpp no longer publishes its engine for Intel Macs. Rebost 1.5.2 is the last version for them: it keeps working and does not offer this update.

### Fixed

- With thinking off, AIs that only offer thinking levels, such as gpt-oss and Inkling 2, now think as little as they can instead of at their default level, so answers start sooner.

## [1.5.2] - 2026-12-15

This is a maintenance release. It adds no new features.

### Changed

- Updated Tauri 2.13.1, Svelte 5.61, Lucide 1.91 and current Rust packages.

## [1.5.1] - 2026-12-13

### Added

- Ask Chat for an HTML page, a CSV or a TSV file. Double-click an HTML file in Chat to open it in your browser. You can also save the file from an earlier answer.
- Create files without choosing a Shelf. Rebost keeps them with the conversation. Use Save as to put a copy anywhere. Deleting the conversation leaves exported copies and Shelf files in place.
- Filter a Shelf by Rebost to see just the files created in Chat.

### Fixed

- A synced folder can start empty. Rebost shows the folder right away and picks up supported files as they arrive.
- The Shelf scan limit now applies only to scanned and imported files. Chat can keep writing files even while a large folder is still being read.
- Asking for an HTML file could produce a Word document or hide the answer. Rebost now keeps the HTML, styles and scripts together in the requested file.
- Meeting minutes could mistake a farewell such as “see you next week” for an agreed appointment.

## [1.5.0] - 2026-12-12

### Added

- Search inside a Shelf. Matching passages show the file, the highlighted words and the page or time when available. Search works offline before installing a chat AI. Open a passage to read it in context or start a question about the results.
- Drop or choose a recording in Chat or on a Shelf. Rebost offers to turn on Voice before copying the file, without asking for microphone access. Read the transcript, listen around a time mark or draft meeting minutes with citations. Longer recordings are read in consecutive sections.
- Open With lets you choose a new conversation or a Shelf before Rebost copies a file. On a Mac, press Space on a Shelf file for Quick Look and use the arrow keys to browse. On Windows, downloads and imports show progress in the taskbar. Linux packages accept multiple files from the file manager. Shelf rows have a native menu for opening, revealing and asking about a file.

### Changed

- Rebost saves new files and updates the search index in small batches. A file becomes ready once it is searchable. The Shelf updates its sorted list in batches too.
- Chat reuses file names and image references while preparing an answer. Long paragraphs are split in one pass. Startup loads the selected interface language and English from the catalogs included with the app.
- A second launch now signals the open window without polling. Errors stay in the selected interface language and technical details go to the log.

### Fixed

- Repeated paragraphs no longer outweigh the matching section when Chat combines searches. Two excerpts with different endings both keep their evidence.
- When a conversation history is damaged or incomplete, image cleanup leaves its files alone. Excerpts around a citation now respect character boundaries in every language.
- Recipes identify file fields and Shelf requirements explicitly in all 15 languages. Adding a file leaves language and free-text fields alone. Personal edits to the default Recipes are preserved.
- A late response from one conversation can no longer replace the Shelf or draft in another. Citations keep the original quote after a file is moved and edited. If the old path is reused, Rebost warns before opening an ambiguous source.

## [1.4.1] - 2026-12-11

### Changed

- Updated jsdom 31.1, pnpm 12.29 (also in the Flatpak) and current Rust packages.

### Fixed

- Answers no longer say "Waited for another answer" under Looked through when no other conversation was answering. Only a reply that really waited its turn says so.
- With thinking off, Qwen4 35B A3B no longer writes its reasoning at the top of some answers. Chat stopped telling the AI where to put its reasoning, which the AI's own settings already handle; in 75 test greetings the reasoning showed up 5 times before and 0 times after.

## [1.4.0] - 2026-12-10

### Added

- Voice. With voice on, the microphone button in Chat (⌘⇧D on a Mac, Ctrl+Shift+D on Windows and Linux) writes what you say into the message at the cursor; nothing is sent until you press Send, and Escape stops without writing. Speech is turned into text on this computer by whisper.cpp with OpenAI's Whisper small model, a 465 MB download checked with SHA-256 the first time voice is turned on. The recording stays in memory and is dropped once the text is in. Settings has a Voice section to turn it on or off, choose the spoken language (detected by default), and remove the model. Voice uses Metal on a Mac and the processor on Windows and Linux, and it is off until it is turned on.
- Recordings and voice notes on a Shelf or attached to a conversation (MP3, M4A/AAC, WAV, FLAC, OGG) are transcribed in the background after the documents, with progress on the Shelf, while voice is on. The transcript has a time mark about every minute, so answers cite the minute they drew on and opening the citation goes there. While voice is off, audio files are skipped quietly and picked up once it is turned on.
- Chat can tidy a Shelf's linked folder: ask it to sort files into folders or rename them, and it shows the full list of moves for approval first. Nothing is deleted, files never leave the folder, a name already taken keeps both files, and at most 200 files move at once. Undo under the answer puts them back, also after a restart, and leaves alone any file that moved again or whose old place is taken. The Shelf follows the moves without reading the files again, and citations made before a move still open. New installs get a "Tidy this Shelf" Recipe; existing installs get it with Restore missing default Recipes.
- What's new: after an update to a new release line, a summary of what changed opens once, with the version and the day it came out. It can be opened again from the app menu or from About. The update window shows the same summary in the interface language.

### Changed

- Settings is split into General, Local AIs, Answers, Voice and Advanced, picked from a list on the left, with related options grouped together. Voice shows the model it downloads, and the address and key for other apps are under Advanced.

### Fixed

- When an AI downloaded but didn't start on its first try, Settings no longer listed it as the AI in use with an Idle badge. It is now under Also installed, where Use tries again without downloading it, and Settings and Chat say it didn't start until the next install or start. The next launch no longer tries to start it on its own.

## [1.3.3] - 2026-12-10

### Added

- Computers with 8 or 12 GB of memory now get Nanbeige4.3 3B as the suggested AI, instead of LFM3 1.7B (8 GB) and Ornith-1.5 9B (12 GB). Artificial Analysis rates it the strongest open model under 20B parameters, and it is a 2.6 GB download that uses about 3 GB of memory while it answers. On a Mac it passed Rebost's cited-answer checks in English, Spanish and Catalan, though its makers only list English and Chinese and in Catalan it sometimes slips in a Spanish word. Computers with less than 8 GB keep LFM3 1.7B, and 16 GB computers keep Ornith-1.5 9B.

### Changed

- Rebost reads documents better. PDFs with several columns are read one column at a time, tables row by row, words split by a hyphen at the end of a line are joined again, and headings, lists, bibliographies and formulas come out cleaner. In PowerPoint files, words that change formatting halfway are no longer split. On the first start after updating, Rebost reads every Shelf file again once; Shelves on drives that aren't connected are read again when they come back.
- Updated Xberg 1.5.5, marked 18.4.1, Vite 8.4.2, Lucide 1.89, oxlint 1.97, pnpm 12.28 (also in the Flatpak) and current Rust packages.

### Fixed

- Opening a citation after its file was read again shows the cited passage, not whatever text now sits where it used to be.

### Security

- calamine 0.39, which reads spreadsheets, fixes RUSTSEC-2026-0628: a crafted .xls, .xlsb or .ods file could hang Rebost or use up its memory.

## [1.3.2] - 2026-12-04

### Added

- Macs with 64 GB of memory or more, and PCs with 96 GB or more, now get Alibaba's new Qwen4 35B A3B as the suggested AI instead of Qwen3.8 27B. It scores higher on Artificial Analysis's independent index and answers faster, because only 3B of its 35B parameters work on each token. 128 GB computers keep Ornith-1.5 122B, and smaller computers keep their current picks. On a Mac with an M5 Max it generated about 80 tokens per second and passed Rebost's cited-answer checks in English, Spanish and Catalan.

### Changed

- Updated the AI engine to llama.cpp 1.1.1 (build b12977), which can run Qwen4. Windows PCs with NVIDIA graphics download newly signed CUDA packages for it.
- Updated Svelte 5.60, Vite 8.4.1, DOMPurify 3.5.1, Rust 1.100.1, pnpm 12.26.0 (also in the Flatpak) and current frontend and Rust packages.

### Fixed

- Explore no longer offers a 2 GB speculative-decoding add-on (`mtp-….gguf`) as if it were the AI, in repositories where every real model file is split into parts.

## [1.3.1] - 2026-12-02

### Changed

- macOS: Rebost now needs macOS 13.3 Ventura or later. Its window is drawn with the WebKit that comes with macOS, and the first version to include one that can draw it by default is 13.3. On older versions the window stayed blank; now macOS says Rebost needs a newer macOS instead of opening it.
- Updated the AI engine to llama.cpp 1.1.0 (build b12774), including Windows PCs with NVIDIA graphics, which download newly signed CUDA packages. Answers, citations and saving documents were checked with a real AI on a Mac.
- Updated Tauri 2.13, Vite 8.4, marked 18.4, pnpm 12.25.1, and current frontend and Rust packages. On Linux this moves to the current GTK and WebKitGTK Rust bindings.

## [1.3.0] - 2026-11-26

### Added

- Chat can save a document to the conversation's Shelf. Ask it to write a report, letter or summary and it saves the answer as a Word file (or Markdown or plain text) in the Shelf folder, never replacing an existing file. Every answer also has a Save to Shelf button, and a saved file can be opened or undone from the conversation. Files Rebost wrote are marked as such when later answers cite them.
- Search conversations from the top of the conversation list. Titles filter as you type, and message text is searched through the local index with stemming, so "vacances" also finds "vacança". The last word can be unfinished: "tomat" finds "tomato". Each result shows a short highlighted snippet, who said it and when. ⌘F (Ctrl+F) focuses the field while the list has focus, and ⌘⇧F (Ctrl+Shift+F) works from anywhere; arrow keys and Return open a result, and Escape clears.
- Shelves read saved web pages (`.html`, `.htm`, `.xhtml`). Rebost keeps a page's main text and drops menus, page headers and footers, sidebars, forms, cookie banners, scripts, and styles. The page's title and language come from the page itself. For a page saved with "Save page as, complete", the folder of images, scripts, and frames saved beside it is ignored. Nothing a page links to is downloaded.

### Changed

- Text read from PDFs and scans is cleaner: page headers and footers that only differ by page number are dropped, fewer words are split at ligatures ("fi nancial"), multi-column scans read in order, and tables are no longer merged or repeated. A PDF that shows the same picture on every page is read much faster.
- A very long PDF that reaches the reading time limit is now indexed up to the last page read instead of failing. Its card says `quality: partial`.
- Spreadsheets with a sheet over the size limit open with that sheet left empty instead of failing. RTF files no longer include text deleted with tracked changes.
- Saved web pages from documentation sites keep their paragraphs apart, and nested layout tables read as separate blocks.
- Updated the document reader (Xberg 1.5), Tauri 2.12.7, Svelte 5.59.2, the HTML sanitizer (DOMPurify 3.5), Rust 1.100 and current frontend and Rust packages. Type checking uses TypeScript 7's native compiler and runs several times faster.

### Fixed

- Windows: Rebost starts on a PC without the Visual C++ runtime. The installer now includes `MSVCP140.dll` and `VCRUNTIME140.dll`, which the app and the AI engine need ([#130](https://github.com/Frontierz-AI/Rebost/issues/130)).
- Windows: files with very long paths can be dropped onto Rebost, and the window reopens on the right monitor when screens use different scaling.
- Fixed a crash when quitting while a scanned PDF was still being read. Folder watching on macOS no longer leaks resources after many changes.

## [1.2.1] - 2026-11-24

- First-run picks use Artificial Analysis's new Progress Index. Computers with 8 GB of memory or less now get Liquid AI's LFM3 1.7B, with Qwen3.5 2B and Gemma 3 1B as alternatives. LFM3 1.7B replaces LFM2.5 2.6B, and Gemma 4 31B is back as the larger Gemma on 48 GB machines.
- The AI may use all memory except 4 GB or a quarter, whichever is larger (it was 65%). Windows and Linux computers with an NVIDIA or AMD card now get Ornith-1.5 9B from 16 GB, like Macs.
- Computers with 12 GB of memory get Ornith-1.5 9B. Computers with 96 GB get Qwen3.8 27B in its larger 8-bit file, and those with 128 GB or more get Ornith-1.5 122B, at the largest file that fits.

## [1.2.0] - 2026-11-23

- On macOS the window uses the system sidebar material, the conversation list is a full-height column, and Chat has a toolbar row with the conversation title. The window drags from that row.
- On Windows 11 the window uses Mica, with the native title bar, Fluent scroll bars, and Fluent sizes for buttons, fields and cards. Windows no longer shows a menu bar; the same keyboard shortcuts work, and About is in Settings.
- Settings → Use this AI from other apps shows the local OpenAI-compatible address and an API key, so other apps on this computer can use the AI running in Rebost.
- Windows on ARM with NVIDIA (RTX Spark N1X) uses its shared memory like a Mac: a wider conversation window on 24 GB and image reading on the GPU.
- Amber status labels such as Warming up are readable in dark mode.
- Fewer repeated lines in the app log, and Shelves no longer restarts an unchanged folder watcher.
- On Windows on Arm, the installed app is now signed as well as the installer, so Smart App Control no longer blocks it.
- Updated the URL and cookie libraries for two security advisories.

## [1.1.3] - 2026-11-21

- Updated the desktop runtime, Markdown renderer, HTML sanitizer, icons and build dependencies.
- Fixed preparation of the Flathub release files by isolating the Rust toolchain in CI.

## [1.1.2] - 2026-11-20

- Reduced the universal Windows download by moving the NVIDIA CUDA packages to first use and fetching Microsoft WebView2 only when missing. The installer still carries both native apps and their CPU, Vulkan or Snapdragon Adreno engines.
- Windows verifies the downloaded CUDA archives against the signed copies shipped in 1.1.1 before it extracts or runs them. If the download fails, Rebost can use its bundled engine.

## [1.1.1] - 2026-11-20

- One Windows installer contains both native apps and selects the right one for Intel, AMD or ARM64. It includes WebView2 and the Windows inference engines for offline installation. AI models are still a separate download.
- Windows uses fresh copies of the signed llama.cpp engines and their libraries, including CUDA and Snapdragon OpenCL. NVIDIA libraries with valid publisher signatures retain them.
- If the selected AI file is missing, Settings shows what happened and offers to download it again. Reconnecting a removable models drive remains an option when the drive is offline.

## [1.1.0] - 2026-11-19

### Added

- Native Windows ARM64 and Linux ARM64 installations can use NVIDIA graphics through CUDA. Rebost downloads the matching engine and runtime when it finds the driver. Your installed GGUF files work with the new engine.
- Diagnostics shows the backend used by the running AI and the most recent reason it fell back to another engine.

### Changed

- Updated llama.cpp to 1.0.0, including OpenCL improvements for Snapdragon laptops with Adreno graphics. Rebost checks that CUDA and OpenCL can see the GPU and generate text before starting a chat.
- Updated the document readers, build tools and dependencies. Dependency updates use a minimum release age of one day.

### Fixed

- The new engine includes the fix for loading AI on macOS 14 and 15 with Apple silicon.

## [1.0.0] - 2026-10-29

Rebost reaches 1.0.0. Thank you to everyone who took part: those who installed the early versions, reported what went wrong, suggested ideas in Discussions and tried Rebost on their Mac, Windows or Linux computer. Removing AIs you no longer use, choosing where AIs are kept and the Linux version all started as requests from you.

This is a maintenance release. It adds no new features and changes nothing in how Rebost works: it finishes polishing 0.9.9 and brings the components inside Rebost up to date, with stability as the goal.

### Changed

- What runs the AI is the llama.cpp 0.8.0 release.
- The file and folder dialogs, the in-app updater, and the parts that read ZIP archives and web pages use their latest versions, with their fixes.
- Current frontend and Rust packages.

## [0.9.9] - 2026-10-28

### Added

- Choose how many files each Shelf reads: 1,000 (still the default), 2,500, 5,000, or 10,000. The setting is at the top of the Shelf. More files take longer to read and use more disk space.
- Raising it reads the files that were left unread. Lowering it keeps every file already on the Shelf; only new files stop being added.
- When a Shelf is full, the message says where to raise the limit.
- An open Shelf shows how many files are still to be read, next to the file count at the bottom.
- Choose where AIs are kept. Settings → Where AIs are kept shows the folder and the free space on its drive. Change… picks another folder, on another drive for example, and moves the installed AIs there with a progress bar. A move that fails, is cancelled or is cut short by a restart leaves every AI whole: an old copy is deleted only once Rebost has checked the new one, and when it can't be sure it keeps both and says so. First run shows where the AI will be saved, with a Change link, before the download starts.
- When the chosen folder is on a drive that isn't connected, Settings says so and offers Try again, another folder, or Rebost's own folder. Installed AIs are not forgotten in the meantime.
- Linux. Each release adds an AppImage, a .deb, and an .rpm for Intel/AMD and ARM computers: the .deb for Ubuntu 22.04 or newer and Debian 12 or newer, the .rpm for Fedora 43 or newer, and the AppImage for other distributions with glibc 2.35 or newer. The AI uses the graphics card through Vulkan and runs on the processor, tuned for it, when there is no graphics card it can use or Vulkan will not start. Each package updates itself in its own format. On computers with NVIDIA's driver, Rebost turns off WebKitGTK's DMA-BUF renderer, which otherwise often leaves the window blank. Rebost follows the desktop's light and dark switch while open, opening a second copy brings the window forward (on Wayland through the launch's activation token, and on Hyprland and sway by asking the compositor), and Linux has no menu bar: the keyboard shortcuts work without it and About is in Settings.
- Packages for the AUR (`rebost-bin`, for Arch, EndeavourOS, CachyOS, Manjaro, and Omarchy) and for Flathub are ready to publish; until they are, Arch-based distributions use the AppImage. Both leave updates to pacman or the software centre instead of the in-app updater, and About says where updates come from.

### Changed

- The free space Rebost shows and checks is measured on the drive that holds the AIs. A download that can't fit stops before it starts.
- What runs the AI is the llama.cpp 0.7.0 release. The toolchain is Rust 1.99.1, with current frontend and Rust packages.
- Search uses a new index format. On the first start after updating, Rebost rebuilds it from the files and conversations it has already read, including Shelves on drives that aren't connected, so nothing has to be read again.

### Fixed

- Long scanned PDFs get the time they need. The time allowed to read a PDF grows with its pages, so a long scan no longer stops with "Reading took too long". Use Try again on files that stopped before.
- Opening Shelves no longer marks a file as failed while it is still being read or waiting its turn.
- Scanned PDFs read at the same time no longer hold each other up.
- The Personal info column in a Shelf's file list shows its full heading.
- A file or link that no app opens now says so instead of doing nothing (Linux).
- A damaged conversation record no longer keeps the rest of the conversations out of search after the rebuild.

### Security

- rustls 0.23.46, rustls-webpki 0.103.16 and webpki-roots 1.0.10 fix RUSTSEC-2026-0346, -0347, -0348 and -0349, and stop trusting the compromised eMudhra intermediate certificates (RUSTSEC-2026-0381, RUSTSEC-2026-0382).
- zip 9 fixes RUSTSEC-2026-0367, -0368 and -0369. Rebost never used the affected extract functions; the updater no longer pulls in its unused zip support.
- source-map-js 1.2.2 (GHSA-68fv-2mgg-jv7q) and vite 8.3.3 fix published advisories in the build tools.

## [0.9.8] - 2026-10-04

### Added

- Keep more than one AI. Settings lists the other installed AIs under the one in use. Use switches to one, Remove deletes it after a confirm, and Open folder shows where they live. Explore marks AIs that are already installed.

### Changed

- Installing a new AI keeps the previous one instead of deleting it.

## [0.9.7] - 2026-10-04

### Changed

- What runs the AI is the 0.5.0 release.
- First-run picks use the current open-weight scores. Gemma 4 26B A4B replaces Gemma 4 31B, which scores lower now and needs more memory. IBM Granite 4.2 30B and 8B and Mistral's Magistral Small 1.2 join the list. On 16 and 24 GB machines the second extra suggestion is Granite 4.2 8B.
- Tauri 2.12 and current frontend packages. The toolchain is Rust 1.99.0.

### Fixed

- When Qwen 3.5 or newer writes a Shelf tool call as text in Deep mode, Chat runs it instead of showing the raw call.

### Security

- devalue 5.9.4 and DOMPurify 3.4.16 fix published advisories in those packages.

## [0.9.6] - 2026-09-26

### Changed

- Chat no longer shows a hint about images under the message box.
- Image thumbnails in Chat keep their full border.

### Fixed

- On a Windows PC whose graphics driver cannot run the AI, Rebost downloads a small CPU version of the engine and answers with it. That AI starts on the CPU version next time.
- The regular Windows download on a Snapdragon (ARM) PC runs the AI with the native ARM engine, so answers no longer hang or come out garbled. Its next update installs the Windows (ARM) version, and the regular installer points ARM PCs to the ARM download.
- When image reading fails to start with an installed AI, Settings says so, deletes the extra download, and stops offering it for that AI. Diagnostics shows the reason.
- Installing from a repository that only has low-bit IQ files picks the strongest one without the extra prediction head, and skips importance-matrix files.

### Security

- Signed Windows releases also sign `llama-server.exe` and its DLLs, which antivirus software flagged when they were unsigned.

## [0.9.5] - 2026-09-22

### Added

- When the installed AI can read images on this computer, Chat can attach or paste a PNG or JPEG, show a preview, and answer questions about it. The images stay with that conversation and are not added to a Shelf.
- Exporting a conversation keeps its images beside the file.
- Settings can add image reading to an installed AI that supports it, with one extra download. The AI already in use stays until the new one is ready.

### Changed

- A new install downloads the matching image file when there is one clear companion and it fits the computer. Chat shows the image button only after the running AI confirms it can see images.

## [0.9.4] - 2026-09-20

### Fixed

- Creating a Shelf, adding files, or linking a folder while Chat is open attaches that Shelf to the conversation if none was chosen. Chat can stay on No Shelf when that is the choice.
- The first file excerpts stay on the question, so a small AI still sees them. Chat names the files it can look through without mentioning the hidden upload Shelf.
- When the installed AI is not asked to think out loud, a reply that 0.4.1 files only as reasoning still becomes the visible answer.

### Changed

- What runs the AI is the 0.4.1 release.
- First-run picks use the current open-weight scores. Gemma 4 31B now ranks above Muse Glimmer. IBM Granite 4.2 3B replaces Granite 4.1 3B. On 8 GB machines the extra suggestions are LFM2.5 2.6B and Phi-4 Mini.

### Security

- HTTPS uses rustls 0.23.45. The chacha20 crate is no longer pinned to a yanked 0.10.1 release.

## [0.9.3] - 2026-09-06

### Added

- On a narrow window, conversations open from a button instead of a side column. The window can shrink further than before.
- Diagnostics can measure Chat speed again when Chat is idle.
- A shipped Recipe can be reset to its original name and prompt.

### Changed

- Restore missing default Recipes adds only the ones that are gone. It no longer replaces Recipes that were added or edited.
- The lowest Shelf look-through step is Basic.
- Onboarding, Settings, Recipes, and Chat wrap on a smaller frame.
- UI copy in every catalog was tightened.
- A speed measurement is kept only for the same AI file and the same engine setup. A change there measures again.

## [0.9.2] - 2026-09-05

### Added

- When Online is on, Chat shows the exact query or address and waits for approval before anything is sent. Allow once sends that one request. Keep this local skips it.
- An interrupted answer keeps the question and any text that already arrived. Continue picks up from the last sentence.
- Opening a citation shows the passage used for that answer. If the file has changed since, the saved passage stays visible and the current file is shown separately.
- Files attached to a conversation appear under the composer, with status and a way to retry ones that failed.
- A large Shelf table can show every row for reading or keyboard navigation.

### Changed

- Settings reports when House rules, Online, text size, or language could not be saved.
- Attaching files stays on the conversation that started the picker, even if another conversation is opened while the picker is up.
- Enter during Japanese composition commits the characters and does not send the question.
- Screen readers hear when an answer is being prepared, when it is being written, and when it is ready.
- Conversation files keep the quoted passage for each citation, so the source panel can show what was used even if the file later changes.
- CI runs the desktop test suite on macOS and Windows.

### Fixed

- A question that is too long for the installed AI, together with House rules, is refused with a clear message instead of a generic failure.
- Asking about attachments that could not be read is refused until those files are retried.
- Damaged settings or library metadata fall back to the last valid snapshot.

### Security

- With Online on, no search query or page request leaves the machine until it is approved.

## [0.9.1] - 2026-09-01

### Changed

- The README screenshots match the current windows.
- What runs the AI is the 0.3.0 release.

## [0.9.0] - 2026-08-29

### Added

- Settings has Language. The menus and the rest of the interface follow that choice. English, Spanish (Spain), and Catalan are maintained. Portuguese, French, Japanese, German, Italian, Swedish, Norwegian, Dutch, Czech, Greek, Danish, and Finnish are in the picker and still need a native speaker.
- System uses the language of the machine. Changing the OS language while Rebost is open has no effect until the next launch, unless Settings pins a language.

### Changed

- Outside English, Shelf and Shelves use the word from that language. Recipe, Chat, House rules, and Online stay English.
- UI copy in Spanish, Catalan, and the other languages in the picker was tightened.

## [0.8.14] - 2026-08-28

### Added

- Settings has Text size, with Default, Large, and Larger. Large and Larger make the text on the window bigger. The View menu, ⌘+ and ⌘- on a Mac, and Ctrl+ and Ctrl- on Windows move between those steps. The size is remembered.

### Fixed

- Citations that open the same page of the same file are listed once under the answer. Separate sections on that page still get their own chip.

### Changed

- The accessibility notes list the text-size shortcuts.

## [0.8.13] - 2026-08-27

### Changed

- Chat can look up earlier turns in the same conversation, not only other conversations on that Shelf. When a reply hits the length cap, Chat continues once from the last sentence.
- Attaching a file no longer switches the conversation to Deep. Extra search queries and how many times Chat may look through files still follow the library Shelf setting. A first-run AI that does not start is not kept as the active one, and first run finishes when that AI is ready. Explore will not install an AI marked too large for the machine.
- A Shelf file summary keeps its headings. Chat notices stay readable in dark mode, and the Conversations pane is a little wider.
- Logs stay short. After a restore, the main window is moved onto the visible display, and the minimum size shrinks when the work area is smaller than the usual frame.

### Fixed

- A long question plus House rules no longer spends the rest of a small window on file excerpts.
- Windows install estimates include the extra memory that path needs, so a file that will not load is not offered as a fit.

## [0.8.12] - 2026-08-26

### Fixed

- A second question in the same conversation still looks through the Shelf. Chat answers it instead of stopping after the first look at those files.

## [0.8.11] - 2026-08-26

### Fixed

- Citations stay attached to the same files for the rest of a conversation. Opening one opens the file that answer used, not a different file from the Shelf.
- Chat answers in the language of the question. Files it looked up on a Shelf are not treated as something the person typed or pasted.

### Changed

- A short follow-up still looks through the last couple of questions and the files already cited.

## [0.8.10] - 2026-08-25

### Changed

- Conversation faces are food instead of animals. A conversation that still had an animal face gets a food one. Chat uses that name if it introduces itself.
- The README screenshots match the current windows.

## [0.8.9] - 2026-08-25

### Changed

- First launch offers an AI sized for the machine's memory, and the suggestion now uses more of that memory when the machine has it. The pick is Qwen3.8 27B on 32 GB or more, Ornith-1.5 9B on 16 to 24 GB, Qwen3.5 4B on 8 to 12 GB, and Qwen3.5 2B on about 6 GB.
- Settings still shows two more suggestions that are not already installed. The first extra is a stronger smaller pick from another family. The second is the nearest other family that still fits. A machine offered Qwen3.8 27B sees Ornith-1.5 9B and Muse Glimmer; one offered Ornith-1.5 9B sees Qwen3.5 4B and Ministral 3 8B; one offered Qwen3.5 4B sees Ministral 3 3B and Phi-4 Mini.
- Opening a citation, or View the text on a file, shows a window around that spot instead of the whole file. Earlier and Later page through the rest.

## [0.8.8] - 2026-08-22

### Added

- A Code of Conduct, adapted from the Contributor Covenant, covers issues, pull requests, and discussions.

### Changed

- Deleting a Shelf now says that Rebost will stop using it, the same wording used when a linked folder is removed. No files are deleted either way.
- The security, contributing, branding, and licensing pages were rewritten in the register the README now uses, and notes meant for whoever maintains the project moved out of them.
- The privacy page says what runs locally and then what the network is used for, rather than marking a broad claim false and leaving it there. Every user agent Rebost sends is quoted there in full.
- Questions about the project, and security reports, go to a project address rather than a personal one. Web lookups carry that address too. Security reports can also come in as a private advisory on GitHub.
- Earlier changelog entries were rewritten to read the way the rest of the documentation does, and links to releases that no longer exist were dropped.
- The version inside the user agent comes from the build, so it cannot disagree with the release.
- The screenshot set used to build the project site is no longer in the repository. The images the README shows are still there.

## 0.8.7 - 2026-08-22

### Changed

- The README opens with what the application does, then Download, then Chat, Shelves, Recipes, and House rules, with a screenshot of each.
- The FAQ, team, and privacy pages were rewritten to match. They name the machine where Rebost is installed rather than pointing at whichever computer the reader is on.

## [0.8.6] - 2026-08-21

### Changed

- First-run cards describe Chat, a Shelf, and Recipes.
- First run asks to install the suggested AI, which Chat needs before it can answer.
- Settings calls the section AI, and the web setting Online.

## [0.8.5] - 2026-08-21

### Changed

- Colors are mint, dark green, and cool gray. Buttons are pills.
- First run stays on the dark screen while an AI installs.
- Once the AI file is in place, Skip the check and continue is the only extra action.
- The sidebar uses a plain gray when a section is not selected.
- Small text buttons such as Diagnostics have a bit of vertical padding.

## [0.8.4] - 2026-08-21

### Added

- In Explore other AIs, pasting a catalog page or an owner and name opens that AI first.

### Changed

- When Chat looks at earlier conversations, it stays on the same Shelf.
- Chat looks through files or the web when the question needs it.

### Fixed

- Opening a long file again continues from where the last look stopped.
- After Chat looks through files, a blank follow-up is answered instead of left empty.

## [0.8.3] - 2026-08-20

### Added

- Each conversation has an animal face in the list and next to replies. Chat uses that name if it introduces itself.
- Settings has Explore other AIs. It browses public catalogs and sorts by what fits the machine, newest, smallest download, or most downloaded. Only the search words leave that machine.

### Changed

- Chat writes more plainly.
- Deleting a short conversation no longer asks first. Rebost still asks when the thread has five or more messages.
- Diagnostics can open the AI log stored on that machine.

### Fixed

- An AI the machine cannot run is refused after download, with a clear message.

## [0.8.2] - 2026-08-19

### Added

- Snapdragon PCs have a Windows (ARM) installer.

### Fixed

- Chat no longer leaves a blank reply.

## [0.8.0] - 2026-08-18

### Changed

- Windows has its own installer. Mac and Windows ship at the same version.

### Security

- HTTPS handling is updated so a noisy connection cannot fill memory.

## [0.7.0] - 2026-08-17

### Fixed

- When the operating system is set to Dark, text and cards stay readable. That includes the first-run install card.
- Recipe slots (`«…»`) stay readable in Dark.
- Edit Recipe no longer shows a stray ">".

## [0.6.0] - 2026-08-17

### Changed

- New conversations keep the last Shelf chosen, including No Shelf.
- An empty conversation picks up a newly created Shelf.

### Fixed

- Chat still answers after it looks through files or earlier conversations.
- A question with no Shelf no longer shows a look-through.
- If the answer stalls, Rebost stops so the question can be sent again.

## 0.5.4 - 2026-08-17

### Changed

- Chat keeps more of a file in view. Answers still stop when the AI is done.

## 0.5.3 - 2026-08-17

### Added

- Thinking shows what Rebost looked through before it answered.

### Changed

- An attached file is read first, and as thoroughly as Deep. Asking for a summary keeps more than the opening.
- Opening a long file again reads the next part. Other excerpts from that file stay.

### Fixed

- The selected Shelf still has room after a file is attached.
- Reading more of a long file keeps going from where it left off.

## 0.5.2 - 2026-08-17

### Added

- A Shelf can be renamed. The folder on disk stays put.
- A Recipe can be edited.
- Settings opens from the menu with ⌘, (Ctrl+, on Windows).

### Changed

- Settings → Online reads Allow your AI to conduct online research. Documents on a Shelf are not part of those lookups, and the answer is still written on the machine where Rebost is installed.
- When Online is on, Chat is asked not to put Shelf text or personal details in a web search or in the page it opens.
- Rebost keeps its data in a new folder, so this version opens as a first run. Saving Settings on a Mac no longer asks to update or delete other applications.

### Fixed

- Failed actions say what went wrong and what to do.

## 0.5.1 - 2026-08-17

### Added

- Onboarding can show the license for an AI and open its Hugging Face or Ollama page.
- Answers can run longer on machines with more context. Short replies still stop when the AI is done.

### Fixed

- Stop works while the AI is still getting ready, and if the reply stalls.
- A file added in Chat stays on that conversation. It does not replace the Shelf.
- If what Rebost has read is damaged, it rebuilds instead of blocking the application from opening.
- Skip and Cancel stay available while the first AI downloads. A failed download shows on the card.
- Privacy Lens counts Social Security numbers and labeled names. The empty state names what it looks for.
- Chat without an AI points at Install. Send stays off, and typing no longer shows a toast.
- An unplugged linked folder is paused. Files stay on the Shelf until the folder is back or the folder is removed.
- An interrupted download no longer looks finished on Windows.

## 0.5.0 - 2026-08-16

### Added

- A setting lets Chat look things up on the web. It stays off until it is turned on. Those requests leave the machine directly and do not go through Rebost.
- Chat can search the Shelf again, open a named file, read more around a match, or look in earlier conversations. Status names those steps.

### Changed

- How Chat looks through a Shelf is Off, Light, or Deep. New Shelves start at Deep. Light and Deep take longer.
- Light and Deep search three extra ways. Deep includes more of the matching files when they fit, and uses the AI's lightest built-in thinking when that AI has it.
- Official is only for the labs that trained the AI, not for forks or community builds. Official results still come first.

### Fixed

- Stop ends the answer even if Chat was still looking through files or the web.
- Words that already arrived stay on screen while Chat looks further.
- A failed look-through is not saved as the answer.
- Chat will not open a page on the local machine or a private network. Turning Online off applies to the current answer.

## 0.4.3 - 2026-08-16

### Added

- A setting lets Chat look things up on the web. It stays off until it is turned on. Those requests leave the machine directly and do not go through Rebost.

### Fixed

- Stop ends a web lookup that was still running. Chat will not open a page on the local machine or a private network. Turning Online off applies to the current answer.

## 0.4.2 - 2026-08-16

### Added

- Chat can search the Shelf again, open a named file, read more around a match, or look in earlier conversations. Status names those steps.

### Changed

- How Chat looks through a Shelf is Off, Light, or Deep. New Shelves start at Deep. Light and Deep take longer.
- Light and Deep search three extra ways. Deep includes more of the matching files when they fit, and uses the AI's lightest built-in thinking when that AI has it.

### Fixed

- Stop ends the answer even if Chat was still looking through files.
- Words that already arrived stay on screen while Chat looks further.
- A failed look-through is not saved as the answer.

## 0.4.1 - 2026-08-16

### Changed

- Official is only for the labs that trained the AI, not for forks or community builds. Official results still come first.

## 0.4.0 - 2026-08-15

### Added

- Each Shelf has a Think level: Min, Some, or Max. New Shelves start at Max.
- Conversations show the start date, message count, Shelf, and Download at the top.
- Chat says what it is doing before the answer arrives: warming up, waiting for another answer, looking through the Shelf, reading.
- Shelves show Ready, Processing, Syncing, or Sync error. Resume tries failed files again.
- Opening Rebost again brings the existing window to the front.

### Changed

- A new Shelf is created inside Rebost, so macOS does not ask for Documents access. Updating Rebost does not delete those files.
- A Shelf stops at 1,000 files. Hidden files and common install folders are skipped.
- Chat includes a bit of text before and after each match. A hyphenated name still matches the unhyphenated spelling.
- Some and Max search three extra ways. Max then asks what is still missing and searches that.
- A long conversation opens on the latest messages. Read more loads earlier ones.
- Chat keeps working on the current AI while a new one downloads.
- Files that have not changed are not read again when Rebost reopens.
- Chat, menus, and dialogs follow the operating system: light or dark, native delete confirms, right-click menus.
- Settings and the Chat warning use the same name for the installed AI. House rules are at the top of Settings.
- Citation previews show formatted text.

### Fixed

- Sending twice quickly only sends once. A question from another conversation waits until the first answer is done.
- Removing a Shelf or a linked folder stops reading those files.
- Files dropped while a Shelf is reading others still count toward 1,000.
- Installing a new AI waits until the current answer is done.
- On Windows, a path that is too long is skipped, and the rest of the drop goes on the Shelf.
- Opening Shelves turns a file that has been Reading for five minutes into Sync error, with Resume to try again.
- A failed update check no longer shows up as an error in the log.
- Word and Excel lock files and temporary files are not read.

## 0.3.9 - 2026-08-15

### Added

- Conversations show the start date, message count, Shelf, and Download at the top.

### Changed

- A new Shelf starts at Max.
- Chat includes a bit of text before and after each match. A hyphenated name still matches the unhyphenated spelling.
- Some and Max search three extra ways. Max then asks what is still missing and searches that.

### Fixed

- A failed update check no longer shows up as an error in the log.

## 0.3.8 - 2026-08-15

### Added

- Chat says what it is doing before the answer arrives: warming up, waiting for another answer, looking through the Shelf, reading the conversation.
- Shelves show Ready, Processing, Syncing, or Sync error. Resume tries failed files again.
- Synced folders and personal-information chips live on the Shelf detail.

### Changed

- Citation previews show formatted text. Pages say Page 1.
- Think level is Min, Some, or Max.
- Removing a synced folder asks for a confirm.

### Fixed

- Opening Shelves turns a file that has been Reading for five minutes into Sync error, with Resume to try again.

## 0.3.7 - 2026-08-15

### Fixed

- Files dropped while a Shelf is reading others still count toward 1,000.
- Installing a new AI waits until the current answer is done.

## 0.3.6 - 2026-08-15

### Changed

- A new Shelf is created inside Rebost, so macOS does not ask for Documents access. Updating Rebost does not delete those files. Adding a folder from the machine, or dropping files in, uses a folder that already exists.
- Think level is on the Shelf.
- House rules are at the top of Settings.

### Fixed

- On Windows, files with a long path still copy. A path that is too long is skipped, and the rest of the drop goes on the Shelf.

## 0.3.5 - 2026-08-15

### Changed

- A long conversation opens on the latest messages. Read more loads earlier ones.
- Chat does not keep a copy of each cited excerpt. Opening a citation reads the file.
- Long thinking is shortened when it is saved.

### Fixed

- Sending twice quickly only sends once. A question from another conversation waits until the first answer is done.
- Removing a Shelf or a linked folder stops reading those files.
- Word and Excel lock files and temporary files are not read. If a file is still being written, Rebost waits and tries once more.

## 0.3.4 - 2026-08-15

### Changed

- Files that have not changed are not read again when Rebost reopens. A file that failed stays as Error until it is tried again.
- A large batch dropped into a linked folder while Rebost is open waits its turn. The Shelf shows how many are waiting.
- Chat keeps working on the current AI while a new one downloads. The previous one stays until the new one is ready.

## 0.3.3 - 2026-08-15

### Added

- Opening Rebost again brings the existing window to the front.

### Changed

- A Shelf stops at 1,000 files. Hidden files and common install folders are skipped. Linking a large folder comes back right away.
- Recipes, House rules, and Chat messages have a length limit. A long paste cannot crowd out the answer.

## 0.3.2 - 2026-08-15

### Changed

- Chat, menus, and dialogs follow the operating system more closely: light or dark, native delete confirms, right-click menus, and the window remembers its size.
- Settings and the Chat warning use the same name for the installed AI.

### Fixed

- Search shuts down more carefully so tests are less likely to run out of files.

## 0.3.1 - 2026-08-15

### Added

- Each Shelf has a Think level, Off by default. Think looks through Shelf files a few extra ways. Think harder looks more thoroughly and reads more of each match.

### Changed

- First-run Install an AI leads with why an AI has to be on the machine, that the download can take a few minutes, and that a different one can be chosen.
- Chat is better at finding a file named in the question, and one document can no longer fill the whole answer.
- Installing an AI can pick up if the download stops. Large downloads use more than one connection.

## 0.3.0 - 2026-08-15

Chat can start from a Recipe, take dropped files, and keep a name given to a conversation.

### Added

- Empty Chat shows Recipes. Recipes that use a Shelf stay hidden until one is chosen.
- Files dropped onto Chat, or added with Add files, go on the selected Shelf, the only Shelf, or a new Shelf. Document-name slots in the message fill with those file names.
- Ask in Chat on a Shelf opens Chat with that Shelf selected.
- When the cursor is in a document-name placeholder, Chat lists files on that Shelf. Arrow keys, Return, and Tab pick one. Escape leaves the slot. If the Shelf has no files, nothing appears.
- File menu: New conversation (`⌘N`, or `Ctrl+N` on Windows). View menu: Chat, Shelves, Recipes (`⌘1`, `⌘2`, `⌘3`).
- A conversation can be renamed from the list (pencil or double-click), and exported as Markdown once it has messages.

### Fixed

- Attaching or dropping files no longer fills paste or language slots in a Recipe.
- Shift+Return still inserts a newline when the file list is open.
- A renamed conversation keeps that name after later messages, including when the name is New conversation.

## 0.2.28 - 2026-08-15

Screens change a little more smoothly, and Reset Rebost comes back to first run instead of a blank window.

### Added

- Onboarding, drawers, and download bars move briefly when something changes. Reduce motion on the operating system turns that off.

### Fixed

- Reset Rebost (type DELETE) opens the first-run screen again. It was leaving a blank white window.

## 0.2.27 - 2026-08-15

Chat gets ready faster, and replies follow the memory available on the machine.

### Changed

- First chat spends less time getting ready. The AI warms up when the composer is about to be used, not on every screen.
- Shelves, Recipes, and Settings load when they are opened, so Chat is available sooner.
- Replies use more of the machine when there is plenty of memory, and smaller steps when memory is tight.
- On some Windows PCs, the first chat may download a faster way to run the AI. If that does not work, Rebost keeps the copy that came with the installer.
- Follow-up questions on the same Shelf keep House rules and Shelf context in place, so the AI spends less time re-reading them.

### Fixed

- If that extra Windows download never becomes ready, the next try uses the included copy instead of looping.
- After a crash, a leftover AI process is stopped the next time Rebost opens.

## 0.2.26 - 2026-08-14

First release. Rebost is a desktop application that runs an AI on the machine where it is installed, either on its own or against documents placed on a Shelf.

### Added

- Chat runs on that machine. A file can be attached, or a Shelf chosen so answers come from those documents, with citations. Conversation memory applies either way. After idle, the first message may say "Warming up…" while the AI gets ready.
- Shelves: named collections. PDFs, Word files, and spreadsheets can be dragged in, or a folder linked so new files show up. Opening a file shows the text Rebost reads and counts of detected personal information (emails, IBANs, Spanish tax ids). Those counts are not a legal opinion.
- Recipes: saved prompts with `«…»` placeholders. House rules are standing tone and language instructions and stay out of retrieved excerpts.
- An answer can be copied with personal identifiers removed when the reply contains them.
- First-run onboarding: the privacy promise, then an AI that fits the machine. Settings later shows two more suggestions that are not already installed.
- Hugging Face search for other AIs (download counts, original publishers first, newest first). More info on a hit opens a card with publisher, downloads, file, and license. After a download, the check can be skipped and the file used as-is.
- In-app updater: a quiet check on startup, a sidebar cue when a newer version exists, and an Update window that downloads and installs it.
- Settings → Reset Rebost wipes app data, the AI, and caches once DELETE is typed. Shelf folders on disk are kept.
- Show in folder on the document drawer and citation panel.
- Installers for Mac (Apple chip and Intel) and Windows. Each includes what Rebost needs to run the AI on that kind of machine. Windows ARM64 can be built from source. Linux is not a supported platform.
- English UI. Deleting conversations, Recipes, and Shelves asks for a confirm.

### Security

- An AI without a checksum is refused. Names and sources are checked before install. After download, Skip the check and use the file skips that verification.
- Searches and downloads use HTTPS. Chat runs on the machine where Rebost is installed.
- Answers are sanitized before they are shown.
- Open and Show in folder only work for files on a Shelf Rebost knows. Linked-folder scans skip shortcuts that point outside.
- App data on Mac and Linux is readable only by the operating-system user account that installed it.
- Diagnostics do not send log contents into the window.

[Unreleased]: https://github.com/Frontierz-AI/Rebost/compare/v1.7.2...HEAD
[1.7.2]: https://github.com/Frontierz-AI/Rebost/compare/v1.7.1...v1.7.2
[1.7.1]: https://github.com/Frontierz-AI/Rebost/compare/v1.7.0...v1.7.1
[1.7.0]: https://github.com/Frontierz-AI/Rebost/compare/v1.6.0...v1.7.0
[1.6.0]: https://github.com/Frontierz-AI/Rebost/compare/v1.5.2...v1.6.0
[1.5.2]: https://github.com/Frontierz-AI/Rebost/compare/v1.5.1...v1.5.2
[1.5.1]: https://github.com/Frontierz-AI/Rebost/compare/v1.5.0...v1.5.1
[1.5.0]: https://github.com/Frontierz-AI/Rebost/compare/v1.4.1...v1.5.0
[1.4.1]: https://github.com/Frontierz-AI/Rebost/compare/v1.4.0...v1.4.1
[1.4.0]: https://github.com/Frontierz-AI/Rebost/compare/v1.3.3...v1.4.0
[1.3.3]: https://github.com/Frontierz-AI/Rebost/compare/v1.3.2...v1.3.3
[1.3.2]: https://github.com/Frontierz-AI/Rebost/compare/v1.3.1...v1.3.2
[1.3.1]: https://github.com/Frontierz-AI/Rebost/compare/v1.3.0...v1.3.1
[1.3.0]: https://github.com/Frontierz-AI/Rebost/compare/v1.2.1...v1.3.0
[1.2.1]: https://github.com/Frontierz-AI/Rebost/compare/v1.2.0...v1.2.1
[1.2.0]: https://github.com/Frontierz-AI/Rebost/compare/v1.1.3...v1.2.0
[1.1.3]: https://github.com/Frontierz-AI/Rebost/compare/v1.1.2...v1.1.3
[1.1.2]: https://github.com/Frontierz-AI/Rebost/compare/v1.1.1...v1.1.2
[1.1.1]: https://github.com/Frontierz-AI/Rebost/compare/v1.1.0...v1.1.1
[1.1.0]: https://github.com/Frontierz-AI/Rebost/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/Frontierz-AI/Rebost/compare/v0.9.9...v1.0.0
[0.9.9]: https://github.com/Frontierz-AI/Rebost/compare/v0.9.8...v0.9.9
[0.9.8]: https://github.com/Frontierz-AI/Rebost/compare/v0.9.7...v0.9.8
[0.9.7]: https://github.com/Frontierz-AI/Rebost/compare/v0.9.6...v0.9.7
[0.9.6]: https://github.com/Frontierz-AI/Rebost/compare/v0.9.5...v0.9.6
[0.9.5]: https://github.com/Frontierz-AI/Rebost/compare/v0.9.4...v0.9.5
[0.9.4]: https://github.com/Frontierz-AI/Rebost/compare/v0.9.3...v0.9.4
[0.9.3]: https://github.com/Frontierz-AI/Rebost/compare/v0.9.2...v0.9.3
[0.9.2]: https://github.com/Frontierz-AI/Rebost/compare/v0.9.1...v0.9.2
[0.9.1]: https://github.com/Frontierz-AI/Rebost/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/Frontierz-AI/Rebost/compare/v0.8.14...v0.9.0
[0.8.14]: https://github.com/Frontierz-AI/Rebost/compare/v0.8.13...v0.8.14
[0.8.13]: https://github.com/Frontierz-AI/Rebost/compare/v0.8.12...v0.8.13
[0.8.12]: https://github.com/Frontierz-AI/Rebost/compare/v0.8.11...v0.8.12
[0.8.11]: https://github.com/Frontierz-AI/Rebost/compare/v0.8.10...v0.8.11
[0.8.10]: https://github.com/Frontierz-AI/Rebost/compare/v0.8.9...v0.8.10
[0.8.9]: https://github.com/Frontierz-AI/Rebost/compare/v0.8.8...v0.8.9
[0.8.8]: https://github.com/Frontierz-AI/Rebost/compare/v0.8.6...v0.8.8
[0.8.6]: https://github.com/Frontierz-AI/Rebost/compare/v0.8.5...v0.8.6
[0.8.5]: https://github.com/Frontierz-AI/Rebost/compare/v0.8.4...v0.8.5
[0.8.4]: https://github.com/Frontierz-AI/Rebost/compare/v0.8.3...v0.8.4
[0.8.3]: https://github.com/Frontierz-AI/Rebost/compare/v0.8.2...v0.8.3
[0.8.2]: https://github.com/Frontierz-AI/Rebost/compare/v0.8.0...v0.8.2
[0.8.0]: https://github.com/Frontierz-AI/Rebost/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/Frontierz-AI/Rebost/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/Frontierz-AI/Rebost/releases/tag/v0.6.0
