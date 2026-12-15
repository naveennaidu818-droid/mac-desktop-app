const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { test } = require("node:test");
const { runInNewContext } = require("node:vm");

const source = readFileSync(join(__dirname, "../src-tauri/src/lib.rs"), "utf8");
const bridge = source.match(/\.initialization_script\(r#"([\s\S]*?)"#\)/)[1];

function startBridge(userAgent, invoke, window = {}) {
  function ServiceWorkerRegistration() {}
  window.addEventListener = () => {};
  window.__TAURI__ = { core: { invoke } };
  runInNewContext(bridge, {
    window,
    navigator: { userAgent },
    document: { readyState: "loading" },
    CustomEvent: class { constructor(type) { this.type = type; } },
    ServiceWorkerRegistration,
  });
  return { window, registration: new ServiceWorkerRegistration() };
}

for (const platform of ["Windows", "Macintosh"]) {
  test(`${platform} sends an actionable native SMS payload`, async () => {
    const { window } = startBridge(platform, async (command, args) => {
      assert.equal(command, "send_native_notification");
      const payload = JSON.parse(args.payloadJson);
      assert.equal(payload.type, "sms");
      assert.equal(payload.screen, "/sms");
      assert.equal(payload.data.peerNumber, "+1234");
      assert.equal(payload.data.messageId, "message-5");
    });
    assert.equal(await window.vitelDesktop.notify({
      type: "sms", data: { conversationId: "+1234", messageId: "message-5" },
    }), true);
  });
}

test("the desktop bridge publishes tray changes once and remembers the current state", () => {
  const events = [];
  const { window } = startBridge("Windows", async () => {}, {
    dispatchEvent: (event) => events.push(event.type),
  });
  assert.equal(window.vitelDesktop.isHiddenToTray(), false);
  window.__vgSetTrayHidden(true);
  window.__vgSetTrayHidden(true);
  assert.equal(window.vitelDesktop.isHiddenToTray(), true);
  window.__vgSetTrayHidden(false);
  assert.equal(window.vitelDesktop.isHiddenToTray(), false);
  assert.deepEqual(events, ["vitelglobal:desktop-tray-changed", "vitelglobal:desktop-tray-changed"]);
});

test("the hosted softphone can cache and clear native call details before closing", async () => {
  const requests = [];
  const { window } = startBridge("Windows", async (command, args) => {
    assert.equal(command, "set_active_call_reminder");
    requests.push(args.reminder);
  });
  const reminder = { title: "Call in progress", body: "Caller", tag: "vitelglobal-active-call-37cae08a-c14c-4704-949f-ec4ce49dfe28" };
  await window.vitelDesktop.setActiveCallReminder(reminder);
  await window.vitelDesktop.setActiveCallReminder(null);
  assert.deepEqual(requests, [reminder, null]);
});

test("incoming call delivery reports a failed native alert to the caller", async () => {
  const { window } = startBridge("Windows", async (command) => {
    if (command === "show_incoming_call_popup") throw new Error("Popup unavailable");
  });
  assert.equal(await window.vitelDesktop.notify({
    type: "incoming-call", title: "Incoming call", data: { callId: "call-1" },
  }), false);
});

for (const platform of ["Windows", "Macintosh"]) {
  test(`${platform} sends one incoming call alert through its native command and clears it`, async () => {
    const commands = [];
    const { registration, window } = startBridge(platform, async (command, args) => {
      commands.push(command);
      if (command === "show_incoming_call_popup") {
        assert.equal(args.title, "Incoming call");
        assert.equal(JSON.parse(args.dataJson).callId, "call-515");
      }
    });

    await registration.showNotification("Incoming call", {
      tag: "incoming-call-call-515", data: { type: "incoming-call", callId: "call-515" },
    });
    await window.vitelDesktop.clearNotifications("incoming-call");

    assert.equal(commands.filter((command) => command === "show_incoming_call_popup").length, 1);
    assert.equal(commands.filter((command) => command === "hide_incoming_call_popup").length, 1);
    assert.equal(commands.includes("send_native_notification"), false);
  });
}

test("worker SMS alerts preserve the sender and message in the native path", async () => {
  const { registration } = startBridge("Windows", async (command, args) => {
    assert.equal(command, "send_native_notification");
    const payload = JSON.parse(args.payloadJson);
    assert.equal(payload.type, "sms");
    assert.equal(payload.data.conversationId, "+1234");
    assert.equal(payload.data.messageId, "message-6");
  });
  await registration.showNotification("New SMS", {
    tag: "sms-1234", data: { type: "sms", data: { conversationId: "+1234", out_id: "message-6" } },
  });
});

test("desktop clicks wait for the hosted router and are delivered once", async () => {
  const payload = { type: "sms", screen: "/sms", data: { conversationId: "+1234", messageId: "message-7" } };
  const pending = [payload];
  let reads = 0;
  const { window } = startBridge("Macintosh", async (command) => {
    assert.equal(command, "take_notification_click");
    reads++;
    return pending.shift();
  });
  window.__vgReadNotificationClicks();
  assert.equal(reads, 0);
  const received = [];
  window.vitelDesktop.onNotificationClick((click) => received.push(click));
  window.__vgReadNotificationClicks();
  await new Promise(setImmediate);
  assert.deepEqual(received, [payload]);
  assert.equal(reads, 2);
});

for (const platform of ["Windows", "Macintosh"]) {
  test(`${platform} returns an active call alert to Calls and clears only its tag`, async () => {
    const tag = "vitelglobal-active-call-37cae08a-c14c-4704-949f-ec4ce49dfe28";
    const commands = [];
    const { window } = startBridge(platform, async (command, args) => {
      commands.push(command);
      if (command === "send_native_notification") {
        assert.equal(args.title, "Call in progress");
        assert.deepEqual(JSON.parse(args.payloadJson), {
          type: "active-call", screen: "/calls", data: { notificationTag: tag },
        });
      } else {
        assert.equal(args.tag, tag);
      }
    });
    assert.equal(await window.vitelDesktop.showActiveCallNotification({
      title: "Call in progress", body: "Audio call", tag,
    }), true);
    await window.vitelDesktop.clearActiveCallNotification(tag);
    assert.deepEqual(commands, ["send_native_notification", "clear_active_call_notification"]);
  });
}
