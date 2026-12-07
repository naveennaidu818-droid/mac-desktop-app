use serde::Serialize;
use tauri::{AppHandle, Runtime};

#[derive(Debug, Serialize)]
pub struct UpdateStatus {
    pub supported: bool,
    pub available: bool,
    pub version: Option<String>,
    pub message: String,
}

#[cfg(feature = "direct-distribution")]
pub async fn check_for_update<R: Runtime>(app: &AppHandle<R>) -> Result<UpdateStatus, String> {
    use tauri_plugin_updater::UpdaterExt;

    let updater = app
        .updater()
        .map_err(|e| format!("Updater unavailable: {e}"))?;

    match updater.check().await {
        Ok(Some(update)) => Ok(UpdateStatus {
            supported: true,
            available: true,
            version: Some(update.version.clone()),
            message: format!("Update {} is available", update.version),
        }),
        Ok(None) => Ok(UpdateStatus {
            supported: true,
            available: false,
            version: None,
            message: "You are running the latest version".to_string(),
        }),
        Err(e) => Err(format!("Update check failed: {e}")),
    }
}

#[cfg(feature = "direct-distribution")]
pub async fn check_and_notify<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;
    use tauri_plugin_updater::UpdaterExt;

    let status = check_for_update(app).await?;
    if status.available {
        if let Some(ver) = &status.version {
            let _ = app
                .notification()
                .builder()
                .title("VitelGlobal Update Available")
                .body(format!("Version {ver} is ready to install."))
                .show();
        }
        if let Ok(updater) = app.updater() {
            if let Ok(Some(update)) = updater.check().await {
                if let Err(err) = update.download_and_install(|_, _| {}, || {}).await {
                    log::error!("Failed to download/install update: {err}");
                } else {
                    app.restart();
                }
            }
        }
    }
    Ok(())
}

#[cfg(not(feature = "direct-distribution"))]
pub async fn check_for_update<R: Runtime>(_app: &AppHandle<R>) -> Result<UpdateStatus, String> {
    Ok(UpdateStatus {
        supported: false,
        available: false,
        version: None,
        message: "Updates are managed by the Mac App Store".to_string(),
    })
}
