// Persistent notices and browser Push share the same activation envelope.
const noticeScope = new URL(self.registration.scope);
const noticePrefix = "ffcrate:";
const noticeCache = "ffcrate-notifications:" + noticeScope.pathname;
const noticeHex = text => Array.from(new TextEncoder().encode(text), byte =>
  byte.toString(16).padStart(2, "0")).join("");
const noticeId = id => typeof id === "string" && /^[a-zA-Z0-9_-]{1,64}$/.test(id);
const localRoute = route => typeof route === "string" && route.length <= 512 &&
  (route === "" || (/^\/(?!\/)[a-zA-Z0-9/_.~?=&#+-]*$/.test(route) &&
    !route.split(/[/?#]/).some(segment => segment === "." || segment === "..")));
const byteLength = value => new TextEncoder().encode(value).length;

async function noticeClients() {
  return (await self.clients.matchAll({ type: "window", includeUncontrolled: true }))
    .filter(client => {
      const address = new URL(client.url);
      return address.origin === noticeScope.origin && address.pathname.startsWith(noticeScope.pathname);
    });
}

function deliverNotice(client, token) {
  const channel = new MessageChannel();
  return new Promise(resolve => {
    const finish = delivered => {
      clearTimeout(timeout);
      channel.port1.close();
      resolve(delivered);
    };
    const timeout = setTimeout(() => finish(false), 1_000);
    channel.port1.onmessage = event => finish(event.data === true);
    try {
      client.postMessage({ ffNotificationToken: token }, [channel.port2]);
    } catch {
      channel.port2.close();
      finish(false);
    }
  });
}

self.addEventListener("notificationclick", event => {
  const data = event.notification.data;
  if (!noticeId(data?.id) || event.notification.tag !== noticePrefix + data.id ||
      !localRoute(data.route) || typeof data.payload !== "string" || byteLength(data.payload) > 2048) return;
  const action = event.action;
  if (action && (!noticeId(action) || action === "default" || !data.actions?.includes(action))) return;
  event.notification.close();
  const packet = ["activated", ...[data.id, action, data.route, data.payload].map(noticeHex)].join("\t");
  event.waitUntil((async () => {
    const destination = new URL(data.route.replace(/^\//, ""), noticeScope);
    if (typeof ffNotificationRoutes !== "undefined" && !ffNotificationRoutes.has(destination.origin + destination.pathname)) {
      destination.pathname = noticeScope.pathname;
      destination.search = "";
      destination.hash = "";
    }
    const token = crypto.randomUUID();
    destination.searchParams.set("ff_notification", token);
    const cache = await caches.open(noticeCache);
    for (const request of await cache.keys()) {
      const previous = await cache.match(request);
      if (Date.now() - Number(previous?.headers.get("x-ff-issued")) >= 86_400_000) await cache.delete(request);
    }
    const key = new URL(".ff-notification/" + token, noticeScope);
    await cache.put(key,
      new Response(packet, { headers: { "x-ff-issued": String(Date.now()) } }));
    const clients = await noticeClients();
    const current = clients.find(client => client.focused) ?? clients[0];
    if (current) {
      try {
        await current.focus();
        if (await deliverNotice(current, token) || !(await cache.match(key))) return;
      } catch { /* A closed client falls through to cold start. */ }
    }
    await self.clients.openWindow(destination);
  })());
});

self.addEventListener("notificationclose", event => {
  const id = event.notification.data?.id;
  if (!noticeId(id) || event.notification.tag !== noticePrefix + id) return;
  event.waitUntil(noticeClients().then(clients => {
    (clients.find(client => client.focused) ?? clients[0])?.postMessage({
      ffNotification: "dismissed\t" + noticeHex(id),
    });
  }));
});

self.addEventListener("push", event => {
  let notice;
  try { notice = event.data?.json(); } catch { return; }
  if (!noticeId(notice?.id) || typeof notice.title !== "string" || !notice.title.trim() ||
      byteLength(notice.title) > 256 || typeof (notice.body ?? "") !== "string" ||
      byteLength(notice.body ?? "") > 2048 || !localRoute(notice.route ?? "") ||
      typeof (notice.payload ?? "") !== "string" || byteLength(notice.payload ?? "") > 2048) return;
  const maxActions = Math.min(4, Notification.maxActions ?? 0);
  const actions = [];
  for (const button of Array.isArray(notice.actions) ? notice.actions.slice(0, maxActions) : []) {
    if (noticeId(button?.id) && button.id !== "default" &&
        !actions.some(action => action.action === button.id) &&
        typeof button.label === "string" && button.label.trim() && byteLength(button.label) <= 128) {
      actions.push({ action: button.id, title: button.label });
    }
  }
  event.waitUntil(self.registration.showNotification(notice.title, {
    body: notice.body ?? "", tag: noticePrefix + notice.id,
    silent: notice.silent === true, actions,
    data: { id: notice.id, route: notice.route ?? "", payload: notice.payload ?? "",
      actions: actions.map(button => button.action) },
  }));
});
