// IndexedDB stores an ordered record page and its revision in the same transaction.
const identifier = (value, limit) => typeof value === "string" && value.length <= limit && /^[A-Za-z0-9_-][A-Za-z0-9._-]*$/.test(value);
const integer = (value, min, max) => /^-?\d+$/.test(value) && Number.isSafeInteger(Number(value)) && Number(value) >= min && Number(value) <= max;
const order = value => integer(value, -2147483648, 2147483647);
const bytes = new TextEncoder();
const wordList = text => text.toLowerCase().split(/[ \n\t\r\v\f]+/).filter(Boolean);

export function browserRecords({ deliver, failed, unsupported }) {
  const available = () => typeof indexedDB !== "undefined" && typeof IDBKeyRange !== "undefined";
  const watches = new Map(), handles = new Map();
  let disposed = false;
  const channel = typeof window !== "undefined" && typeof BroadcastChannel !== "undefined" ? new BroadcastChannel("ffcrate.records.v1") : null;

  function open(namespace) {
    if (disposed || !available()) return Promise.reject(unsupported("IndexedDB"));
    if (!handles.has(namespace)) {
      if (handles.size >= 32) return Promise.reject(failed("Too many open record namespaces"));
      const handle = new Promise((resolve, reject) => {
        const request = indexedDB.open("ffcrate.records." + namespace, 1);
        request.onupgradeneeded = () => {
          const db = request.result;
          const records = db.createObjectStore("records", { keyPath: ["collection", "id"] });
          records.createIndex("order", ["collection", "order", "id"]);
          db.createObjectStore("revisions");
        };
        request.onerror = () => reject(failed(request.error?.message ?? "Could not open record database"));
        request.onsuccess = () => {
          const db = request.result;
          db.onversionchange = () => { db.close(); handles.delete(namespace); };
          if (disposed) { db.close(); reject(failed("Record database was closed")); }
          else resolve(db);
        };
      });
      handles.set(namespace, handle);
      void handle.catch(() => { if (handles.get(namespace) === handle) handles.delete(namespace); });
    }
    return handles.get(namespace);
  }

  function queryFields(args) {
    const [text, limit, sort, id] = args;
    if (args.length !== 4 || bytes.encode(text).length > 256 || !integer(limit, 1, 64) ||
      (id !== "" && (!identifier(id, 100) || !order(sort)))) throw failed("Invalid record query");
    return { terms: wordList(text), limit: Number(limit), order: Number(sort), id };
  }

  async function page(namespace, collection, query) {
    const db = await open(namespace);
    return new Promise((resolve, reject) => {
      const tx = db.transaction(["revisions", "records"], "readonly");
      const revision = tx.objectStore("revisions").get(collection);
      const boundary = query.id ? [collection, query.order, query.id] : [collection, []];
      const range = IDBKeyRange.bound([collection], boundary, false, !!query.id);
      const cursor = tx.objectStore("records").index("order").openCursor(range, "prev");
      const values = [];
      let next = ["", ""], size = 0;
      cursor.onsuccess = () => {
        const row = cursor.result;
        if (!row) return;
        const value = row.value;
        if (query.terms.every(term => value.searchable.includes(term))) {
          size += bytes.encode(value.text).length + value.payload.length + value.id.length + 20;
          if (size > 117000 || values.length === query.limit) {
            const last = values.at(-1);
            next = last ? [last.order, last.id] : next;
            return;
          }
          values.push(value);
        }
        row.continue();
      };
      tx.oncomplete = () => resolve(["page", revision.result ?? 0, ...next, ...values.flatMap(value => [value.id, value.order, value.text, value.payload])]);
      tx.onabort = () => reject(failed(tx.error?.message ?? "Record query failed"));
    });
  }

  async function mutate(namespace, collection, id, value) {
    const db = await open(namespace);
    return new Promise((resolve, reject) => {
      const tx = db.transaction(["records", "revisions"], "readwrite");
      const records = tx.objectStore("records"), revisions = tx.objectStore("revisions");
      const key = [collection, id], current = records.get(key);
      const revision = revisions.get(collection);
      let changed, version;
      revision.onsuccess = () => {
        const before = current.result;
        changed = value ? before?.order !== value.order || before?.text !== value.text || before?.payload !== value.payload : !!before;
        version = revision.result ?? 0;
        if (!changed) return;
        value ? records.put(value) : records.delete(key);
        revisions.put(++version, collection);
      };
      tx.oncomplete = () => {
        resolve(["revision", version]);
        if (changed) {
          channel?.postMessage({ namespace, collection });
          refreshAll(namespace, collection);
        }
      };
      tx.onabort = () => reject(failed(tx.error?.message ?? "Record write failed"));
    });
  }

  async function refresh(id, watch) {
    watch.pending = true;
    if (watch.running) return;
    watch.running = true;
    try {
      while (watch.pending && watches.get(id) === watch) {
        watch.pending = false;
        const next = await page(watch.namespace, watch.collection, watch.query);
        if (watches.get(id) === watch && next[1] !== watch.version) {
          watch.version = next[1];
          deliver(id, "ready", next);
        }
      }
    } catch (error) {
      if (watches.get(id) === watch) {
        watches.delete(id);
        deliver(id, error.status ?? "failed", [error.message]);
      }
    } finally { watch.running = false; }
  }

  function refreshAll(namespace, collection) {
    for (const [id, watch] of watches) {
      if (watch.namespace === namespace && watch.collection === collection) void refresh(id, watch);
    }
  }

  let timer;
  function refreshFallback() {
    if (watches.size && !channel) {
      timer ??= setInterval(() => {
        for (const [id, watch] of watches) void refresh(id, watch);
      }, 1000);
    } else if (timer !== undefined) { clearInterval(timer); timer = undefined; }
  }
  if (channel) channel.onmessage = ({ data }) => refreshAll(data?.namespace, data?.collection);

  return {
    available,
    async run([namespace, collection, verb, ...args], callback) {
      if (!identifier(namespace, 100) || !identifier(collection, 64)) throw failed("Invalid record collection");
      switch (verb) {
        case "put": {
          const [id, rank, text, payload] = args;
          if (args.length !== 4 || !identifier(id, 100) || !order(rank) || bytes.encode(text).length > 8192 ||
            payload.length > 49152 || !/^(?:[0-9a-f]{2})*$/.test(payload)) throw failed("Invalid record");
          return mutate(namespace, collection, id, { collection, id, order: Number(rank), text, searchable: text.toLowerCase(), payload });
        }
        case "remove": {
          if (args.length !== 1 || !identifier(args[0], 100)) throw failed("Invalid record ID");
          return mutate(namespace, collection, args[0]);
        }
        case "query": return page(namespace, collection, queryFields(args));
        case "watch": {
          if (watches.size >= 64 && !watches.has(callback)) throw failed("Too many record subscriptions");
          const watch = { namespace, collection, query: queryFields(args) };
          watches.set(callback, watch);
          refreshFallback();
          // Event-driven operations use undefined to indicate deferred delivery.
          void refresh(callback, watch);
          return undefined;
        }
        case "stop": {
          if (args.length !== 1 || !/^\d+$/.test(args[0])) throw failed("Invalid record subscription");
          for (const [id, watch] of watches) {
            if (String(id) === args[0] && watch.namespace === namespace && watch.collection === collection) watches.delete(id);
          }
          refreshFallback();
          return [];
        }
        default: throw failed("Invalid record operation");
      }
    },
    dispose() {
      disposed = true;
      watches.clear();
      refreshFallback();
      channel?.close();
      for (const handle of handles.values()) void handle.then(db => db.close(), () => {});
      handles.clear();
    },
  };
}
