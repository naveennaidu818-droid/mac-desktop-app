pub mod commands;
pub mod security;
pub mod services;

use tauri::{
    webview::NewWindowResponse, window::Color, Manager, RunEvent, WebviewUrl,
    WebviewWindowBuilder, WindowEvent,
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
                .with_denylist(&["incoming-call", "splash"])
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED
                        | tauri_plugin_window_state::StateFlags::FULLSCREEN,
                )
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
            services::notifications::prevent_macos_app_nap();
            services::notifications::setup_macos_notifications(&app_handle);
            if let Err(err) = services::menu::setup_app_menu(&app_handle) {
                log::error!("Failed to initialize application menu bar: {err}");
            }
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
            // (window_start, rapid_start_count, cleared_cache_once, saw_finished)
            let loop_guard = std::sync::Arc::new(std::sync::Mutex::new((
                std::time::Instant::now(),
                0u32,
                false,
                false,
            )));
            let nav_loop_guard = loop_guard.clone();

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
            .disable_drag_drop_handler()
            .background_color(Color(246, 248, 255, 255))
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
                var explicitBadgeCount = 0;
                var badgeRetryTimer = null;
                var sendBadge = function(count, fromExplicitApi) {
                  var n = Math.max(0, Math.min(9999, Math.floor(Number(count) || 0)));
                  if (fromExplicitApi) {
                    explicitBadgeCount = n;
                    if (n === 0 && typeof readSidebarBadgeCount === "function") {
                      n = Math.max(0, readSidebarBadgeCount());
                    }
                  }
                  if (n === lastSentBadge) return Promise.resolve();
                  return tauriInvoke("set_unread_badge", { count: n }).then(function() {
                    lastSentBadge = n;
                    if (badgeRetryTimer) {
                      clearTimeout(badgeRetryTimer);
                      badgeRetryTimer = null;
                    }
                  }).catch(function() {
                    lastSentBadge = -1;
                    if (!badgeRetryTimer) {
                      badgeRetryTimer = setTimeout(function() {
                        badgeRetryTimer = null;
                        sendBadge(n, fromExplicitApi);
                      }, 600);
                    }
                  });
                };

                var recentNotifKeys = {};
                var shouldDeliverNotif = function(key) {
                  if (!key) return true;
                  var now = Date.now();
                  for (var k in recentNotifKeys) {
                    if (now - recentNotifKeys[k] > 10000) delete recentNotifKeys[k];
                  }
                  if (recentNotifKeys[key] && (now - recentNotifKeys[key]) < 2500) {
                    return false;
                  }
                  recentNotifKeys[key] = now;
                  return true;
                };
                var activeVgNotifications = [];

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
                window.__vgStopRingtones = function() {
                  try {
                    document.querySelectorAll("audio").forEach(function(a) {
                      if (!a.srcObject && (a.loop || String(a.currentSrc || a.src || "").toLowerCase().indexOf("ringtone") !== -1)) {
                        a.pause();
                        a.currentTime = 0;
                      }
                    });
                  } catch (_) {}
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
                  if (window.__vgStopRingtones) window.__vgStopRingtones();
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
                    openExternal: function(url) {
                      return tauriInvoke("open_external_url", { url: String(url || "") }).catch(function(){});
                    },
                    getAutoLaunch: function() {
                      return tauriInvoke("is_autostart_enabled", {}).catch(function(){ return false; });
                    },
                    setAutoLaunch: function(enabled) {
                      return tauriInvoke("set_autostart", { enabled: !!enabled }).catch(function(){ return false; });
                    },
                    checkForUpdates: function() {
                      return tauriInvoke("check_for_updates", {}).catch(function(){ return null; });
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
                        return Promise.resolve(true);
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
                      // On Windows, non-call notifications (Chat, SMS, Voicemail, Missed Call)
                      // proceed to WebView2's native ServiceWorker / Browser Notification API.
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
                      try {
                        var now = Date.now();
                        var raw = sessionStorage.getItem("__vg_reload_guard") || "";
                        var parts = raw ? raw.split(",") : [];
                        var ts = Number(parts[0]) || 0;
                        var cnt = Number(parts[1]) || 0;
                        if (now - ts < 15000) {
                          cnt += 1;
                        } else {
                          ts = now;
                          cnt = 1;
                        }
                        sessionStorage.setItem("__vg_reload_guard", ts + "," + cnt);
                        if (cnt >= 3) {
                          console.warn("[VitelGlobalBridge] Reload loop suppressed");
                          if ("serviceWorker" in navigator && navigator.serviceWorker.getRegistrations) {
                            navigator.serviceWorker.getRegistrations().then(function(regs) {
                              regs.forEach(function(r) { r.unregister().catch(function(){}); });
                            }).catch(function(){});
                          }
                          if ("caches" in window && caches.keys) {
                            caches.keys().then(function(keys) {
                              keys.forEach(function(k) { caches.delete(k).catch(function(){}); });
                            }).catch(function(){});
                          }
                          return;
                        }
                      } catch (_) {}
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
                      activeVgNotifications = activeVgNotifications.filter(function(n) {
                        var nt = String((n && n._notifType) || "").toLowerCase();
                        if (!t || nt === t || (t === "incoming-call" && (nt === "incoming-call" || nt === "call" || nt === "ringing"))) {
                          try { n.close(); } catch (_) {}
                          return false;
                        }
                        return true;
                      });
                      if ("serviceWorker" in navigator && navigator.serviceWorker.getRegistration) {
                        navigator.serviceWorker.getRegistration().then(function(reg) {
                          if (!reg || !reg.getNotifications) return;
                          return reg.getNotifications().then(function(list) {
                            (list || []).forEach(function(notif) {
                              var nTag = String(notif.tag || "").toLowerCase();
                              var nType = String((notif.data && notif.data.type) || "").toLowerCase();
                              if (!t || nType === t || nTag.indexOf(t) === 0) {
                                try { notif.close(); } catch (_) {}
                              }
                            });
                          });
                        }).catch(function(){});
                      }
                      return Promise.resolve(true);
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
                    this._notifType = opts.type || opts.tag || (this._isIncomingCall ? "incoming-call" : "general");
                    var notifPayload = {
                      type: this._notifType,
                      screen: opts.data && opts.data.screen ? opts.data.screen : null,
                      data: opts.data || {}
                    };
                    if (this._isIncomingCall) {
                      showIncomingPopup(this.title, this.body, opts.data || {});
                      if (!/Mac|Macintosh/i.test(navigator.userAgent || "")) {
                        return;
                      }
                    } else if (isCallEndedType(opts.type || opts.tag, opts.data)) {
                      hideIncomingPopup();
                    }
                    var dedupeKey = this._notifType + ":" + this.title + ":" + (opts.tag || (opts.data && (opts.data.callId || opts.data.conversationId || opts.data.id)) || "");
                    if (!shouldDeliverNotif(dedupeKey)) {
                      return;
                    }
                    activeVgNotifications.push(this);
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
                    } else if (NativeNotification && NativeNotification.permission === "granted") {
                      try {
                        var nWin = new NativeNotification(title, options);
                        nWin.onclick = function(ev) {
                          tauriInvoke("focus_window", {}).catch(function(){});
                          if (window.__vgDispatchNotificationClick) {
                            window.__vgDispatchNotificationClick(notifPayload);
                          }
                          if (typeof self.onclick === "function") self.onclick(ev);
                        };
                        nWin.onerror = function() {
                          sendNotify(self.title, self.body, notifPayload).catch(function(){});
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
                        if (!/Mac|Macintosh/i.test(navigator.userAgent || "")) {
                          return Promise.resolve();
                        }
                      } else if (isCallEndedType(opts.type || opts.tag, opts.data)) {
                        hideIncomingPopup();
                      }
                      var swFallback = function() {
                        return sendNotify(t, b, {
                          type: opts.type || opts.tag || (isCall ? "incoming-call" : null),
                          screen: opts.data && opts.data.screen ? opts.data.screen : null,
                          data: opts.data || {}
                        }).catch(function(){});
                      };
                      var isMac = /Mac|Macintosh/i.test(navigator.userAgent || "");
                      if (!isMac && typeof origSwShow === "function") {
                        try {
                          var swPromise = origSwShow.apply(this, arguments);
                          if (swPromise && typeof swPromise.catch === "function") {
                            return swPromise.catch(function() { return swFallback(); });
                          }
                          return Promise.resolve(swPromise);
                        } catch (_) {
                          return swFallback();
                        }
                      }
                      return swFallback();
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

                // 4. Sync unread count from document.title and sidebar nav badges (Chat, SMS, Call History, Voicemails, Meetings)
                var readSidebarBadgeCount = function() {
                  var total = 0;
                  try {
                    var routes = ["/call-history", "/chat", "/sms", "/voicemails", "/meetings", "/whatsapp"];
                    for (var i = 0; i < routes.length; i++) {
                      var link = document.querySelector('a[href="' + routes[i] + '"], a[href^="' + routes[i] + '?"]');
                      if (!link) continue;
                      var spans = link.querySelectorAll("span");
                      var maxForLink = 0;
                      for (var j = 0; j < spans.length; j++) {
                        var txt = String(spans[j].textContent || "").trim();
                        if (/^\d+\+?$/.test(txt)) {
                          var val = parseInt(txt, 10) || 0;
                          if (val > maxForLink) maxForLink = val;
                        }
                      }
                      total += maxForLink;
                    }
                  } catch (_) {}
                  return total;
                };
                var syncTitleBadge = function() {
                  var m = (document.title || "").match(/^\((\d+)\)\s*/);
                  var titleCount = m ? parseInt(m[1], 10) : 0;
                  var sidebarCount = readSidebarBadgeCount();
                  var effective = Math.max(explicitBadgeCount, titleCount, sidebarCount);
                  if (effective !== lastSentBadge) {
                    sendBadge(effective, false);
                  }
                };
                window.addEventListener("vitelglobal:clear-call-toasts", hideIncomingPopup);
                window.addEventListener("vitelglobal:clear-active-call-notification", hideIncomingPopup);
                window.addEventListener("vitelglobal:silence-incoming-call", function() {
                  if (window.__vgStopRingtones) window.__vgStopRingtones();
                });
                window.addEventListener("vitelglobal:reject-incoming-call", function() {
                  if (window.__vgStopRingtones) window.__vgStopRingtones();
                });
                window.addEventListener("vitelglobal:answer-incoming-call", function() {
                  if (window.__vgStopRingtones) window.__vgStopRingtones();
                });
                // WebKit/WKWebView on macOS requires dragenter preventDefault() for Finder file drops.
                try {
                  window.addEventListener("dragenter", function(e) {
                    try {
                      if (e.dataTransfer && e.dataTransfer.types && Array.prototype.indexOf.call(e.dataTransfer.types, "Files") !== -1) {
                        e.preventDefault();
                      }
                    } catch (_) {}
                  }, false);
                } catch (_) {}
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
                var diagCount = 0;
                window.addEventListener("error", function(ev) {
                  if (diagCount < 3) {
                    diagCount += 1;
                    var errStack = ev && ev.error && ev.error.stack ? " | stack=" + String(ev.error.stack).replace(/\s+/g, " ").slice(0, 350) : "";
                    tauriInvoke("bridge_ping", {
                      msg: "JS error: " + String(ev && ev.message || "unknown") + " @ " + String(ev && ev.filename || "") + ":" + String(ev && ev.lineno || 0) + errStack
                    }).catch(function(){});
                  }
                });
                window.addEventListener("unhandledrejection", function(ev) {
                  if (diagCount < 3) {
                    diagCount += 1;
                    var reason = ev && ev.reason;
                    var rStack = reason && reason.stack ? " | stack=" + String(reason.stack).replace(/\s+/g, " ").slice(0, 350) : "";
                    tauriInvoke("bridge_ping", {
                      msg: "UnhandledRejection: " + String((reason && reason.message) || reason || "unknown") + rStack
                    }).catch(function(){});
                  }
                });
                if (document.readyState === "loading") {
                  window.addEventListener("DOMContentLoaded", onReady);
                } else {
                  onReady();
                }
              })();
            "#)
            .on_page_load(move |window, payload| {
                log::info!("WebView page load {:?}: {}", payload.event(), payload.url());
                if payload.url().as_str().starts_with("https://") {
                    if let Ok(mut guard) = loop_guard.lock() {
                        match payload.event() {
                            tauri::webview::PageLoadEvent::Finished => {
                                if guard.1 < 3 || guard.0.elapsed() > std::time::Duration::from_secs(20) {
                                    guard.0 = std::time::Instant::now();
                                    guard.1 = 0;
                                    guard.3 = true;
                                }
                            }
                            tauri::webview::PageLoadEvent::Started => {
                                let elapsed = guard.0.elapsed();
                                if elapsed > std::time::Duration::from_secs(20) {
                                    guard.0 = std::time::Instant::now();
                                    guard.1 = 1;
                                    guard.3 = false;
                                } else {
                                    guard.1 += 1;
                                    if guard.1 >= 4 && !guard.2 {
                                        guard.2 = true;
                                        log::warn!("Detected rapid WebView reload loop on {}; clearing browsing cache", payload.url());
                                        let _ = window.clear_all_browsing_data();
                                    }
                                }
                            }
                        }
                    }
                }
            })
            .on_navigation(move |url| match classify_navigation(url) {
                NavigationDecision::AllowInApp => {
                    if url.as_str().starts_with("https://") {
                        if let Ok(guard) = nav_loop_guard.lock() {
                            if guard.1 >= 4
                                && guard.0.elapsed() <= std::time::Duration::from_secs(20)
                            {
                                log::warn!(
                                    "Blocking rapid WebView reload loop navigation to {url} (count={})",
                                    guard.1
                                );
                                return false;
                            }
                        }
                    }
                    true
                }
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

            #[cfg(target_os = "windows")]
            install_windows_webview_permissions(&main_window);

            // Prewarm incoming-call popup safely after startup so first call renders with zero white flash.
            let prewarm_handle = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
                let ui_handle = prewarm_handle.clone();
                let _ = prewarm_handle.run_on_main_thread(move || {
                    commands::desktop::prewarm_incoming_call_window(&ui_handle);
                });
            });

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
        .build(tauri::generate_context!())
        .expect("error while building VitelGlobal Desktop")
        .run(|app_handle, event| {
            #[cfg(target_os = "macos")]
            if let RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = event
            {
                show_main_window(app_handle);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app_handle, event);
        });
}

