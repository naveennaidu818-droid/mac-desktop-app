# Windows Build, Signing & Release Guide

## Prerequisites

1. **Rust Toolchain** (`x86_64-pc-windows-msvc`):
   Install via [rustup](https://rustup.rs/):
   ```powershell
   winget install Rustlang.Rustup
   rustup default stable-x86_64-pc-windows-msvc
   ```
2. **Visual Studio C++ Build Tools**:
   Install **Desktop development with C++** workload (MSVC v143 + Windows 10/11 SDK).
3. **Node.js** (v20+ LTS) & npm.
4. **WiX Toolset** (automatically fetched by Tauri CLI on first MSI build, or pre-installed for offline CI).

## Building Installers

Run the build script from the repository root:

```powershell
.\scripts\build-windows.ps1
```

This runs `cargo test` and produces:
- NSIS EXE installer: `src-tauri\target\x86_64-pc-windows-msvc\release\bundle\nsis\VitelGlobal_<version>_x64-setup.exe`
- WiX MSI installer: `src-tauri\target\x86_64-pc-windows-msvc\release\bundle\msi\VitelGlobal_<version>_x64_en-US.msi`

## Code Signing (Authenticode)

1. Obtain an OV or EV Code Signing Certificate (USB hardware token, Azure Trusted Signing, or PFX in CI).
2. Set `bundle.windows.certificateThumbprint` in `src-tauri/tauri.conf.json` (or override via CI config) and keep `timestampUrl` set to `http://timestamp.digicert.com`.
3. Never commit `.pfx`, `.p12`, or certificate passwords to Git.

## Signed Auto-Updater Artifacts

1. Generate a Minisign keypair once:
   ```powershell
   npx tauri signer generate -w vitelglobal-signing.key
   ```
2. Put the **public key** into `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`.
3. Set `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` in your CI environment before running `build-windows.ps1`.
4. Publish the generated `.nsis.zip` / `.exe` + `.sig` + `latest.json` manifest to `https://updates.officemeetings.net/vitelglobal-desktop/`.
