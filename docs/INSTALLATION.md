# Installation Guide

## Windows (Windows 10 & Windows 11)

### System Requirements
- Windows 10 (version 1809 or later) or Windows 11 (x64)
- Microsoft Edge WebView2 Runtime (automatically installed by the setup bootstrapper if missing)
- Microphone and camera permissions enabled in **Windows Settings > Privacy & security**

### Installing
1. Download `VitelGlobal_<version>_x64-setup.exe` (NSIS) or `VitelGlobal_<version>_x64_en-US.msi` (WiX MSI for enterprise deployment).
2. Run the installer and follow the prompts.
3. Launch **VitelGlobal** from the Start Menu or Desktop shortcut.

Open **Run** with **Windows + R** and enter `%APPDATA%\VitelGlobal` to find the app's logs. The EXE installer creates the folder, and the app writes logs there on launch. The browser profile remains in `%LOCALAPPDATA%\com.vitelglobal.desktop`.

### Upgrading & Uninstalling
- **Upgrade**: Run the newer EXE/MSI installer or accept the in-app auto-update prompt. Session cookies and window state are preserved in `%LOCALAPPDATA%\com.vitelglobal.desktop`.
- **Uninstall**: Open **Settings > Apps > Installed apps**, select **VitelGlobal**, and click **Uninstall**.
- **Clean Reinstall**: After uninstalling, optionally remove `%LOCALAPPDATA%\com.vitelglobal.desktop` and `%APPDATA%\com.vitelglobal.desktop` before reinstalling.

---

## macOS (Apple Silicon & Intel)

### System Requirements
- macOS 12.0 (Monterey) or later
- Apple Silicon (M1/M2/M3/M4) or Intel x64 Mac

### Installing (Direct Distribution DMG)
1. Download `VitelGlobal_<version>_universal.dmg`.
2. Open the DMG and drag **VitelGlobal.app** into **Applications**.
3. On first launch, grant **Microphone**, **Camera**, and **Screen Recording** permissions when prompted (or in **System Settings > Privacy & Security**).

### Installing (Mac App Store)
1. Install **VitelGlobal** directly from the Mac App Store.
2. Updates are delivered automatically through the App Store.

### Uninstalling on macOS
1. Quit VitelGlobal from the menu bar tray (**Quit VitelGlobal**).
2. Drag **VitelGlobal.app** from **Applications** to the Trash.
3. For a clean reset, remove `~/Library/Application Support/com.vitelglobal.desktop` and `~/Library/Caches/com.vitelglobal.desktop`.
