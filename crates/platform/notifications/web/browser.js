const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true });
const tagPrefix = "ffcrate:";
const hex = text => Array.from(encoder.encode(text), byte => byte.toString(16).padStart(2, "0")).join("");
const unhex = text => decoder.decode(Uint8Array.from(text.match(/../g) ?? [], pair => parseInt(pair, 16)));
const error = (kind, message) => ["error", kind, hex(message)].join("\t");

export function mountToastTimers(root, expire) {
  const clocks = new Map();
  let timer;
  let paintFrame;
  let hovered;
  let focused = document.hasFocus();
  let previous = performance.now();
  const announcements = new Map();
  const regions = new Map();
  for (const priority of ["polite", "assertive"]) {
    const region = document.createElement("div");
    region.setAttribute("role", priority === "assertive" ? "alert" : "status");
    region.setAttribute("aria-atomic", "true");
    region.style.cssText = "position:absolute;width:1px;height:1px;padding:0;overflow:hidden;clip-path:inset(50%);white-space:nowrap;";
    root.after(region);
    regions.set(priority, region);
  }
  let announcing = false;
  const announcementsPending = new Map();

  function announce(card, live) {
    const { ffKey } = card.dataset;
    live.add(ffKey);
    if (card.closest("[inert]")) return;
    const message = card.querySelector("[data-ff-toast-announce]");
    if (!message) return;
    const text = Array.from(message.children, child => child.textContent).join(". ");
    const signature = message.dataset.ffToastAnnounce + text;
    if (!text || announcements.get(ffKey) === signature) return;
    announcements.set(ffKey, signature);
    announcementsPending.set(ffKey, [message.dataset.ffToastAnnounce, text]);
    if (announcing) return;
    announcing = true;
    requestAnimationFrame(() => {
      for (const region of regions.values()) region.replaceChildren();
      requestAnimationFrame(() => {
        for (const priority of regions.keys()) {
          const texts = Array.from(announcementsPending.values()).filter(item => item[0] === priority);
          regions.get(priority).textContent = texts.map(item => item[1]).join(". ");
        }
        announcementsPending.clear();
        announcing = false;
      });
    });
  }

  function paintClock(clock, now) {
    const remaining = clock.remaining - (clock.running ? now - previous : 0);
    const elapsed = 1 - Math.max(0, remaining) / clock.duration;
    const value = (elapsed * 100).toFixed(2) + "%";
    if (clock.card.style.getPropertyValue("--ff-toast-elapsed") !== value) {
      clock.card.style.setProperty("--ff-toast-elapsed", value);
    }
    return clock.running && remaining > 0;
  }

  function paint(now) {
    paintFrame = undefined;
    let running = false;
    for (const clock of clocks.values()) {
      if (clock.running) running = paintClock(clock, Math.max(previous, now)) || running;
    }
    if (running) paintFrame = requestAnimationFrame(paint);
  }

  function update() {
    clearTimeout(timer);
    if (paintFrame !== undefined) cancelAnimationFrame(paintFrame);
    paintFrame = undefined;
    const now = performance.now();
    const elapsed = now - previous;
    previous = now;
    const live = new Set();
    const announced = new Set();
    const due = [];
    let next = Infinity;
    for (const node of root.querySelectorAll("[data-ff-toast-waiting]")) {
      for (const entry of node.dataset.ffToastWaiting.split(" ")) {
        const [key, revision] = entry.split(":");
        const clock = clocks.get(key);
        if (!clock || clock.revision !== revision) continue;
        if (clock.running) clock.remaining = Math.max(0, clock.remaining - elapsed);
        clock.running = false;
        clock.fired = false;
        clock.card = null;
        live.add(key);
        announced.add(key);
      }
    }
    for (const card of root.querySelectorAll("[data-ff-toast-card]")) {
      if (card.closest("[data-ff-exit-ghost]")) continue;
      announce(card, announced);
      const { ffKey, ffToastMs, ffToastRevision, ffToastCallback } = card.dataset;
      if (ffToastMs === undefined) {
        card.style.removeProperty("--ff-toast-elapsed");
        continue;
      }
      live.add(ffKey);
      let clock = clocks.get(ffKey);
      const duration = Number(ffToastMs);
      if (!clock || clock.revision !== ffToastRevision || clock.duration !== duration) {
        clock = { revision: ffToastRevision, duration, remaining: duration, running: false, fired: false };
        clocks.set(ffKey, clock);
      }
      clock.card = card;
      if (clock.running) clock.remaining = Math.max(0, clock.remaining - elapsed);
      if (!clock.fired && clock.remaining === 0) {
        clock.fired = true;
        due.push([ffKey, ffToastCallback, ffToastRevision]);
      }
      clock.running = !clock.fired && focused && !document.hidden &&
        !card.contains(hovered) && !card.contains(document.activeElement) &&
        !card.closest("[inert]") && card.getClientRects().length > 0;
      paintClock(clock, now);
      if (clock.running) next = Math.min(next, clock.remaining);
    }
    for (const key of clocks.keys()) if (!live.has(key)) clocks.delete(key);
    for (const key of announcements.keys()) if (!announced.has(key)) announcements.delete(key);
    if (Number.isFinite(next)) {
      timer = setTimeout(update, Math.max(1, Math.ceil(next)));
      paintFrame = requestAnimationFrame(paint);
    }
    // Dispatch outside DOM patching or modal focus reconciliation.
    for (const args of due) queueMicrotask(() => expire(...args));
  }

  root.addEventListener("pointerover", event => {
    if (event.pointerType === "touch") return;
    const card = event.target.closest("[data-ff-toast-card]");
    if (card === hovered) return;
    hovered = card;
    update();
  });
  root.addEventListener("pointerout", event => {
    if (!hovered?.contains(event.target) || hovered.contains(event.relatedTarget)) return;
    hovered = null;
    update();
  });
  // During focusout, document.activeElement can still be the previous button.
  root.addEventListener("focusin", () => queueMicrotask(update));
  root.addEventListener("focusout", () => queueMicrotask(update));
  document.addEventListener("visibilitychange", update);
  window.addEventListener("focus", () => { focused = true; update(); });
  window.addEventListener("blur", () => { focused = false; hovered = null; update(); });
  return update;
}

