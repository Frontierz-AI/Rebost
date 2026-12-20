# Installing Rebost for an organization

An IT department can install Rebost on many computers without accounts or a server. One policy file per computer turns Online off, turns in-app updates off, and points Rebost at an AI the department ships. People can't change in Rebost what the policy sets, and their documents and questions stay on their computer.

## The policy

Rebost reads the policy once, when it starts. Quit and reopen Rebost after changing it.

| OS      | Where                                                                                                                                                                                                            |
| ------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| macOS   | `/Library/Application Support/Rebost/policy.json`, and a configuration profile for `io.rebost.desktop` (macOS writes it to `/Library/Managed Preferences/io.rebost.desktop.plist`). The profile wins key by key. |
| Windows | `%ProgramData%\Rebost\policy.json`, usually `C:\ProgramData\Rebost\policy.json`                                                                                                                                  |
| Linux   | `/etc/rebost/policy.json`                                                                                                                                                                                        |

Every key is optional. A key that is absent leaves that choice to each person.

| Key            | Value       | What it does                                                                                                                                                                                            |
| -------------- | ----------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `online`       | true, false | Settings → Online is on or off for everyone, and its switch is locked. With `true`, each lookup is still shown for approval before it is sent.                                                          |
| `modelsFolder` | full path   | The folder Rebost reads AIs from. Rebost never writes there: nothing is downloaded into it or removed from it, and the folder can't be changed. Voice and search by meaning aren't available, because their models are downloads. |
| `model`        | file name   | The `.gguf` file Chat uses, in `modelsFolder`. First launch welcomes people without asking them to choose or download an AI, and Settings can't install, switch or remove AIs.                          |
| `updates`      | true, false | `false`: Rebost never asks GitHub for a newer release and shows nothing about updates. About says updates come from the organization. Install new releases yourself.                                    |

Set `modelsFolder` and `model` together. With only `model`, Rebost looks for the file in each person's own folder for AIs. With only `modelsFolder`, nobody can choose an AI from it.

The policy never changes a person's own settings. Removing it gives each person back the choices they had made.

```json
{
  "online": false,
  "modelsFolder": "/Library/Application Support/Rebost/AIs",
  "model": "Ornith-1.5-9B-Q4_K_M.gguf",
  "updates": false
}
```

On Windows, write the backslashes in a path twice: `"C:\\ProgramData\\Rebost\\AIs"`.

### A policy Rebost can't use

A policy file that can't be read, isn't JSON, gives a key the wrong kind of value, names `modelsFolder` without a full path, or puts a folder in `model` turns Online and updates off, and the rest of that file is ignored. Every Settings page then says which file Rebost couldn't read. Unknown keys are ignored and written to the log.

## The AI

1. Choose an AI. Any GGUF file that llama.cpp runs works. One from Rebost's catalog keeps its name, license and settings: Rebost recognizes it by its file name.
2. Get the file. The simplest way is to install that AI with Rebost on one computer, then in Settings → Local AIs open its menu, choose Show in folder, and copy the `.gguf` file.
3. Copy it into the same folder on every computer with your software-distribution tool, readable by everyone and writable only by administrators. A local folder is faster than a network share, since Rebost reads the whole file each time it starts the AI.
4. Name the folder in `modelsFolder` and the file in `model`.

When the file isn't there, Chat says the organization's AI isn't available and Settings names the missing file and folder. Nothing is downloaded. The organization's AI runs without image support.

## Installing silently

### macOS

Copy `Rebost.app` from the disk image into `/Applications`, or deploy it with your MDM. Releases built with a Developer ID Installer certificate also include a signed, notarized `.pkg`:

```bash
sudo installer -pkg Rebost_X.Y.Z_aarch64.pkg -target /
```