#[cfg(target_os = "windows")]
fn install_windows_webview_permissions<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
    use webview2_com::{
        take_pwstr,
        Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_PERMISSION_KIND_CAMERA,
            COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ,
            COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
            COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
            COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
            COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
            COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        },
        PermissionRequestedEventHandler,
    };
    use windows::core::PWSTR;

    let _ = window.with_webview(|webview| unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else {
            log::warn!("Failed to access ICoreWebView2 for permission handler");
            return;
        };
        let mut token: i64 = 0;
        let handler = PermissionRequestedEventHandler::create(Box::new(|_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut kind = Default::default();
            if args.PermissionKind(&mut kind).is_err() {
                return Ok(());
            }
            let mut uri_ptr = PWSTR::null();
            let uri_str = if args.Uri(&mut uri_ptr).is_ok() {
                take_pwstr(uri_ptr)
            } else {
                String::new()
            };
            let is_trusted = uri_str.starts_with("https://desktop.officemeetings.net")
                || uri_str.contains(".officemeetings.net")
                || uri_str.contains(".vitelglobal.com")
                || uri_str.starts_with("http://tauri.localhost")
                || uri_str.starts_with("https://tauri.localhost");

            if is_trusted
                && matches!(
                    kind,
                    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS
                        | COREWEBVIEW2_PERMISSION_KIND_MICROPHONE
                        | COREWEBVIEW2_PERMISSION_KIND_CAMERA
                        | COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION
                        | COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ
                        | COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS
                )
            {
                let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
            }
            Ok(())
        }));
        if let Err(err) = core.add_PermissionRequested(&handler, &mut token) {
            log::warn!("Failed to register WebView2 PermissionRequested handler: {err}");
        } else {
            log::info!("Registered WebView2 PermissionRequested handler for notifications/media");
        }
    });
}
