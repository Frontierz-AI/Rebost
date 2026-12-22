# Models

The installed catalog is `src-tauri/src/engine/catalog.rs` (`CATALOG`, `recommend`, alternatives).

## Recommendation

`recommend()` picks the first **document-work** catalog row that fits (the catalog is ordered by capability, highest first):

`runtime = file_bytes * 1.15 + 2 GiB` on Metal, CPU and OpenCL, and `file_bytes * 1.5 + 2 GiB` on CUDA and Vulkan (no mmap; a small card spills into shared memory). A row fits when `runtime ≤ RAM − max(4 GiB, RAM / 4)`.

A catalog row may name a quant (`quant: Some("Q6_K")`); its install reference is then `owner/repo:Q6_K`, the same form `llama-server -hf` takes, and the download picks that single file. Rows of one model at several quants sit largest first, so the first that fits is the best file for that RAM. A row can also set `min_ram_gib`, so a file that would fit smaller machines is only offered where it should be. Ornith-1.5 122B takes the bands above 96 GB: Q6_K on 192 GB and up, Q4_K_M on 128 GB (and Windows 192 GB), IQ3_XXS only where Q4 misses (Windows 128 GB, `min_ram_gib: 100`). Qwen4 35B A3B is Q4_K_M on 64 GB Macs and 96 GB PCs, and IQ4_XS on 64 GB PCs with Vulkan or CUDA.

Small machines have a fixed pick (`RAM_BAND_PICKS`), whatever the scores and the budget say. Under 8 GB gets **LFM3 1.7B**. 8 GB to 14 GiB get **Nanbeige4.3 3B** (Progress Index 281), including 16 GB PCs that lend 2 GB to integrated graphics: it is over the 8 GB budget, but with the 4k context those machines get it uses about 3.1 GiB. It is tagged English and Chinese only, so it sits in `BAND_ONLY`, not in `CATALOG`, and no larger machine gets it. Their alternatives are the strongest other families that still fit, not only smaller files.

Capability order is set on the maintainer machine, never at runtime. Family heads use `CatalogStanding` in `catalog.rs`:

- **Scored** — Artificial Analysis Progress Index v1, higher first. It replaced the Intelligence Index in November 2026 and runs to ~350, so standings are `u16`.
- **BenchLead** — no Index yet. Published benches show a clear lead over the current document pick for the RAM bands the new row would take. The row sorts just above that pick’s score (`BenchLead { above }`). Ornith-1.5 9B is the current example (`above: 232`, ahead of Gemma 4 12B).

A coding-only sweep does not unseat a document default. Overlapping benches the incumbent also reports count (Terminal-Bench v2.1, HLE, GPQA Diamond, and office or document benches when both sides publish them). Clear means ahead on at least two of those, and not clearly behind on the rest.

The catalog is general document and office models (mixed-language shelves, chat, recipes). Coding checkpoints and single-language specialists are not listed; Explore can still find them.

Explore other AIs is a Settings modal. An empty search browses popular Hugging Face GGUFs tagged `text-generation` or general `image-text-to-text`; a typed query also merges Ollama. A pasted `owner/repo` or Hugging Face model page URL looks that repo up directly and keeps it first, even when browse would hide a specialist. Default order mixes fit, recency (last 90 days), how much of the machine's memory the file uses, Official, then download counts. The list can be re-sorted by release date, download size, or download count, and **See more** pages 50 at a time. Hugging Face hits show public download counts and mark **Official** only for original-lab Hub namespaces (`ORIGINAL_MAKERS` in `models.rs`: Qwen, google, meta-llama, and similar, never quantizers or forks). Ollama library hits are Ollama's packaging, so they are never Official. Browse keeps general chat AIs (`text-generation`, or vision-chat without OCR/layout tags). Repos that only ship a projector stack and are not general chat are hidden, as are Hub specialists (OCR, layout, coder). A search that includes `ocr`, `coder`, or `code` can surface those specialists. Experimental `custom_*` / packed 1-bit files and CI stubs such as `ggml-org/models-moved` stay hidden, and so are repos whose publisher requires an account and permission (`gated` on Hugging Face), since Rebost downloads without an account. Settings also shows up to two catalog suggestions that fit and are not installed (`uninstalled_suggestions`, same order as first run). Those alternatives are other families: the strongest step-down (a smaller download, not a near-twin of the suggested AI), then the remaining row whose file is closest to the suggested AI. Install resolves a single-file GGUF and requires a SHA-256. After download, Skip the check and use the file uses the file without hashing. Explore marks AIs that are already installed: **In use**, or **Use** to switch without downloading again.