Deploy the policy as a configuration profile, scoped to the computer. Replace both `PayloadUUID` values with your own (`uuidgen`):

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>PayloadContent</key>
  <array>
    <dict>
      <key>PayloadType</key>
      <string>com.apple.ManagedClient.preferences</string>
      <key>PayloadIdentifier</key>
      <string>com.example.rebost.policy</string>
      <key>PayloadUUID</key>
      <string>00000000-0000-0000-0000-000000000001</string>
      <key>PayloadVersion</key>
      <integer>1</integer>
      <key>PayloadContent</key>
      <dict>
        <key>io.rebost.desktop</key>
        <dict>
          <key>Forced</key>
          <array>
            <dict>
              <key>mcx_preference_settings</key>
              <dict>
                <key>online</key>
                <false/>
                <key>modelsFolder</key>
                <string>/Library/Application Support/Rebost/AIs</string>
                <key>model</key>
                <string>Ornith-1.5-9B-Q4_K_M.gguf</string>
                <key>updates</key>
                <false/>
              </dict>
            </dict>
          </array>
        </dict>
      </dict>
    </dict>
  </array>
  <key>PayloadDisplayName</key>
  <string>Rebost</string>
  <key>PayloadIdentifier</key>
  <string>com.example.rebost</string>
  <key>PayloadScope</key>
  <string>System</string>
  <key>PayloadType</key>
  <string>Configuration</string>
  <key>PayloadUUID</key>
  <string>00000000-0000-0000-0000-000000000002</string>
  <key>PayloadVersion</key>
  <integer>1</integer>
</dict>
</plist>
```

Without an MDM, a root-owned `policy.json` (mode `644`) in `/Library/Application Support/Rebost/` does the same.

### Windows

The installer installs Rebost for the person who runs it, in `%LOCALAPPDATA%\Rebost`, without administrator rights, so each person's copy can update itself. Deploy it in each person's context:

| Command                                         | What it does                                                 |
| ----------------------------------------------- | ------------------------------------------------------------ |
| `Rebost-X.Y.Z-Windows.exe /S`                   | Installs without any window. It adds a desktop shortcut.     |
| `Rebost-X.Y.Z-Windows.exe /P`                   | Shows progress only, with no questions.                      |
| `Rebost-X.Y.Z-Windows.exe /S /NS`               | Installs without a desktop shortcut.                         |
| `Rebost-X.Y.Z-Windows.exe /S /D=C:\Apps\Rebost` | Installs in another folder. `/D=` goes last, without quotes. |
| `"%LOCALAPPDATA%\Rebost\uninstall.exe" /S`      | Uninstalls without any window.                               |

The installer exits with 0 when it worked; any other code means it didn't (1633: the computer isn't 64-bit). On Windows 10 computers without WebView2, it downloads WebView2 from Microsoft; where that is blocked, deploy the WebView2 Runtime first.

In Intune, add the installer as a Win32 app with Install behavior: User, the commands above, and a detection rule for the file `%LOCALAPPDATA%\Rebost\uninstall.exe`. Deploy the policy and the AI as a separate app or script that runs as System. So that only administrators can change the policy (the three SIDs are Administrators, SYSTEM and Users, in any Windows language):

```bat
mkdir "%ProgramData%\Rebost"
icacls "%ProgramData%\Rebost" /inheritance:r /grant:r *S-1-5-32-544:(OI)(CI)F *S-1-5-18:(OI)(CI)F *S-1-5-32-545:(OI)(CI)RX
```

Rebost finds that folder through the `ProgramData` environment variable.

### Linux

Install the .deb or .rpm with your configuration management (`apt-get install -y ./Rebost-X.Y.Z-Linux-amd64.deb`, `dnf install -y ./Rebost-X.Y.Z-Linux-x86_64.rpm`) and write `/etc/rebost/policy.json`, owned by root with mode `644`. The AppImage reads the same file. The Flatpak can't see `/etc/rebost`, so use the packages on managed computers.

## Checking a computer

- Settings shows "Set by your organization." under each control the policy sets, and About shows "Updates come from your organization." when `updates` is `false`.
- The log has a line starting `organization policy` for each file Rebost read, with the keys it found, or why it couldn't use the file. The log is under Settings → Diagnostics, or on disk: `~/Library/Logs/io.rebost.desktop/` on macOS, `%LOCALAPPDATA%\io.rebost.desktop\logs\` on Windows, `~/.local/share/io.rebost.desktop/logs/` on Linux.

## What still uses the network

With the example policy, Rebost doesn't search for or download AIs, check for updates, or look anything up online. Two requests are left. Adding a language for scanned documents in Settings downloads it from `raw.githubusercontent.com` when someone asks. And the engine that runs the AI: the first time it starts the AI, Rebost may download a faster engine for the graphics card (NVIDIA, and Adreno on Windows on ARM) from `github.com`, or on Linux a CPU-only engine when the included one can't start. With GitHub blocked, Rebost keeps the engine that came with the installer. [privacy.md](privacy.md) lists every request.

The policy keeps these choices out of reach in Rebost. It doesn't stop someone who can run other programs, change the environment Rebost starts in, or install their own copy. Use your firewall or application control for that.
