use tauri::{AppHandle, Emitter, Runtime};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::services::tray::show_main_window;

/// Registers non-fatal global keyboard shortcuts for quick window focus and call mute.
pub fn setup_global_shortcuts<R: Runtime>(app: &AppHandle<R>) {
    #[cfg(target_os = "macos")]
    let (focus_shortcut, mute_shortcut) = (
        Shortcut::new(Some(Modifiers::SUPER | Modifiers::SHIFT), Code::KeyV),
        Shortcut::new(Some(Modifiers::SUPER | Modifiers::SHIFT), Code::KeyM),
    );
    #[cfg(not(target_os = "macos"))]
    let (focus_shortcut, mute_shortcut) = (
        Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyV),
        Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyM),
    );

    let app_handle = app.clone();
    if let Err(err) = app.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(move |app, shortcut, event| {
                if event.state() != ShortcutState::Pressed {
                    return;
                }
                if shortcut == &focus_shortcut {
                    show_main_window(app);
                } else if shortcut == &mute_shortcut {
                    let _ = app.emit("vitelglobal://shortcut-toggle-mute", ());
                }
            })
            .build(),
    ) {
        log::warn!("Failed to initialize global shortcut plugin: {err}");
        return;
    }

    for (label, sc) in [("focus", focus_shortcut), ("mute", mute_shortcut)] {
        if let Err(err) = app_handle.global_shortcut().register(sc) {
            log::warn!("Could not register global {label} shortcut: {err}");
        }
    }
}
