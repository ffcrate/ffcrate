const MiB = 1024 * 1024;
const defaultLimits = { maxItemBytes: 16 * MiB, maxTotalBytes: 256 * MiB };

function request(operation) {
  return new Promise((resolve, reject) => {
    operation.onsuccess = () => resolve(operation.result);
    operation.onerror = () => reject(operation.error);
  });
}

function number(value) {
  return value === undefined ? Infinity : Math.max(0, Number(value) || 0);
}

function timestamp() {
  return performance.timeOrigin + performance.now();
}

/** Grouped browser Blob storage. The namespace selects a separate IndexedDB database. */
export class ResourceCache {
  constructor({ namespace = "ffcrate-assets-v1", maxTotalBytes, groups = { images: defaultLimits } } = {}) {
    this.name = namespace;
    this.groups = new Map(Object.entries(groups));
    this.maxTotalBytes = number(maxTotalBytes);
    this.listeners = new Set();
    this.channel = typeof BroadcastChannel === "function" ? new BroadcastChannel(namespace) : null;
    if (this.channel) this.channel.onmessage = event => this.notify(event.data);
    this.opening = null;
  }

  open() {
    if (!this.opening) {
      const opening = indexedDB.open(this.name, 1);
      opening.onupgradeneeded = () => {
        opening.result.createObjectStore("blobs");
        const info = opening.result.createObjectStore("info", { keyPath: ["group", "key"] });
        info.createIndex("group", "group");
        info.createIndex("access", "access");
      };
      this.opening = request(opening).then(db => {
        db.onversionchange = () => {
          db.close();
          this.opening = null;
        };
        return db;
      }, error => {
        this.opening = null;
        throw error;
      });
    }
    return this.opening;
  }

  limits(group) {
    if (!this.groups.has(group)) throw new RangeError("Unknown cache group");
    return this.groups.get(group);
  }

  async transaction(mode, operation) {
    const db = await this.open();
    const transaction = db.transaction(["blobs", "info"], mode);
    const complete = new Promise((resolve, reject) => {
      transaction.oncomplete = resolve;
      transaction.onabort = () => reject(transaction.error ?? new Error("Cache transaction aborted"));
    });
    try {
      const result = await operation(transaction.objectStore("blobs"), transaction.objectStore("info"));
      await complete;
      return result;
    } catch (error) {
      try { transaction.abort(); } catch { /* The transaction has already finished. */ }
      await complete.catch(() => {});
      throw error;
    }
  }

  async get(group, key) {
    this.limits(group);
    return this.transaction("readwrite", async (blobs, info) => {
      const id = [group, key];
      const entry = await request(info.get(id));
      if (!entry) return null;
      const blob = await request(blobs.get(id));
      if (!blob) {
        info.delete(id);
        return null;
      }
      info.put({ ...entry, access: timestamp() });
      return blob;
    });
  }

  async put(group, key, blob) {
    const { maxItemBytes, maxTotalBytes } = this.limits(group);
    const groupBudget = number(maxTotalBytes);
    if (blob.size > Math.min(number(maxItemBytes), groupBudget, this.maxTotalBytes)) return false;
    await this.transaction("readwrite", async (blobs, info) => {
      const id = [group, key];
      const meta = { group, key, access: timestamp(), bytes: blob.size };
      blobs.put(blob, id);
      info.put(meta);
      const entries = await request(info.index("access").getAll());
      let total = entries.reduce((sum, entry) => sum + entry.bytes, 0);
      let groupTotal = entries.reduce((sum, entry) => sum + (entry.group === group ? entry.bytes : 0), 0);
      const removed = new Set();
      const evict = entry => {
        const old = [entry.group, entry.key];
        blobs.delete(old);
        info.delete(old);
        removed.add(entry);
        total -= entry.bytes;
        if (entry.group === group) groupTotal -= entry.bytes;
      };
      for (const entry of entries) {
        if (groupTotal <= groupBudget) break;
        if (entry.group === group && entry.key !== key) evict(entry);
      }
      for (const entry of entries) {
        if (total <= this.maxTotalBytes) break;
        if (!removed.has(entry) && (entry.group !== group || entry.key !== key)) evict(entry);
      }
    });
    return true;
  }

  async stats() {
    return this.transaction("readonly", async (_, info) => {
      const stats = new Map(Array.from(this.groups.keys(), group => [group, { group, items: 0, bytes: 0 }]));
      for (const record of await request(info.getAll())) {
        if (!stats.has(record.group)) stats.set(record.group, { group: record.group, items: 0, bytes: 0 });
        const entry = stats.get(record.group);
        entry.items++;
        entry.bytes += record.bytes;
      }
      return Array.from(stats.values());
    });
  }

