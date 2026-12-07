use tauri::{Runtime, Webview};

use crate::{commands::ensure_trusted_origin, services::storage};

#[tauri::command]
pub fn store_secure_value<R: Runtime>(
    webview: Webview<R>,
    key: String,
    value: String,
) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    storage::set_secret(&key, &value)
}

#[tauri::command]
pub fn read_secure_value<R: Runtime>(
    webview: Webview<R>,
    key: String,
) -> Result<Option<String>, String> {
    ensure_trusted_origin(&webview)?;
    storage::get_secret(&key)
}

#[tauri::command]
pub fn remove_secure_value<R: Runtime>(webview: Webview<R>, key: String) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    storage::delete_secret(&key)
}
