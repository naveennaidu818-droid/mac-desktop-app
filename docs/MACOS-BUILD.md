# macOS Build, Notarization & App Store Guide

## Prerequisites

- macOS 13+ build host with **Xcode** (Command Line Tools installed)
- **Rust** with both Apple targets:
  ```bash
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  ```
- **Node.js** (v20+ LTS)
- **Apple Developer Program** membership

---

## 1. Direct Distribution Build (Developer ID + Notarization)

Direct builds include `tauri-plugin-updater` for signed in-app updates.

```bash
chmod +x scripts/build-macos.sh
./scripts/build-macos.sh direct
```

### Signing & Notarization
Set these environment variables in CI before running `tauri build`:
- `APPLE_SIGNING_IDENTITY="Developer ID Application: VitelGlobal Inc. (TEAMID)"`
- `APPLE_ID` / `APPLE_PASSWORD` (app-specific password) / `APPLE_TEAM_ID` (or App Store Connect API key `APPLE_API_KEY`, `APPLE_API_ISSUER`, `APPLE_API_KEY_PATH`)

To notarize manually if needed:
```bash
xcrun notarytool submit "src-tauri/target/universal-apple-darwin/release/bundle/dmg/VitelGlobal_1.0.0_universal.dmg" \
  --keychain-profile "AC_PASSWORD" --wait
xcrun stapler staple "src-tauri/target/universal-apple-darwin/release/bundle/dmg/VitelGlobal_1.0.0_universal.dmg"
```

---

## 2. Mac App Store Build (Sandboxed, No Self-Updater)

> **Important**: Direct-distribution builds MUST NOT be submitted to the Mac App Store. App Store builds require `com.apple.security.app-sandbox`, `3rd Party Mac Developer Application` / `Apple Distribution` signing, and must omit self-updating frameworks.

Build with the `appstore` feature and override config:
```bash
./scripts/build-macos.sh appstore
```

### Packaging & Uploading `.pkg` to App Store Connect
1. Embed your Mac App Store provisioning profile inside `VitelGlobal.app/Contents/embedded.provisionprofile`.
2. Sign with your **Apple Distribution** certificate and [Entitlements.appstore.plist](../src-tauri/macos/Entitlements.appstore.plist):
   ```bash
   codesign --deep --force --options runtime \
     --entitlements src-tauri/macos/Entitlements.appstore.plist \
     --sign "Apple Distribution: VitelGlobal Inc. (TEAMID)" \
     "src-tauri/target/universal-apple-darwin/release/bundle/macos/VitelGlobal.app"
   ```
3. Build the installer `.pkg`:
   ```bash
   productbuild --component "src-tauri/target/universal-apple-darwin/release/bundle/macos/VitelGlobal.app" /Applications \
     --sign "3rd Party Mac Developer Installer: VitelGlobal Inc. (TEAMID)" \
     "VitelGlobal-AppStore.pkg"
   ```
4. Upload via **Transporter** or `xcrun altool --upload-app`.

## Permissions (`Info.plist`)
[src-tauri/macos/Info.plist](../src-tauri/macos/Info.plist) configures:
- `NSMicrophoneUsageDescription` (SIP/WebRTC audio)
- `NSCameraUsageDescription` (WebRTC video)
- `NSScreenCaptureUsageDescription` (Screen sharing)
- `NSAppTransportSecurity` (`NSAllowsArbitraryLoads = false`)