  async remove(group, key) {
    this.limits(group);
    await this.transaction("readwrite", (blobs, info) => {
      blobs.delete([group, key]);
      info.delete([group, key]);
    });
    this.changed(group);
  }

  async clear(group) {
    if (group !== undefined) this.limits(group);
    const removed = await this.transaction("readwrite", async (blobs, info) => {
      const entries = group === undefined ? await request(info.getAll()) : await request(info.index("group").getAll(group));
      for (const entry of entries) {
        blobs.delete([entry.group, entry.key]);
        info.delete([entry.group, entry.key]);
      }
      return entries.reduce((sum, entry) => sum + entry.bytes, 0);
    });
    this.changed(group);
    return removed;
  }

  subscribe(listener) {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  changed(group) {
    this.notify(group);
    this.channel?.postMessage(group);
  }

  notify(group) {
    for (const listener of this.listeners) listener(group);
  }
}

/** Downloads on a miss, caps streamed bytes, and shares concurrent requests for the same URL. */
export class ImageSource {
  constructor({ disk = new ResourceCache(), group = "images", maxDownloadBytes = 64 * MiB } = {}) {
    this.disk = disk;
    this.group = group;
    this.limit = maxDownloadBytes;
    this.pending = new Map();
  }

  async load(source) {
    const url = new URL(source, document.baseURI);
    if (!["https:", "http:"].includes(url.protocol)) return null;
    if (this.pending.has(url.href)) return this.pending.get(url.href);
    const loading = this.download(url.href);
    this.pending.set(url.href, loading);
    try {
      return await loading;
    } finally {
      this.pending.delete(url.href);
    }
  }

  async download(url) {
    const cached = await this.disk?.get(this.group, url).catch(() => null);
    if (cached) return cached;
    const response = await fetch(url, { credentials: "omit" });
    if (!response.ok || Number(response.headers.get("Content-Length")) > this.limit) return null;
    const reader = response.body?.getReader();
    if (!reader) return null;
    const parts = [];
    let bytes = 0;
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      bytes += value.length;
      if (bytes > this.limit) {
        await reader.cancel();
        return null;
      }
      parts.push(value);
    }
    const blob = new Blob(parts, { type: response.headers.get("Content-Type") ?? "" });
    await this.disk?.put(this.group, url, blob).catch(() => {});
    return blob;
  }
}

/** Bitmap budget for Canvas. Current drawing can use a bitmap once even when it exceeds admission limits. */
export class CanvasImages {
  constructor({ source, invalidate, maxItemBytes = 24 * MiB, maxTotalBytes = 64 * MiB }) {
    this.source = source;
    this.invalidate = invalidate;
    this.maxItem = maxItemBytes;
    this.maxTotal = maxTotalBytes;
    this.entries = new Map();
    this.bytes = 0;
    this.unsubscribe = source?.disk?.subscribe(group => {
      if (group === undefined || group === source.group) {
        this.clear();
        this.invalidate();
      }
    });
  }

  get(path) {
    if (!path) return null;
    if (this.entries.has(path)) {
      const entry = this.entries.get(path);
      this.entries.delete(path);
      this.entries.set(path, entry);
      if (entry.once && entry.ready) {
        this.entries.delete(path);
      }
      return entry.ready ? entry.image : null;
    }
    const entry = { image: new Image(), ready: false, bytes: 0 };
    entry.image.crossOrigin = "anonymous";
    this.entries.set(path, entry);
    this.load(path, entry);
    this.enforce();
    return null;
  }

  async load(path, entry) {
    let objectUrl;
    try {
      const blob = await this.source?.load(path).catch(() => null);
      if (this.entries.get(path) !== entry) return;
      if (blob) objectUrl = URL.createObjectURL(blob);
      entry.image.src = objectUrl ?? path;
      await entry.image.decode();
      if (this.entries.get(path) !== entry) return;
      const bytes = entry.image.naturalWidth * entry.image.naturalHeight * 4;
      entry.ready = true;
      if (bytes > Math.min(this.maxItem, this.maxTotal)) {
        entry.once = true;
      } else {
        entry.bytes = bytes;
        this.bytes += bytes;
      }
      this.enforce();
      this.invalidate();
    } catch {
      // Keep a bounded negative entry to avoid retrying an invalid image every frame.
    } finally {
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    }
  }

  enforce() {
    while (this.entries.size > 256 || this.bytes > this.maxTotal) {
      const [path, oldest] = this.entries.entries().next().value;
      this.entries.delete(path);
      this.bytes -= oldest.bytes;
    }
  }

  clear() {
    this.entries.clear();
    this.bytes = 0;
  }

  dispose() {
    this.clear();
    this.unsubscribe?.();
  }
}
