# VitelGlobal Desktop (Tauri 2)

Native Windows and macOS desktop wrapper for **VitelGlobal** (`https://desktop.officemeetings.net`), built with **Tauri 2** and **Rust**.

## Architecture

- **Hosted Web Application**: Loads `https://desktop.officemeetings.net` directly inside the OS native WebView (Windows WebView2 / macOS WKWebView) without duplicating or rewriting the React.js frontend or Node.js backend.
- **Offline / Recovery Fallback**: Embedded local UI ([ui/index.html](ui/index.html)) displayed when `desktop.officemeetings.net` is unreachable on startup, with one-click connectivity retry and log folder diagnostics.
- **Native Desktop Integration**:
  - System tray with show/hide, mute shortcut trigger, update check, and clean exit
  - Close-to-tray behavior (keeps SIP registration, incoming calls, WebRTC, and chat WebSockets alive)
  - Single-instance enforcement with deep-link forwarding (`vitelglobal://`)
  - Window size/position persistence (`tauri-plugin-window-state`)
  - Native desktop notifications (`tauri-plugin-notification`)
  - Autostart on system login (`tauri-plugin-autostart`)
  - Global keyboard shortcuts (`Ctrl/Cmd+Shift+V` focus, `Ctrl/Cmd+Shift+M` mute event)
  - OS-native credential vault via `keyring` (Windows Credential Manager / macOS Keychain)
  - Signed auto-updates for direct distribution (`tauri-plugin-updater`), excluded at compile time for Mac App Store builds (`--no-default-features --features appstore`)

## Technical Risk Assessment

| Area | Risk | Mitigation in This Project |
|---|---|---|
| **Remote WebView Permissions** | Hosted origins must not gain unrestricted native access, and third-party SSO redirects must not receive Tauri IPC. | [capabilities/remote.json](src-tauri/capabilities/remote.json) scopes native permissions strictly to `https://desktop.officemeetings.net/*` and `https://*.officemeetings.net/*`. Rust commands also verify caller origin via `ensure_trusted_origin`. |
| **SIP / WSS / WebRTC** | WebView2 & WKWebView require HTTPS/WSS, valid media permissions, and background survival when minimized/closed. | Close-to-tray hides the window instead of terminating; [Info.plist](src-tauri/macos/Info.plist) declares Mic, Camera, and Screen Recording descriptions; CSP allows `wss://*.officemeetings.net` and `mediastream:`. |
| **macOS Screen Sharing & TCC** | `getDisplayMedia` on macOS WKWebView requires macOS 12+ and Screen Recording TCC approval; App Sandbox restricts some capture APIs. | Separate entitlements for Direct Distribution ([Entitlements.plist](src-tauri/macos/Entitlements.plist)) vs. Mac App Store ([Entitlements.appstore.plist](src-tauri/macos/Entitlements.appstore.plist)). |
| **Mac App Store vs. Direct Updates** | Apple rejects apps containing self-update binaries/frameworks. | `direct-distribution` Cargo feature enables `tauri-plugin-updater`; `appstore` feature + [tauri.appstore.conf.json](src-tauri/tauri.appstore.conf.json) omits it completely. |

## Project Structure

```text
vitelglobal-tauri-desktop/
├── src-tauri/
│   ├── src/
│   │   ├── main.rs                 # Desktop binary entrypoint
│   │   ├── lib.rs                  # Plugin setup, WebView navigation/popup/download guards
│   │   ├── commands/               # Allowlisted IPC commands (origin-checked)
│   │   ├── services/               # Tray, shortcuts, deep links, keyring, updater, connectivity
│   │   └── security/               # URL navigation policy & input validation
│   ├── capabilities/               # Least-privilege Tauri 2 capability files
│   ├── macos/                      # Info.plist & Direct/AppStore Entitlements
│   ├── icons/                      # App icons
│   ├── binaries/                   # Reserved for optional sidecar binaries
│   ├── tauri.conf.json             # Primary Tauri 2 configuration
│   ├── tauri.appstore.conf.json    # Mac App Store configuration override
│   └── Cargo.toml                  # Rust crate & feature flags
├── ui/                             # Local offline/network-error recovery UI
├── scripts/
│   ├── build-windows.ps1           # Windows NSIS/MSI build script
│   └── build-macos.sh              # macOS Universal Direct & App Store build script
└── docs/
    ├── INSTALLATION.md
    ├── WINDOWS-BUILD.md
    ├── MACOS-BUILD.md
    ├── SECURITY.md
    └── QA-CHECKLIST.md
```

## Quick Start (Development)

```bash
npm install
npm run dev
```

## Documentation

- [Installation Guide](docs/INSTALLATION.md)
- [Windows Build & Signing Guide](docs/WINDOWS-BUILD.md)
- [macOS Build, Notarization & App Store Guide](docs/MACOS-BUILD.md)
- [Security Architecture](docs/SECURITY.md)
- [QA & Performance Benchmark Checklist](docs/QA-CHECKLIST.md)
