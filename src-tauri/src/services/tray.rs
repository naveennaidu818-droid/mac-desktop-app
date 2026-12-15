use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Runtime, WebviewWindow, WindowEvent,
};

pub fn keep_window_running_in_tray<R: Runtime>(window: &WebviewWindow<R>) {
    let main = window.clone();
    let reminder_generation = Arc::new(AtomicU64::new(0));
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if main.is_visible().unwrap_or(false) && main.hide().is_ok() {
                let generation = reminder_generation.fetch_add(1, Ordering::Relaxed) + 1;
                let current_generation = Arc::clone(&reminder_generation);
                let main = main.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    let app = main.app_handle().clone();
                    let _ = app.run_on_main_thread(move || {
                        if current_generation.load(Ordering::Relaxed) != generation
                            || main.is_visible().unwrap_or(true)
                        {
                            return;
                        }
                        if let Err(error) =
                            super::notifications::show_background_reminder(main.app_handle())
                        {
                            log::debug!("Background reminder could not be displayed: {error}");
                        }
                    });
                });
            }
        }
        WindowEvent::Focused(true) | WindowEvent::Destroyed => {
            reminder_generation.fetch_add(1, Ordering::Relaxed);
            super::notifications::clear_background_reminder();
        }
        _ => {}
    });
}

/// Restores, unminimizes, and focuses the main application window.
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        super::notifications::clear_background_reminder();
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
