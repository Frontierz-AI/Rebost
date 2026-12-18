# Experience quality gate

The normal test suite covers retrieval, file extraction, queued cancellation, UTF-8 stream boundaries, interrupted streams, metadata recovery, import/navigation races, event subscription ordering, and large-table bounds. CI runs frontend checks on Linux and Rust unit/integration checks on macOS and Windows. The Linux Rust job covers static checks and unit tests, and `release-linux.yml` installs and opens the Linux packages on Ubuntu, Debian, and Fedora containers.

Run the real-model gate on each release candidate using a GGUF and the pinned engine archive already on the test computer:

```sh
node scripts/quality-gate.mjs /path/model.gguf /path/pinned-engine-archive /tmp/quality.json
```

This uses a temporary workspace and synthetic files. It never opens the user's library or downloads a model. On Unix it links the model; on Windows it uses a hard link, falling back to a copy if the volume requires it. The ignored `experience_quality` integration test is intentionally separate from ordinary CI, which cannot represent users' GPU performance.

The JSON report records platform, architecture, model size, engine warmup, ingestion time and bytes, first visible answer time, total answer time, cancellation time, grounded facts, and exact citation counts. The long fixture places a known fact near the end; separate English, Spanish and Catalan questions must return the correct fact and cite the exact saved text and file version. A wrong answer or unverifiable citation fails the gate.

A ten-turn conversation on a second Shelf, too long to send whole, then asks follow-ups after cited answers, asks the AI to open a file, saves an answer with the save tool and runs past the history window. Every case and turn lists the tools the AI called and its engine rounds as llama-server timed them: prompt tokens evaluated (`prompt_n`), prompt tokens reused from the KV cache (`cache_n`), `prompt_ms`, `predicted_n` and `predicted_per_second`. `reuse` is `cache_n / (cache_n + prompt_n)` for the turn's first answer round, and `citation_review_kept` says whether a citation review ran and replaced the answer. Reuse has no threshold yet. The app log carries the same data as `engine round`, `tool call` and `citation review` lines.

Defaults are first visible answer under 30 seconds per warm query, ingestion of the synthetic long Markdown file under 30 seconds, and cancellation under 250 ms. Override with positive `REBOST_MAX_TTFT_MS`, `REBOST_MAX_INGEST_MS`, and `REBOST_MAX_CANCEL_MS` for a documented device/model baseline. Do not loosen a threshold merely to make a regression pass. Compare the same model, engine, power mode, device and corpus across builds; three language cases are a smoke sample, not a statistically useful p95.

Before a download-button release, run on Apple Silicon, Intel macOS, Windows x64 and Windows ARM64, including the actual GPU/CPU fallback used on that machine. Save the report alongside the release validation. CI's macOS and Windows runners complement this hardware check; they do not certify every accelerator or architecture.

Manual acceptance checks:

- VoiceOver on macOS and Narrator on Windows: find the composer, open and dismiss file suggestions with arrows/Escape, choose a file with Enter/Tab, and switch the selected library using only the keyboard. Confirm focus returns after closing panels.
- Receive a streamed answer without hearing every token repeatedly. Confirm the preparing/writing/completed announcements and read the final answer and citation controls normally.
- Type Japanese with an IME: Enter commits composition without sending. Send the completed draft with the next Enter.
- At the largest text size and narrowest supported window: inspect settings, source panels, composer, and file-table horizontal scrolling. Navigate the virtual table with arrows/Home/End, or enable “Show all rows” for full native table navigation.
- Attach files, ask while they are processing, then Stop. Test one unreadable attachment, retry its processing, and retry the question. Switch conversations while a file picker is open; files must remain on the original conversation.
- Interrupt the model process after visible text arrives. The partial answer must remain after reopening the conversation, with Retry and Continue available. Simulate a failed send and verify the draft returns.
- Enable online research and inspect the exact outbound query or URL. Deny it, cancel the answer, and disable online access while a decision is pending. No request should leave the app without the corresponding approval. Public lookup responses remain untrusted source material.
- Edit standing instructions, change language or text size, and navigate away/back. Unsaved text must survive. Make settings persistence fail and verify the UI does not claim the save succeeded.
- Open a citation, edit and reprocess its file, then reopen it. The saved quoted evidence must remain available with a changed-version notice and separate current context. Old conversations without saved anchors retain their legacy location lookup.

Automatic tests do not establish screen-reader usability, general answer quality, or performance on hardware that was not exercised. Record those manual results explicitly.

## Image input

- With a ready vision model, pick a PNG and paste a screenshot; verify thumbnails, remove, preview, Escape/focus restoration, and image-only send. Repeat at the minimum window size and in dark appearance.
- Ask a factual visual question and a follow-up after reopening the conversation. Compare two images when the runtime admits them. Stop a visual answer and retry.
- Switch to a text-only model: hide the image button, reject pasted images with a clear message, and keep normal document attachment and text chat usable. A draft retained across a capability change must block an unsupported send.
- Check corrupt/oversize images, count limits, navigation during intake, missing stored images, export assets, and deletion with the conversation. Use `vision_smoke` for real engine coverage and the unit suites for hardware, context, and wire contracts.

## Shelf search, recording and desktop checks

- With no chat AI installed, search for a phrase in a PDF. Check the highlight, page, filters and original. With an AI installed, ask about the results. Move a cited file, edit it and reopen the conversation. Reuse its old path and verify the ambiguity notice.
- Pick and drop the same MP3 with Voice off, installed but off, and on. Check the download size, dismissal before copying, transcription and playback around a time mark. Only Dictate should request the microphone.
- For a real local test, use a synthetic Spanish MP3 with a few seconds of spoken introduction, then “Marta enviará el presupuesto el martes. Pedro llamará a los músicos el jueves. Gracias a todos, hasta la semana que viene.” The sign-off does not schedule another meeting. Set `REBOST_TEST_RECORDING`, `REBOST_TEST_WHISPER` (the pinned small model), `REBOST_TEST_MODEL` and `REBOST_ENGINE_ARCHIVE` to local paths. Run `cargo test --manifest-path src-tauri/Cargo.toml --test recording_smoke -- --ignored --nocapture`. Check assignments, dates, citations and any unsupported statements in the draft. Repeat with a recording longer than the context window.
- Open multiple files with spaces and accents when Rebost is closed, minimized and already open. Check that dismissal copies nothing. On macOS check Quick Look, arrows, Escape and focus with VoiceOver. On Windows check taskbar progress through cancellation, failure and completion, Narrator and high contrast. On Linux check the file manager and keyboard menu in Nautilus and Dolphin, including Wayland and Flatpak portal paths.
