pub mod desktop;
pub mod security_bridge;

use tauri::{Runtime, Webview};

use crate::security::policy::is_trusted_ipc_origin;

/// Verifies that the invoking WebView is currently on an approved VitelGlobal or local recovery origin.
pub fn ensure_trusted_origin<R: Runtime>(webview: &Webview<R>) -> Result<(), String> {
    let current_url = webview
        .url()
        .map_err(|e| format!("Failed to inspect caller origin: {e}"))?;
    if !is_trusted_ipc_origin(&current_url) {
        log::warn!("Blocked IPC call from untrusted origin: {current_url}");
        return Err("Unauthorized origin for native bridge".to_string());
    }
    Ok(())
}
