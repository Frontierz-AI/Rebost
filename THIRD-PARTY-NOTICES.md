# Third-party notices

Rebost is MIT-licensed ([LICENSE](LICENSE)). Copyright (c) 2026 Frontierz.

This file lists bundled and runtime third-party material. Direct dependencies are declared in `src-tauri/Cargo.toml` and `package.json`; lockfiles record the exact graph. A more complete dump can be generated at release time with `cargo about` and `pnpm licenses` (see `scripts/generate-notices.sh`).

## Bundled with the app

### Tesseract OCR traineddata

- Location: `src-tauri/resources/tessdata/`
- Project: [tesseract-ocr/tessdata](https://github.com/tesseract-ocr/tessdata)
- License: Apache License 2.0 (`src-tauri/resources/tessdata/LICENSE`)

OCR itself is provided by the `xberg` crate (vendored Tesseract, statically linked). English data is also pulled in via xberg's `bundle-tessdata-eng` feature. Any `*.traineddata` file in that directory is copied at startup and used for OCR.

### llama.cpp (`llama-server`)

- Not compiled into the Rebost binary.
- Downloaded on first need from the pinned official llama.cpp release in `src-tauri/src/engine/pin.rs` (`ENGINE_RELEASE`, archive tag `ENGINE_BUILD`, URL, SHA-256).
- License: MIT (ggml-org/llama.cpp)

## Direct Rust dependencies (high level)

| Crate | Role | License (as declared) |
|-------|------|------------------------|
| tauri and Tauri plugins | Desktop shell | MIT OR Apache-2.0 |
| xberg | Document extraction / OCR | MIT |
| tantivy / tantivy-stemmers | Local search | MIT |
| pii-vault | Privacy Lens | MIT |
| reqwest, tokio, serde, anyhow | Plumbing | MIT OR Apache-2.0 |
| whisper-rs (compiles whisper.cpp and ggml in) | Speech to text | Unlicense (whisper.cpp: MIT) |
| cpal | Microphone | Apache-2.0 |
| symphonia | Audio file decoding | MPL-2.0 |

Symphonia is **MPL-2.0**, file-level copyleft, and is used unmodified; so are transitive MPL-2.0 crates (for example CSS-related crates used through the frontend toolchain). Source for those files remains available via the lockfile and upstream repositories.

## Direct frontend dependencies

Svelte, Vite, Tailwind CSS, marked, DOMPurify, Lucide, svelte-sonner, `@tauri-apps/api`. Licenses are MIT/Apache-2.0 unless a package README says otherwise.

## AI model weights

**Not part of this repository.** Models are downloaded at the user's request from Hugging Face or Ollama and are subject to **their** licenses (Apache-2.0, MIT, Gemma Terms, and others). The in-app catalog shows the license before install. Installing Rebost does not grant rights to those weights.

The voice model, OpenAI Whisper `small` in whisper.cpp's GGML conversion (`ggerganov/whisper.cpp` on Hugging Face, pinned by commit and SHA-256 in `src-tauri/src/voice/mod.rs`), is MIT-licensed and downloaded only when the person turns voice on.

## Disclaimer

This notice is for attribution. It is not legal advice. If a lockfile entry disagrees with this summary, the lockfile and the upstream license file win.
