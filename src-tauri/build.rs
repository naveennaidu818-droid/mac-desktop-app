fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-lib=framework=UserNotifications");
    }
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "get_app_version",
                "send_native_notification",
                "clear_active_call_notification",
                "set_active_call_reminder",
                "take_notification_click",
                "open_external_url",
                "set_autostart",
                "is_autostart_enabled",
                "retry_connection",
                "open_log_directory",
                "set_unread_badge",
                "focus_window",
                "flash_window",
                "bridge_ping",
                "show_incoming_call_popup",
                "hide_incoming_call_popup",
                "respond_incoming_call",
                "get_incoming_call_payload",
                "check_for_updates",
                "store_secure_value",
                "read_secure_value",
                "remove_secure_value",
            ]),
        ),
    )
    .expect("failed to run tauri_build");
}
