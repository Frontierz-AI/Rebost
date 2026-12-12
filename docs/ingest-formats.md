# Adding an ingest format

1. Confirm [xberg](https://crates.io/crates/xberg) already understands the format, or add the crate feature in `src-tauri/Cargo.toml`.
2. Extend `REBOST_EXTENSIONS` / `is_supported_file` in `src-tauri/src/ingest/extract.rs`.
3. Add a small fixture under `src-tauri/tests/fixtures/` and a case in `pipeline_test.rs` (and retrieval eval if the format should be searchable).
4. Mention the extension in Diagnostics (`supported_extensions`).

Unsupported files are skipped. They should not appear as errors on the Shelf.

## Web pages

HTML goes through Xberg's HTML extractor with Rebost's own conversion options (`html_options` in `extract.rs`): the Aggressive cleanup preset, images and frames left out, and a short list of cookie and consent banner selectors. The resulting Markdown has its YAML front matter and link targets removed before it is cached or indexed. A page inside a `Name_files/` folder next to `Name.html` (a browser's "Save page as, complete") is skipped by `is_saved_page_asset` in `shelf/scan.rs`, which looks at the disk, so the folder walk, the watcher, and `process_file` use `is_shelf_document` rather than `is_supported_file` alone.

## Audio

MP3, M4A/AAC, WAV, FLAC and OGG (`AUDIO_EXTENSIONS` in `src-tauri/src/voice/mod.rs`) are Shelf documents, but they are read only while voice is on (`Settings::voice_ready`); with voice off, `process_file` returns before registering them, so they leave no error and the next sync after voice is turned on picks them up. Already transcribed files stay when voice is turned off.

Symphonia decodes them one packet at a time to 16 kHz mono (`voice/audio.rs`), and whisper.cpp transcribes five minutes at a time, so a long recording never sits in memory whole. Audio goes to its own single ingest worker, so documents never wait behind a recording, and `rebost://audio-progress` reports minutes done for the Shelf's "Reading audio" status. New transcripts keep a heading such as `## 4:05` for each Whisper segment. Indexing groups segments into passages about a minute long. Search uses the nearest preceding mark within that passage. The transcript reader plays up to 24 seconds starting three seconds before the selected time. An explicit import from Chat or a Shelf offers to turn on Voice before copying. Dismissing that offer cancels the import. Opus in OGG and ALAC in M4A have no Symphonia decoder and show "This audio format isn't supported."
