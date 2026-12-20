# Signed installers

Windows releases include one signed universal installer with both native installers. The app updater uses the individually signed native packages. Each native installer, its uninstaller and `rebost.exe` are signed on both x64 and ARM64, and the release workflow fails if any installed executable or DLL lacks a valid signature. The release workflow verifies Authenticode for every executable and DLL in each Windows inference archive. It preserves valid vendor signatures, signs unsigned binaries, and stops if a signature is invalid. The downloadable CUDA engine and runtime are signed copies of the upstream archives, published on the `engine-b13368` prerelease of this repository, one prerelease per engine build (1.3.2 to 1.5.2 use `engine-b12977`; 1.3.1 uses `engine-b12774`; 1.1.1 to 1.3.0 use the archives on the 1.1.1 release). Their exact SHA-256 digests are pinned in the app. Each release downloads both archives on native x64 and ARM64, checks Authenticode on every executable and DLL, and runs llama-server. The signed Snapdragon OpenCL engine ships in the ARM64 installer. Windows copies from before 1.1.1 use a different extraction directory.

Mac releases ship signed and notarized DMGs. In-app updates on all platforms are verified against the updater key.

```bash
pnpm tauri build
```

That writes an unsigned DMG, NSIS, or Linux AppImage/.deb/.rpm for this machine. Gatekeeper will warn on macOS.

Signed builds need the maintainers' credentials, which are not in this repository. On a Mac, `scripts/release-macos.sh` reads them from the login Keychain. Each variable is a generic password with the service `rebost-release` and the variable name as the account: `APPLE_SIGNING_IDENTITY`, `APPLE_TEAM_ID`, `APPLE_ID`, `APPLE_PASSWORD`, `TAURI_SIGNING_PRIVATE_KEY`, and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if the key has a password. Each value must be one line of printable text, because `security` returns anything else as hex. Ending the command with `-w` makes `security` ask for the value, which keeps it out of the shell history. That prompt keeps only 128 characters, so pass the updater key from the file that `pnpm tauri signer generate` wrote, which is one line of base64:

```bash
security add-generic-password -U -s rebost-release -a APPLE_PASSWORD -w
security add-generic-password -U -s rebost-release -a TAURI_SIGNING_PRIVATE_KEY -w "$(cat ~/.tauri/rebost.key)"
```

The Windows and Linux scripts read the same updater variables from the environment. On Windows, signing also needs `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_TENANT_ID`, `AZURE_ARTIFACT_SIGNING_ENDPOINT`, `AZURE_ARTIFACT_SIGNING_ACCOUNT` and `AZURE_ARTIFACT_SIGNING_CERTIFICATE_PROFILE`; without them the installer is unsigned. The release workflows set these variables from GitHub Actions secrets.
