/// Registers the application's AppUserModelID (`com.vitelglobal.desktop`) in HKCU
/// so Windows 10/11 Toast Notifications work reliably for both portable and installed EXEs.
#[cfg(target_os = "windows")]
pub fn ensure_windows_aumid() {
    let key_path = r"Software\Classes\AppUserModelId\com.vitelglobal.desktop";
    match windows_registry::CURRENT_USER.create(key_path) {
        Ok(key) => {
            if let Err(err) = key.set_string("DisplayName", "VitelGlobal Desktop") {
                log::warn!("Failed to set AUMID DisplayName: {err}");
            }
            if let Ok(exe_path) = std::env::current_exe() {
                let _ = key.set_string("IconUri", exe_path.to_string_lossy().as_ref());
            }
            log::info!("Registered Windows AppUserModelId: com.vitelglobal.desktop");
        }
        Err(err) => {
            log::warn!("Failed to register Windows AppUserModelId: {err}");
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn ensure_windows_aumid() {}
