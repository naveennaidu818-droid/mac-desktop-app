use std::sync::atomic::{AtomicU32, Ordering};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    AppHandle, Manager, Runtime,
};
use tauri_plugin_opener::OpenerExt;
#[cfg(target_os = "windows")]
use tauri_plugin_dialog::DialogExt;

use crate::security::policy::HOSTED_APP_URL;

static ZOOM_PERCENT: AtomicU32 = AtomicU32::new(100);

fn open_logs_dir<R: Runtime>(app: &AppHandle<R>) {
    if let Ok(log_dir) = app.path().app_log_dir() {
        let _ = app
            .opener()
            .open_path(log_dir.to_string_lossy().to_string(), None::<&str>);
    }
}

#[cfg(target_os = "windows")]
fn request_taskbar_pin<R: Runtime>(app: &AppHandle<R>) {
    use windows::{
        core::factory,
        UI::Shell::{ITaskbarManagerDesktopAppSupportStatics, TaskbarManager},
    };

    let request = (|| {
        factory::<TaskbarManager, ITaskbarManagerDesktopAppSupportStatics>()?;
        let manager = TaskbarManager::GetDefault()?;
        if manager.IsPinningAllowed()? {
            // Windows handles its own confirmation and returns success if already pinned.
            manager.RequestPinCurrentAppAsync().map(Some)
        } else {
            Ok(None)
        }
    })();
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let unavailable = match request {
            Ok(Some(operation)) => operation.await.is_err(),
            Ok(None) | Err(_) => true,
        };
        if unavailable {
            handle.dialog()
                .message("Right-click the VitelGlobal icon on the Windows taskbar and select Pin to taskbar.")
                .title("Pin VitelGlobal to the taskbar")
                .show(|_| {});
        }
    });
}

