// tus core over Fetch, with the input copied once to a private OPFS staging file.
export function browserUploads({ lookup, failed, unsupported }) {
  const active = new Set();
  const available = () => !!(navigator.storage?.getDirectory && navigator.locks?.request);
  function number(value) {
    return /^\d+$/.test(value ?? "") && Number.isSafeInteger(Number(value)) ? Number(value) : undefined;
  }
  async function run([namespace, verb, id, url, input, limit, chunk]) {
    if (!available()) throw unsupported("Durable browser uploads");
    if (verb === "enqueue_background" || verb === "enqueue_bits") throw unsupported("Operating system background uploads");
    if (!/^[\w-][\w.-]{0,99}$/.test(namespace) || !/^[1-9]\d{0,19}$/.test(id)) throw failed("Invalid upload identity");
    const key = `ffcrate.upload.v1.${namespace}:${id}`;
    return navigator.locks.request(key, async () => {
      const folder = await (await navigator.storage.getDirectory()).getDirectoryHandle("ffcrate.uploads", { create: true });
      const queue = await folder.getDirectoryHandle(namespace, { create: true });
      const load = () => JSON.parse(localStorage.getItem(key) ?? "null");
      const store = job => localStorage.setItem(key, JSON.stringify(job));
      const snapshot = job => [id, job.state, job.sent, job.total];
      const previous = load();
      if (verb === "enqueue") {
        const endpoint = new URL(url), cap = number(limit), size = number(chunk);
        if (endpoint.protocol !== "https:" || endpoint.username || endpoint.password || endpoint.hash || !cap || !size || size > 8 * 1024 * 1024) throw failed("Invalid upload resource");
        if (previous) {
          if (previous.url !== endpoint.href || previous.input !== input || previous.cap !== cap || previous.chunk !== size) throw failed("Upload identity already describes another file");
          return snapshot(previous);
        }
        const blob = lookup(input);
        if (!(blob instanceof Blob) || blob.size > Math.min(cap, 512 * 1024 * 1024)) throw failed("Upload input is unavailable or too large");
        const destination = await queue.getFileHandle(id, { create: true });
        const writer = await destination.createWritable();
        try { await writer.write(blob); await writer.close(); }
        catch (error) { await writer.abort().catch(() => {}); throw error; }
        const job = { url: endpoint.href, input, cap, chunk: size, total: blob.size, sent: 0, state: "queued" };
        store(job);
        return snapshot(job);
      }
      if (!previous) throw failed("Upload identity is unknown");
      if (verb === "inspect" || previous.state === "complete" || previous.state === "cancelled") return snapshot(previous);
      if (verb === "pause" || verb === "resume" || verb === "cancel") {
        previous.state = { pause: "paused", resume: "queued", cancel: "cancelled" }[verb];
        store(previous);
        if (verb === "cancel") await queue.removeEntry(id).catch(() => {});
        return snapshot(previous);
      }
      if (verb !== "advance") throw failed("Unknown upload operation");
      if (previous.state !== "queued") return snapshot(previous);
      const controller = new AbortController();
      active.add(controller);
      const timer = setTimeout(() => controller.abort(), 90000);
      try {
        const flags = { signal: controller.signal, credentials: "omit", redirect: "error", cache: "no-store" };
        const base = { "Tus-Resumable": "1.0.0" };
        const head = await fetch(previous.url, { ...flags, method: "HEAD", headers: base });
        const offset = number(head.headers.get("Upload-Offset"));
        if (![200, 204].includes(head.status) || head.headers.get("Tus-Resumable") !== "1.0.0"
            || number(head.headers.get("Upload-Length")) !== previous.total || offset === undefined || offset < previous.sent || offset > previous.total) {
          throw failed("Invalid server upload checkpoint");
        }
        let next = offset;
        if (offset < previous.total) {
          const bytes = await (await queue.getFileHandle(id)).getFile();
          if (bytes.size !== previous.total) throw failed("Staged upload file size changed");
          next = Math.min(previous.total, offset + previous.chunk);
          const headers = { ...base, "Content-Type": "application/offset+octet-stream", "Upload-Offset": String(offset) };
          const result = await fetch(previous.url, { ...flags, method: "PATCH", headers, body: bytes.slice(offset, next) });
          if (result.status !== 204 || result.headers.get("Tus-Resumable") !== "1.0.0" || number(result.headers.get("Upload-Offset")) !== next) {
            throw failed("Server did not confirm the upload segment");
          }
        }
        previous.sent = next;
        if (next === previous.total) previous.state = "complete";
        store(previous);
        if (previous.state === "complete") await queue.removeEntry(id).catch(() => {});
        return snapshot(previous);
      } finally { clearTimeout(timer); active.delete(controller); }
    });
  }
  return { available, run, dispose() { for (const controller of active) controller.abort(); active.clear(); } };
}
