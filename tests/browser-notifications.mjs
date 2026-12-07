import assert from "node:assert/strict";
import { setImmediate } from "node:timers/promises";
import test from "node:test";
import { browserNotifications } from "../crates/platform/notifications/web/browser.js";

function fixture(t) {
  const token = "01234567-abcd-0000-0000-123456789abc";
  const active = { scriptURL: "https://app.example/sw.js" };
  const packet = "activated\t73616d706c65\t\t\t";
  const location = new URL("https://app.example/?ff_notification=" + token);
  let present = true;
  let listener;
  const globals = {
    navigator: { serviceWorker: {
      addEventListener(_type, callback) { listener = callback; },
      getRegistration: async () => ({ active }),
    } },
    isSecureContext: true,
    location,
    history: { replaceState(_state, _unused, url) { location.href = url.href; } },
    caches: { open: async () => ({
      match: async () => present
        ? new Response(packet, { headers: { "x-ff-issued": Date.now().toString() } }) : undefined,
      delete: async () => {
        const deleted = present;
        present = false;
        return deleted;
      },
    }) },
  };
  for (const [name, value] of Object.entries(globals)) {
    const previous = Object.getOwnPropertyDescriptor(globalThis, name);
    Object.defineProperty(globalThis, name, { configurable: true, value });
    t.after(() => {
      if (previous) Object.defineProperty(globalThis, name, previous);
      else delete globalThis[name];
    });
  }
  return {
    packet, token,
    deliver(port) { listener({ source: active, data: { ffNotificationToken: token }, ports: [port] }); },
  };
}

test("two restorations claim one persistent click", async t => {
  const { packet } = fixture(t);
  const replies = [];
  const notifications = browserNotifications("/", (_, value) => replies.push(value));
  await Promise.all([notifications.restore(), notifications.restore()]);
  assert.deepEqual(replies, [packet]);
  assert.equal(location.searchParams.has("ff_notification"), false);
});

test("a worker message is acknowledged after the app becomes ready", async t => {
  const { packet, deliver } = fixture(t);
  const ready = Promise.withResolvers();
  const send = t.mock.fn();
  const acknowledge = t.mock.fn();
  const close = t.mock.fn();
  browserNotifications("/", send, ready.promise);
  deliver({ postMessage: acknowledge, close });
  await setImmediate();
  assert.equal(send.mock.callCount(), 0);
  assert.equal(acknowledge.mock.callCount(), 0);
  ready.resolve();
  await setImmediate();
  assert.deepEqual(send.mock.calls[0].arguments, ["0", packet]);
  assert.deepEqual(acknowledge.mock.calls[0].arguments, [true]);
  assert.equal(close.mock.callCount(), 1);
});
