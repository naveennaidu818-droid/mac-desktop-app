# Security Architecture

VitelGlobal Desktop applies defense-in-depth across the WebView boundary, Tauri capabilities, and Rust IPC layer.

## 1. Origin & Navigation Isolation
- **Navigation Policy** ([policy.rs](../src-tauri/src/security/policy.rs)):
  - Only `https://desktop.officemeetings.net`, `*.officemeetings.net`, `*.vitelglobal.com`, and approved SSO identity providers (`login.microsoftonline.com`, `accounts.google.com`, `*.okta.com`, `*.auth0.com`, `appleid.apple.com`) may load inside the application WebView.
  - All other `https://`, `http://`, `mailto:`, and `tel:` links are intercepted in `on_navigation` and `on_new_window` and opened in the user's system browser via `tauri-plugin-opener`.
  - Dangerous schemes (`javascript:`, `file:`, `data:`, `vbscript:`) are blocked.

## 2. Least-Privilege Capabilities & IPC Origin Guard
- [capabilities/default.json](../src-tauri/capabilities/default.json) grants minimal window/logging permissions to the local recovery UI (`ui/index.html`).
- [capabilities/remote.json](../src-tauri/capabilities/remote.json) grants only allowlisted native features (notifications, file dialogs, autostart, opener) to `https://desktop.officemeetings.net/*` and `https://*.officemeetings.net/*`.
- **SSO Identity Providers receive zero Tauri IPC capabilities.**
- Every Rust command in [commands/desktop.rs](../src-tauri/src/commands/desktop.rs) and [commands/security_bridge.rs](../src-tauri/src/commands/security_bridge.rs) calls `ensure_trusted_origin(&webview)` to verify the live WebView URL at invocation time.

## 3. Input Validation & No Arbitrary Execution
- `tauri-plugin-shell` is **not** included; arbitrary shell command execution is impossible from the WebView.
- All IPC arguments (notification text, external URLs, keyring keys/values, `vitelglobal://` deep links) are validated in [validation.rs](../src-tauri/src/security/validation.rs).

## 4. Content Security Policy (CSP)
- Configured in [tauri.conf.json](../src-tauri/tauri.conf.json) with `freezePrototype: true`.
- Restricts `connect-src` to HTTPS and WSS on `officemeetings.net` / `vitelglobal.com` and `media-src` to `blob:` / `mediastream:` for WebRTC.

## 5. Secure Credential Storage & Updates
- Native secrets use OS vaults via `keyring` (Windows Credential Manager / macOS Keychain).
- Direct-distribution updates require Minisign cryptographic signature verification (`tauri-plugin-updater`).
- Mac App Store builds compile without `tauri-plugin-updater` and run inside Apple's App Sandbox.