## Installed AIs

Several AIs can be installed; Chat uses one. `settings.json` keeps it in `activeModel` and the rest in `otherModels`, most recently used first. Each entry names its file in the models folder (and its image file, if any).

- **Install** keeps the previous AI in `otherModels`. Reinstalling the same source and reference replaces it instead, once the new process is Ready. A file name already taken by another installed AI gets a `.next` sibling name.
- **Use** (`model_use`) waits for an answer in progress, swaps the two entries, and starts the chosen AI. Calibration starts over for it. A failed start puts the previous AI back.
- **Remove** (`model_remove`) deletes an AI that is not in use, after a confirm. Its image file goes too unless another installed AI shares it. The AI in use can't be removed; switch first.
- **Show in folder** reveals one AI's file; **Open folder** opens the models folder (`model_reveal`). Only installed file names are accepted.
- Use and Remove refuse while a download holds the install lock. At launch, `otherModels` entries whose file is gone are forgotten, unless the chosen models folder itself is missing.

## Where AIs are kept

The models folder defaults to `<app-data>/models/`. Settings → Where AIs are kept (and a Change link on the first-run install step) can choose another one, stored as `modelsFolder` in `settings.json`. Logic lives in `src-tauri/src/models_folder/` (`mod.rs`, `mover.rs`) and `engine/relocate.rs`.

**The one rule.** A name of an AI file is removed only when the same bytes stay reachable under another name Rebost checked, in a folder proven to be a different place: both names are regular files (not links) of the same size; the folders differ by file identity (device and inode, or volume serial and file index on Windows, via `same-file`), never by path text; and the other name is the very same file (a hard link) or a copy that was flushed and read back with the original's SHA-256. What can't be proven keeps both names. The rule guards every removal: old names after a move, new names when a move is undone, and both when a restart finds a half-done move.

- **Pick** (`models_folder_pick`) opens the OS folder dialog in Rust and keeps the path; the webview never sends one. Folders are compared as places (`models_folder::relation`): the current folder under another path (symlink, junction, `subst`, `..`, casing) is no change; one inside it or holding it is refused (`models-folder-nested`). The preflight also reports a folder that isn't writable, lacks room (installed AIs plus 1 GiB, unless on the same drive), sits inside Rebost's data, has a different file under an installed AI's name or a link with that name, or (when the current folder is missing) holds none of the installed AIs.
- **Apply** (`models_folder_apply`, `models_folder_use_default`) takes the install lock, waits for Chat, and stops the engine while holding its start lock, so Chat waits instead of starting it on the old files. `mover::stage` writes a journal (`models-move.json` in app data), then places each file in the new folder: a regular file already there is reused when it is the same file or has the same SHA-256; otherwise a hard link (same drive) or a copy written to a `.rebost-moving` name, flushed, read back and renamed. Each placed file is recorded in the journal. Only after every file is placed is `settings.json` saved; then `Mover::finish` removes the old names the rule allows. A failure or Cancel (`download_cancel` with `move:models`) runs `Mover::roll_back`, which removes only names this move created, again under the rule. The result is `done`, `cancelled` or `kept-copies` (Settings says some old copies stayed). Progress arrives as `rebost://models-move`.
- **Restart mid-move.** At startup `models_folder::recover` reads a leftover journal: if the setting already points at the new folder it finishes the move, otherwise it undoes it and clears half-written copies. Both go through the rule; old copies a restart had to keep are mentioned in Settings.
- A chosen folder is never created. When it is missing (an unplugged drive), downloads, image support, Use and Remove refuse with `models-folder-missing`, the engine reports that code, and nothing installed is forgotten. Settings offers Try again (`models_folder_recheck`), another folder (a folder that already holds the files is adopted without copying), or Rebost's own folder, which forgets the AIs it can't reach after a confirm.
- Free space (`MachineProfile::free_disk_bytes`) is measured on the drive that holds the models folder: the mount point that is the longest prefix of its path. A download (AI or image file) whose remaining bytes don't fit stops before it starts; a leftover `.part` counts only the space it already takes on disk. Right before each download the models folder is checked again, so a drive unplugged mid-install fails cleanly instead of a folder being created in its place.
- Reset deletes installed AIs' files in a chosen folder by name; the folder and anything else in it stay.
- An organization's policy ([deployment.md](deployment.md)) can name the folder and the AI instead (`src-tauri/src/policy.rs`). Rebost only reads that folder: install, Use, Remove, image support, folder changes, voice downloads and Explore refuse with `set-by-organization`, and launch neither finishes a move nor forgets AIs. `settings.json` keeps the person's own folder and AIs for when the policy goes.

