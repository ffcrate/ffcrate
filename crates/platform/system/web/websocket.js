const maxMessage = 48 * 1024;
const maxPending = 512 * 1024;

export function browserSockets({ deliver, failed, unsupported, hex, unhex }) {
  const sockets = new Map(), encoder = new TextEncoder();
  const available = () => typeof globalThis.WebSocket === "function";
  function run([verb, id, value], callback) {
    if (!available()) throw unsupported("WebSocket");
    if (!/^[1-9]\d{0,19}$/.test(id)) throw failed("Invalid WebSocket identity");
    const existing = sockets.get(id);
    if (verb === "open") {
      if (existing || sockets.size >= 32) throw failed("WebSocket is already open or the connection limit was reached");
      const url = new URL(value);
      if (value.length > 4096 || url.username || url.password || url.hash ||
          !(url.protocol === "wss:" || (url.protocol === "ws:" && ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname)))) {
        throw failed("WebSocket requires WSS or a loopback WS endpoint");
      }
      const socket = new WebSocket(url.href);
      sockets.set(id, socket);
      socket.binaryType = "arraybuffer";
      const current = () => sockets.get(id) === socket;
      const ready = (...fields) => { if (current()) deliver(callback, "ready", fields); };
      socket.addEventListener("open", () => ready("open", id));
      socket.addEventListener("message", ({ data }) => {
        if (!current()) return;
        const text = typeof data === "string";
        if ((text ? encoder.encode(data).length : data.byteLength) > maxMessage) {
          socket.close(4009, "Message too large");
          return;
        }
        ready(text ? "text" : "binary", id, text ? data : hex(new Uint8Array(data)));
      });
      socket.addEventListener("close", ({ code, reason }) => {
        ready("closed", id, code, reason);
        if (current()) sockets.delete(id);
      });
      return [];
    }
    if (verb === "close") { existing?.close(1000); return []; }
    if (!existing || existing.readyState !== WebSocket.OPEN) throw failed("WebSocket is not open");
    if (verb !== "text" && verb !== "binary") throw failed("Unknown WebSocket operation");
    const binary = verb === "binary";
    if (value.length > maxMessage * (binary ? 2 : 1)) throw failed("WebSocket message exceeds its size limit");
    const message = binary ? unhex(value) : value;
    const bytes = binary ? message.byteLength : encoder.encode(message).length;
    if (bytes > maxMessage) throw failed("WebSocket message exceeds its size limit");
    if (existing.bufferedAmount + bytes > maxPending) throw failed("WebSocket send queue is full");
    existing.send(message);
    return [];
  }
  return { available, run, dispose() {
    for (const socket of sockets.values()) socket.close(1000);
    sockets.clear();
  } };
}