/// Builds and attaches the native application menu bar (`File`, `Edit`, `View`, `Window`, `Help`)
/// for both Windows and macOS, matching the Electron desktop shell.
pub fn setup_app_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let menu = Menu::new(app)?;

    #[cfg(target_os = "macos")]
    {
        let about_item = PredefinedMenuItem::about(app, Some("About VitelGlobal Desktop"), None)?;
        let open_logs_mac = MenuItem::with_id(app, "menu_open_logs", "Open Logs", true, None::<&str>)?;
        let sep1 = PredefinedMenuItem::separator(app)?;
        let services = PredefinedMenuItem::services(app, None)?;
        let sep2 = PredefinedMenuItem::separator(app)?;
        let hide = PredefinedMenuItem::hide(app, None)?;
        let hide_others = PredefinedMenuItem::hide_others(app, None)?;
        let show_all = PredefinedMenuItem::show_all(app, None)?;
        let sep3 = PredefinedMenuItem::separator(app)?;
        let quit = PredefinedMenuItem::quit(app, Some("Quit VitelGlobal"))?;

        #[cfg(feature = "direct-distribution")]
        let app_sub = {
            let check_upd_mac = MenuItem::with_id(
                app,
                "menu_check_updates",
                "Check for Updates...",
                true,
                None::<&str>,
            )?;
            Submenu::with_items(
                app,
                "VitelGlobal",
                true,
                &[
                    &about_item,
                    &sep1,
                    &check_upd_mac,
                    &open_logs_mac,
                    &services,
                    &sep2,
                    &hide,
                    &hide_others,
                    &show_all,
                    &sep3,
                    &quit,
                ],
            )?
        };
        #[cfg(not(feature = "direct-distribution"))]
        let app_sub = Submenu::with_items(
            app,
            "VitelGlobal",
            true,
            &[
                &about_item,
                &sep1,
                &open_logs_mac,
                &services,
                &sep2,
                &hide,
                &hide_others,
                &show_all,
                &sep3,
                &quit,
            ],
        )?;

        menu.append(&app_sub)?;
    }

    // File menu
    let file_home = MenuItem::with_id(app, "menu_home", "Home", true, Some("CmdOrCtrl+H"))?;
    let file_reload = MenuItem::with_id(app, "menu_reload", "Reload", true, Some("CmdOrCtrl+R"))?;
    let file_force_reload = MenuItem::with_id(
        app,
        "menu_force_reload",
        "Force Reload (Clear Cache)",
        true,
        Some("CmdOrCtrl+Shift+R"),
    )?;
    let file_sep1 = PredefinedMenuItem::separator(app)?;
    let file_hide = MenuItem::with_id(app, "menu_hide", "Minimize to Tray", true, None::<&str>)?;

    #[cfg(not(target_os = "macos"))]
    let file_sub = {
        let file_open_logs = MenuItem::with_id(app, "menu_open_logs", "Open Logs", true, None::<&str>)?;
        let file_sep2 = PredefinedMenuItem::separator(app)?;
        let file_exit = PredefinedMenuItem::quit(app, Some("Exit"))?;

        #[cfg(feature = "direct-distribution")]
        {
            let file_check_upd = MenuItem::with_id(
                app,
                "menu_check_updates",
                "Check for Updates...",
                true,
                None::<&str>,
            )?;
            Submenu::with_items(
                app,
                "File",
                true,
                &[
                    &file_home,
                    &file_reload,
                    &file_force_reload,
                    &file_sep1,
                    &file_check_upd,
                    &file_open_logs,
                    &file_sep2,
                    &file_hide,
                    &file_exit,
                ],
            )?
        }
        #[cfg(not(feature = "direct-distribution"))]
        {
            Submenu::with_items(
                app,
                "File",
                true,
                &[
                    &file_home,
                    &file_reload,
                    &file_force_reload,
                    &file_sep1,
                    &file_open_logs,
                    &file_sep2,
                    &file_hide,
                    &file_exit,
                ],
            )?
        }
    };

    #[cfg(target_os = "macos")]
    let file_sub = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &file_home,
            &file_reload,
            &file_force_reload,
            &file_sep1,
            &file_hide,
        ],
    )?;

    menu.append(&file_sub)?;

    // Edit menu
    let undo = PredefinedMenuItem::undo(app, None)?;
    let redo = PredefinedMenuItem::redo(app, None)?;
    let edit_sep = PredefinedMenuItem::separator(app)?;
    let cut = PredefinedMenuItem::cut(app, None)?;
    let copy = PredefinedMenuItem::copy(app, None)?;
    let paste = PredefinedMenuItem::paste(app, None)?;
    let select_all = PredefinedMenuItem::select_all(app, None)?;
    let edit_sub = Submenu::with_items(
        app,
        "Edit",
        true,
        &[&undo, &redo, &edit_sep, &cut, &copy, &paste, &select_all],
    )?;
    menu.append(&edit_sub)?;

    // View menu
    let view_reload = MenuItem::with_id(app, "menu_view_reload", "Reload", true, None::<&str>)?;
    let view_fullscreen = PredefinedMenuItem::fullscreen(app, None)?;
    let view_sep = PredefinedMenuItem::separator(app)?;
    let view_zoom_in = MenuItem::with_id(app, "menu_zoom_in", "Zoom In", true, Some("CmdOrCtrl+Equal"))?;
    let view_zoom_out = MenuItem::with_id(app, "menu_zoom_out", "Zoom Out", true, Some("CmdOrCtrl+-"))?;
    let view_zoom_reset = MenuItem::with_id(app, "menu_zoom_reset", "Reset Zoom", true, Some("CmdOrCtrl+0"))?;
    let view_sub = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &view_reload,
            &view_fullscreen,
            &view_sep,
            &view_zoom_in,
            &view_zoom_out,
            &view_zoom_reset,
        ],
    )?;
    menu.append(&view_sub)?;

    // Window menu
    let win_min = PredefinedMenuItem::minimize(app, None)?;
    let win_close = PredefinedMenuItem::close_window(app, None)?;
    let window_sub = Submenu::with_items(app, "Window", true, &[&win_min, &win_close])?;
    menu.append(&window_sub)?;

    // Help menu
    let help_website = MenuItem::with_id(app, "menu_help_website", "VitelGlobal Website", true, None::<&str>)?;
    let help_webapp = MenuItem::with_id(app, "menu_help_webapp", "Launch Web App", true, None::<&str>)?;
    let help_logs = MenuItem::with_id(app, "menu_help_logs", "Open Logs", true, None::<&str>)?;
    let help_sub = Submenu::with_items(app, "Help", true, &[&help_website, &help_webapp, &help_logs])?;
    #[cfg(target_os = "windows")]
    help_sub.append(&MenuItem::with_id(
        app, "menu_pin_taskbar", "Pin to taskbar", true, None::<&str>,
    )?)?;
    menu.append(&help_sub)?;

    app.set_menu(menu)?;

    app.on_menu_event(|app, event| match event.id().as_ref() {
        "menu_home" => {
            if let Some(win) = app.get_webview_window("main") {
                if let Ok(url) = HOSTED_APP_URL.parse() {
                    let _ = win.navigate(url);
                }
            }
        }
        "menu_reload" | "menu_view_reload" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.eval("window.location.reload();");
            }
        }
        "menu_force_reload" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.clear_all_browsing_data();
                if let Ok(url) = HOSTED_APP_URL.parse() {
                    let _ = win.navigate(url);
                }
            }
        }
        "menu_open_logs" | "menu_help_logs" => open_logs_dir(app),
        #[cfg(target_os = "windows")]
        "menu_pin_taskbar" => {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || request_taskbar_pin(&handle));
        }
        #[cfg(feature = "direct-distribution")]
        "menu_check_updates" => {
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = crate::services::updater::check_and_notify(&handle).await {
                    log::warn!("Manual update check failed: {err}");
                }
            });
        }
        "menu_hide" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.hide();
            }
        }
        "menu_quit" => app.exit(0),
        "menu_zoom_in" => {
            let next = (ZOOM_PERCENT.load(Ordering::SeqCst) + 10).min(200);
            ZOOM_PERCENT.store(next, Ordering::SeqCst);
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.set_zoom(next as f64 / 100.0);
            }
        }
        "menu_zoom_out" => {
            let next = ZOOM_PERCENT.load(Ordering::SeqCst).saturating_sub(10).max(60);
            ZOOM_PERCENT.store(next, Ordering::SeqCst);
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.set_zoom(next as f64 / 100.0);
            }
        }
        "menu_zoom_reset" => {
            ZOOM_PERCENT.store(100, Ordering::SeqCst);
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.set_zoom(1.0);
            }
        }
        "menu_help_website" => {
            let _ = app.opener().open_url("https://www.vitelglobal.com/", None::<&str>);
        }
        "menu_help_webapp" => {
            let _ = app.opener().open_url(HOSTED_APP_URL, None::<&str>);
        }
        _ => {}
    });

    Ok(())
}