function browserPermission() {
  return ({ default: "prompt", denied: "denied", granted: "granted" })[globalThis.Notification?.permission]
    ?? "unsupported";
}

function encodeSubscription(subscription) {
  if (!subscription) return "push";
  const data = subscription.toJSON();
  return ["push", hex(data.endpoint), hex(data.keys?.p256dh ?? ""), hex(data.keys?.auth ?? "")].join("\t");
}

export function browserNotifications(base, send, ready = Promise.resolve()) {
  const scope = new URL(base, location.href);
  const cacheName = "ffcrate-notifications:" + scope.pathname;
  const worker = navigator.serviceWorker;
  const display = Boolean(isSecureContext && globalThis.Notification && worker &&
    typeof globalThis.ServiceWorkerRegistration?.prototype.showNotification === "function");
  const badge = typeof navigator.setAppBadge === "function";
  const push = Boolean(display && "PushManager" in globalThis);
  const registration = async () => {
    const entry = await worker.getRegistration(scope.href);
    if (!entry?.active) throw new Error("Wait for the application's service worker to activate.");
    return entry;
  };

  const validToken = token => typeof token === "string" && /^[a-f\d-]{36}$/.test(token);

  async function claim(token) {
    const cache = await caches.open(cacheName);
    const key = new URL(".ff-notification/" + token, scope);
    const response = await cache.match(key);
    if (!response) return;
    const packet = await response.text();
    const fresh = Date.now() - Number(response.headers.get("x-ff-issued")) < 86_400_000;
    if (await cache.delete(key) && fresh) send("0", packet);
  }

  async function receive(event) {
    const packet = event.data?.ffNotification;
    const token = event.data?.ffNotificationToken;
    if (!event.source?.scriptURL || (typeof packet !== "string" && !validToken(token))) return;
    const entry = await worker.getRegistration(scope.href);
    if (event.source.scriptURL !== entry?.active?.scriptURL) return;
    await ready;
    if (validToken(token)) {
      await claim(token);
      event.ports[0]?.postMessage(true);
    } else {
      send("0", packet);
    }
  }

  worker?.addEventListener("message", event => {
    receive(event).catch(console.error).finally(() => event.ports[0]?.close());
  });

  async function restore() {
    const token = new URL(location.href).searchParams.get("ff_notification");
    if (!validToken(token) || !globalThis.caches) return;
    await ready;
    await claim(token);
    // Delivery can navigate the app. Strip the token only from the active URL.
    const address = new URL(location.href);
    if (address.searchParams.get("ff_notification") === token) {
      address.searchParams.delete("ff_notification");
      history.replaceState(history.state, "", address);
    }
  }

  async function run(packet) {
    const [operation, ...fields] = packet.split("\t");
    if (operation === "capabilities") return "caps\t" +
      ((display ? 1 | 8 | 128 : 0) | (display && Notification.maxActions > 0 ? 4 : 0) |
      (badge ? 32 : 0) | (push ? 64 : 0));
    if (operation === "permission") return "permission\t" + (display ? browserPermission() : "unsupported");
    if (operation === "request") {
      if (!display) return "permission\tunsupported";
      await Notification.requestPermission();
      return "permission\t" + browserPermission();
    }
    if (operation === "badge" && badge) {
      const count = Number(fields[0]);
      if (!count && navigator.clearAppBadge) await navigator.clearAppBadge();
      else await navigator.setAppBadge(count);
      return "badge\t" + count;
    }
    if (["push_status", "push_subscribe", "push_unsubscribe"].includes(operation)) {
      if (!push) return error("unsupported", "Web Push is unavailable in this browser.");
      const manager = (await registration()).pushManager;
      if (operation === "push_unsubscribe") {
        const existing = await manager.getSubscription();
        if (existing && !(await existing.unsubscribe())) return error("platform", "Could not unsubscribe.");
        return "push";
      }
      if (operation === "push_status") return encodeSubscription(await manager.getSubscription());
      if (browserPermission() !== "granted") return error("denied", "Enable browser notifications first.");
      const key = unhex(fields[0]).replace(/-/g, "+").replace(/_/g, "/");
      const bytes = Uint8Array.from(atob(key), byte => byte.charCodeAt(0));
      return encodeSubscription(await manager.subscribe({ userVisibleOnly: true, applicationServerKey: bytes }));
    }
    if (!display || !["post", "cancel", "clear", "inventory"].includes(operation)) {
      return error("unsupported", "This operation is unavailable in the browser.");
    }
    if (operation === "post") {
      const [id, title, body, , route, payload] = fields.slice(0, 6).map(unhex);
      if (Number(fields[7])) return error("unsupported", "The browser has no persistent local schedule.");
      if (browserPermission() !== "granted") return error("denied", "Allow notifications in the browser first.");
      const actions = [];
      for (let index = 8; index < fields.length; index += 2) {
        actions.push({ action: unhex(fields[index]), title: unhex(fields[index + 1]) });
      }
      if (actions.length > (Notification.maxActions ?? 0)) {
        return error("unsupported", "This browser supports fewer notification action buttons.");
      }
      await (await registration()).showNotification(title, {
        tag: tagPrefix + id, body, silent: fields[6] === "1", actions,
        data: { id, route, payload, actions: actions.map(button => button.action) },
      });
      return "posted\t" + fields[0] + "\tdelivered";
    }
    const entry = await registration();
    const id = operation === "cancel" ? unhex(fields[0]) : undefined;
    const records = (await entry.getNotifications(id ? { tag: tagPrefix + id } : {}))
      .filter(record => record.tag.startsWith(tagPrefix));
    if (operation === "inventory") {
      return ["inventory", ...records.slice(0, 256).map(record =>
        ["delivered", hex(record.tag.slice(tagPrefix.length)), hex(record.title)].join("\t"))].join("\n");
    }
    for (const notification of records) notification.close();
    return id ? "cancelled\t" + fields[0] : "cleared";
  }

  let queue = Promise.resolve();
  let waiting = 0;
  const reply = (callback, result) => result.then(packet => send(callback, packet), failure =>
    send(callback, error(failure?.name === "NotAllowedError" ? "denied" : "platform",
      String(failure?.message ?? failure).slice(0, 1_024))));
  return {
    command(callback, packet) {
      // Permission prompts need the activation from the initiating input event.
      if (packet === "request") { reply(callback, run(packet)); return; }
      if (waiting === 64) {
        queueMicrotask(() => send(callback, error("busy", "Too many notification requests are waiting.")));
        return;
      }
      waiting++;
      queue = queue.then(() => reply(callback, run(packet))).catch(console.error).finally(() => waiting--);
    },
    restore,
  };
}
