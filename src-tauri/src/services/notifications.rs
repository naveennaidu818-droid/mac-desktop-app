use serde_json::{json, Value};
use std::{collections::VecDeque, sync::Mutex};
use tauri::{AppHandle, Manager, Runtime};
use url::Url;

#[derive(Default)]
pub struct NotificationClicks(pub Mutex<VecDeque<Value>>);

#[derive(serde::Deserialize)]
pub struct ActiveCallReminder {
    pub title: String,
    pub body: String,
    pub tag: String,
    #[serde(skip)]
    presented: bool,
}

#[derive(Default)]
pub struct ActiveCallReminderState(Mutex<Option<ActiveCallReminder>>);

pub fn set_active_call_reminder<R: Runtime>(app: &AppHandle<R>, mut next: Option<ActiveCallReminder>) {
    let state = app.state::<ActiveCallReminderState>();
    let Ok(mut pending) = state.0.lock() else { return };
    if let Some(previous) = pending.as_ref() {
        if let Some(same_call) = next.as_mut().filter(|call| call.tag == previous.tag) {
            same_call.presented = previous.presented;
        } else if previous.presented {
            clear_active_call_tag(&previous.tag);
        }
    }
    *pending = next;
}

pub fn show_tray_active_call<R: Runtime>(app: &AppHandle<R>) -> bool {
    let state = app.state::<ActiveCallReminderState>();
    let Ok(mut pending) = state.0.lock() else { return false };
    let Some(call) = pending.as_mut() else { return false };
    if call.presented {
        return true;
    }
    let payload = json!({ "type": "active-call", "screen": "/calls", "data": { "notificationTag": call.tag } });
    #[cfg(target_os = "windows")]
    { call.presented = send_windows_notification(&call.title, &call.body, &payload).unwrap_or(false); }
    #[cfg(target_os = "macos")]
    { call.presented = send_macos_notification(&call.title, &call.body, Some(&payload.to_string())).is_ok(); }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let _ = payload;
    if call.presented { clear_background_reminder(); }
    call.presented
}

pub fn clear_tray_active_call<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<ActiveCallReminderState>();
    if let Ok(mut pending) = state.0.lock() {
        if let Some(call) = pending.as_mut().filter(|call| call.presented) {
            clear_active_call_tag(&call.tag);
            call.presented = false;
        }
    };
}

fn clear_active_call_tag(_tag: &str) {
    #[cfg(target_os = "windows")]
    let _ = clear_windows_active_call_notification(_tag);
    #[cfg(target_os = "macos")]
    clear_macos_active_call_notification(_tag);
}

pub const ACTIVE_CALL_NOTIFICATION_URL: &str = "vitelglobal://notification/active-call";
pub const BACKGROUND_REMINDER_URL: &str = "vitelglobal://notification/background";
pub const INCOMING_CALL_NOTIFICATION_URL: &str = "vitelglobal://notification/incoming-call";
pub const INCOMING_CALL_ACTION_PREFIX: &str = "vitelglobal://notification/incoming-call/";

#[cfg(any(target_os = "windows", target_os = "macos"))]
const BACKGROUND_REMINDER_TAG: &str = "vg-background";
#[cfg(any(target_os = "windows", target_os = "macos"))]
const INCOMING_CALL_TAG: &str = "vg-incoming-call";

