pub mod commands;
pub mod security;
pub mod services;

use tauri::{
    webview::NewWindowResponse, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

use crate::{
    security::policy::{classify_navigation, NavigationDecision, HOSTED_APP_URL},
    services::{
        connectivity::is_hosted_app_reachable,
        deep_link::{handle_deep_link_urls, setup_deep_links},
        shortcuts::setup_global_shortcuts,
        tray::{setup_tray, show_main_window},
    },
};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(if cfg!(debug_assertions) {
                    log::LevelFilter::Debug
                } else {
                    log::LevelFilter::Info
                })
                .build(),
        )
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            show_main_window(app);
            let deep_links: Vec<String> = args
                .into_iter()
                .filter(|arg| arg.starts_with("vitelglobal://"))
                .collect();
            if !deep_links.is_empty() {
                handle_deep_link_urls(app, &deep_links);
            }
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_denylist(&["incoming-call"])
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_store::Builder::default().build());

    #[cfg(feature = "direct-distribution")]
    {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }

    builder
        .invoke_handler(tauri::generate_handler![
            commands::desktop::get_app_version,
            commands::desktop::send_native_notification,
            commands::desktop::open_external_url,
            commands::desktop::set_autostart,
            commands::desktop::is_autostart_enabled,
            commands::desktop::retry_connection,
            commands::desktop::open_log_directory,
            commands::desktop::set_unread_badge,
            commands::desktop::focus_window,
            commands::desktop::flash_window,
            commands::desktop::bridge_ping,
            commands::desktop::show_incoming_call_popup,
            commands::desktop::hide_incoming_call_popup,
            commands::desktop::respond_incoming_call,
            commands::desktop::get_incoming_call_payload,
            commands::desktop::check_for_updates,
            commands::security_bridge::store_secure_value,
            commands::security_bridge::read_secure_value,
            commands::security_bridge::remove_secure_value,
        ])
        .setup(|app| {
            let app_handle = app.handle().clone();

            services::notifications::ensure_windows_aumid();
            setup_tray(&app_handle)?;
            setup_global_shortcuts(&app_handle);
            setup_deep_links(&app_handle);

            // Handle OS notification clicks (Chat, SMS, Voicemails, Meetings, Missed Calls)
            // so clicking a toast restores the window and redirects straight to that module.
            let notif_app = app_handle.clone();
            let _ = app_handle.notification().on_action(move |event| {
                log::info!("Native notification action: {}", event.action_id());
                show_main_window(&notif_app);
                if let Some(payload) = event
                    .notification()
                    .and_then(|n| n.extra().get("payload"))
                {
                    if let Some(main_win) = notif_app.get_webview_window("main") {
                        let js = format!(
                            "window.__vgDispatchNotificationClick && window.__vgDispatchNotificationClick({payload});"
                        );
                        let _ = main_win.eval(&js);
                    }
                }
            });

            let hosted_url: url::Url = HOSTED_APP_URL
                .parse()
                .expect("HOSTED_APP_URL must be a valid URL");

            let nav_app = app_handle.clone();
            let popup_app = app_handle.clone();

            let main_window = WebviewWindowBuilder::new(
                app,
                "main",
                WebviewUrl::External(hosted_url),
            )
            .title("VitelGlobal Desktop")
            .inner_size(1280.0, 820.0)
            .min_inner_size(900.0, 620.0)
            .resizable(true)
            .center()
            .additional_browser_args(
                "--autoplay-policy=no-user-gesture-required \
                 --disable-background-timer-throttling \
                 --disable-renderer-backgrounding \
                 --disable-backgrounding-occluded-windows",
            )
            .initialization_script(r#"
              (function() {
                if (window.__vgDesktopBridgeInit) return;
                window.__vgDesktopBridgeInit = true;

                var tauriInvoke = function(cmd, args) {
                  try {
                    var invoker =
                      (window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke) ||
                      (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke);
                    if (invoker) {
                      return invoker(cmd, args || {}).catch(function(err) {
                        console.warn("[VitelGlobalBridge] invoke failed:", cmd, err);
                        throw err;
                      });
                    }
                  } catch (err) {
                    console.warn("[VitelGlobalBridge] invoke error:", cmd, err);
                    return Promise.reject(err);
                  }
                  return Promise.reject(new Error("Tauri invoker unavailable"));
                };

                var lastSentBadge = -1;
                var hasExplicitBadge = false;
                var sendBadge = function(count, fromExplicitApi) {
                  var n = Math.max(0, Math.min(9999, Number(count) || 0));
                  if (fromExplicitApi) {
                    hasExplicitBadge = true;
                  }
                  if (n !== 0 && n === lastSentBadge) return Promise.resolve();
                  if (n === 0 && !fromExplicitApi && lastSentBadge === 0) return Promise.resolve();
                  lastSentBadge = n;
                  return tauriInvoke("set_unread_badge", { count: n }).catch(function() {});
                };

                var sendNotify = function(title, body, payloadObj) {
                  var rawTitle = String(title || "").trim();
                  var t = (rawTitle || "VitelGlobal Desktop").slice(0, 120);
                  var b = String(body || "").slice(0, 500);
                  var pJson = payloadObj ? JSON.stringify(payloadObj) : null;
                  return tauriInvoke("send_native_notification", { title: t, body: b, payloadJson: pJson });
                };

                var isIncomingCallType = function(type, title, data) {
                  var t = String(type || "").trim().toLowerCase();
                  var dt = String((data && data.type) || "").trim().toLowerCase();
                  if (
                    t === "incoming-call" || t === "call" || t === "ringing" ||
                    t.indexOf("incoming-call") === 0 || t.indexOf("ringing") === 0 ||
                    dt === "incoming-call" || dt === "ringing"
                  ) return true;
                  var tl = String(title || "").toLowerCase();
                  return tl.indexOf("incoming") !== -1 && tl.indexOf("call") !== -1;
                };
                var isCallEndedType = function(type, data) {
                  var t = String(type || "").trim().toLowerCase();
                  var dt = String((data && data.type) || "").trim().toLowerCase();
                  return (
                    t === "missed-call" || t === "call-ended" || t === "ended" ||
                    t.indexOf("missed-call") === 0 || dt === "missed-call" || dt === "call-ended"
                  );
                };
                var showIncomingPopup = function(title, body, dataObj) {
                  tauriInvoke("flash_window", { flash: true }).catch(function(){});
                  tauriInvoke("show_incoming_call_popup", {
                    title: String(title || "Incoming Audio Call"),
                    body: String(body || ""),
                    dataJson: JSON.stringify(dataObj || {})
                  }).catch(function(){});
                };
                var hideIncomingPopup = function() {
                  tauriInvoke("hide_incoming_call_popup").catch(function(){});
                  tauriInvoke("flash_window", { flash: false }).catch(function(){});
                };

                // 1. Provide complete window.vitelDesktop bridge expected by the hosted VitelGlobal app
                if (!window.vitelDesktop) {
                  var notifyClickCbs = [];
                  var notifyActionCbs = [];
                  var winActivatedCbs = [];
                  var pendingClick = null;
                  window.addEventListener("focus", function() {
                    winActivatedCbs.forEach(function(cb) { try { cb(); } catch (_) {} });
                  });

                  window.vitelDesktop = {
                    getInfo: function() {
                      return tauriInvoke("get_app_version", {}).then(function(ver) {
                        return { version: ver || "1.0.0", platform: navigator.platform || "", isDesktop: true, shell: "tauri" };
                      });
                    },
                    openLogs: function() {
                      return tauriInvoke("open_log_directory", {}).catch(function(){});
                    },
                    home: function() {
                      window.location.href = "https://desktop.officemeetings.net";
                      return Promise.resolve();
                    },
                    setBadgeCount: function(count) {
                      return sendBadge(count, true);
                    },
                    notify: function(opts) {
                      var o = opts || {};
                      var title = String(o.title || "VitelGlobal Desktop");
                      var body = String(o.body || "");
                      var payload = {
                        type: o.type || null,
                        screen: o.screen || null,
                        data: o.data || {}
                      };
                      var isCall = isIncomingCallType(o.type, title, o.data);
                      if (isCall) {
                        showIncomingPopup(title, body, o.data || {});
                      } else if (isCallEndedType(o.type, o.data)) {
                        hideIncomingPopup();
                      }
                      var isMac = /Mac|Macintosh/i.test(navigator.userAgent || "");
                      if (isMac) {
                        return sendNotify(title, body, payload).then(
                          function() { return true; },
                          function() { return false; }
                        );
                      }
                      // On Windows, let notificationPlatformBridge proceed to WebView2's native
                      // ServiceWorker / Browser Notification API so Windows Action Center toasts
                      // and Answer/Decline/Open action buttons render cleanly without silent drops.
                      return Promise.resolve(false);
                    },
                    flashFrame: function(flag) {
                      return tauriInvoke("flash_window", { flash: !!flag }).catch(function(){});
                    },
                    focus: function() {
                      return tauriInvoke("focus_window", {}).catch(function(){});
                    },
                    restore: function() {
                      return tauriInvoke("focus_window", {}).catch(function(){});
                    },
                    reload: function() {
                      window.location.reload();
                    },
                    setCallActive: function(active) {
                      if (!active) {
                        hideIncomingPopup();
                      }
                      return Promise.resolve();
                    },
                    clearNotifications: function(type) {
                      var t = String(type || "").trim().toLowerCase();
                      if (!t || t === "incoming-call" || t === "call" || t === "ringing") {
                        hideIncomingPopup();
                      }
                      return Promise.resolve();
                    },
                    getPendingNotificationClick: function() {
                      var p = pendingClick;
                      pendingClick = null;
                      return Promise.resolve(p);
                    },
                    onNotificationClick: function(cb) {
                      if (typeof cb === "function") notifyClickCbs.push(cb);
                      return function() {
                        notifyClickCbs = notifyClickCbs.filter(function(fn) { return fn !== cb; });
                      };
                    },
                    onNotificationAction: function(cb) {
                      if (typeof cb === "function") notifyActionCbs.push(cb);
                      return function() {
                        notifyActionCbs = notifyActionCbs.filter(function(fn) { return fn !== cb; });
                      };
                    },
                    onWindowActivated: function(cb) {
                      if (typeof cb === "function") winActivatedCbs.push(cb);
                      return function() {
                        winActivatedCbs = winActivatedCbs.filter(function(fn) { return fn !== cb; });
                      };
                    },
                    onUpdateProgress: function() { return function() {}; },
                    onUpdateStatus: function() { return function() {}; },
                    quitAndInstall: function() { return Promise.resolve(); },
                    clearAllData: function() { return Promise.resolve(); },
                    clearPortalCookies: function() { return Promise.resolve(); }
                  };
                }

                // 2. Ensure Browser Notification API works reliably in WebView2 / WKWebView
                try {
                  var NativeNotification = window.Notification;
                  var VgNotification = function(title, options) {
                    var opts = options || {};
                    this.title = String(title || "");
                    this.body = String(opts.body || "");
                    this.onclick = null;
                    this.onclose = null;
                    this.onerror = null;
                    this.onshow = null;
                    this._isIncomingCall = isIncomingCallType(opts.type || opts.tag, this.title, opts.data);
                    var notifPayload = {
                      type: opts.type || opts.tag || (this._isIncomingCall ? "incoming-call" : null),
                      screen: opts.data && opts.data.screen ? opts.data.screen : null,
                      data: opts.data || {}
                    };
                    if (this._isIncomingCall) {
                      showIncomingPopup(this.title, this.body, opts.data || {});
                    } else if (isCallEndedType(opts.type || opts.tag, opts.data)) {
                      hideIncomingPopup();
                    }
                    var self = this;
                    var isMac = /Mac|Macintosh/i.test(navigator.userAgent || "");
                    if (isMac) {
                      sendNotify(this.title, this.body, notifPayload).catch(function() {
                        if (NativeNotification && NativeNotification.permission === "granted") {
                          try {
                            var n = new NativeNotification(title, options);
                            n.onclick = function(ev) {
                              tauriInvoke("focus_window", {}).catch(function(){});
                              if (window.__vgDispatchNotificationClick) {
                                window.__vgDispatchNotificationClick(notifPayload);
                              }
                              if (typeof self.onclick === "function") self.onclick(ev);
                            };
                            n.onclose = function(ev) {
                              if (typeof self.onclose === "function") self.onclose(ev);
                            };
                            self._native = n;
                          } catch (_) {}
                        }
                      });
                    } else if (NativeNotification) {
                      try {
                        var nWin = new NativeNotification(title, options);
                        nWin.onclick = function(ev) {
                          tauriInvoke("focus_window", {}).catch(function(){});
                          if (window.__vgDispatchNotificationClick) {
                            window.__vgDispatchNotificationClick(notifPayload);
                          }
                          if (typeof self.onclick === "function") self.onclick(ev);
                        };
                        nWin.onclose = function(ev) {
                          if (typeof self.onclose === "function") self.onclose(ev);
                        };
                        this._native = nWin;
                      } catch (_) {
                        sendNotify(this.title, this.body, notifPayload).catch(function(){});
                      }
                    } else {
                      sendNotify(this.title, this.body, notifPayload).catch(function(){});
                    }
                  };
                  VgNotification.prototype.close = function() {
                    if (this._native && typeof this._native.close === "function") {
                      try { this._native.close(); } catch (_) {}
                    }
                    if (typeof this.onclose === "function") {
                      try { this.onclose(); } catch (_) {}
                    }
                  };
                  Object.defineProperty(VgNotification, "permission", {
                    get: function() { return "granted"; },
                    configurable: true
                  });
                  VgNotification.requestPermission = function(cb) {
                    if (typeof cb === "function") {
                      try { cb("granted"); } catch (_) {}
                    }
                    return Promise.resolve("granted");
                  };
                  window.Notification = VgNotification;

                  if (navigator.permissions && typeof navigator.permissions.query === "function") {
                    var origPermQuery = navigator.permissions.query.bind(navigator.permissions);
                    navigator.permissions.query = function(desc) {
                      if (desc && desc.name === "notifications") {
                        return Promise.resolve({ state: "granted", onchange: null });
                      }
                      return origPermQuery(desc);
                    };
                  }

                  if (typeof ServiceWorkerRegistration !== "undefined" && ServiceWorkerRegistration.prototype) {
                    var origSwShow = ServiceWorkerRegistration.prototype.showNotification;
                    ServiceWorkerRegistration.prototype.showNotification = function(title, options) {
                      var opts = options || {};
                      var t = String(title || "VitelGlobal Desktop");
                      var b = String(opts.body || "");
                      var isCall = isIncomingCallType(opts.type || opts.tag, t, opts.data);
                      if (isCall) {
                        showIncomingPopup(t, b, opts.data || {});
                      } else if (isCallEndedType(opts.type || opts.tag, opts.data)) {
                        hideIncomingPopup();
                      }
                      var isMac = /Mac|Macintosh/i.test(navigator.userAgent || "");
                      if (!isMac && typeof origSwShow === "function") {
                        try { return origSwShow.apply(this, arguments); } catch (_) {}
                      }
                      return sendNotify(t, b, {
                        type: opts.type || opts.tag || (isCall ? "incoming-call" : null),
                        screen: opts.data && opts.data.screen ? opts.data.screen : null,
                        data: opts.data || {}
                      }).catch(function(){});
                      if (typeof origSwShow === "function") {
                        try { return origSwShow.apply(this, arguments); } catch (_) {}
                      }
                      return Promise.resolve();
                    };
                  }
                } catch (_) {}

                // 3. Ensure navigator.setAppBadge / clearAppBadge are present & bridged
                try {
                  var navProto = (typeof Navigator !== "undefined" && Navigator.prototype) ? Navigator.prototype : navigator;
                  if (navProto) {
                    navProto.setAppBadge = function(contents) {
                      return sendBadge(contents === undefined ? 1 : contents, true);
                    };
                    navProto.clearAppBadge = function() {
                      return sendBadge(0, true);
                    };
                  }
                } catch (_) {}

                // 4. Sync unread count from "(N) VitelGlobal Desktop" document.title updates
                var lastTitleCount = -1;
                var syncTitleBadge = function() {
                  var m = (document.title || "").match(/^\((\d+)\)\s*/);
                  var c = m ? parseInt(m[1], 10) : 0;
                  if (hasExplicitBadge && c === 0) {
                    return;
                  }
                  if (c !== lastTitleCount) {
                    lastTitleCount = c;
                    sendBadge(c, false);
                  }
                };
                window.addEventListener("vitelglobal:clear-call-toasts", hideIncomingPopup);
                window.addEventListener("vitelglobal:clear-active-call-notification", hideIncomingPopup);
                window.__vgDispatchNotificationAction = function(payload) {
                  if (notifyActionCbs.length > 0) {
                    notifyActionCbs.forEach(function(cb) { try { cb(payload); } catch (_) {} });
                    return;
                  }
                  var p = payload || {};
                  var d = p.data || {};
                  var act = p.action || p.notificationAction || d.notificationAction || "";
                  if (act === "answer" || act === "accept" || act === "accept-video" || d.answerImmediately) {
                    window.dispatchEvent(new CustomEvent("vitelglobal:answer-incoming-call", {
                      detail: Object.assign({ video: !!(d.video || d.isVideo || act === "accept-video") }, d)
                    }));
                  } else if (act === "decline" || act === "reject" || d.rejectImmediately) {
                    window.dispatchEvent(new CustomEvent("vitelglobal:reject-incoming-call", { detail: d }));
                  }
                };
                window.__vgDispatchNotificationClick = function(payload) {
                  if (notifyClickCbs.length === 0) {
                    pendingClick = payload;
                    return;
                  }
                  notifyClickCbs.forEach(function(cb) { try { cb(payload); } catch (_) {} });
                };
                var pingWithRetry = function(attempt) {
                  var hasTauri = !!(window.__TAURI__ && window.__TAURI__.core);
                  var hasInternals = !!(window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke);
                  if (!hasTauri && !hasInternals && attempt < 25) {
                    setTimeout(function() { pingWithRetry(attempt + 1); }, 200);
                    return;
                  }
                  tauriInvoke("bridge_ping", {
                    msg: "Ready state=" + document.readyState + " tauri=" + hasTauri + " internals=" + hasInternals + " attempt=" + attempt
                  }).catch(function(){});
                };
                var onReady = function() {
                  pingWithRetry(0);
                  syncTitleBadge();
                  var titleEl = document.querySelector("title");
                  if (titleEl && typeof MutationObserver !== "undefined") {
                    new MutationObserver(syncTitleBadge).observe(titleEl, { childList: true, characterData: true, subtree: true });
                  }
                  setInterval(syncTitleBadge, 2000);
                  window.addEventListener("focus", syncTitleBadge);
                };
                if (document.readyState === "loading") {
                  window.addEventListener("DOMContentLoaded", onReady);
                } else {
                  onReady();
                }
              })();
            "#)
            .on_page_load(move |_window, payload| {
                log::info!("WebView page load {:?}: {}", payload.event(), payload.url());
            })
            .on_navigation(move |url| match classify_navigation(url) {
                NavigationDecision::AllowInApp => true,
                NavigationDecision::OpenExternalBrowser => {
                    log::info!("Opening external URL in system browser: {url}");
                    let _ = nav_app.opener().open_url(url.as_str(), None::<&str>);
                    false
                }
                NavigationDecision::Block => {
                    log::warn!("Blocked disallowed navigation scheme: {url}");
                    false
                }
            })
            .on_new_window(move |url, _features| match classify_navigation(&url) {
                NavigationDecision::AllowInApp => NewWindowResponse::Allow,
                NavigationDecision::OpenExternalBrowser => {
                    log::info!("Opening external popup URL in system browser: {url}");
                    let _ = popup_app.opener().open_url(url.as_str(), None::<&str>);
                    NewWindowResponse::Deny
                }
                NavigationDecision::Block => {
                    log::warn!("Blocked disallowed popup URL: {url}");
                    NewWindowResponse::Deny
                }
            })
            .on_download(|_webview, event| {
                match event {
                    tauri::webview::DownloadEvent::Requested { url, destination } => {
                        log::info!("Download requested: {url} -> {}", destination.display());
                    }
                    tauri::webview::DownloadEvent::Finished { url, path, success } => {
                        log::info!("Download finished ({success}): {url} -> {path:?}");
                    }
                    _ => {}
                }
                true
            })
            .build()?;

            // Close-to-tray behavior: keep SIP/WebRTC/Chat alive in the background.
            let win_clone = main_window.clone();
            main_window.on_window_event(move |event| {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = win_clone.hide();
                }
            });

            // Non-blocking startup connectivity check: show local recovery UI if offline.
            let offline_handle = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                if !is_hosted_app_reachable().await {
                    log::warn!("Hosted app unreachable on startup; switching to recovery UI");
                    if let Some(win) = offline_handle.get_webview_window("main") {
                        let fallback = if cfg!(target_os = "windows") {
                            "http://tauri.localhost/index.html?reason=Unable%20to%20reach%20desktop.officemeetings.net"
                        } else {
                            "tauri://localhost/index.html?reason=Unable%20to%20reach%20desktop.officemeetings.net"
                        };
                        if let Ok(url) = fallback.parse() {
                            let _ = win.navigate(url);
                        }
                    }
                }
            });

            // Non-blocking background update check for direct distribution builds.
            #[cfg(feature = "direct-distribution")]
            {
                let upd_handle = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = services::updater::check_and_notify(&upd_handle).await {
                        log::debug!("Startup update check skipped or failed: {err}");
                    }
                });
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running VitelGlobal Desktop");
}
