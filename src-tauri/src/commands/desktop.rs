use std::sync::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime, UserAttentionType, Webview, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

use crate::{
    commands::ensure_trusted_origin,
    security::{
        policy::HOSTED_APP_URL,
        validation::{validate_external_url, validate_notification},
    },
    services::{badge, connectivity::is_hosted_app_reachable, notifications::{self, NotificationClicks}, updater},
};

#[derive(Debug, Serialize)]
pub struct AppVersionInfo {
    pub name: String,
    pub version: String,
    pub platform: &'static str,
    pub arch: &'static str,
    pub channel: &'static str,
}

#[tauri::command]
pub fn get_app_version<R: Runtime>(app: AppHandle<R>) -> AppVersionInfo {
    let channel = if cfg!(feature = "direct-distribution") {
        "direct"
    } else {
        "appstore"
    };

    AppVersionInfo {
        name: app.package_info().name.clone(),
        version: app.package_info().version.to_string(),
        platform: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        channel,
    }
}

#[tauri::command]
pub fn send_native_notification<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    title: String,
    body: String,
    payload_json: Option<String>,
) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    let (clean_title, clean_body) = validate_notification(&title, &body)?;
    log::info!("Sending native notification: {clean_title}");
    let payload: Option<serde_json::Value> = payload_json
        .as_deref()
        .and_then(|raw| serde_json::from_str(raw).ok());
    #[cfg(target_os = "windows")]
    if let Some(value) = &payload {
        if crate::services::notifications::send_windows_notification(&clean_title, &clean_body, value)? {
            return Ok(());
        }
    }
    #[cfg(target_os = "macos")]
    {
        let result = crate::services::notifications::send_macos_notification(
            &clean_title,
            &clean_body,
            payload.as_ref().map(serde_json::Value::to_string).as_deref(),
        );
        if result.is_ok() || payload.as_ref().and_then(|value| value["type"].as_str()) == Some("active-call") {
            return result;
        }
    }
    let mut builder = app.notification().builder().title(clean_title).body(clean_body);
    if let Some(value) = payload {
        builder = builder.extra("payload", value);
    }
    builder.show().map_err(|e| {
        log::error!("Failed to display notification: {e}");
        format!("Failed to display notification: {e}")
    })
}

#[tauri::command]
pub fn clear_active_call_notification<R: Runtime>(
    webview: Webview<R>,
    tag: String,
) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    #[cfg(target_os = "windows")]
    crate::services::notifications::clear_windows_active_call_notification(&tag)?;
    #[cfg(target_os = "macos")]
    crate::services::notifications::clear_macos_active_call_notification(&tag);
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let _ = tag;
    Ok(())
}

#[tauri::command]
pub fn set_active_call_reminder<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    mut reminder: Option<notifications::ActiveCallReminder>,
) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    if let Some(call) = reminder.as_mut() {
        if notifications::active_call_tag(&call.tag).is_none() {
            return Err("Invalid active call notification tag".into());
        }
        (call.title, call.body) = validate_notification(&call.title, &call.body)?;
    }
    let app_for_ui = app.clone();
    app.run_on_main_thread(move || {
        notifications::set_active_call_reminder(&app_for_ui, reminder);
        if crate::services::tray::is_hidden_to_tray(&app_for_ui) || app_for_ui.get_webview_window("main")
            .is_some_and(|window| !window.is_focused().unwrap_or(true))
        {
            notifications::show_active_call_reminder(&app_for_ui);
        }
    }).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn take_notification_click<R: Runtime>(
    webview: Webview<R>,
    pending: tauri::State<'_, NotificationClicks>,
) -> Result<Option<serde_json::Value>, String> {
    ensure_trusted_origin(&webview)?;
    if webview.label() != "main" {
        return Err("Notification clicks are only available to the main window".into());
    }
    pending.0.lock().map(|mut queue| queue.pop_front()).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn open_external_url<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    url: String,
) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    let parsed = validate_external_url(&url)?;
    app.opener()
        .open_url(parsed.as_str(), None::<&str>)
        .map_err(|e| format!("Failed to open external URL: {e}"))
}

#[tauri::command]
pub fn set_autostart<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    enabled: bool,
) -> Result<bool, String> {
    ensure_trusted_origin(&webview)?;
    let manager = app.autolaunch();
    if enabled {
        manager
            .enable()
            .map_err(|e| format!("Failed to enable autostart: {e}"))?;
    } else {
        manager
            .disable()
            .map_err(|e| format!("Failed to disable autostart: {e}"))?;
    }
    manager
        .is_enabled()
        .map_err(|e| format!("Failed to query autostart state: {e}"))
}

