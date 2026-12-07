// The build prepends BUILD, ASSETS and ROUTES for this deployment.
const scope = new URL(self.registration.scope);
const cacheName = "ffcrate:" + scope.pathname + ":" + BUILD;
const url = path => new URL(path, scope).href;
const routes = new Map(ROUTES.map(([path, snapshot]) => [url(path), url(snapshot)]));
const assets = new Set(ASSETS.map(url));

async function mediaRange(response, range, validator) {
  if (!range || !/^(?:(?:audio|video)\/|application\/pdf)/i.test(response.headers.get("content-type") ?? "")) return response;
  const etag = response.headers.get("etag") ?? ('"ffcrate-' + BUILD + '"');
  if (validator && validator !== etag) return response;
  const parsed = /^bytes=(\d*)-(\d*)$/.exec(range);
  if (!parsed || (!parsed[1] && !parsed[2])) return response;
  const body = await response.blob();
  const first = parsed[1] ? Number(parsed[1]) : Math.max(0, body.size - Number(parsed[2]));
  const last = parsed[1] && parsed[2] ? Math.min(Number(parsed[2]), body.size - 1) : body.size - 1;
  if (!Number.isSafeInteger(first) || first > last) {
    return new Response(null, { status: 416, headers: { "content-range": `bytes */${body.size}` } });
  }
  const headers = new Headers(response.headers);
  headers.delete("content-encoding");
  headers.set("content-range", `bytes ${first}-${last}/${body.size}`);
  headers.set("content-length", String(last - first + 1));
  headers.set("accept-ranges", "bytes");
  headers.set("etag", etag);
  return new Response(body.slice(first, last + 1), { status: 206, headers });
}

self.addEventListener("install", event => {
  event.waitUntil((async () => {
    const cache = await caches.open(cacheName);
    await cache.addAll([...assets].map(path => new Request(path, { cache: "reload" })));
    // Cache immutable snapshots under their public routes so all offline
    // documents reference the same release even if a deploy overlaps install.
    for (const [path, snapshot] of routes) {
      const response = await fetch(snapshot, { cache: "reload" });
      if (!response.ok) throw new Error("Missing offline snapshot: " + snapshot);
      await cache.put(path, response);
    }
  })());
});

self.addEventListener("activate", event => {
  event.waitUntil((async () => {
    const prefix = "ffcrate:" + scope.pathname + ":";
    const older = (await caches.keys()).filter(key => key.startsWith(prefix) && key !== cacheName);
    await Promise.all(older.slice(0, -1).map(key => caches.delete(key)));
    await self.clients.claim();
  })());
});

self.addEventListener("message", event => {
  if (event.data === "activate") self.skipWaiting();
});

self.addEventListener("fetch", event => {
  const request = event.request;
  const address = new URL(request.url);
  if (address.origin !== scope.origin) return;
  if (request.method === "POST" && address.href === url("receive-share/")) {
    event.respondWith((async () => {
      try {
        const form = await request.formData();
        await saveShare("local.factory.ffcrate.storybook", {
          title: String(form.get("title") ?? ""), text: String(form.get("text") ?? ""),
          url: String(form.get("url") ?? ""), files: form.getAll("files").filter(value => value instanceof File && value.size),
        });
        return Response.redirect(url("files-and-transfers/?incoming=share"), 303);
      } catch {
        return new Response("This share could not be saved.", { status: 400, headers: { "Content-Type": "text/plain" } });
      }
    })());
    return;
  }
  if (request.method !== "GET") return;
  if (address.href === url(`assets/${BUILD}/device-preview.wasm`)) {
    event.respondWith((async () => {
      const cache = await caches.open(cacheName);
      const hit = await cache.match(request);
      if (hit) return hit;
      const response = await fetch(request);
      if (response.ok) await cache.put(request, response.clone());
      return response;
    })());
  } else if (assets.has(address.href)) {
    event.respondWith((async () => {
      const cache = await caches.open(cacheName);
      const response = await cache.match(request);
      return response ? mediaRange(response, request.headers.get("range"), request.headers.get("if-range")) : fetch(request);
    })());
  } else if (request.mode === "navigate") {
    const key = address.origin + address.pathname;
    if (!routes.has(key)) return;
    // Only public, build-time Storybook pages are cached. A response from a newer
    // build must stay paired with the worker that has its own versioned assets.
    event.respondWith((async () => {
      try {
        return await fetch(request);
      } catch {
        const cache = await caches.open(cacheName);
        return await cache.match(key) ?? Response.error();
      }
    })());
  }
});

const ffNotificationRoutes = routes;
