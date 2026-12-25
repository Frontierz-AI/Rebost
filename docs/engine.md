# Local engine

The language model is llama.cpp `llama-server`, managed as a child process. It is not a Tauri `externalBin` sidecar: official builds ship dylibs (macOS), DLLs (Windows), and `.so` files (Linux), so Rebost bundles the **pinned archive** as a resource and unpacks it into app data.

Each installer contains **one** archive for that OS/arch.

## Pin

Rebost follows official llama.cpp `v*` releases, not nightlies. The `v*` tag does not attach OS archives; those live on the nightly tag named in that release. [v1.2.0](https://github.com/ggml-org/llama.cpp/releases/tag/v1.2.0) names `b13368` in its [`nightly-tag.txt`](https://github.com/ggml-org/llama.cpp/releases/download/v1.2.0/nightly-tag.txt). The archive SHA-256 values come from the `digest` fields in the [official build's release metadata](https://api.github.com/repos/ggml-org/llama.cpp/releases/tags/b13368).

llama.cpp stopped publishing a macOS x64 archive after 1.1.1 ([ggml-org/llama.cpp#34402](https://github.com/ggml-org/llama.cpp/pull/34402)), and its last one was a CPU build without Metal. Rebost has no Intel Mac pin: 1.5.2, on llama.cpp 1.1.1, is the last version for Intel Macs, and its updater finds no `darwin-x86_64` entry in later releases and stays on 1.5.2.

`src-tauri/src/engine/pin.rs`:

- `ENGINE_RELEASE` (e.g. `1.2.0`) — official semver; Settings diagnostics and extract folders use this
- `ENGINE_BUILD` (e.g. `b13368`) — GitHub tag that hosts the archives
- `ENGINE_PINS`: one GitHub archive URL + SHA-256 per OS/arch (what the installer ships)
- `ENGINE_OPTIONAL_PINS`: faster GPU archives downloaded at first warmup when the hardware matches. Not bundled.

| Host | Archive | Accelerator | Typical archive size |
|------|---------|-------------|----------------------|
| macOS arm64 | `macos-arm64.tar.gz` | Metal | ~17 MiB |
| Windows x64 | `win-vulkan-x64.zip` | Vulkan | ~29 MiB |
| Windows arm64 | `win-cpu-arm64.zip` | CPU | ~15 MiB |
| Linux x64 / arm64 | `ubuntu-vulkan-*.tar.gz` | Vulkan | ~23–28 MiB |

Optional downloads (app data, not the installer):

| Host | When | Archive | Extra |
|------|------|---------|-------|
| Windows x64 | NVIDIA driver (`nvcuda.dll`) | `win-cuda-12.4-x64.zip` (~386 MiB) | `cudart-llama-bin-win-cuda-12.4-x64.zip` (~383 MiB), because llama.cpp does not ship `cudart`/`cublas` in the CUDA zip |
| Windows x64 | The bundled Vulkan build would not start | `win-cpu-x64.zip` (~26 MiB) | — |
| Windows x64 copy on an ARM PC | Always (native ARM64 under x64 emulation) | `win-cpu-arm64.zip` (~15 MiB), the ARM installer's own pin | — |
| Windows arm64 | Snapdragon / Adreno | `win-opencl-adreno-arm64.zip` (~16 MiB) | — |
| Windows arm64 | NVIDIA display driver | `win-cuda-13.5-arm64.zip` | CUDA 13.5 ARM64 runtime ZIP |
| Linux arm64 | NVIDIA driver device exposed to the process | `ubuntu-cuda-13.5-arm64.tar.gz` | CUDA 13.5 ARM64 runtime tarball |
| Linux x64 / arm64 | The bundled Vulkan build would not start | `ubuntu-x64.tar.gz` (~23 MiB) / `ubuntu-arm64.tar.gz` (~19 MiB) | — |

Windows x64 uses CUDA 12.4 for older drivers. Native ARM64 uses CUDA 13.5 on Windows and Linux. Rebost checks that the engine lists the expected GPU and generates a short completion before using it for chat. If the optional download fails, or llama-server **exits or never becomes healthy** (missing DLL, wrong GPU, hung driver), Rebost uses the bundled Vulkan or CPU build and skips the optional pin for the rest of that session. A slow load of the *bundled* pin is still a timeout, not a reason to fetch CUDA.

Windows on ARM with NVIDIA (RTX Spark N1X) is treated like Apple Silicon: the GPU shares system memory, so the window can widen to 16k on 24 GB and the image encoder runs on the GPU. Windows reports only a small dedicated carve-out there, and the rest spills into the same RAM. Linux arm64 CUDA stays on the discrete rules, since it can be a separate card on an Arm server.

If the bundled Vulkan build also exits or never becomes healthy (an old or broken graphics driver), Rebost downloads the CPU build for that OS and architecture (Windows x64, Linux x64, Linux arm64) and starts the AI there. `settings.json` keeps `cpuEngineFor` (`<release>/<model file>`) so that AI starts on CPU next time without retrying Vulkan; another AI or a new engine release tries Vulkan again.

CI HEAD-checks every URL. `node scripts/fetch-engine.mjs` downloads the **bundled** pin for this build target into `src-tauri/resources/engine/` (gitignored). `pnpm tauri build` runs that fetch first. `--all` fills the cache with macOS + Windows installer pins only (`--all --include-linux` adds the Linux ones); it does not pull CUDA or the CPU fallbacks.

Cross-compile:

```bash
node scripts/fetch-engine.mjs --triple=aarch64-pc-windows-msvc
pnpm tauri build --target aarch64-pc-windows-msvc
```

Signed Mac installers **codesign every Mach-O inside the archive** (notary unpacks `.tar.gz`), then notarize. llama.cpp still unpacks on first chat; it is not a Tauri sidecar.

Windows x64 prefers a working Vulkan driver for the bundled pin and falls back to the CPU build without one. Windows arm64 ships CPU and can download Adreno OpenCL or NVIDIA CUDA at warmup. GitHub Releases attach both NSIS installers from `release-windows.yml` (x64 on `windows-latest`, ARM64 on `windows-11-arm`).

The official Windows builds of llama.cpp import the Visual C++ runtime (`MSVCP140.dll`, `VCRUNTIME140.dll`) without shipping it, and so does `rebost.exe` through Tesseract, which Xberg builds with `/MD`. A fresh Windows may not have that runtime (issue #130). `scripts/release-windows.ps1` (`Copy-VcRuntime`) copies the runtime DLLs for the installer's architecture from Visual Studio's redistributable folder into `src-tauri/windows/vcrt/`, the NSIS hooks install them next to `rebost.exe` and remove them on uninstall, and Rebost starts `llama-server` with that folder first on `PATH` (`use_app_runtime`). Windows searches the system folders before `PATH`, so an installed runtime still wins.

An x64 copy running on Windows ARM (the regular installer on a Snapdragon PC) downloads the ARM64 CPU build and runs it natively; `IsWow64Process2` detects the ARM host. If that build is unavailable, it falls back to the bundled Vulkan build with `--device none --no-op-offload`: `-ngl 0` alone still let llama.cpp send prompt batches of 32+ tokens to Adreno Vulkan under emulation, which hung or wrote garbage. The in-app updater of that copy asks for the `windows-aarch64` entry in `latest.json` and accepts the same version, so the next update moves it to the ARM build (both installers use the same per-user folder, and app data stays). Settings links to the same update, and the x64 installer, run by hand on an ARM PC, offers the ARM download page before it installs (`src-tauri/windows/installer-hooks.nsh`).

### Linux

The Linux packages bundle the upstream `ubuntu-vulkan-*` archive. Those builds are compiled on Ubuntu 22.04 and need glibc 2.34 and `GLIBCXX_3.4.30` (libstdc++ from GCC 12), which Ubuntu 22.04, Debian 12, and Fedora 43 and newer have. `llama-server` finds its `.so` files through an `$ORIGIN` rpath, so nothing is installed system-wide. The ggml backends are loaded at run time: without `libvulkan.so.1` (the `libvulkan1` or `vulkan-loader` package, which the .deb and .rpm only recommend) or without a Vulkan driver, the same build runs on the CPU. Before starting it, Rebost runs `llama-server --list-devices` once per launch; when no device is listed (no driver, or only a software one such as lavapipe, which llama.cpp skips) the server gets the CPU flags and the CPU wait for the first token. When the Vulkan build exits instead, for example on a broken driver, Rebost downloads the CPU-only archive as on Windows. On Linux ARM64 with an NVIDIA driver, Rebost first tries the optional CUDA archive. If CUDA fails it tries the bundled Vulkan engine, then CPU. Linux x64 continues to use Vulkan or CPU.

## Flags

Spawn flags follow the machine and the loaded file (`src-tauri/src/engine/tune.rs`): context 4k–16k (GGUF `context_length` is a ceiling; never below 4k; no 32k). 16k only on Metal with enough unified memory. Answer cap 768–2,048, batch/ubatch, `--cache-type-k/v q8_0` (OpenCL uses `f16`; q8_0 KV crashes Adreno), and `-fa on` (Metal/Vulkan/CUDA) or `-fa auto` (CPU/OpenCL). CPU uses `-ngl 0`. The x64-on-ARM Vulkan copy, and the Linux Vulkan build on a PC where it lists no device, are tuned as CPU and add `--device none --no-op-offload`. `--load-mode none` only on discrete Vulkan and CUDA (0.4.1 dropped `--no-mmap`). CPU and OpenCL stay at 4k–6k. Vulkan/CUDA stay at 4k–8k. OpenCL and CUDA are probed with a tiny completion after `/health`; a hang or empty reply falls back to the bundled pin.

The pinned release includes the [upstream fix for older Metal toolchains](https://github.com/ggml-org/llama.cpp/pull/31360).

Extracted binaries live in `engine/<release>-<accelerator>/` (for example `1.2.0-metal`, `1.2.0-cuda`). At startup Rebost deletes the folders of other releases and any unpack folder an interrupted install left; OCR packs in `engine/tessdata/` stay.

## First run

1. If `engine/<release>-<accelerator>/llama-server` (`.exe` on Windows) exists, use it. CUDA pins also need the CUDA runtime sidecar for their platform present.
2. Else if the host matches an optional GPU pin, download that archive (and the matching CUDA runtime on NVIDIA systems).
3. Else if `REBOST_ENGINE_ARCHIVE` is set, unpack that archive and SHA-256-verify it (tests / air-gapped). Used for the bundled pin only.
4. Else if the installer bundled the pin, unpack it in place. Signed Mac builds re-sign Mach-O inside it for notarization, so that archive is **not** checked against the GitHub pin SHA.
5. Else download the host pin and verify SHA-256 (`tauri dev` without a prior fetch).
6. Unpack tar.gz or zip (path-safe), chmod `0755` on Unix, spawn on `127.0.0.1`. Working directory is the engine folder so Windows DLLs load.

Each launch of Rebost makes a random API key and passes it to `llama-server` in `LLAMA_API_KEY`, not on the command line. Rebost sends it as a bearer token on every request. Settings → Use this AI from other apps shows the OpenAI-compatible address (`http://127.0.0.1:<port>/v1`) and the key, so other apps on the same computer can use the loaded AI. The port and key change when Rebost starts the AI again.

Logs live under the OS app-data directory (`logs/engine.log`). Settings → Diagnostics shows the path, not the log body.

## Offline

A release build already contains the bundled archive. For tests, point `REBOST_ENGINE_ARCHIVE` at a copy of the **host** pin (same SHA). Models still have to be present under `models/`. Optional CUDA/OpenCL still need a network the first time, or they stay on the bundled pin.

## Warmup

`warm_engine` and Chat both call `ensure_ready`. The UI shows "Warming up..." while weights load. Closing Rebost kills the process (and leftover PIDs from crashed dev builds).

Calibration is tied to the model file, engine build, active accelerator, and context/batch settings. Older or mismatched measurements are discarded when the engine starts. The next idle pause after an answer measures again; Settings → Diagnostics → Measure speed again reruns it on demand. Chat interrupts calibration, and failed measurements do not replace a valid result.

## Voice engine

Speech to text is whisper.cpp, compiled into the Rebost binary by the `src-tauri/whisper` crate (not a child process). Its source is in the repository: `scripts/vendor-whisper.sh <tag>` replaces it with another release and keeps only the library and ggml's CPU, BLAS and Metal backends. It uses Metal on macOS and the CPU on Windows and Linux: ggml's Vulkan backend needs the Vulkan SDK at build time, which the CI images do not have. Rust calls whisper.cpp through `src/shim.cpp`, which fills in the settings that whisper.cpp takes as structs, so the build needs no binding generator.

ggml would otherwise compile for the build machine's processor (`-march=native`); `src-tauri/whisper/build.rs` sets `GGML_NATIVE=OFF` and turns on AVX2/FMA/F16C for x86_64, and `voice::cpu_supported` hides voice on processors without them. Windows on Arm builds whisper.cpp with Visual Studio's ClangCL toolset (`release-windows.yml`), because ggml refuses MSVC on ARM.

The model is OpenAI Whisper `small`, multilingual, from whisper.cpp's own GGML conversion. `voice::MODEL` in `src-tauri/src/voice/mod.rs` pins a Hugging Face commit, with its size and SHA-256; `Engine::download_pinned` reuses the AI download (resume, stall detection, SHA-256 check, `rebost://download` with id `voice`) into the models folder, so a chosen folder, a move, and Reset treat it like an AI file (`Settings::model_files`). A model file that goes missing turns voice off at the next start.

The model loads on the first dictation or audio file and is dropped after a minute idle. Dictation transcribes the whole recording in one pass; audio files go five minutes at a time on their own ingest worker. Language is detected per recording unless Settings → Voice → Spoken language pins one.

## Search engines

Search by meaning (Settings → Answers, [ADR 0004](adr/0004-search-by-meaning.md)) runs two more `llama-server` processes from the build Chat runs on, one per model, each on its own loopback port with its own per-launch API key (`src-tauri/src/semantic/mod.rs`). Chat's engine hands its binary over each time it starts; a search server starts on first use after that and stops after five idle minutes, or when Chat's engine stops (closing Rebost, switching AIs, moving the models folder). On Apple Silicon each starts in about three seconds; the first start after install also compiles GPU shaders and takes about fifteen.

- **Embedder**, EmbeddingGemma 300M: `--embedding --pooling mean` (the pooling it was trained with), `/v1/embeddings`, 768 dimensions. Questions go as `task: search result | query: …` and passages as `title: … | text: …`, its retrieval prompts.
- **Reranker**, Qwen3 Reranker 0.6B: `--rerank`, `/v1/rerank`. The GGUF carries Qwen3's rerank template, which llama-server fills in; scores are 0–1. Passages are clipped to 1,000 characters.
- Both run with `-c 4096 -np 2 -b 2048 -ub 2048`: two requests at a time, each up to 2,048 tokens, with a whole input in one batch, which embedding and reranking require. They add `--device none --no-op-offload` when Chat runs CPU-only. llama-server does not truncate: an input it turns down as too long is sent again alone at half the length, and a passage still turned down at 100 characters gets the zero vector, which matches nothing.
- Pid files are per server (`engine/llama-server.pid` for Chat, `engine/llama-server-embed.pid`, `engine/llama-server-rerank.pid`). Starting or stopping Chat's engine stops copies a crash left behind, never a server this process still runs. Logs: `logs/search-embed.log`, `logs/search-rerank.log`.

The models are pinned like the voice model (`semantic::EMBEDDER`, `semantic::RERANKER`) and downloaded through `Engine::download_pinned` with ids `search-embedder` and `search-reranker`.
