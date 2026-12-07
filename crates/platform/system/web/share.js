// Used by the page and the installed application's Share Target.
const dbName = "ffcrate-share-v1";
const limit = 128 * 1024 * 1024;
const request = operation => new Promise((resolve, reject) => {
  operation.onsuccess = () => resolve(operation.result);
  operation.onerror = () => reject(operation.error);
});

export async function shareTransaction(mode, operate) {
  const pending = indexedDB.open(dbName, 1);
  pending.onupgradeneeded = () => pending.result.createObjectStore("incoming", { keyPath: "id" });
  const database = await request(pending);
  try {
    const tx = database.transaction("incoming", mode);
    const committed = new Promise((resolve, reject) => {
      tx.oncomplete = resolve;
      tx.onabort = () => reject(tx.error);
      tx.onerror = () => reject(tx.error);
    });
    const operation = Promise.resolve().then(() => operate(tx.objectStore("incoming")));
    try { return (await Promise.all([operation, committed]))[0]; }
    catch (error) {
      try { tx.abort(); } catch { /* The transaction already ended. */ }
      throw error;
    }
  } finally { database.close(); }
}

export async function saveShare(namespace, { title = "", text = "", url = "", files = [] }) {
  if (files.length > 16 || files.reduce((total, file) => total + file.size, 0) > limit) {
    throw new Error("Shared files exceed the inbox limit");
  }
  if (!title && !text && !url && !files.length) throw new Error("Empty share");
  const values = crypto.getRandomValues(new Uint8Array(16));
  const id = Array.from(values, value => value.toString(16).padStart(2, "0")).join("");
  const attachments = [];
  for (const file of files) {
    const name = file.name?.slice(0, 160) || "attachment";
    let mime = file.type || "application/octet-stream";
    if (name.toLowerCase().endsWith(".pdf") || mime === "application/pdf") {
      if (await file.slice(0, 5).text() !== "%PDF-") throw new Error("The shared file has no PDF header");
      mime = "application/pdf";
    }
    attachments.push({ name, mime, bytes: file });
  }
  const item = { id, namespace, title: title.slice(0, 4096), text: text.slice(0, 4096), url: url.slice(0, 4096),
    attachments, time: Date.now(), accepted: false };
  await shareTransaction("readwrite", async store => {
    if (await request(store.count()) >= 64) throw new Error("The application's share inbox is full");
    await request(store.add(item));
  });
  return item;
}

export function browserShare({ output, lookup, failed, unsupported }) {
  async function inbox([namespace, verb, id, type, source]) {
    if (!/^[\w-][\w.-]{0,99}$/.test(namespace)) throw failed("Invalid application identity");
    if (!globalThis.indexedDB) throw unsupported("Share inbox storage");
    const fields = item => [item.id, item.title, item.text, item.url, ...item.attachments.flatMap(file =>
      [file.name, file.mime, output(file.bytes.slice(0, file.bytes.size, file.mime))[0]])];
    if (verb === "import") {
      const bytes = lookup(source);
      if (!bytes) throw failed("The selected file is no longer available");
      const item = await saveShare(namespace, { files: [new File([bytes], id, { type })] });
      return fields(item);
    }
    if (verb === "read") {
      const items = await shareTransaction("readonly", store => request(store.getAll()));
      const item = items.filter(item => item.namespace === namespace && !item.accepted).sort((a, b) => a.time - b.time)[0];
      return item ? fields(item) : [];
    }
    if (verb !== "ack" && verb !== "release") throw failed("Unknown share inbox operation");
    return shareTransaction("readwrite", async store => {
      const item = await request(store.get(id));
      if (!item || item.namespace !== namespace) throw failed("No share with this identity");
      if (verb === "ack") {
        item.accepted = true;
        await request(store.put(item));
      } else {
        if (!item.accepted) throw failed("Acknowledge this share before releasing it");
        await request(store.delete(id));
      }
      return [];
    });
  }

  async function clipboard([verb, kind, value, text, source]) {
    if (!navigator.clipboard || !["read", "write"].includes(verb)) throw unsupported("Clipboard");
    if (verb === "read") {
      if (typeof navigator.clipboard.read !== "function") return ["text", await navigator.clipboard.readText()];
      const items = await navigator.clipboard.read();
      for (const item of items) {
        if (item.types.includes("text/html")) return ["html", await (await item.getType("text/html")).text(),
          item.types.includes("text/plain") ? await (await item.getType("text/plain")).text() : ""];
        if (item.types.includes("image/png")) {
          const bytes = await item.getType("image/png");
          if (bytes.size > limit) throw failed("Clipboard image exceeds its size limit");
          return ["image", "clipboard.png", "image/png", output(bytes)[0]];
        }
        if (item.types.includes("text/plain")) return ["text", await (await item.getType("text/plain")).text()];
      }
      return [];
    }
    if (kind === "text") { await navigator.clipboard.writeText(value); return []; }
    if (!globalThis.ClipboardItem || !navigator.clipboard.write) throw unsupported("Rich clipboard");
    if (kind === "html") {
      await navigator.clipboard.write([new ClipboardItem({
        "text/html": new Blob([value], { type: "text/html" }),
        "text/plain": new Blob([text], { type: "text/plain" }),
      })]);
    } else if (kind === "image" && text === "image/png" && lookup(source)) {
      await navigator.clipboard.write([new ClipboardItem({ "image/png": lookup(source) })]);
    } else throw unsupported("Clipboard format");
    return [];
  }
  return { inbox, clipboard };
}
