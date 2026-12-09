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

#[cfg(target_os = "macos")]
mod macos_un {
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2::{define_class, msg_send, AnyThread};
    use objc2_foundation::{NSObject, NSString};
    use std::sync::{
        atomic::{AtomicU64, Ordering},
        OnceLock,
    };
    use tauri::{AppHandle, Manager};

    static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
    static DELEGATE: OnceLock<Retained<VgNotificationDelegate>> = OnceLock::new();
    static NOTIF_SEQ: AtomicU64 = AtomicU64::new(1);

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "VgNotificationDelegate"]
        #[ivars = ()]
        struct VgNotificationDelegate;

        impl VgNotificationDelegate {
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                _center: &AnyObject,
                _notification: &AnyObject,
                completion_handler: &block2::Block<dyn Fn(usize)>,
            ) {
                // UNNotificationPresentationOptionBadge (1) | Sound (2) | List (8) | Banner (16) = 27
                completion_handler.call((27,));
            }

            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn did_receive_response(
                &self,
                _center: &AnyObject,
                response: &AnyObject,
                completion_handler: &block2::Block<dyn Fn()>,
            ) {
                unsafe {
                    if let Some(app) = APP_HANDLE.get() {
                        crate::services::tray::show_main_window(app);
                        let notification: Option<Retained<AnyObject>> =
                            msg_send![response, notification];
                        if let Some(notif) = notification {
                            let request: Option<Retained<AnyObject>> =
                                msg_send![&*notif, request];
                            if let Some(req) = request {
                                let content: Option<Retained<AnyObject>> =
                                    msg_send![&*req, content];
                                if let Some(cnt) = content {
                                    let user_info: Option<Retained<AnyObject>> =
                                        msg_send![&*cnt, userInfo];
                                    if let Some(info) = user_info {
                                        let key = NSString::from_str("payload");
                                        let val: Option<Retained<NSString>> =
                                            msg_send![&*info, objectForKey: &*key];
                                        if let Some(payload_ns) = val {
                                            let payload_str = payload_ns.to_string();
                                            if let Some(main_win) =
                                                app.get_webview_window("main")
                                            {
                                                let js = format!(
                                                    "window.__vgDispatchNotificationClick && window.__vgDispatchNotificationClick({payload_str});"
                                                );
                                                let _ = main_win.eval(&js);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                completion_handler.call(());
            }
        }
    );

    impl VgNotificationDelegate {
        fn new() -> Retained<Self> {
            unsafe { msg_send![Self::alloc(), init] }
        }
    }

    pub fn setup(app: &AppHandle) {
        let _ = APP_HANDLE.set(app.clone());
        unsafe {
            let Some(center_cls) = AnyClass::get(c"UNUserNotificationCenter") else {
                log::warn!("UNUserNotificationCenter class unavailable");
                return;
            };
            let center: Option<Retained<AnyObject>> =
                msg_send![center_cls, currentNotificationCenter];
            let Some(center) = center else {
                log::warn!("UNUserNotificationCenter.currentNotificationCenter returned nil");
                return;
            };

            let delegate = DELEGATE.get_or_init(VgNotificationDelegate::new);
            let _: () = msg_send![&*center, setDelegate: &**delegate];

            // UNAuthorizationOptionBadge (1) | Sound (2) | Alert (4) = 7
            let handler = RcBlock::new(|granted: Bool, err: *mut AnyObject| {
                if granted.as_bool() {
                    log::info!("macOS UNUserNotificationCenter authorization granted");
                } else {
                    log::warn!(
                        "macOS UNUserNotificationCenter authorization denied (err={:?})",
                        !err.is_null()
                    );
                }
            });
            let _: () = msg_send![
                &*center,
                requestAuthorizationWithOptions: 7usize,
                completionHandler: &*handler
            ];
        }
    }

    pub fn send(title: &str, body: &str, payload_json: Option<&str>) -> Result<(), String> {
        unsafe {
            let center_cls = AnyClass::get(c"UNUserNotificationCenter")
                .ok_or_else(|| "UNUserNotificationCenter unavailable".to_string())?;
            let center: Option<Retained<AnyObject>> =
                msg_send![center_cls, currentNotificationCenter];
            let center = center
                .ok_or_else(|| "UNUserNotificationCenter.currentNotificationCenter nil".to_string())?;

            let content_cls = AnyClass::get(c"UNMutableNotificationContent")
                .ok_or_else(|| "UNMutableNotificationContent unavailable".to_string())?;
            let content: Retained<AnyObject> = msg_send![content_cls, new];

            let title_ns = NSString::from_str(title);
            let body_ns = NSString::from_str(body);
            let _: () = msg_send![&*content, setTitle: &*title_ns];
            let _: () = msg_send![&*content, setBody: &*body_ns];

            if let Some(sound_cls) = AnyClass::get(c"UNNotificationSound") {
                let default_sound: Option<Retained<AnyObject>> =
                    msg_send![sound_cls, defaultSound];
                if let Some(sound) = default_sound {
                    let _: () = msg_send![&*content, setSound: &*sound];
                }
            }

            if let Some(raw_payload) = payload_json {
                if let Some(dict_cls) = AnyClass::get(c"NSDictionary") {
                    let key_ns = NSString::from_str("payload");
                    let val_ns = NSString::from_str(raw_payload);
                    let dict: Retained<AnyObject> = msg_send![
                        dict_cls,
                        dictionaryWithObject: &*val_ns,
                        forKey: &*key_ns
                    ];
                    let _: () = msg_send![&*content, setUserInfo: &*dict];
                }
            }

            let seq = NOTIF_SEQ.fetch_add(1, Ordering::Relaxed);
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let req_id = NSString::from_str(&format!("vg-{ts}-{seq}"));

            let req_cls = AnyClass::get(c"UNNotificationRequest")
                .ok_or_else(|| "UNNotificationRequest unavailable".to_string())?;
            let nil_trigger: *const AnyObject = std::ptr::null();
            let request: Retained<AnyObject> = msg_send![
                req_cls,
                requestWithIdentifier: &*req_id,
                content: &*content,
                trigger: nil_trigger
            ];

            let completion = RcBlock::new(|err: *mut AnyObject| {
                if !err.is_null() {
                    log::error!("macOS UNUserNotificationCenter addNotificationRequest failed");
                }
            });
            let _: () = msg_send![
                &*center,
                addNotificationRequest: &*request,
                withCompletionHandler: &*completion
            ];
            Ok(())
        }
    }
}

#[cfg(target_os = "macos")]
static APP_NAP_DISABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "macos")]
pub fn prevent_macos_app_nap() {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::AnyClass;
    use objc2_foundation::{NSObject, NSString};
    use std::sync::atomic::Ordering;

    if APP_NAP_DISABLED.swap(true, Ordering::SeqCst) {
        return;
    }
    unsafe {
        let Some(proc_cls) = AnyClass::get(c"NSProcessInfo") else {
            return;
        };
        let proc_info: Option<Retained<NSObject>> = msg_send![proc_cls, processInfo];
        let Some(proc_info) = proc_info else {
            return;
        };
        // NSActivityUserInitiatedAllowingIdleSystemSleep (0x00EFFFFF) disables App Nap
        // so SIP/WebRTC WebSocket keep-alives and incoming call signaling stay responsive.
        let options: u64 = 0x00EF_FFFF;
        let reason = NSString::from_str("Keep SIP/WebRTC call signaling and notifications active");
        let token: Option<Retained<NSObject>> = msg_send![
            &*proc_info,
            beginActivityWithOptions: options,
            reason: &*reason
        ];
        if let Some(tok) = token {
            // Keep the activity token retained for the entire process lifetime.
            std::mem::forget(tok);
            log::info!("macOS App Nap disabled for background SIP/WebRTC signaling");
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn prevent_macos_app_nap() {}

#[cfg(target_os = "macos")]
pub fn setup_macos_notifications(app: &tauri::AppHandle) {
    macos_un::setup(app);
}

#[cfg(not(target_os = "macos"))]
pub fn setup_macos_notifications(_app: &tauri::AppHandle) {}

#[cfg(target_os = "macos")]
pub fn send_macos_notification(
    title: &str,
    body: &str,
    payload_json: Option<&str>,
) -> Result<(), String> {
    macos_un::send(title, body, payload_json)
}