#[tauri::command]
pub fn is_autostart_enabled<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
) -> Result<bool, String> {
    ensure_trusted_origin(&webview)?;
    app.autolaunch()
        .is_enabled()
        .map_err(|e| format!("Failed to query autostart state: {e}"))
}

#[tauri::command]
pub async fn retry_connection<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
) -> Result<bool, String> {
    ensure_trusted_origin(&webview)?;
    if !is_hosted_app_reachable().await {
        return Ok(false);
    }

    let target: url::Url = HOSTED_APP_URL
        .parse()
        .map_err(|e| format!("Invalid hosted URL: {e}"))?;

    if let Some(window) = app.get_webview_window("main") {
        window
            .navigate(target)
            .map_err(|e| format!("Failed to navigate to hosted app: {e}"))?;
    }
    Ok(true)
}

#[tauri::command]
pub fn open_log_directory<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    let log_dir = app
        .path()
        .app_log_dir()
        .map_err(|e| format!("Failed to resolve log directory: {e}"))?;
    app.opener()
        .open_path(log_dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| format!("Failed to open log directory: {e}"))
}

#[tauri::command]
pub fn set_unread_badge<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    count: u32,
) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    badge::update_unread_badge(&app, count).map_err(|e| {
        log::error!("Failed to update unread badge: {e}");
        e
    })
}

#[tauri::command]
pub fn focus_window<R: Runtime>(webview: Webview<R>, app: AppHandle<R>) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    crate::services::tray::show_main_window(&app);
    Ok(())
}

#[tauri::command]
pub fn flash_window<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    flash: bool,
) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    if let Some(window) = app.get_webview_window("main") {
        let attention = if flash {
            Some(UserAttentionType::Critical)
        } else {
            None
        };
        window
            .request_user_attention(attention)
            .map_err(|e| format!("Failed to set window attention: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
pub fn bridge_ping<R: Runtime>(webview: Webview<R>, msg: String) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    log::info!("[VitelGlobalBridge] {msg}");
    Ok(())
}

/// Pre-creates the hidden `incoming-call` WebView window so it is already loaded
/// and renders instantaneously without a white flash when a call arrives.
pub fn prewarm_incoming_call_window<R: Runtime>(app: &AppHandle<R>) {
    if app.get_webview_window("incoming-call").is_some() {
        return;
    }

    let mut builder = WebviewWindowBuilder::new(
        app,
        "incoming-call",
        WebviewUrl::App("incoming-call.html".into()),
    )
    .title("VitelGlobal Incoming Call")
    .inner_size(380.0, 168.0)
    .resizable(false)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .focused(false)
    .additional_browser_args(
        "--autoplay-policy=no-user-gesture-required \
         --disable-background-timer-throttling \
         --disable-renderer-backgrounding \
         --disable-backgrounding-occluded-windows",
    )
    .on_page_load(|_win, payload| {
        log::info!(
            "Incoming-call popup load {:?}: {}",
            payload.event(),
            payload.url()
        );
    });

    if let Ok(Some(monitor)) = app.primary_monitor() {
        let pos = monitor.position();
        let size = monitor.size();
        let scale = monitor.scale_factor();
        let origin_x = pos.x as f64 / scale;
        let origin_y = pos.y as f64 / scale;
        let logical_w = size.width as f64 / scale;
        let logical_h = size.height as f64 / scale;
        let x = origin_x + (logical_w - 400.0).max(20.0);
        let y = origin_y + (logical_h - 255.0).max(20.0);
        builder = builder.position(x, y);
    }

    match builder.build() {
        Ok(win) => {
            let win_clone = win.clone();
            win.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = win_clone.hide();
                }
            });
        }
        Err(e) => {
            log::error!("Failed to prewarm incoming call popup: {e}");
        }
    }
}

struct PendingIncomingCall {
    payload: serde_json::Value,
    action_token: uuid::Uuid,
}

static PENDING_INCOMING_CALL: Mutex<Option<PendingIncomingCall>> = Mutex::new(None);