pub fn show_incoming_call_notification(
    _title: &str,
    _body: &str,
    _action_token: uuid::Uuid,
    _on_error: impl Fn() + 'static,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let payload = json!({ "type": "incoming-call", "actionToken": _action_token.to_string() });
        return match send_windows_notification(_title, _body, &payload) {
            Ok(true) => Ok(()),
            Ok(false) => Err("Windows notifications are disabled for VitelGlobal".into()),
            Err(error) => Err(error),
        };
    }
    #[cfg(target_os = "macos")]
    return macos_un::send_with_error_handler(_title, _body, Some(r#"{"type":"incoming-call","screen":"/calls"}"#), _on_error);
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    Err("Incoming call system notifications are unavailable on this platform".into())
}

pub fn clear_incoming_call_notification() {
    #[cfg(target_os = "windows")]
    let _ = remove_windows_notification(INCOMING_CALL_TAG, INCOMING_CALL_TAG);
    #[cfg(target_os = "macos")]
    macos_un::clear(INCOMING_CALL_TAG);
}

pub fn show_background_reminder<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let title = "Desktop app running in the background";
    let body = "Select this notification to return to VitelGlobal.";
    #[cfg(target_os = "windows")]
    if send_windows_notification(title, body, &json!({ "type": "background-reminder" })).unwrap_or(false) {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if macos_un::send(title, body, Some(r#"{"type":"background-reminder"}"#)).is_ok() {
        return Ok(());
    }
    use tauri_plugin_notification::NotificationExt;
    app.notification().builder().title(title).body(body).show().map_err(|err| err.to_string())
}

pub fn clear_background_reminder() {
    #[cfg(target_os = "windows")]
    let _ = remove_windows_notification(BACKGROUND_REMINDER_TAG, BACKGROUND_REMINDER_TAG);
    #[cfg(target_os = "macos")]
    macos_un::clear(BACKGROUND_REMINDER_TAG);
}

pub fn open_notification<R: Runtime>(app: &AppHandle<R>, payload: Value) {
    if payload["type"].as_str() == Some("background-reminder") {
        crate::services::tray::show_main_window(app);
        return;
    }
    {
        let state = app.state::<NotificationClicks>();
        let Ok(mut pending) = state.0.lock() else { return };
        if pending.len() >= 32 {
            pending.pop_front();
        }
        pending.push_back(payload);
    }
    crate::services::tray::show_main_window(app);
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.eval("window.__vgReadNotificationClicks?.()");
    }
}

#[cfg(any(target_os = "windows", test))]
fn sms_activation_url(payload: &Value) -> Option<Url> {
    if payload.get("type")?.as_str()? != "sms" {
        return None;
    }
    let data = payload.get("data")?;
    let peer = data.get("peerNumber").or_else(|| data.get("conversationId"))?.as_str()?;
    if peer.is_empty() || peer.len() > 128 {
        return None;
    }
    let mut url = Url::parse("vitelglobal://notification/sms").ok()?;
    url.query_pairs_mut().append_pair("conversationId", peer);
    if let Some(message) = data.get("messageId").and_then(Value::as_str) {
        if !message.is_empty() && message.len() <= 256 {
            url.query_pairs_mut().append_pair("messageId", message);
        }
    }
    Some(url)
}

pub fn sms_click_from_url(raw: &str) -> Option<Value> {
    let url = Url::parse(raw).ok()?;
    if url.scheme() != "vitelglobal" || url.host_str() != Some("notification")
        || url.path() != "/sms" || url.port().is_some() || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    sms_click_from_query(&url)
}

pub fn sms_click_from_hosted_url(url: &Url) -> Option<Value> {
    let hosted = Url::parse(crate::security::policy::HOSTED_APP_URL).ok()?;
    if url.origin() != hosted.origin() || url.path() != "/sms" {
        return None;
    }
    sms_click_from_query(url)
}

fn sms_click_from_query(url: &Url) -> Option<Value> {
    let peer = url.query_pairs().find(|(name, _)| name == "conversationId")?.1;
    if peer.is_empty() || peer.len() > 128 {
        return None;
    }
    let message = url.query_pairs()
        .find(|(name, value)| name == "messageId" && !value.is_empty() && value.len() <= 256)
        .map(|(_, value)| value);
    Some(json!({
        "type": "sms", "screen": "/sms",
        "data": { "conversationId": peer, "peerNumber": peer, "messageId": message }
    }))
}

#[cfg(target_os = "windows")]
const WINDOWS_AUMID: &str = "com.vitelglobal.desktop";
#[cfg(target_os = "windows")]
static WINDOWS_TOAST_ICON: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub(crate) fn active_call_tag(tag: &str) -> Option<&str> {
    tag.strip_prefix("vitelglobal-active-call-").filter(|id| {
        id.len() == 36 && id.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
    })
}

#[cfg(target_os = "windows")]
const WINDOWS_ACTIVE_CALL_GROUP: &str = "active-call";

#[cfg(target_os = "windows")]
pub fn send_windows_notification(title: &str, body: &str, payload: &Value) -> Result<bool, String> {
    use windows::{
        core::HSTRING,
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{NotificationSetting, ToastNotification, ToastNotificationManager},
    };

    let active_call = payload["type"].as_str() == Some("active-call");
    let incoming_call = payload["type"].as_str() == Some("incoming-call");
    let (url, identity) = if active_call {
        let tag = payload["data"]["notificationTag"].as_str().and_then(active_call_tag)
            .ok_or_else(|| "Invalid active call notification tag".to_string())?;
        (ACTIVE_CALL_NOTIFICATION_URL.to_string(), Some((&tag[..16], WINDOWS_ACTIVE_CALL_GROUP)))
    } else if incoming_call {
        (INCOMING_CALL_NOTIFICATION_URL.to_string(), Some((INCOMING_CALL_TAG, INCOMING_CALL_TAG)))
    } else if payload["type"].as_str() == Some("background-reminder") {
        (BACKGROUND_REMINDER_URL.to_string(), Some((BACKGROUND_REMINDER_TAG, BACKGROUND_REMINDER_TAG)))
    } else if let Some(url) = sms_activation_url(payload) {
        (url.to_string(), None)
    } else {
        return Ok(false);
    };
    fn xml_escape(text: &str) -> String {
        text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
    }
    let audio = if identity.is_some() { r#"<audio silent="true"/>"# } else { "" };
    let (scenario, actions) = if incoming_call {
        let token = payload["actionToken"].as_str().and_then(|raw| uuid::Uuid::parse_str(raw).ok())
            .ok_or_else(|| "Missing incoming call action token".to_string())?;
        (r#" scenario="incomingCall" useButtonStyle="true""#, format!(
            r#"<actions><action content="Answer" arguments="{INCOMING_CALL_ACTION_PREFIX}answer/{token}" activationType="protocol" hint-buttonStyle="Success"/><action content="Decline" arguments="{INCOMING_CALL_ACTION_PREFIX}decline/{token}" activationType="protocol" hint-buttonStyle="Critical"/></actions>"#,
        ))
    } else if active_call {
        (r#" scenario="reminder""#, r#"<actions><action content="Close" arguments="dismiss" activationType="system"/></actions>"#.into())
    } else {
        ("", String::new())
    };
    let icon = WINDOWS_TOAST_ICON.get().map(|url| {
        format!(r#"<image placement="appLogoOverride" src="{}" alt="VitelGlobal"/>"#, xml_escape(url))
    }).unwrap_or_default();
    let xml = format!(
        r#"<toast activationType="protocol" launch="{}"{}><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text>{}</binding></visual>{}{}</toast>"#,
        xml_escape(&url), scenario, xml_escape(title), xml_escape(body), icon, actions, audio
    );
    let result = (|| -> windows::core::Result<bool> {
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(WINDOWS_AUMID))?;
        if incoming_call && notifier.Setting()? != NotificationSetting::Enabled {
            return Ok(false);
        }
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(xml))?;
        let toast = ToastNotification::CreateToastNotification(&document)?;
        if let Some((tag, group)) = identity {
            toast.SetTag(&HSTRING::from(tag))?;
            toast.SetGroup(&HSTRING::from(group))?;
        }
        notifier.Show(&toast)?;
        Ok(true)
    })();
    result.map_err(|err| err.to_string())
}

#[cfg(target_os = "windows")]
pub fn clear_windows_active_call_notification(tag: &str) -> Result<(), String> {
    let Some(tag) = active_call_tag(tag) else { return Ok(()) };
    remove_windows_notification(&tag[..16], WINDOWS_ACTIVE_CALL_GROUP)
}

#[cfg(target_os = "windows")]
fn remove_windows_notification(tag: &str, group: &str) -> Result<(), String> {
    use windows::{core::HSTRING, UI::Notifications::ToastNotificationManager};
    ToastNotificationManager::History().and_then(|history| history.RemoveGroupedTagWithId(
        &HSTRING::from(tag),
        &HSTRING::from(group),
        &HSTRING::from(WINDOWS_AUMID),
    )).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sms_toast_activation_preserves_sender_and_exact_message_id() {
        let payload = json!({
            "type": "sms",
            "data": { "peerNumber": "+17324443154", "messageId": "sms:1&a=b/2" }
        });
        let url = sms_activation_url(&payload).unwrap();
        let click = sms_click_from_url(url.as_str()).unwrap();
        assert_eq!(click["data"]["conversationId"], "+17324443154");
        assert_eq!(click["data"]["messageId"], "sms:1&a=b/2");
    }

    #[test]
    fn sms_activation_only_handles_its_own_scheme_and_route() {
        assert!(sms_click_from_url("https://notification/sms?conversationId=123").is_none());
        assert!(sms_click_from_url("vitelglobal://notification/sms?messageId=123").is_none());
        assert!(sms_click_from_url("vitelglobal://notification/chat?conversationId=123").is_none());
        let click = sms_click_from_url("vitelglobal://notification/sms?conversationId=123").unwrap();
        assert!(click["data"]["messageId"].is_null());
    }

    #[test]
    fn sms_service_worker_window_opens_in_the_main_webview() {
        let target = Url::parse("https://desktop.vitelglobal.com/sms?conversationId=%2B123&messageId=42").unwrap();
        let click = sms_click_from_hosted_url(&target).unwrap();
        assert_eq!(click["data"]["conversationId"], "+123");
        assert_eq!(click["data"]["messageId"], "42");
        let external = Url::parse("https://example.com/sms?conversationId=123").unwrap();
        assert!(sms_click_from_hosted_url(&external).is_none());
    }
}

/// Registers the application's AppUserModelID (`com.vitelglobal.desktop`) in HKCU
/// so Windows 10/11 Toast Notifications work reliably for both portable and installed EXEs.
#[cfg(target_os = "windows")]
pub fn ensure_windows_aumid<R: Runtime>(app: &AppHandle<R>) {
    let icon_path = app.path().app_local_data_dir().ok().and_then(|folder| {
        std::fs::create_dir_all(&folder).ok()?;
        let path = folder.join("notification-icon.png");
        let bytes = include_bytes!("../../icons/64x64.png");
        if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
            std::fs::write(&path, bytes).ok()?;
        }
        if let Ok(url) = Url::from_file_path(&path) {
            let _ = WINDOWS_TOAST_ICON.set(url.to_string());
        }
        Some(path)
    });
    let key_path = format!(r"Software\Classes\AppUserModelId\{WINDOWS_AUMID}");
    match windows_registry::CURRENT_USER.create(key_path.as_str()) {
        Ok(key) => {
            if let Err(err) = key.set_string("DisplayName", "VitelGlobal Desktop") {
                log::warn!("Failed to set AUMID DisplayName: {err}");
            }
            if let Some(path) = icon_path.or_else(|| std::env::current_exe().ok()) {
                let _ = key.set_string("IconUri", path.to_string_lossy().as_ref());
            }
            log::info!("Registered Windows AppUserModelId: com.vitelglobal.desktop");
        }
        Err(err) => {
            log::warn!("Failed to register Windows AppUserModelId: {err}");
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn ensure_windows_aumid<R: Runtime>(_app: &AppHandle<R>) {}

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
    use tauri::AppHandle;

    static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
    static DELEGATE: OnceLock<Retained<VgNotificationDelegate>> = OnceLock::new();
    static NOTIF_SEQ: AtomicU64 = AtomicU64::new(1);

    pub fn clear(tag: &str) {
        unsafe {
            let (Some(center_cls), Some(array_cls)) = (
                AnyClass::get(c"UNUserNotificationCenter"),
                AnyClass::get(c"NSArray"),
            ) else {
                return;
            };
            let center: Option<Retained<AnyObject>> = msg_send![center_cls, currentNotificationCenter];
            if let Some(center) = center {
                let id = NSString::from_str(tag);
                let ids: Retained<AnyObject> = msg_send![array_cls, arrayWithObject: &*id];
                let _: () = msg_send![&*center, removePendingNotificationRequestsWithIdentifiers: &*ids];
                let _: () = msg_send![&*center, removeDeliveredNotificationsWithIdentifiers: &*ids];
            }
        }
    }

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
                                            if let Ok(payload) = serde_json::from_str(&payload_ns.to_string()) {
                                                super::open_notification(app, payload);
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
        send_with_error_handler(title, body, payload_json, || {})
    }

    pub fn send_with_error_handler(
        title: &str,
        body: &str,
        payload_json: Option<&str>,
        on_error: impl Fn() + 'static,
    ) -> Result<(), String> {
        let payload = payload_json.and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok());
        let active_call_tag = payload.as_ref().and_then(|value| {
            (value["type"].as_str() == Some("active-call"))
                .then(|| value["data"]["notificationTag"].as_str())
                .flatten()
                .filter(|tag| super::active_call_tag(tag).is_some())
        });
        let tag = match payload.as_ref().and_then(|value| value["type"].as_str()) {
            Some("background-reminder") => Some(super::BACKGROUND_REMINDER_TAG),
            Some("incoming-call") => Some(super::INCOMING_CALL_TAG),
            _ => active_call_tag,
        };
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

            if let Some(sound_cls) = AnyClass::get(c"UNNotificationSound").filter(|_| tag.is_none()) {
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
            let generated_id = format!("vg-{ts}-{seq}");
            let req_id = NSString::from_str(tag.unwrap_or(&generated_id));

            let req_cls = AnyClass::get(c"UNNotificationRequest")
                .ok_or_else(|| "UNNotificationRequest unavailable".to_string())?;
            let nil_trigger: *const AnyObject = std::ptr::null();
            let request: Retained<AnyObject> = msg_send![
                req_cls,
                requestWithIdentifier: &*req_id,
                content: &*content,
                trigger: nil_trigger
            ];

            let completion = RcBlock::new(move |err: *mut AnyObject| {
                if !err.is_null() {
                    log::error!("macOS UNUserNotificationCenter addNotificationRequest failed");
                    on_error();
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

#[cfg(target_os = "macos")]
pub fn clear_macos_active_call_notification(tag: &str) {
    if active_call_tag(tag).is_some() {
        macos_un::clear(tag);
    }
}
