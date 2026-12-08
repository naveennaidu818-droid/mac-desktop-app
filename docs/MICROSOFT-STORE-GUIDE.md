# Microsoft Store (MSIX) Packaging & Submission Guide

## Configured Azure AD App Registration

- **Display Name**: `Vitelglobal Desktop`
- **Application (client) ID**: `9c035dc0-9828-4359-8d20-8a1dd526fc05`
- **Object ID**: `cc8e60a4-129b-467c-947d-9181994701c6`
- **Directory (tenant) ID**: `8d4d1e0a-4b89-440f-bf8a-5e3641787d5a`
- **Secret ID**: `ae09418c-e589-45e5-85df-1b568ec6b833`

> **Important**: `Secret ID` is only the metadata identifier. The Microsoft Store Submission API requires the **Client Secret Value** (shown once when creating the secret in Azure Portal -> App registrations -> Certificates & secrets).

## Required GitHub Repository Secrets

In GitHub -> **Settings -> Secrets and variables -> Actions**, add these secrets before running `upload_to_store = true` (or before building a Store-ready `.msix`):

1. `MS_STORE_PACKAGE_NAME` — From **Partner Center -> Product Management -> Product Identity -> Package/Identity/Name** (e.g. `12345VitelGlobal.VitelglobalDesktop`).
2. `MS_STORE_PUBLISHER` — From **Partner Center -> Product Identity -> Package/Identity/Publisher** (e.g. `CN=XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX`).
3. `MS_STORE_PUBLISHER_DISPLAY_NAME` — From **Partner Center -> Product Identity -> Package/Properties/PublisherDisplayName**.
4. `MS_STORE_APP_ID` — The Store ID in your Partner Center app URL (e.g. `9N...`).
5. `MS_STORE_CLIENT_SECRET` — The **Value** of secret `ae09418c-e589-45e5-85df-1b568ec6b833` from Azure Portal.

## Partner Center Setup (One-Time)

1. In **Microsoft Partner Center**, go to **Account settings -> User management -> Azure AD applications**.
2. Click **Add Azure AD application** and link `9c035dc0-9828-4359-8d20-8a1dd526fc05` (`Vitelglobal Desktop`) with the **Manager** or **Developer** role.
3. Reserve the app name **Vitelglobal Desktop** in Partner Center -> **Apps and games -> New product -> MSIX or PWA**.
4. Copy `Package/Identity/Name`, `Package/Identity/Publisher`, `PublisherDisplayName`, and `Store ID` into the GitHub secrets above.

## Building & Submitting

- **Build `.msix` only**: Trigger `.github/workflows/build-windows-store.yml` (runs automatically on `tauri-desktop` / `main` pushes or via **Actions -> Build Windows Microsoft Store (MSIX) -> Run workflow**). Download `vitelglobal-desktop-windows-msix` (`VitelGlobal_1.0.0_x64.msix`).
- **Auto-upload to Partner Center draft**: Run **Actions -> Build Windows Microsoft Store (MSIX) -> Run workflow** with `upload_to_store = true`, then open Partner Center to complete store listing / age rating / privacy policy and click **Submit to the Store**.
