# Rebost

Private AI that works with your files. What happens on your computer stays on your computer.

<p align="center">
  <img src="docs/assets/R.webp" alt="Rebost" width="160" />
</p>

Rebost is a desktop application for Mac, Windows, and Linux. It runs an AI on the machine where it is installed and answers questions about documents kept there. Questions go in Chat, the answer is generated locally, and each answer cites the files it drew on.

Documents reach the AI through a Shelf, a folder on the same machine that a conversation can be pointed at. Chat searches the selected Shelf, quotes what it finds, and links each citation back to the file it came from. There are two more ideas to know. A Recipe is a prompt saved for reuse, and House rules are standing instructions that apply to every conversation.

The first launch offers an AI sized for the machine's memory and downloads it. That file stays on disk, and every later answer is generated from it. The application is MIT licensed and free to use, and it works without an account. Rebost uses the network to find and install an AI and to check for a newer release. Documents on a Shelf are not uploaded, and web lookups are a setting that stays off until it is turned on.

[![CI](https://github.com/Frontierz-AI/Rebost/actions/workflows/ci.yml/badge.svg)](https://github.com/Frontierz-AI/Rebost/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![GitHub release](https://img.shields.io/github/v/release/Frontierz-AI/Rebost?include_prereleases)](https://github.com/Frontierz-AI/Rebost/releases)

<p align="center">
  <img src="docs/assets/chat.webp" alt="Rebost Chat: an empty conversation ready for a question." width="880" />
</p>

## Download

The current release is **1.7.2**. Installers are published on [GitHub Releases](https://github.com/Frontierz-AI/Rebost/releases), including one Windows installer for Intel, AMD and ARM64 PCs, and the project site is [rebost.ai](https://rebost.ai/).

| Machine                               | Installer                                  |
| ------------------------------------- | ------------------------------------------ |
| Mac with an Apple chip, macOS 13.3+   | Mac (Apple chip)                           |
| Windows 10/11 (Intel, AMD or ARM64)   | Windows                                    |
| Ubuntu 22.04+, Debian 12+ (Intel/AMD) | Linux (.deb)                               |
| Fedora 43+ (Intel/AMD)                | Linux (.rpm)                               |
| Arch Linux and its derivatives        | AUR: `rebost-bin` (coming soon)            |
| Other Linux distributions (Intel/AMD) | Linux (AppImage), or Flathub (coming soon) |
| Linux on ARM (64-bit)                 | Linux ARM (.deb), (.rpm), or (AppImage)    |

The Mac download is a disk image: open it and drag Rebost into Applications. It needs a Mac with an Apple chip and macOS 13.3 Ventura or later; [Rebost 1.5.2](https://github.com/Frontierz-AI/Rebost/releases/tag/v1.5.2) is the last version for Intel Macs. The Windows installer selects the native app and includes CPU, Vulkan or Snapdragon Adreno support. It installs Microsoft WebView2 if missing. On NVIDIA PCs, Rebost downloads its signed CUDA engine on first use. The [1.1.1 offline Windows installer](https://github.com/Frontierz-AI/Rebost/releases/download/v1.1.1/Rebost-1.1.1-Windows.exe) includes WebView2 and CUDA for offline setups.

On Linux, the .deb and .rpm packages install Rebost with the distribution's own WebKitGTK and add it to the applications menu. Open them with the software installer, or from a terminal:

```bash
sudo apt install ./Rebost-X.Y.Z-Linux-amd64.deb
```

```bash
sudo dnf install ./Rebost-X.Y.Z-Linux-x86_64.rpm
```

On Arch Linux, EndeavourOS, CachyOS, Manjaro, and Omarchy, Rebost will be in the AUR as `rebost-bin`, the same build as the .deb packaged for pacman. Until then, use the AppImage. Once it is published:

```bash
yay -S rebost-bin
```

A Flathub release, installable from GNOME Software and KDE Discover on any distribution, is coming soon.

The AppImage carries its own WebKitGTK and runs on other desktop distributions with glibc 2.35 or newer: make it executable (`chmod +x Rebost-X.Y.Z-Linux-x86_64.AppImage`) and open it. The AI uses the graphics card through Vulkan (Mesa for AMD and Intel, or NVIDIA's driver); the packages recommend the Vulkan loader and Mesa drivers, and without them the AI runs on the processor, more slowly.

Windows 11 already ships the component Rebost uses to draw its windows; on Windows 10 the installer adds [WebView2](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) when it is missing. A regular Windows PC, meaning anything other than Windows on ARM, also needs a graphics driver with Vulkan support from NVIDIA, AMD, or Intel.

Once installed, Rebost checks GitHub for a newer release and shows it in the sidebar. Nothing is shown when that check fails. On Linux each package updates itself in its own format; the .deb and .rpm ask for an administrator password to install the update. The AUR package and the Flatpak leave updates to pacman or the software centre, and About says so.

## Chat, Shelves, Recipes, and House rules

### Chat

Chat is the main window. The installed AI answers each question there without the question leaving the machine. A file can be attached to a single conversation, either through the composer or by dropping it onto Chat; attachments belong to that conversation and do not become a Shelf. When the installed AI and computer support images, an image button also appears: attach or paste a PNG/JPEG, preview it, and ask about it locally. Rebost prepares images to fit the computer and keeps them with the conversation. Picking a Shelf in the composer instead points the question at a whole folder. Answers that used a file carry a citation. Opening the citation shows the passage used for that answer and the source file. The search field above the conversation list finds earlier conversations by title or by what was said in them, without leaving the computer.

Ask Chat to create a file, with or without a Shelf. Try “Make an HTML file with a memory game” or “Make a CSV of the dates in these notes.” Rebost can write Word, Markdown, plain text, HTML, CSV and TSV files. Double-click an HTML file in Chat to open it in your browser. You can also save an answer you already have.

With a Shelf selected, the file goes into the Shelf’s own folder. Filter by **Rebost** in the source list to find files created in Chat. Without a Shelf, the file stays with the conversation until you delete it. Choose **Save as** to keep a separate copy anywhere. Undo removes the original only if it hasn’t changed.

Chat can also tidy a Shelf's folder: ask it to sort or rename the files, and it shows every move for approval first. Nothing is deleted, files stay inside that folder, and Undo puts them back.

Drop a recording into Chat or use Add files. If Voice is off, Rebost offers to turn it on before copying the file. The first download is 465 MB. Working with a file needs no microphone access. Open the transcript to listen at a time mark, or choose Draft minutes. Review the question and press Send. Check the draft against the recording using the time links.

With voice on, the microphone button in the composer (⌘⇧D on a Mac, Ctrl+Shift+D on Windows and Linux) writes what is said into the message instead of typing it. Speech is turned into text on the computer by whisper.cpp with a 465 MB model downloaded once, the recording is not kept, and nothing is sent until Send is pressed.

<p align="center">
  <img src="docs/assets/conversation.webp" alt="Rebost Chat: a Shelf selected and an answer with citations." width="880" />
</p>

### Shelves

A Shelf is how a folder becomes available to Chat. Creating a Shelf and linking a folder, or dropping files into it, is what lets Rebost read those documents and search them later. Linking does not move or copy the folder, and renaming a Shelf inside Rebost leaves the folder on disk untouched. You can link an empty folder. Supported files appear as you add them.

A Shelf scans up to 1,000 files by default. You can change that number in the Shelf’s settings. The scan limit doesn’t apply to files created in Chat. Each Shelf also has its own search settings.

Search a Shelf to find both file names and matching passages. Open a result to see its source, or choose Ask about these results to write a question in Chat. Search works offline without a chat AI. Chat and meeting minutes use an installed AI.

Choose Rebost from a file’s Open With menu to copy it to a new conversation or an existing Shelf. A menu on each Shelf file offers Open, Show in folder and Ask about this file. On a Mac, press Space to preview an original and use the arrow keys to browse. Return opens its details in Rebost. On Windows, the taskbar shows progress during downloads and imports.

A Shelf reads PDFs, Word, Excel, and PowerPoint files, their OpenDocument equivalents, email (`.eml`, `.msg`), EPUB, Markdown, plain text, RTF, CSV, TSV, and saved web pages (`.html`, `.htm`). A web page is read as its main text, without menus, cookie banners, or scripts, and the folder of images and scripts a browser saves beside it is ignored. With voice on, recordings and voice notes (MP3, M4A, WAV, FLAC, OGG) are transcribed after the documents, and answers can cite a time in the recording. Other files in a linked folder are skipped quietly.

<p align="center">
  <img src="docs/assets/shelves.webp" alt="Rebost Shelves: a Shelf created from a folder on disk." width="880" />
</p>

### Recipes

A Recipe is a prompt saved once and reopened later against any Shelf. Opening one starts a new conversation with that prompt already in the composer, so a request that comes up every week does not have to be typed again. A saved Recipe can still be edited. Packs for a line of work, such as law firms, tax advisors, property managers, or town halls and schools, add ready-made Recipes in one click. Recipes already in the library stay as they are.

<p align="center">
  <img src="docs/assets/recipes.webp" alt="Rebost Recipes: saved prompts ready to reuse." width="880" />
</p>

### House rules

House rules are standing instructions kept in Settings: tone, language, and anything the AI should never promise. They are written once and applied to every conversation and every Recipe. Settings also holds Online, which allows Chat to look things up on the public web: Wikipedia in the question's language, plus You.com, the Brave Search API with your own key, or your own SearXNG server. Online is off until it is turned on, and each query or address is shown for approval, with where it goes, before it is sent. Turning it on does not send Shelf documents to the web. Text size (Default, Large, and Larger) and Language for the menus and the rest of the interface are in the same window, with the languages Rebost reads in scanned documents: Catalan, English, and Spanish are included, and others can be downloaded.

<p align="center">
  <img src="docs/assets/settings.webp" alt="Rebost Settings: House rules and the installed AI." width="880" />
</p>

Settings opens from the sidebar or the macOS menu (Windows and Linux have no menu bar), or with ⌘, on a Mac and Ctrl+, on Windows and Linux. Text size can also be changed with ⌘+ and ⌘- on a Mac, or Ctrl+ and Ctrl- on Windows and Linux. Explore other AIs is in the same window for cases where the suggested AI is not the right one.

## Getting started

A first session usually runs in this order.

1. Install Rebost from the release that matches the machine.
2. Install the AI offered on first launch, or skip it and install one later from Settings. Rebost refuses an AI the machine cannot run.
3. Create a Shelf, then link a folder or drop files into it. Rebost reads those documents so Chat can search them.
4. In Chat, select that Shelf and ask. Citations on the answer open the source file.
5. Save recurring requests as Recipes, and write House rules once for a consistent tone.

The first message after launch waits while the AI is loaded into memory. Later messages in the same session do not.

A team works the same way, one install per person. Each person runs Rebost on their own machine and points a Shelf at the folder the team already shares, which leaves no server in the middle. [docs/team.md](docs/team.md) covers that setup.

## Questions

**Is it free?** Yes. Rebost is MIT licensed and free to use. There is no paid tier, no seat count, and no usage meter.

**Is an account required?** No. There is nothing to sign up for and no one to sign in as. The first launch sets up an AI, and Chat works from then on.

**Do documents leave the machine?** Documents on a Shelf stay on the machine that holds them. Rebost uses the network to find or install an AI and to check for a newer release. The public web is reached only when Online is turned on in Settings, and that setting does not upload Shelf documents.

**Which AI does it run?** The first launch suggests one sized for the machine's memory and hides any that will not run on it. A different AI can be installed later from Settings. Each AI carries its own license, shown before the download starts.

**What hardware is needed?** A Mac with an Apple chip and macOS 13.3 Ventura or later, a Windows 10/11 PC including Windows on ARM, or a 64-bit Linux computer (Intel/AMD or ARM) with a graphical desktop. Running an AI locally also needs several GB of free disk space for the download.

**Are phones or Linux supported?** Linux is, on Ubuntu 22.04 or newer, Debian 12 or newer, Fedora 43 or newer, and other distributions with glibc 2.35 or newer through the AppImage. Phones are not: Rebost is a desktop application.

**Can a team use it?** Yes, with one install per person and a Shelf pointed at a shared folder. There is no Rebost account and nothing to administer. See [how a small team uses Rebost](docs/team.md). An IT department can install it silently on many computers and set Online, updates and the AI for everyone: [docs/deployment.md](docs/deployment.md).

**Which languages does the interface use?** The menus and the rest of the interface follow the language in Settings. English, Spanish (Spain), and Catalan are maintained. Portuguese, French, Japanese, German, Italian, Swedish, Norwegian, Dutch, Czech, Greek, Danish, and Finnish are in the same picker and still need a native speaker: they were written from the English and Spanish catalogs. System uses the language of the machine where Rebost is installed. How a catalog is added is in [docs/i18n.md](docs/i18n.md).

## Privacy

Documents on a Shelf stay on the machine that holds them, and reading, searching, and answering all happen there. Counts of personal information are counts, not a legal opinion.

A file’s details on a Shelf count the personal information Rebost recognizes in it: emails, phone numbers, IBANs, card numbers, IP addresses, Spanish NIF and NIE, US Social Security numbers and labeled names. When there is some, Anonymized copy… shows the text with each value replaced by a numbered placeholder, the same one wherever that value appears, such as [Person 1] or [Email 2]. Untick any replacement that isn’t personal information, then save the copy as Word or Markdown in the same Shelf, next to the original. Detection can miss things, so read the copy before you share it.

Rebost does reach the network in a few places. Searching for or installing an AI contacts Hugging Face or Ollama, turning on voice downloads its model from Hugging Face once, adding a language for scanned documents downloads it from GitHub once, startup may check GitHub for a newer release, and on some Linux PCs the first chat downloads a faster or more compatible way to run the AI. Online, in Settings, allows Chat to look things up on the public web and is off until it is turned on. [docs/privacy.md](docs/privacy.md) lists every request.

The application is MIT licensed. An installed AI carries its own license, shown before the download starts: [docs/licensing.md](docs/licensing.md).

Anything that looks like local files leaking belongs in [SECURITY.md](SECURITY.md) rather than a public issue. Other bugs go to [GitHub issues](https://github.com/Frontierz-AI/Rebost/issues), and a chat stuck while the AI loads is covered in [docs/troubleshooting.md](docs/troubleshooting.md).

## Develop

### Requirements

- macOS (Apple Silicon), Windows 10/11 (x64 with Vulkan, or ARM64), or Linux (x86_64 or aarch64; Ubuntu 22.04+, Debian 12+, Fedora 43+)
- Disk space for a GGUF model (several GB)
- Rust 1.100.1, Node 22.22.2+ on the 22.x line, pnpm 12 (`rust-toolchain.toml` and `.nvmrc`)
- macOS: Xcode Command Line Tools
- Windows: MSVC toolchain. Windows 11 includes WebView2. On Windows 10, install the [Evergreen WebView2 Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) before `pnpm tauri dev`. The release installer adds it when needed.
- Linux: WebKitGTK 4.1 and GTK 3 development packages. On Debian and Ubuntu: `sudo apt install build-essential cmake pkg-config file libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev librsvg2-dev libdbus-1-dev libasound2-dev`. On Fedora: `sudo dnf install gcc-c++ cmake file webkit2gtk4.1-devel gtk3-devel libsoup3-devel librsvg2-devel dbus-devel alsa-lib-devel`.
- First build: CMake and a C++ compiler (xberg compiles Tesseract, `src-tauri/whisper` compiles whisper.cpp)

### Run locally

```bash
pnpm install
pnpm tauri dev
```

`pnpm tauri dev` without a prior `pnpm fetch-engine` downloads the pinned llama.cpp archive on first chat. Run `pnpm fetch-engine` once so first chat can stay offline.

### Checks and installers

```bash
pnpm check                         # svelte-check
pnpm format:check
cargo test --manifest-path src-tauri/Cargo.toml
pnpm test                          # Vitest
pnpm tauri build                   # unsigned DMG / NSIS / AppImage, deb, rpm
```

`pnpm tauri build` writes a DMG under `src-tauri/target/release/bundle/dmg/`, an NSIS installer under `src-tauri/target/release/bundle/nsis/`, or on Linux an AppImage, .deb, and .rpm under `src-tauri/target/release/bundle/`. Without signing credentials the installer is unsigned, and Gatekeeper will warn on macOS. See [docs/signing.md](docs/signing.md).

`./scripts/reset.sh` (macOS and Linux) or `./scripts/reset.ps1` (Windows) returns the app to first-run state, keeping Shelf folders on disk. Settings → Reset Rebost does the same from the running app. `cargo run --manifest-path src-tauri/Cargo.toml --example seed` loads demo data.

Contributing, commands, and architecture: [CONTRIBUTING.md](CONTRIBUTING.md), [docs/development.md](docs/development.md), [docs/releasing.md](docs/releasing.md), [docs/architecture.md](docs/architecture.md), [docs/engine.md](docs/engine.md).

## Docs

- [docs/faq.md](docs/faq.md): frequently asked questions
- [docs/team.md](docs/team.md): how a small team uses Rebost
- [docs/deployment.md](docs/deployment.md): installing Rebost for an organization
- [docs/accessibility.md](docs/accessibility.md): keyboard and VoiceOver notes
- [docs/ui.md](docs/ui.md): colors, buttons, and other UI tokens
- [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md): bundled software notices

## License

[MIT](LICENSE). Trademark: [docs/branding.md](docs/branding.md).