#[tauri::command]
pub fn get_incoming_call_payload<R: Runtime>(
    webview: Webview<R>,
) -> Result<Option<serde_json::Value>, String> {
    ensure_trusted_origin(&webview)?;
    let guard = PENDING_INCOMING_CALL
        .lock()
        .map_err(|_| "Failed to lock incoming call payload".to_string())?;
    Ok(guard.as_ref().map(|call| call.payload.clone()))
}

#[tauri::command]
pub fn show_incoming_call_popup<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    title: String,
    body: String,
    data_json: String,
) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    let (clean_title, clean_body) = validate_notification(&title, &body)?;
    let data_val: serde_json::Value =
        serde_json::from_str(&data_json).unwrap_or(serde_json::Value::Object(Default::default()));
    let init_payload = serde_json::json!({
        "title": clean_title,
        "body": clean_body,
        "data": data_val
    });
    let action_token = {
        let mut pending = PENDING_INCOMING_CALL.lock()
            .map_err(|_| "Failed to lock incoming call payload".to_string())?;
        if pending.as_ref().is_some_and(|call| call.payload == init_payload) {
            return Ok(());
        }
        let action_token = uuid::Uuid::new_v4();
        *pending = Some(PendingIncomingCall { payload: init_payload.clone(), action_token });
        action_token
    };

    let app_for_ui = app.clone();
    app.run_on_main_thread(move || {
        if !incoming_call_is_pending(action_token) {
            return;
        }
        #[cfg(target_os = "windows")]
        if init_payload["data"]["callId"].as_str().map_or(true, str::is_empty) {
            show_incoming_call_fallback(&app_for_ui, &init_payload, action_token);
            return;
        }
        let fallback_app = app_for_ui.clone();
        let fallback_payload = init_payload.clone();
        let fallback = move || {
            let ui_app = fallback_app.clone();
            let payload = fallback_payload.clone();
            let _ = fallback_app.run_on_main_thread(move || show_incoming_call_fallback(&ui_app, &payload, action_token));
        };
        if let Err(error) = notifications::show_incoming_call_notification(&clean_title, &clean_body, action_token, fallback) {
            log::warn!("Could not post the incoming call system notification: {error}");
            show_incoming_call_fallback(&app_for_ui, &init_payload, action_token);
        }
    })
    .map_err(|e| format!("Failed to schedule incoming call notification: {e}"))?;

    Ok(())
}

fn incoming_call_is_pending(token: uuid::Uuid) -> bool {
    PENDING_INCOMING_CALL.lock().is_ok_and(|pending| pending.as_ref().is_some_and(|call| call.action_token == token))
}

fn show_incoming_call_fallback<R: Runtime>(app: &AppHandle<R>, payload: &serde_json::Value, token: uuid::Uuid) {
    if !incoming_call_is_pending(token) {
        return;
    }
    prewarm_incoming_call_window(app);
    if let Some(win) = app.get_webview_window("incoming-call") {
        let js = format!(
            "window.__VG_INCOMING_CALL__ = {payload}; window.__vgUpdateIncomingCall && window.__vgUpdateIncomingCall({payload});"
        );
        let _ = win.eval(&js);
        let _ = win.unminimize();
        let _ = win.set_always_on_top(true);
        let _ = win.show();
    }
}

#[tauri::command]
pub fn hide_incoming_call_popup<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    if let Ok(mut guard) = PENDING_INCOMING_CALL.lock() {
        *guard = None;
    }
    let app_for_ui = app.clone();
    let _ = app.run_on_main_thread(move || {
        notifications::clear_incoming_call_notification();
        if let Some(win) = app_for_ui.get_webview_window("incoming-call") {
            let _ = win.hide();
        }
        if let Some(main_win) = app_for_ui.get_webview_window("main") {
            let _ = main_win.request_user_attention(None);
        }
    });
    Ok(())
}

#[tauri::command]
pub fn respond_incoming_call<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
    action: String,
    data_json: String,
) -> Result<(), String> {
    ensure_trusted_origin(&webview)?;
    if let Ok(mut guard) = PENDING_INCOMING_CALL.lock() {
        *guard = None;
    }
    let data = serde_json::from_str(&data_json).unwrap_or_else(|_| serde_json::json!({}));
    dispatch_incoming_call_action(&app, &action, data);
    Ok(())
}

