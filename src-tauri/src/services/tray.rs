use std::{sync::{atomic::{AtomicBool, AtomicU64, Ordering}, Arc}, time::Duration};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Runtime, WebviewWindow, WindowEvent,
};

#[derive(Default)]
pub struct TrayHidden(AtomicBool);

pub fn is_hidden_to_tray<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.state::<TrayHidden>().0.load(Ordering::Relaxed)
}

pub fn sync_tray_hidden<R: Runtime>(window: &WebviewWindow<R>) {
    let hidden = window.state::<TrayHidden>().0.load(Ordering::Relaxed);
    let _ = window.eval(format!("window.__vgSetTrayHidden?.({hidden});"));
}

fn set_tray_hidden<R: Runtime>(window: &WebviewWindow<R>, hidden: bool) {
    window.state::<TrayHidden>().0.store(hidden, Ordering::Relaxed);
    sync_tray_hidden(window);
}

pub fn keep_window_running_in_tray<R: Runtime>(window: &WebviewWindow<R>) {
    let main = window.clone();
    let focus_generation = Arc::new(AtomicU64::new(0));
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            focus_generation.fetch_add(1, Ordering::Relaxed);
            if !is_hidden_to_tray(main.app_handle()) && main.hide().is_ok() {
                super::notifications::clear_background_reminder();
                set_tray_hidden(&main, true);
                super::notifications::show_active_call_reminder(main.app_handle());
                show_background_reminder(&main);
            }
        }
        WindowEvent::Focused(true) if main.is_visible().unwrap_or(false) => {
            focus_generation.fetch_add(1, Ordering::Relaxed);
            set_tray_hidden(&main, false);
            super::notifications::clear_background_reminder();
            super::notifications::clear_active_call_reminder(main.app_handle());
        }
        WindowEvent::Focused(false) => {
            let generation = focus_generation.fetch_add(1, Ordering::Relaxed) + 1;
            let current = Arc::clone(&focus_generation);
            let main = main.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(350)).await;
                let app = main.app_handle().clone();
                let _ = app.run_on_main_thread(move || {
                    if current.load(Ordering::Relaxed) == generation
                        && !is_hidden_to_tray(main.app_handle())
                        && !main.is_focused().unwrap_or(true)
                    {
                        super::notifications::show_active_call_reminder(main.app_handle());
                    }
                });
            });
        }
        _ => {}
    });
}

fn show_background_reminder<R: Runtime>(window: &WebviewWindow<R>) {
    if let Err(error) = super::notifications::show_background_reminder(window.app_handle()) {
        log::debug!("Background reminder could not be displayed: {error}");
    }
}

/// Restores, unminimizes, and focuses the main application window.
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        super::notifications::clear_background_reminder();
        if window.show().is_ok() {
            set_tray_hidden(&window, false);
            super::notifications::clear_active_call_reminder(app);
        }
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
