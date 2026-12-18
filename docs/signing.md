# Signed installers

Windows releases include one signed universal installer with both native installers. The app updater uses the individually signed native packages. Each native installer, its uninstaller and `rebost.exe` are signed on both x64 and ARM64, and the release workflow fails if any installed executable or DLL lacks a valid signature. The release workflow verifies Authenticode for every executable and DLL in each Windows inference archive. It preserves valid vendor signatures, signs unsigned binaries, and stops if a signature is invalid. The downloadable CUDA engine and runtime are signed copies of the upstream archives, published on the `engine-b13368` prerelease of this repository, one prerelease per engine build (1.3.2 to 1.5.2 use `engine-b12977`; 1.3.1 uses `engine-b12774`; 1.1.1 to 1.3.0 use the archives on the 1.1.1 release). Their exact SHA-256 digests are pinned in the app. Each release downloads both archives on native x64 and ARM64, checks Authenticode on every executable and DLL, and runs llama-server. The signed Snapdragon OpenCL engine ships in the ARM64 installer. Windows copies from before 1.1.1 use a different extraction directory.

Mac releases ship signed and notarized DMGs. In-app updates on all platforms are verified against the updater key.

```bash
pnpm tauri build
```

That writes an unsigned DMG, NSIS, or Linux AppImage/.deb/.rpm for this machine. Gatekeeper will warn on macOS.

Signed builds use a gitignored `.env.signing` file (variable names are in `.env.example`). Those credentials are not in this repository.
