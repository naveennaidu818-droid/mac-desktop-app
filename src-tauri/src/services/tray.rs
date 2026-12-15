use std::{sync::Mutex, time::Duration};

use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Runtime, WebviewWindow, WindowEvent,
};

const BACKGROUND_REMINDER_INTERVAL: Duration = Duration::from_secs(60);
const FOCUS_CHANGE_DELAY: Duration = Duration::from_millis(250);

#[derive(Default)]
struct BackgroundReminder {
    has_focused: bool,
    task: Option<tauri::async_runtime::JoinHandle<()>>,
}

impl BackgroundReminder {
    fn stop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }

    fn start<R: Runtime>(&mut self, window: WebviewWindow<R>, first_delay: Duration) {
        self.stop();
        self.task = Some(tauri::async_runtime::spawn(async move {
            if !first_delay.is_zero() {
                tokio::time::sleep(first_delay).await;
            }
            loop {
                if !matches!(window.is_visible(), Ok(false)) && !matches!(window.is_focused(), Ok(false)) {
                    break;
                }
                if let Err(error) = super::notifications::show_background_reminder(window.app_handle()) {
                    log::debug!("Background reminder could not be displayed: {error}");
                }
                tokio::time::sleep(BACKGROUND_REMINDER_INTERVAL).await;
            }
        }));
    }
}

pub fn keep_window_running_in_tray<R: Runtime>(window: &WebviewWindow<R>) {
    let main = window.clone();
    let reminder = Mutex::new(BackgroundReminder::default());
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if main.hide().is_ok() {
                let mut reminder = reminder.lock().unwrap_or_else(|error| error.into_inner());
                reminder.start(main.clone(), Duration::ZERO);
            }
            return;
        }
        match event {
            WindowEvent::Focused(true) | WindowEvent::Destroyed => {
                let mut reminder = reminder.lock().unwrap_or_else(|error| error.into_inner());
                reminder.has_focused = true;
                reminder.stop();
                super::notifications::clear_background_reminder();
            }
            WindowEvent::Focused(false) => {
                let mut reminder = reminder.lock().unwrap_or_else(|error| error.into_inner());
                if reminder.has_focused && reminder.task.is_none() {
                    reminder.start(main.clone(), FOCUS_CHANGE_DELAY);
                }
            }
            _ => {}
        }
    });
}

/// Restores, unminimizes, and focuses the main application window.
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    crate::services::badge::reapply_unread_badge(app);
}

/// Initializes the native system tray icon and context menu.
pub fn setup_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "tray_show", "Show VitelGlobal", true, None::<&str>)?;
    let mute_item = MenuItem::with_id(
        app,
        "tray_toggle_mute",
        "Toggle Mute (Shortcut)",
        true,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, "tray_quit", "Quit VitelGlobal", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;

    #[cfg(feature = "direct-distribution")]
    let update_item =
        MenuItem::with_id(app, "tray_check_updates", "Check for Updates...", true, None::<&str>)?;

    #[cfg(feature = "direct-distribution")]
    let menu = Menu::with_items(app, &[&show_item, &mute_item, &update_item, &sep, &quit_item])?;

    #[cfg(not(feature = "direct-distribution"))]
    let menu = Menu::with_items(app, &[&show_item, &mute_item, &sep, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("VitelGlobal Desktop")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "tray_show" => show_main_window(app),
            "tray_toggle_mute" => {
                let _ = app.emit("vitelglobal://shortcut-toggle-mute", ());
            }
            #[cfg(feature = "direct-distribution")]
            "tray_check_updates" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = crate::services::updater::check_and_notify(&handle).await {
                        log::warn!("Manual update check failed: {err}");
                    }
                });
            }
            "tray_quit" => {
                log::info!("Application exit requested from system tray");
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}
