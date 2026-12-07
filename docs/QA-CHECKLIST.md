# Cross-Platform QA & Performance Benchmark Checklist

> Record actual observed results during release validation on Windows 10/11 and macOS (Apple Silicon & Intel). Do not mark items passed without executing them against a signed/release build.

## 1. Functional QA Matrix

| # | Test Area | Windows 10/11 | macOS (ARM64/x64) | Notes / Observed Behaviour |
|---|---|---|---|---|
| 1 | Login & SSO (OAuth/SAML redirects, session persistence, logout, token refresh) | [ ] | [ ] | |
| 2 | Network loss on startup & mid-session recovery (`ui/index.html` retry) | [ ] | [ ] | |
| 3 | External links & popups (open untrusted links in system browser) | [ ] | [ ] | |
| 4 | SIP registration & WSS connection stability | [ ] | [ ] | |
| 5 | Incoming & outgoing audio calls (hold, mute, transfer, hangup) | [ ] | [ ] | |
| 6 | Audio device selection & Bluetooth headset switching | [ ] | [ ] | |
| 7 | Video calls (camera permissions, local/remote video) | [ ] | [ ] | |
| 8 | Screen sharing (window/display picker, macOS Screen Recording TCC) | [ ] | [ ] | |
| 9 | Background incoming call behavior (minimized & closed-to-tray) | [ ] | [ ] | |
| 10 | Real-time Chat (messaging, WebSocket reconnect, unread counts, attachments) | [ ] | [ ] | |
| 11 | Meetings (create, join, group A/V, screen share, reconnect) | [ ] | [ ] | |
| 12 | Native desktop notifications | [ ] | [ ] | |
| 13 | System tray (show, mute shortcut, check updates, quit) | [ ] | [ ] | |
| 14 | Global shortcuts (`Ctrl/Cmd+Shift+V`, `Ctrl/Cmd+Shift+M`) | [ ] | [ ] | |
| 15 | Deep links (`vitelglobal://`) & single-instance focus | [ ] | [ ] | |
| 16 | Window state persistence & autostart on login | [ ] | [ ] | |
| 17 | File upload & download dialogs | [ ] | [ ] | |
| 18 | Auto-update (signed update check, download, install, restart) | [ ] | [ ] | Direct distribution only |
| 19 | Installer: clean install, upgrade, uninstall, clean reinstall | [ ] | [ ] | |

## 2. Performance Benchmark Template (vs. Electron App)

| Metric | Electron Baseline | Tauri 2 (Windows) | Tauri 2 (macOS) | Measurement Method |
|---|---|---|---|---|
| Cold startup time (ms) | _TBD_ | _TBD_ | _TBD_ | Launch to login/home render |
| Idle RAM (MB) | _TBD_ | _TBD_ | _TBD_ | 5 min after login, idle |
| Active Chat RAM / CPU | _TBD_ | _TBD_ | _TBD_ | Active messaging |
| Audio Call RAM / CPU | _TBD_ | _TBD_ | _TBD_ | 10-min SIP/WebRTC audio call |
| Video Call RAM / CPU | _TBD_ | _TBD_ | _TBD_ | 10-min 720p video call |
| Screen Sharing RAM / CPU | _TBD_ | _TBD_ | _TBD_ | Active screen share |
| 8-hour stability / leak check | _TBD_ | _TBD_ | _TBD_ | Idle + periodic calls |

## 3. Release Sign-Off Checklist

- [ ] `cargo test` passes with zero warnings/failures
- [ ] Windows EXE & MSI signed with Authenticode & timestamped
- [ ] macOS Direct DMG signed with Developer ID, notarized, and stapled
- [ ] macOS App Store `.pkg` built with `appstore` feature + `Entitlements.appstore.plist`
- [ ] Updater `latest.json` and `.sig` files verified against `plugins.updater.pubkey`
- [ ] All secrets excluded from repository (`git status` clean of `.key`, `.pfx`, `.env`)
