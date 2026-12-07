// Durable browser downloads use OPFS for the bytes and one lock per queue job.
export function browserTransfer({ output, failed, unsupported, hex }) {
  const active = new Map();
  const urls = new Map();
  const limit = 256 * 1024 * 1024;
  const available = () => !!(navigator.storage?.getDirectory && navigator.locks?.request && globalThis.crypto?.subtle);

  function source(value) {
    const url = new URL(value, document.baseURI);
    if (url.username || url.password || url.hash ||
        !(url.protocol === "https:" || (url.protocol === "http:" && url.origin === location.origin))) {
      throw failed("Expected an HTTPS or same-origin download");
    }
    return url.href;
  }

  function tag(value) {
    return /^"[^"\r\n]{0,510}"$/.test(value ?? "") ? value : "";
  }

  async function stage(job, signal) {
    const end = Math.min(job.received + job.chunk - 1, job.limit - 1);
    const headers = { Range: "bytes=" + job.received + "-" + end };
    if (job.etag) headers["If-Range"] = job.etag;
    const response = await fetch(job.url, { headers, signal, credentials: "omit", cache: "no-store" });
    const responseTag = tag(response.headers.get("etag"));
    let offset = 0, total = null, expected = null;
    if (response.status === 206) {
      const bounds = /^bytes (\d+)-(\d+)\/(\d+)$/.exec(response.headers.get("content-range") ?? "");
      if (!bounds) throw failed("Invalid Content-Range");
      offset = Number(bounds[1]);
      const last = Number(bounds[2]);
      total = Number(bounds[3]);
      expected = last - offset + 1;
      if (offset !== job.received || last > end || last >= total || total > job.limit || expected <= 0 ||
          (job.total != null && job.total !== total) || (job.etag && job.etag !== responseTag)) {
        throw failed("Server returned a range outside the saved checkpoint");
      }
    } else if (response.status !== 200) {
      throw failed("Download returned HTTP " + response.status);
    }
    if (!response.body) throw failed("No response body");
    const reader = response.body.getReader();
    const chunks = [];
    let size = 0;
    try {
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        size += value.byteLength;
        if (size > (expected ?? job.limit)) throw failed("Download exceeds its bound");
        chunks.push(value);
      }
    } finally { await reader.cancel().catch(() => {}); }
    if (expected !== null && size !== expected) throw failed("Range body has the wrong length");
    return { offset, total: total ?? size, etag: responseTag, bytes: new Blob(chunks) };
  }

  async function run([namespace, verb, id, url, name, digest, maximum, segment]) {
    if (verb === "enqueue_background") throw unsupported("Operating system managed downloads");
    if (!available()) throw unsupported("Durable browser downloads");
    if (!/^[\w-][\w.-]{0,99}$/.test(namespace) || !/^[1-9]\d{0,19}$/.test(id)) throw failed("Invalid download identity");
    const key = "ffcrate.transfer.v1." + namespace + ":" + id;
    const hold = operation => navigator.locks.request(key, operation);
    const load = () => {
      const value = localStorage.getItem(key);
      if (!value) throw failed("No download with this identity");
      return JSON.parse(value);
    };
    const store = value => localStorage.setItem(key, JSON.stringify(value));
    const origin = await navigator.storage.getDirectory();
    const root = await origin.getDirectoryHandle("ffcrate.transfers", { create: true });
    const queue = await root.getDirectoryHandle(namespace, { create: true });
    const file = create => queue.getFileHandle(id, { create });
    const mime = value => value.endsWith(".pdf") ? "application/pdf" :
      value.endsWith(".mp4") ? "video/mp4" : "application/octet-stream";
    const snapshot = async job => {
      let locator = "";
      if (job.state === "complete") {
        if (!urls.has(key)) {
          const bytes = await (await file(false)).getFile();
          if (bytes.size !== job.total) throw failed("Published download is missing or incomplete");
          urls.set(key, output(bytes.slice(0, bytes.size, mime(job.name)))[0]);
        }
        locator = urls.get(key);
      }
      return [id, job.state, job.received, job.total, locator, job.error];
    };

    if (verb === "enqueue") {
      const max = Number(maximum), chunk = Number(segment);
      if (!name || name.startsWith(".") || /[. ]$/.test(name) || /[/\\:*?"<>|\u0000-\u001f]/u.test(name)
          || name.length > 160 || !/^[0-9a-f]{64}$/.test(digest) ||
          !Number.isSafeInteger(max) || max <= 0 || !Number.isInteger(chunk) || chunk < 1 || chunk > 4 * 1024 * 1024) {
        throw failed("Invalid download parameters");
      }
      const spec = { url: source(url), name, digest, limit: Math.min(max, limit), chunk };
      return hold(async () => {
        if (localStorage.getItem(key) != null) {
          const job = load();
          if (Object.keys(spec).some(field => job[field] !== spec[field])) throw failed("The identity refers to a different file");
          return snapshot(job);
        }
        const job = { ...spec, state: "queued", received: 0, revision: 1, etag: "" };
        store(job);
        return snapshot(job);
      });
    }
    if (verb === "inspect") return hold(() => snapshot(load()));
    if (["pause", "resume", "cancel"].includes(verb)) {
      return hold(async () => {
        const job = load();
        if (job.state === "complete") return snapshot(job);
        job.revision++;
        job.error = "";
        job.state = verb === "resume" ? "queued" : verb === "pause" ? "paused" : "cancelled";
        if (verb === "cancel") {
          job.received = 0;
          job.total = null;
          job.etag = "";
        }
        store(job);
        active.get(key)?.abort();
        if (verb === "cancel") await queue.removeEntry(id).catch(error => {
          if (error.name !== "NotFoundError") throw error;
        });
        return snapshot(job);
      });
    }
    if (verb !== "advance") throw failed("Unknown download control");
    const initial = await hold(load);
    if (initial.state !== "queued" || active.has(key)) return snapshot(initial);
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 120_000);
    active.set(key, controller);
    try {
      const chunk = await stage(initial, controller.signal);
      return await hold(async () => {
        const job = load();
        if (job.revision !== initial.revision || job.state !== "queued") return snapshot(job);
        const handle = await file(true);
        if ((await handle.getFile()).size < chunk.offset) throw failed("Missing saved download checkpoint");
        const writer = await handle.createWritable({ keepExistingData: chunk.offset !== 0 });
        try {
          await writer.truncate(chunk.offset);
          await writer.seek(chunk.offset);
          await writer.write(chunk.bytes);
          await writer.close();
        } catch (error) {
          await writer.abort().catch(() => {});
          throw error;
        }
        job.revision++;
        job.received = chunk.offset + chunk.bytes.size;
        job.total = chunk.total;
        job.etag = chunk.etag;
        if (job.received === job.total) {
          const data = await (await handle.getFile()).arrayBuffer();
          const actual = hex(new Uint8Array(await crypto.subtle.digest("SHA-256", data)));
          if (actual === job.digest) job.state = "complete";
          else {
            job.state = "failed";
            job.error = "Download SHA-256 does not match";
            job.received = 0;
            job.etag = "";
          }
        }
        store(job);
        return snapshot(job);
      });
    } catch (error) {
      return await hold(async () => {
        const job = load();
        if (job.revision === initial.revision && job.state === "queued") {
          job.state = "failed";
          job.error = String(error.message ?? error).slice(0, 500);
          store(job);
        }
        return snapshot(job);
      });
    } finally {
      clearTimeout(timeout);
      if (active.get(key) === controller) active.delete(key);
    }
  }

  return { available, run, dispose: () => { for (const controller of active.values()) controller.abort(); } };
}