fn take_incoming_call_action<'a>(
    pending: &mut Option<PendingIncomingCall>,
    action_path: &'a str,
) -> Option<(&'a str, serde_json::Value)> {
    let (action, raw_token) = action_path.split_once('/')?;
    if !matches!(action, "answer" | "decline") {
        return None;
    }
    let token = uuid::Uuid::parse_str(raw_token).ok()?;
    let call = pending.as_ref()?;
    if call.action_token != token {
        return None;
    }
    let mut data = call.payload["data"].as_object()?.clone();
    if data.get("callId").and_then(serde_json::Value::as_str)?.is_empty() {
        return None;
    }
    data.insert("matchRingingCall".into(), serde_json::Value::Bool(true));
    pending.take();
    Some((action, serde_json::Value::Object(data)))
}

pub(crate) fn activate_incoming_call_notification<R: Runtime>(app: &AppHandle<R>, action_path: &str) {
    let activation = PENDING_INCOMING_CALL.lock().ok()
        .and_then(|mut pending| take_incoming_call_action(&mut pending, action_path));
    if let Some((action, data)) = activation {
        dispatch_incoming_call_action(app, action, data);
    }
}

fn dispatch_incoming_call_action<R: Runtime>(app: &AppHandle<R>, action: &str, mut data_val: serde_json::Value) {
    let app_for_ui = app.clone();
    let should_focus = action == "answer";
    let _ = app.run_on_main_thread(move || {
        notifications::clear_incoming_call_notification();
        if let Some(win) = app_for_ui.get_webview_window("incoming-call") {
            let _ = win.hide();
        }
        if should_focus {
            crate::services::tray::show_main_window(&app_for_ui);
        }
        if let Some(main_win) = app_for_ui.get_webview_window("main") {
            let _ = main_win.request_user_attention(None);
        }
    });

    if let Some(main_win) = app.get_webview_window("main") {
        let is_video = data_val
            .get("isVideo")
            .and_then(|v| v.as_bool().or_else(|| v.as_str().map(|s| s == "true")))
            .unwrap_or(false);
        let normalized_action = if action == "answer" {
            if is_video { "accept-video" } else { "accept" }
        } else if action == "decline" {
            "reject"
        } else {
            action
        };
        if let Some(obj) = data_val.as_object_mut() {
            obj.insert(
                "notificationAction".to_string(),
                serde_json::Value::String(normalized_action.to_string()),
            );
            obj.insert(
                "video".to_string(),
                serde_json::Value::Bool(is_video),
            );
            obj.insert(
                "answerImmediately".to_string(),
                serde_json::Value::Bool(action == "answer"),
            );
            obj.insert(
                "answerWithVideo".to_string(),
                serde_json::Value::Bool(normalized_action == "accept-video"),
            );
            obj.insert(
                "rejectImmediately".to_string(),
                serde_json::Value::Bool(action == "decline"),
            );
        }
        let payload = serde_json::json!({
            "action": action,
            "notificationAction": normalized_action,
            "data": data_val
        });
        log::info!(
            "Dispatching incoming call action to main window: action={action}, normalized={normalized_action}"
        );
        let js = format!("window.__vgDispatchNotificationAction && window.__vgDispatchNotificationAction({payload});");
        let main_for_eval = main_win.clone();
        let _ = app.run_on_main_thread(move || {
            let _ = main_for_eval.eval(&js);
        });
    }
}

#[cfg(test)]
mod incoming_call_tests {
    use super::*;

    #[test]
    fn notification_actions_are_bound_to_one_pending_call() {
        let token = uuid::Uuid::new_v4();
        let mut pending = Some(PendingIncomingCall {
            action_token: token,
            payload: serde_json::json!({ "data": { "callId": "sip-call-186", "isVideo": true } }),
        });
        assert!(take_incoming_call_action(&mut pending, &format!("open/{token}")).is_none());
        assert!(take_incoming_call_action(&mut pending, &format!("decline/{}", uuid::Uuid::new_v4())).is_none());
        let path = format!("answer/{token}");
        let (action, data) = take_incoming_call_action(&mut pending, &path).unwrap();
        assert_eq!(action, "answer");
        assert_eq!(data, serde_json::json!({ "callId": "sip-call-186", "isVideo": true, "matchRingingCall": true }));
        assert!(take_incoming_call_action(&mut pending, &path).is_none());
    }
}

#[tauri::command]
pub async fn check_for_updates<R: Runtime>(
    webview: Webview<R>,
    app: AppHandle<R>,
) -> Result<updater::UpdateStatus, String> {
    ensure_trusted_origin(&webview)?;
    updater::check_for_update(&app).await
}
