use tauri::{AppHandle, Emitter, Runtime};
use tauri_plugin_deep_link::DeepLinkExt;

use crate::{security::validation::validate_deep_link, services::tray::show_main_window};
use super::notifications::{open_notification, sms_click_from_url, ACTIVE_CALL_NOTIFICATION_URL, BACKGROUND_REMINDER_URL, INCOMING_CALL_ACTION_PREFIX, INCOMING_CALL_NOTIFICATION_URL};

/// Processes incoming `vitelglobal://` URLs and forwards sanitized routes to the WebView.
pub fn handle_deep_link_urls<R: Runtime>(app: &AppHandle<R>, urls: &[String]) {
    for raw in urls {
        if let Some(action_path) = raw.strip_prefix(INCOMING_CALL_ACTION_PREFIX) {
            crate::commands::desktop::activate_incoming_call_notification(app, action_path);
            continue;
        }
        if raw == BACKGROUND_REMINDER_URL {
            show_main_window(app);
            continue;
        }
        if raw == ACTIVE_CALL_NOTIFICATION_URL {
            open_notification(app, serde_json::json!({ "type": "active-call", "screen": "/calls" }));
            continue;
        }
        if raw == INCOMING_CALL_NOTIFICATION_URL {
            open_notification(app, serde_json::json!({ "type": "incoming-call", "screen": "/calls" }));
            continue;
        }
        if let Some(payload) = sms_click_from_url(raw) {
            open_notification(app, payload);
            continue;
        }
        match validate_deep_link(raw) {
            Ok(route) => {
                log::info!("Handling validated deep link route: {route}");
                show_main_window(app);
                let _ = app.emit("vitelglobal://deep-link", route);
            }
            Err(err) => {
                log::warn!("Rejected invalid deep link: {err}");
            }
        }
    }
}

/// Registers cold-start and warm-start deep link handlers.
pub fn setup_deep_links<R: Runtime>(app: &AppHandle<R>) {
    if let Ok(Some(initial_urls)) = app.deep_link().get_current() {
        let strings: Vec<String> = initial_urls.into_iter().map(|u| u.to_string()).collect();
        handle_deep_link_urls(app, &strings);
    }

    let handle = app.clone();
    app.deep_link().on_open_url(move |event| {
        let strings: Vec<String> = event.urls().into_iter().map(|u| u.to_string()).collect();
        handle_deep_link_urls(&handle, &strings);
    });
}
