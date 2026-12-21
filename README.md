<p align="center">
  <img src="docs/ikon.png" width="112" alt="NooXBT">
</p>

<h1 align="center">NooXBT</h1>

<p align="center">
  A lightweight, fast Bluetooth manager that lives in the Windows 10 and 11 system tray.<br>
  <b>Developer:</b> NooXRii · NIGHTCREW &nbsp;|&nbsp; <b>Version:</b> 1.1.0 &nbsp;|&nbsp; <b>Language:</b> Rust
</p>

<p align="center">
  🇬🇧 <b>English</b> &nbsp;·&nbsp; 🇹🇷 <a href="README.tr.md">Türkçe</a>
</p>

---

## 📡 What is it?

NooXBT lets you manage your Bluetooth devices in one click, without digging through Windows Settings > Bluetooth. Click the tray icon and a small panel opens next to the taskbar; it closes as soon as you click elsewhere, and the app keeps waiting quietly in the tray.

The interface uses the **"Frequency"** theme, inspired by the amber display of an old radio receiver: the tabs are a tuning scale, the selected tab is a needle, and scanning is a rotating radar dial.

![NooXBT interface preview](docs/preview.png)

> The preview was captured on Linux with Wine; on Windows the fonts render as Bahnschrift, Segoe UI and Consolas.

---

## ⬇️ Download