## Licenses

The app is MIT. Weights are not. The UI shows the upstream license before download. Gemma has its own terms; Apache-2.0/MIT models are still not covered by Rebost's MIT grant. See [licensing.md](licensing.md).

## Search models

Settings → Answers → Search by meaning downloads two pinned files into the models folder, so a chosen folder, a move and Reset treat them like an AI ([ADR 0004](adr/0004-search-by-meaning.md)):

| Model | Hugging Face repository | Size | License |
| ----- | ----------------------- | ---- | ------- |
| EmbeddingGemma 300M (Google), quantization-aware Q8_0 | `ggml-org/embeddinggemma-300m-qat-q8_0-GGUF` | 313 MiB | Gemma Terms of Use |
| Qwen3 Reranker 0.6B (Qwen), Q8_0 | `ggml-org/Qwen3-Reranker-0.6B-Q8_0-GGUF` | 610 MiB | Apache-2.0 |

Both pin a Hugging Face commit, size and SHA-256 in `src-tauri/src/semantic/mod.rs`. Both are multilingual, so a question finds passages written in another of the 15 UI languages, or in many more. Remove deletes both files and keeps the passage vectors for a later install. A file that goes missing turns search by meaning off at the next start.

Replacing the embedder, its prompts, or how passages are cut means changing `FORMAT` in `search/vectors.rs`, so every file is embedded again. To measure a change, run `cargo test --test retrieval_eval -- --ignored --nocapture` from `src-tauri` with `REBOST_LLAMA_SERVER` (the pinned build's `llama-server`) and `REBOST_SEARCH_MODELS` (a folder with both files): it prints recall and MRR for paraphrased and cross-lingual questions with and without the models, and the timings.

## Changing the catalog

1. Edit `CATALOG` in `catalog.rs`. Set `standing` to `Scored` or `BenchLead`.
2. Keep family heads in `CatalogStanding::sort_key` descending.
3. Adjust `recommend` / `smaller_alternatives` if the policy changes.
4. Run `cargo test --manifest-path src-tauri/Cargo.toml catalog` (and `model_catalog` ignored tests if live APIs are touched).

## Image-capable models

Install also resolves an unambiguous matching `mmproj` GGUF from the same Hugging Face repository, or the projector layer in an Ollama manifest. The complete package must fit the machine budget, and the companion must have a SHA-256. Ambiguous repositories remain text-only. Existing installations can add only their missing companion from Settings. Downloads share progress and cancellation; the old model remains installed until the replacement is ready.

Vision requires at least 8 GiB RAM and room for the language weights, projector, ordinary runtime overhead, and another 512 MiB within the existing 65% model budget. Conservative ceilings are one image at 768px on CPU/small machines, two at 1024px on accelerated machines with at least 16 GiB, and four at 1536px on Metal with at least 32 GiB and 4 GiB remaining headroom. Context capacity can lower these counts or disable vision. Discrete GPU memory is not measured, so their image encoder runs in system RAM and keeps the middle tier ceiling. These are resource guardrails, not promises of model accuracy.

The runtime starts with `--mmproj` and `--image-max-tokens`, then must confirm vision through `/props`. A vision startup failure retries text-only. A compute failure disables vision for that model for the session. Pending images are never silently converted into a text-only question. Image embeddings are reserved separately when fitting the context because `/tokenize` counts only their text markers.

For a real local integration check, run `cargo test --test vision_smoke -- --ignored --nocapture` from `src-tauri` with `REBOST_ENGINE_ARCHIVE`, `REBOST_VISION_MODEL`, and `REBOST_VISION_PROJECTOR` pointing to compatible local files. The test uses an isolated data directory. Set `REBOST_VISION_REPO` to the matching Hugging Face repository to also check discovery and upgrading an existing text-only installation using the cached companion.