Get `NooXBT-Setup-x.y.z.exe` from the [**Releases**](https://github.com/nightcrewlab/NooXBT/releases/latest) page and run it. The installer does not need admin rights.

Once installed, NooXBT **updates itself silently from GitHub**, so you never have to click through an installer again.

---

## ✨ Features

| Feature | Description |
|---|---|
| 🔎 **Active scan** | Press SCAN to list nearby new devices; each one appears as a dot on the radar, placed by signal strength. Scanning stops on its own after the time set in Settings (15/30/60 s). |
| 🎧 **Paired devices** | Connected and disconnected devices are listed separately, with an icon per device type (headphones, mouse/keyboard, phone, computer, watch). |
| ✂️ **Disconnect / Connect** | Classic Bluetooth devices (headphones, speakers, etc.) can be disconnected and reconnected. |
| 🗑️ **Forget** | Removes the pairing (asks for a second click so it isn't pressed by accident). |
| 🔋 **Battery level** | If a connected device reports its battery, you get a 5-segment gauge plus a percentage, refreshed at the chosen interval (30 s – 5 min). Also shown in the tray tooltip. |
| 📻 **Bluetooth on / off** | Toggle the radio from the switch in the header or the tray menu. |
| 🌐 **Türkçe / English** | Choose the language in Settings; on first launch it follows the Windows display language. The installer is bilingual too. |
| 🔄 **Auto update** | Downloads new versions from GitHub, installs them silently in the background and restarts itself. |
| 🚀 **Start with Windows** | One toggle in Settings; starts quietly in the tray when you sign in. |
| 🛡️ **Admin mode** | If needed, **ALLOW** in Settings restarts NooXBT as administrator and keeps it that way. |
| 🪶 **Lightweight** | A single exe (~800 KB), no dependencies, no constant background scanning. |

---

## 🔄 How auto update works

1. One minute after launch, and every 6 hours after that, NooXBT checks the **latest Release** of the `nightcrewlab/NooXBT` repository.
2. If a newer version exists, it downloads that release's `NooXBT-Setup-*.exe` in the background.
3. Right away if the panel is closed, or as soon as you close it, it runs the installer in **silent mode** (`/S /UPDATE`): no setup wizard appears on screen.
4. When the install finishes, NooXBT reopens in the tray and shows a "NooXBT updated" notification. Your settings and your "Start with Windows" choice are kept.

You can turn auto update off, or check manually with **CHECK NOW**, from the **UPDATES** card in Settings. Only release files from this repository are accepted. A portable (not installed) copy doesn't update itself; it only tells you a new version is out.

> Version 1.0.0 had no updater: install 1.1.0 once by hand and later versions will arrive automatically.

### Publishing a new version (for developers)

1. Bump `version` in `Cargo.toml` (e.g. `1.2.0`); optionally update the version lines in `res/app.rc` too.
2. Push your changes and tag them:
   ```bat
   git tag v1.2.0
   git push && git push --tags
   ```
3. `.github/workflows/release.yml` builds on Windows, produces `NooXBT-Setup-1.2.0.exe` with NSIS and attaches it to the Release. Every installed NooXBT updates itself within a few hours.

If you publish by hand, just attach a file named **`NooXBT-Setup-x.y.z.exe`** to the Release; the tag must look like `vX.Y.Z`.

---

## 📦 Building the installer from source

Double-click **`build_setup.bat`** in the folder. It will:

1. Check for **Rust**, and offer to install it with winget if it's missing.
2. Check for **Visual C++ Build Tools** (Rust's linker). If they're missing, you get two choices:
   - **[V]** Install Build Tools with winget (recommended, ~2–3 GB)
   - **[G]** Build with the **GNU toolchain**, no Visual Studio needed (~300 MB; the icon isn't embedded in the exe, but shortcuts still use the NooXBT icon)
3. Build `NooXBT.exe` with `cargo build --release`.
4. Create the installer with **NSIS 3** (offers to install it if missing).

Every install step asks for your **Y/N** first (the prompt is in Turkish: **E** = yes, **H** = no). The version number is read from `Cargo.toml`. When it's done, the `dist` folder opens:

```
dist/
├── NooXBT-Setup-1.1.0.exe   ← installer
└── NooXBT.exe               ← portable version
```

### Manual build

```bat
cargo build --release
"C:\Program Files (x86)\NSIS\makensis.exe" /DVERSION=1.1.0 installer\NooXBT.nsi
```

### What the installer does

- Needs no admin rights; installs to `%LOCALAPPDATA%\Programs\NooXBT`.
- Opens in Turkish if Windows is Turkish, otherwise in English.
- Options: **Start with Windows** (on by default) and **Desktop shortcut**.
- Adds a Start menu shortcut and registers in "Apps & features".
- On uninstall it closes the app and removes the startup entry, the admin task and the `%APPDATA%\NooXBT` settings.

---

## 🖱️ Usage

| Action | How |
|---|---|
| Open / close the panel | Left-click the tray icon (Esc or clicking outside closes it) |
| Quick menu | Right-click the tray icon: Open · Bluetooth on/off · Scan for devices · Quit |
| Device actions | Click a device row in the DEVICES tab → DISCONNECT / CONNECT / FORGET |
| Add a new device | SCAN tab → put the device in pairing mode → SCAN → PAIR |
| Switch tabs | Click the tab name or press `Tab` |

If the device shows a PIN while pairing, it also appears on the panel's bottom line; just confirm it on the device.

### Command line

| Argument | Effect |
|---|---|
| `--tray` | Start in the tray only, without opening the panel (used when starting with Windows) |
| `--lang=tr` / `--lang=en` | Change the language for that launch |
| `--demo=0..4` | Interface preview with sample data, without touching Bluetooth |

---

## 🛡️ When is admin permission needed?

Turning Bluetooth on/off, scanning, pairing and reading battery levels **don't need admin rights**. For classic devices, **disconnecting / reconnecting** is done by turning the device's services off and on in Windows, which needs admin rights on some systems. When that happens, NooXBT takes you straight to the **ADMIN PERMISSION** card in Settings.

- **ALLOW:** NooXBT restarts itself as administrator after a UAC prompt and stays admin on later launches.
- If "Start with Windows" is on in admin mode, a Task Scheduler task named **NooXBT** is created so it starts at sign-in without a UAC prompt (also on battery power).
- **BACK TO NORMAL:** deletes the task, switches back to the normal startup entry and reopens the app without admin rights.

---

## ⚙️ Technical notes

- **Language / stack:** Rust + the official `windows` crate. The interface is fully hand-drawn with Win32 + Direct2D + DirectWrite (no WebView, Electron or heavy GUI library).
- **Memory:** When the panel is closed, the window and drawing resources are released completely and the working set is handed back to the OS. Direct2D uses a software render target, so no GPU driver DLLs are loaded.
- **Scanning:** Runs only when you press SCAN, for the configured time. In the background only the paired devices' state is read, at the battery interval; while the panel is open the list refreshes every 10 s.
- **Bluetooth APIs:** `Windows.Devices.Radios` (on/off), `Windows.Devices.Enumeration` (scan, pair, forget), the Windows battery property `{104EA319-…} 2` plus the GATT Battery Service (0x180F) for BLE devices, and `BluetoothSetServiceState` for disconnect/connect.
- **Updates:** GitHub Releases API (`/repos/nightcrewlab/NooXBT/releases/latest`) over WinHTTP, no extra libraries.
- **Settings:** `%APPDATA%\NooXBT\ayarlar.ini`

### Project layout

```
nooxbt/
├── src/
│   ├── main.rs        entry point, single instance, admin relaunch
│   ├── app.rs         app state, tray icon, panel, events
│   ├── bt.rs          Bluetooth worker thread (WinRT + Win32)
│   ├── ui.rs          interface drawing (tabs, radar, settings)
│   ├── gfx.rs         Direct2D / DirectWrite drawing layer
│   ├── update.rs      silent auto update from GitHub
│   ├── lang.rs        Türkçe / English
│   ├── settings.rs    settings, start with Windows, Task Scheduler
│   ├── theme.rs       "Frequency" color palette
│   └── util.rs        helpers
├── res/               icons, manifest, version info (app.rc)
├── installer/         NSIS installer script and wizard images
├── .github/workflows/ build + Release on tag
├── docs/              README images
├── build.rs           embeds resources into the exe
└── build_setup.bat    one-click build + installer
```

---

## ⚠️ Known limitations

- For **BLE devices** (most mice, keyboards and watches) Windows manages the connection itself; use **Forget** instead of "Disconnect" for them.
- **Battery levels** depend on the device reporting them to Windows; devices that don't report get no gauge.
- Headphones disconnected with NooXBT won't reconnect on their own until you press **CONNECT** (that's the point of disconnecting).
- The exe and installer are unsigned, so Windows SmartScreen may warn on first run: **More info → Run anyway**.
- The startup task created in admin mode may not be removable by an uninstall run without admin rights; using **BACK TO NORMAL** in Settings first is the cleanest way.

---

## 📄 License

MIT — see [LICENSE](LICENSE).

<p align="center"><sub>NooXBT · NooXRii · NIGHTCREW · 2026</sub></p>
