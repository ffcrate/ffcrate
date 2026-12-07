// Browser implementation of the owned FFCrate system request protocol.
import { browserTransfer } from "./transfer.js";
import { browserShare } from "./share.js";
import { browserSpeech } from "./speech.js";
import { browserLiveTranscription } from "./live-transcription.js";
import { browserGL } from "./gl.js";
import { browserSockets } from "./websocket.js";
import { browserMediaStreams } from "./media-stream.js";
import { browserUploads } from "./upload.js";
import { browserCodecs } from "./codec.js";
import { browserRecords } from "./records.js";
const decoder = new TextDecoder("utf-8", { fatal: true });
const encoder = new TextEncoder();
const maxPacket = 256 * 1024;
const maxRecording = 96 * 1024 * 1024;
const maxPrivateFile = 48 * 1024;

class CommandError extends Error {
  constructor(status, message) { super(message); this.status = status; }
}

const unsupported = feature => new CommandError("unsupported", feature + " is unavailable in this browser");
const failed = message => new CommandError("failed", message);
const cancelled = message => new CommandError("cancelled", message);
const field = value => value == null ? "" : String(value);
const hex = data => Array.from(data, byte => byte.toString(16).padStart(2, "0")).join("");

function unhex(value) {
  if (value.length % 2 !== 0 || !/^[0-9a-f]*$/i.test(value)) throw failed("Invalid system field");
  return Uint8Array.from(value.match(/../g) ?? [], byte => parseInt(byte, 16));
}

function decode(packet) {
  if (typeof packet !== "string" || packet.length > maxPacket) throw failed("Invalid system request");
  const [name, ...raw] = packet.split("\t");
  return [name, raw.map(value => decoder.decode(unhex(value)))];
}

function encode(status, fields) {
  const result = [status, ...fields.map(value => hex(encoder.encode(field(value))))].join("\t");
  return result.length <= maxPacket ? result : encode("failed", ["System result exceeds its size limit"]);
}

function safeUrl(source) {
  const url = new URL(source, document.baseURI);
  if (url.protocol === "https:" || url.protocol === "blob:" ||
      (url.protocol === "http:" && (url.origin === location.origin || ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname)))) {
    if (!url.username && !url.password) return url.href;
  }
  throw failed("Unsupported media URL");
}

function awaitEvent(target, event, timeout = 12_000) {
  return new Promise((resolve, reject) => {
    const controller = new AbortController();
    const options = { once: true, signal: controller.signal };
    const cleanup = () => { clearTimeout(timer); controller.abort(); };
    const timer = setTimeout(() => { cleanup(); reject(failed(event + " timed out")); }, timeout);
    target.addEventListener(event, value => { cleanup(); resolve(value); }, options);
    target.addEventListener("error", () => { cleanup(); reject(failed("The browser could not load this media")); }, options);
  });
}

function mediaDialog(element, title, onClose) {
  const dialog = document.createElement("dialog");
  dialog.className = "ff-system-media";
  dialog.setAttribute("aria-label", title);
  const close = document.createElement("button");
  close.type = "button";
  close.textContent = "Close";
  close.addEventListener("click", () => dialog.close());
  dialog.append(element, close);
  dialog.addEventListener("close", onClose, { once: true });
  document.body.append(dialog);
  dialog.showModal();
  return dialog;
}

function canvasFrame(element, width, height, output = "image/png") {
  return new Promise((resolve, reject) => {
    if (!width || !height) { reject(failed("The source has no image")); return; }
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    canvas.getContext("2d").drawImage(element, 0, 0, width, height);
    canvas.toBlob(blob => blob ? resolve(blob) : reject(failed("The browser could not encode the image")), output);
  });
}

export function browserSystem(deliver, fileForUrl = () => undefined, loadPeers) {
  const players = new Map();
  const recorders = new Map();
  const owners = new Map();
  const files = new Map();
  const samples = new Map();
  const pendingSensors = new Map();
  let networkWatch;
  let lifecycleWatch;
  let camera;
  let cameraPermission;
  let mediaSessionPlayer;
  let locationWatch;
  let wakeLock;
  let wakePending;
  let disposed = false;
  const transfers = browserTransfer({ output, failed, unsupported, hex });
  const shares = browserShare({ output, lookup: path => files.get(path) ?? fileForUrl(path), failed, unsupported });
  const speech = browserSpeech({ unsupported, failed, safeUrl, deliver: (id, status, fields) => {
    if (!disposed) deliver(id, encode(status, fields));
  } });
  const liveTranscription = browserLiveTranscription({ unsupported, failed, output, makeRecorder, stopRecorder,
    deliver: (id, status, fields) => { if (!disposed) deliver(id, encode(status, fields)); } });
  const gl = browserGL({ failed, unsupported, unhex });
  const sockets = browserSockets({ failed, unsupported, hex, unhex,
    deliver: (id, status, fields) => { if (!disposed) deliver(id, encode(status, fields)); } });
  const deliverSystem = (id, status, fields) => { if (!disposed) deliver(id, encode(status, fields)); };
  const streams = browserMediaStreams({ deliver: deliverSystem, failed, unsupported, output,
    makeRecorder, stopRecorder, hex, canvasFrame, mediaDialog, awaitEvent });
  let peers;
  const peerAvailable = () => typeof loadPeers === "function" && typeof globalThis.RTCPeerConnection === "function";
  async function peerCommand(fields, callback) {
    if (!peerAvailable()) throw unsupported("WebRTC");
    if (!peers) {
      const { browserPeers } = await loadPeers();
      if (disposed) throw cancelled("The application was closed");
      peers ??= browserPeers({ streams, deliver: deliverSystem, failed, unsupported, hex, unhex });
    }
    return peers.run(fields, callback);
  }
  const codecs = browserCodecs({ lookup: path => files.get(path) ?? fileForUrl(path), output, safeUrl, failed, unsupported });
  const records = browserRecords({ deliver: deliverSystem, failed, unsupported });
  const uploads = browserUploads({ lookup: path => files.get(path) ?? fileForUrl(path), failed, unsupported });

  function output(blob) {
    const url = URL.createObjectURL(blob);
    files.set(url, blob);
    return [url, blob.type];
  }

  function releaseFile(path) {
    if (files.delete(path)) URL.revokeObjectURL(path);
  }

  function lifecycleState() {
    return document.hidden ? "background" : document.hasFocus?.() ? "foreground" : "inactive";
  }

  function lifecycleChanged() {
    const state = lifecycleState();
    if (lifecycleWatch && state !== lifecycleWatch.state) {
      lifecycleWatch.state = state;
      deliver(lifecycleWatch.callback, encode("ready", [state]));
    }
  }

  function stopLifecycle() {
    lifecycleWatch = undefined;
    document.removeEventListener("visibilitychange", lifecycleChanged);
    window.removeEventListener("focus", lifecycleChanged);
    window.removeEventListener("blur", lifecycleChanged);
  }

  async function permission([verb, kind]) {
    if (kind === "notifications" && "Notification" in window) {
      const state = verb === "request" ? await Notification.requestPermission() : Notification.permission;
      return state === "default" ? ["undetermined", "1"] : [state, "0"];
    }
    const name = kind === "location" ? "geolocation" : kind;
    if (!["camera", "microphone", "geolocation"].includes(name) || !navigator.permissions?.query) return ["unsupported", "0"];
    let status;
    try { status = await navigator.permissions.query({ name }); }
    catch { return ["unsupported", "0"]; }
    if (verb === "request" && status.state === "prompt") {
      try {
        if (name === "geolocation") {
          await new Promise((resolve, reject) => navigator.geolocation.getCurrentPosition(resolve, reject, { timeout: 5000 }));
        } else {
          const stream = await navigator.mediaDevices.getUserMedia({ audio: name === "microphone", video: name === "camera" });
          stream.getTracks().forEach(track => track.stop());
        }
      } catch {
        if (status.state === "prompt") return ["undetermined", "1"];
      }
    }
    return status.state === "prompt" ? ["undetermined", "1"] : [status.state, "0"];
  }

  function sharedFile(path, blob) {
    if (blob instanceof File) return blob;
    const type = blob.type.split(";")[0];
    const extension = {
      "image/png": ".png", "image/jpeg": ".jpg", "image/webp": ".webp",
      "audio/mp4": ".m4a", "video/mp4": ".mp4", "audio/webm": ".webm", "video/webm": ".webm",
    }[type] ?? "";
    const name = new URL(path, document.baseURI).pathname.split("/").pop() || "attachment";
    return new File([blob], extension && !name.includes(".") ? name + extension : name, { type: blob.type });
  }

  function closePlayer(id) {
    const player = players.get(id);
    if (!player) return;
    players.delete(id);
    if (mediaSessionPlayer === id) mediaSession(id);
    player.media.pause();
    player.media.removeAttribute("src");
    player.media.load();
    player.media.remove();
    player.dialog?.remove();
  }

  function syncMedia() {
    gl.sync();
    for (const [id, player] of players) {
      if (!player.inline) continue;
      const target = document.querySelector(`[data-ff-video-surface="${CSS.escape(id)}"]`);
      if (target && player.media.parentElement !== target) target.append(player.media);
      else if (!target && player.media.isConnected) player.media.remove();
    }
    if (camera?.surface) {
      const target = document.querySelector(`[data-ff-video-surface="${CSS.escape(camera.surface)}"]`);
      if (target && camera.video.parentElement !== target) target.append(camera.video);
      else if (!target && camera.video.isConnected) camera.video.remove();
    }
  }

  function mediaSession(id, metadata) {
    const session = navigator.mediaSession;
    if (!session) throw unsupported("System media session");
    if (!metadata && mediaSessionPlayer !== id) return;
    const media = metadata && players.get(id)?.media;
    mediaSessionPlayer = media ? id : undefined;
    session.metadata = media ? new MediaMetadata(metadata) : null;
    const handlers = {
      play: () => void media.play().catch(() => {}), pause: () => media.pause(),
      stop: () => media.pause(), seekto: ({ seekTime }) => { media.currentTime = seekTime; },
      seekforward: ({ seekOffset = 10 }) => { media.currentTime += seekOffset; },
      seekbackward: ({ seekOffset = 10 }) => { media.currentTime = Math.max(0, media.currentTime - seekOffset); },
    };
    for (const [action, handler] of Object.entries(handlers)) {
      try { session.setActionHandler(action, media ? handler : null); } catch { /* Optional OS actions. */ }
    }
  }

  async function snapshot([key]) {
    const element = document.querySelector(`[data-ff-snapshot-key="${CSS.escape(key)}"]`);
    if (!element) throw failed("The component is not visible");
    if (element.matches("iframe, object, embed")) throw unsupported("Snapshot of an embedded surface");
    const bounds = element.getBoundingClientRect();
    const width = Math.ceil(bounds.width), height = Math.ceil(bounds.height);
    if (width <= 0 || height <= 0 || width * height > 4000000) throw failed("Invalid snapshot size");
    const originals = [element, ...element.querySelectorAll("*")];
    if (originals.length > 500) throw failed("The component exceeds the snapshot node limit");
    const clone = element.cloneNode(true);
    const targets = [clone, ...clone.querySelectorAll("*")];
    for (let index = 0; index < originals.length; index++) {
      const source = originals[index], target = targets[index];
      if (source.matches("iframe, object, embed, script, style, link")) { target.remove(); continue; }
      const style = getComputedStyle(source);
      for (const property of style) {
        const value = style.getPropertyValue(property);
        if (!value.includes("url(")) target.style?.setProperty(property, value);
      }
      for (const attr of target.getAttributeNames()) {
        if (attr.startsWith("on") || attr === "srcset") target.removeAttribute(attr);
      }
      if (source instanceof HTMLInputElement) target.setAttribute("value", source.type === "password" ? "" : source.value);
      if (source instanceof HTMLTextAreaElement) target.textContent = source.value;
      if (source instanceof HTMLImageElement && !source.currentSrc.startsWith("data:")) {
        target.removeAttribute("src");
        try {
          const image = new URL(source.currentSrc);
          if (image.origin !== location.origin && image.protocol !== "blob:") continue;
          if (!source.complete || !source.naturalWidth || source.naturalWidth * source.naturalHeight > 4000000) continue;
          const imageCanvas = document.createElement("canvas");
          imageCanvas.width = source.naturalWidth; imageCanvas.height = source.naturalHeight;
          imageCanvas.getContext("2d").drawImage(source, 0, 0);
          target.src = imageCanvas.toDataURL("image/png");
        } catch { /* Images unavailable to the canvas are omitted. */ }
      }
    }
    Object.assign(clone.style, { position: "relative", inset: "auto", margin: "0", transform: "none", width: width + "px", height: height + "px" });
    const markup = new XMLSerializer().serializeToString(clone);
    if (markup.length > 8000000) throw failed("Snapshot data is too large");
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}"><foreignObject width="100%" height="100%">${markup}</foreignObject></svg>`;
    const image = new Image();
    image.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
    await image.decode();
    const [locator] = output(await canvasFrame(image, width, height));
    return [locator, width, height];
  }

  async function wake() {
    if (!navigator.wakeLock?.request) throw unsupported("Screen wake lock");
    if (owners.size === 0 || disposed) {
      const current = wakeLock;
      wakeLock = undefined;
      await current?.release();
      return;
    }
    if (document.hidden || (wakeLock && !wakeLock.released)) return;
    if (!wakePending) {
      wakePending = navigator.wakeLock.request("screen").then(async lock => {
        if (document.hidden || owners.size === 0 || disposed) {
          await lock.release();
          return false;
        }
        wakeLock = lock;
        lock.addEventListener("release", () => {
          if (wakeLock === lock) wakeLock = undefined;
        }, { once: true });
        return true;
      }).finally(() => { wakePending = undefined; });
    }
    // An owner can join while a previous request is releasing an unused lock.
    if (!await wakePending && owners.size && !disposed && !document.hidden) await wake();
  }

  const resumeDisplay = () => { if (!document.hidden) wake().catch(() => {}); };
  document.addEventListener("visibilitychange", resumeDisplay);

  const position = ({ coords: c, timestamp }) => [c.latitude, c.longitude, c.accuracy, c.altitude, c.speed, c.heading, timestamp];

  function networkSnapshot() {
    const connection = navigator.connection;
    const interfaceName = { wifi: "wifi", cellular: "cellular", ethernet: "ethernet", bluetooth: "bluetooth" }[connection?.type] ?? "";
    return [navigator.onLine ? "1" : "0", navigator.onLine ? "" : "0", "",
      typeof connection?.saveData === "boolean" ? Number(connection.saveData) : "", interfaceName];
  }

  function stopNetwork() {
    networkWatch?.abort();
    networkWatch = undefined;
  }

  async function probe([source, timeout, mode]) {
    const url = new URL(source);
    if (url.protocol !== "https:" || url.username || url.password || url.hash) throw failed("Expected an HTTPS endpoint");
    const graphql = mode === "graphql";
    const start = performance.now();
    const result = await fetch(url, {
      method: graphql ? "POST" : "HEAD", credentials: "omit", cache: "no-store", redirect: "error",
      signal: AbortSignal.timeout(Math.max(250, Math.min(30000, Number(timeout)))),
      ...(graphql ? {
        headers: { "Content-Type": "application/json", Accept: "application/graphql-response+json, application/json" },
        body: JSON.stringify({ query: "query FFCrateConnectionProbe { __typename }" }),
      } : {}),
    });
    let graph = "";
    if (graphql) {
      graph = "0";
      if (result.ok && result.body) {
        const reader = result.body.getReader();
        const parts = [];
        let length = 0;
        try {
          for (;;) {
            const { done, value } = await reader.read();
            if (done) break;
            length += value.length;
            if (length > 16384) { await reader.cancel(); return [result.status, Math.round(performance.now() - start), graph]; }
            parts.push(value);
          }
          const value = JSON.parse(await new Blob(parts).text());
          if (typeof value?.data?.__typename === "string" &&
              (!Object.hasOwn(value, "errors") || (Array.isArray(value.errors) && !value.errors.length))) graph = "1";
        } catch { /* The endpoint responded without a usable GraphQL result. */ }
        finally { reader.releaseLock(); }
      } else {
        await result.body?.cancel();
      }
    }
    return [result.status, Math.round(performance.now() - start), graph];
  }

  function stopLocation(message) {
    if (!locationWatch) return;
    const active = locationWatch;
    locationWatch = undefined;
    navigator.geolocation.clearWatch(active.id);
    if (message) queueMicrotask(() => { if (!disposed) deliver(active.callback, encode("cancelled", [message])); });
  }

  function motion(event) {
    const a = event.accelerationIncludingGravity;
    const r = event.rotationRate;
    const entries = [
      ["accelerometer", a && [a.x, a.y, a.z]],
      ["gyroscope", r && [r.beta, r.gamma, r.alpha].map(value => value === null ? null : value * Math.PI / 180)],
    ];
    for (const [kind, value] of entries) {
      const stream = samples.get(kind);
      if (stream && value?.every(Number.isFinite) && (!stream.data || event.timeStamp - stream.data[0] >= stream.interval)) {
        stream.data = [event.timeStamp, ...value];
      }
    }
  }

  function makeRecorder(stream, ownsStream, mimeType) {
    const recorder = new MediaRecorder(stream, mimeType ? { mimeType } : undefined);
    const chunks = [];
    let total = 0;
    let overflow = false;
    const stopped = new Promise((resolve, reject) => {
      recorder.addEventListener("dataavailable", event => {
        total += event.data.size;
        if (total > maxRecording) {
          overflow = true;
          if (recorder.state === "recording") recorder.stop();
        } else if (event.data.size) chunks.push(event.data);
      });
      recorder.addEventListener("stop", () => {
        if (ownsStream) stream.getTracks().forEach(track => track.stop());
        if (overflow) reject(failed("Recording reached its size limit"));
        else resolve(new Blob(chunks, { type: recorder.mimeType }));
      }, { once: true });
      recorder.addEventListener("error", () => {
        if (ownsStream) stream.getTracks().forEach(track => track.stop());
        reject(failed("The browser could not record the stream"));
      }, { once: true });
    });
    stopped.catch(() => {});
    recorder.start(1_000);
    return { recorder, stopped };
  }

  function stopRecorder(recording) {
    if (recording?.recorder?.state === "recording") recording.recorder.stop();
    return recording?.stopped;
  }

  function closeCamera() {
    cameraPermission = undefined;
    if (!camera) return;
    const previous = camera;
    camera = undefined;
    stopRecorder(previous.recording);
    previous.stream.getTracks().forEach(track => track.stop());
    previous.video.remove();
    previous.dialog?.remove();
  }

  async function openCamera(facing, surface) {
    if (camera && camera.facing === facing && camera.surface === surface) return camera;
    if (camera) closeCamera();
    if (cameraPermission) throw failed("A camera request is pending");
    if (!navigator.mediaDevices?.getUserMedia) throw unsupported("Camera");
    const pending = navigator.mediaDevices.getUserMedia({ video: { facingMode: facing === "front" ? "user" : "environment" }, audio: false });
    cameraPermission = pending;
    let stream;
    try { stream = await pending; }
    catch (error) { if (cameraPermission === pending) cameraPermission = undefined; throw error; }
    if (disposed || cameraPermission !== pending) {
      stream.getTracks().forEach(track => track.stop());
      throw new CommandError("cancelled", "Camera was released");
    }
    cameraPermission = undefined;
    const video = document.createElement("video");
    video.autoplay = true;
    video.playsInline = true;
    video.muted = true;
    video.srcObject = stream;
    if (surface) Object.assign(video.style, { width: "100%", height: "100%", objectFit: "cover", pointerEvents: "none" });
    const dialog = surface ? undefined : mediaDialog(video, "Camera", closeCamera);
    camera = { stream, video, dialog, surface, facing };
    if (surface) { syncMedia(); await video.play().catch(() => {}); }
    return camera;
  }

  async function thumbnail([source, milliseconds, width, height]) {
    const video = document.createElement("video");
    video.crossOrigin = "anonymous";
    video.muted = true;
    video.preload = "auto";
    try {
      const loaded = awaitEvent(video, "loadeddata");
      video.src = safeUrl(source);
      await loaded;
      const duration = Number.isFinite(video.duration) ? video.duration : 0;
      const time = Math.max(0, Math.min(Number(milliseconds) / 1000, Math.max(0, duration - 0.001)));
      if (time > 0) {
        const seeking = awaitEvent(video, "seeked");
        video.currentTime = time;
        await seeking;
      }
      const scale = Math.min(1, Number(width) / video.videoWidth, Number(height) / video.videoHeight);
      if (!Number.isFinite(scale) || scale <= 0) throw failed("Invalid thumbnail dimensions");
      return output(await canvasFrame(video, Math.max(1, Math.round(video.videoWidth * scale)), Math.max(1, Math.round(video.videoHeight * scale))));
    } finally {
      video.removeAttribute("src");
      video.load();
    }
  }

  async function imageTransform([source, rotation, flip, maxWidth, maxHeight, x, y, cropWidth, cropHeight]) {
    const image = new Image();
    image.crossOrigin = "anonymous";
    const loaded = awaitEvent(image, "load");
    image.src = safeUrl(source);
    await loaded;
    const sx = Number(x || 0), sy = Number(y || 0);
    const sw = Number(cropWidth || image.naturalWidth), sh = Number(cropHeight || image.naturalHeight);
    const turn = Number(rotation || 0);
    if (![sx, sy, sw, sh, turn].every(Number.isInteger) || sx < 0 || sy < 0 || sw < 1 || sh < 1 ||
        sx + sw > image.naturalWidth || sy + sh > image.naturalHeight || ![0, 90, 180, 270].includes(turn)) {
      throw failed("Invalid image transform");
    }
    const vertical = turn % 180 !== 0;
    const w = vertical ? sh : sw, h = vertical ? sw : sh;
    const scale = Math.min(1, Number(maxWidth) / w, Number(maxHeight) / h);
    const width = Math.max(1, Math.round(w * scale)), height = Math.max(1, Math.round(h * scale));
    if (!(scale > 0) || width * height > 16_777_216) throw failed("Image exceeds its size limit");
    const canvas = document.createElement("canvas");
    canvas.width = width; canvas.height = height;
    const ctx = canvas.getContext("2d");
    ctx.translate(width / 2, height / 2);
    ctx.scale(flip.includes("x") ? -1 : 1, flip.includes("y") ? -1 : 1);
    ctx.rotate(turn * Math.PI / 180);
    const dw = vertical ? height : width, dh = vertical ? width : height;
    ctx.drawImage(image, sx, sy, sw, sh, -dw / 2, -dh / 2, dw, dh);
    const blob = await new Promise(resolve => canvas.toBlob(resolve, "image/png"));
    if (!blob) throw failed("Could not encode the transformed image");
    return output(blob);
  }

  async function file([command, name, contents]) {
    if (!navigator.storage?.getDirectory) throw unsupported("Origin-private file storage");
    if (!name || name === "." || name === ".." || name.length > 255 || /[/\\\u0000-\u001f]/u.test(name)) throw failed("Invalid file name");
    if (!["read", "write", "delete"].includes(command)) throw failed("Unknown file operation");
    const root = await navigator.storage.getDirectory();
    if (command === "delete") { await root.removeEntry(name); return []; }
    const handle = await root.getFileHandle(name, { create: command === "write" });
    if (command === "write") {
      if (contents.length > maxPrivateFile * 2) throw failed("File exceeds its size limit");
      const bytes = unhex(contents);
      const writer = await handle.createWritable();
      try { await writer.write(bytes); await writer.close(); }
      catch (error) { await writer.abort().catch(() => {}); throw error; }
      return [];
    }
    const selected = await handle.getFile();
    if (selected.size > maxPrivateFile) throw failed("File exceeds its size limit");
    return [hex(new Uint8Array(await selected.arrayBuffer()))];
  }

  const operations = {
    capabilities: () => Object.keys(operations).filter(name => ({
      battery: !!navigator.getBattery, display_acquire: !!navigator.wakeLock, display_release: !!navigator.wakeLock,
      location: !!navigator.geolocation, location_watch: !!navigator.geolocation, location_stop: !!navigator.geolocation,
      sensor_start: "DeviceMotionEvent" in window,
      sensor_read: "DeviceMotionEvent" in window, sensor_stop: "DeviceMotionEvent" in window,
      orientation: !!screen.orientation?.lock, share: !!navigator.share,
      camera: !!navigator.mediaDevices?.getUserMedia,
      record: !!navigator.mediaDevices?.getUserMedia && "MediaRecorder" in window,
      vibration: typeof navigator.vibrate === "function", browser_file: !!navigator.storage?.getDirectory,
      haptics: typeof navigator.vibrate === "function",
      transfer: transfers.available(),
      share_inbox: !!globalThis.indexedDB,
      clipboard: !!navigator.clipboard,
      speech: speech.available(),
      live_transcription: liveTranscription.available(),
      barcodes: typeof globalThis.BarcodeDetector === "function",
      gl_surface: typeof globalThis.WebGL2RenderingContext === "function",
      websocket: sockets.available(),
      media_stream: streams.available(),
      peer_connection: peerAvailable(),
      upload: uploads.available(),
      record_store: records.available(),
      media_codec: codecs.available(),
    })[name] ?? true),
    transfer: transfers.run,
    share_inbox: shares.inbox,
    clipboard: shares.clipboard,
    speech: speech.run,
    live_transcription: liveTranscription.run,
    gl_surface: gl.command,
    websocket: sockets.run,
    media_stream: streams.run,
    peer_connection: peerCommand,
    upload: uploads.run,
    record_store: records.run,
    media_codec: codecs.run,
    permission,
    lifecycle: ([verb], callback) => {
      if (verb === "stop") { stopLifecycle(); return []; }
      const state = lifecycleState();
      if (verb === "watch") {
        stopLifecycle();
        lifecycleWatch = { callback, state };
        document.addEventListener("visibilitychange", lifecycleChanged);
        window.addEventListener("focus", lifecycleChanged);
        window.addEventListener("blur", lifecycleChanged);
      }
      return [state];
    },
    composer: ([kind, recipient, subject, body]) => {
      if (kind !== "mail" && kind !== "sms") throw unsupported("This composer");
      const link = document.createElement("a");
      const query = kind === "mail" ? new URLSearchParams({ subject, body }) : new URLSearchParams({ body: subject });
      link.href = (kind === "mail" ? "mailto:" : "sms:") + encodeURIComponent(recipient) + "?" + query;
      link.click();
      return ["presented"];
    },
    store_review: ([verb, url]) => {
      if (verb !== "listing" || !url.startsWith("https://")) throw unsupported("System review prompt");
      window.open(safeUrl(url), "_blank", "noopener");
      return ["presented"];
    },
    device: () => [
      "web", "", "", "", navigator.userAgentData?.platform ?? navigator.platform ?? "",
      navigator.hardwareConcurrency ?? "", navigator.deviceMemory ? navigator.deviceMemory * 1024 ** 3 : "",
    ],
    application: () => {
      const { ffAppId, ffAppName, ffAppVersion, ffVersion } = document.body.dataset;
      return [ffAppId ?? "", ffAppName ?? document.title, ffAppVersion ?? "", ffVersion ?? ""];
    },
    network: networkSnapshot,
    network_watch: (_, callback) => {
      stopNetwork();
      stopLifecycle();
      const watch = new AbortController();
      networkWatch = watch;
      const options = { signal: watch.signal };
      let last;
      const publish = () => {
        const packet = encode("ready", networkSnapshot());
        if (packet !== last) deliver(callback, last = packet);
      };
      window.addEventListener("online", publish, options);
      window.addEventListener("offline", publish, options);
      navigator.connection?.addEventListener("change", publish, options);
      queueMicrotask(() => { if (!watch.signal.aborted) publish(); });
    },
    network_stop: stopNetwork,
    network_probe: probe,
    snapshot,
    browser_blob: async ([operation, locator, offset, length]) => {
      if (operation === "publish") {
        if (offset.length > 2 * maxPrivateFile) throw failed("Blob exceeds its transfer limit");
        return output(new Blob([unhex(offset)], { type: locator }));
      }
      if (operation !== "read") throw unsupported("Blob request");
      const source = files.get(locator) ?? fileForUrl(locator);
      if (!source) throw failed("Blob is unavailable");
      const start = Number(offset), count = Number(length);
      if (!Number.isSafeInteger(start) || !Number.isSafeInteger(count) || start < 0 || start > source.size ||
          count < 0 || count > maxPrivateFile) throw failed("Invalid blob slice");
      const bytes = await source.slice(start, start + count).arrayBuffer();
      return [source.size, source.type, hex(new Uint8Array(bytes))];
    },
    haptics: ([kind]) => {
      if (typeof navigator.vibrate !== "function") throw unsupported("Haptics");
      const pattern = { selection: 10, light: 14, medium: 25, heavy: 40,
        success: [12, 35, 18], warning: [24, 45, 24], error: [35, 45, 35, 45, 35] }[kind];
      if (pattern === undefined) throw failed("Invalid haptic effect");
      if (!navigator.vibrate(pattern)) throw new CommandError("denied", "Vibration is unavailable now");
    },
    battery: async () => {
      if (!navigator.getBattery) throw unsupported("Battery");
      const battery = await navigator.getBattery();
      return [battery.level, battery.charging ? (battery.level >= 1 ? "full" : "charging") : "discharging", ""];
    },
    display_acquire: ([id]) => {
      const current = owners.get(id);
      if (current?.pending) return current.pending;
      const token = current ?? {};
      owners.set(id, token);
      const checkOwner = () => {
        if (owners.get(id) !== token) throw cancelled("Screen wake lock was released");
      };
      token.pending = wake().then(checkOwner, error => {
        checkOwner();
        if (!current) owners.delete(id);
        throw error;
      }).finally(() => { token.pending = undefined; });
      return token.pending;
    },
    display_release: async ([id]) => { owners.delete(id); await wake(); },
    orientation: async ([orientation]) => {
      if (orientation === "system") { screen.orientation?.unlock?.(); return; }
      if (!screen.orientation?.lock) throw unsupported("Orientation locking");
      const modes = { "portrait-reverse": "portrait-secondary", "landscape-reverse": "landscape-secondary" };
      await screen.orientation.lock(modes[orientation] ?? orientation);
    },
    location: ([high, timeout, maxAge]) => {
      if (!navigator.geolocation) throw unsupported("Location");
      return new Promise((resolve, reject) => navigator.geolocation.getCurrentPosition(
        value => resolve(position(value)),
        error => reject(new CommandError(error.code === 1 ? "denied" : "failed", error.message)),
        { enableHighAccuracy: high === "1", timeout: Number(timeout), maximumAge: Number(maxAge) },
      ));
    },
    location_watch: ([high, timeout, maxAge, interval], callback) => {
      if (!navigator.geolocation) throw unsupported("Location");
      if (locationWatch) throw failed("A location watch is already active");
      const active = { callback, last: -Infinity };
      active.id = navigator.geolocation.watchPosition(value => {
        const now = performance.now();
        if (locationWatch !== active || now - active.last < Number(interval)) return;
        active.last = now;
        deliver(callback, encode("ready", position(value)));
      }, error => {
        if (locationWatch !== active) return;
        stopLocation();
        deliver(callback, encode(error.code === 1 ? "denied" : "failed", [error.message]));
      }, { enableHighAccuracy: high === "1", timeout: Number(timeout), maximumAge: Number(maxAge) });
      locationWatch = active;
    },
    location_stop: () => stopLocation("Location watch stopped"),
    sensor_start: async ([sensor, interval]) => {
      if (!["gyroscope", "accelerometer"].includes(sensor) || !("DeviceMotionEvent" in window)) throw unsupported(sensor);
      const token = {};
      pendingSensors.set(sensor, token);
      try {
        const permission = typeof DeviceMotionEvent.requestPermission === "function"
          ? await DeviceMotionEvent.requestPermission() : "granted";
        if (permission !== "granted") throw new CommandError("denied", "Motion permission was denied");
      } finally {
        if (pendingSensors.get(sensor) !== token) throw cancelled("Sensor start was cancelled");
        pendingSensors.delete(sensor);
      }
      if (samples.size === 0) window.addEventListener("devicemotion", motion);
      samples.set(sensor, { interval: Number(interval), data: samples.get(sensor)?.data });
    },
    sensor_read: ([sensor]) => {
      const sample = samples.get(sensor)?.data;
      if (!sample) throw failed("No sensor sample is available");
      return sample;
    },
    sensor_stop: ([sensor]) => {
      pendingSensors.delete(sensor);
      samples.delete(sensor);
      if (samples.size === 0) window.removeEventListener("devicemotion", motion);
    },
    share: async ([title, text, url, ...paths]) => {
      if (!navigator.share) throw unsupported("Sharing");
      const data = {};
      if (title) data.title = title;
      if (text) data.text = text;
      if (url) data.url = safeUrl(url);
      if (paths.length) {
        const attachments = paths.map(path => {
          const blob = files.get(path) ?? fileForUrl(path);
          if (blob) return sharedFile(path, blob);
          return fetch(safeUrl(path)).then(async response => {
            if (!response.ok) throw failed("A shared file could not be read");
            return sharedFile(path, await response.blob());
          });
        });
        // Local file sharing can begin during the original input event.
        data.files = attachments.every(file => file instanceof File) ? attachments : await Promise.all(attachments);
      }
      if (navigator.canShare && !navigator.canShare(data)) throw unsupported("This share content");
      await navigator.share(data);
    },
    player_open: async ([id, kind, source, autoplay, loop, mute, resume, placement]) => {
      const url = safeUrl(source);
      closePlayer(id);
      const media = document.createElement(kind === "video" ? "video" : "audio");
      const inline = kind === "video" && placement === "inline";
      media.controls = !inline; media.playsInline = true; media.preload = "metadata";
      media.loop = loop === "1"; media.muted = mute === "1"; media.src = url;
      if (Number(resume) > 0) media.currentTime = Number(resume) / 1000;
      const entry = { media, inline, dialog: inline ? undefined : mediaDialog(media, kind === "video" ? "Video playback" : "Audio playback", () => {
        if (players.get(id) === entry) closePlayer(id);
      }) };
      players.set(id, entry);
      if (inline) syncMedia();
      if (autoplay === "1") await media.play();
    },
    player_control: async ([id, command, value, ...parameters]) => {
      const media = players.get(id)?.media;
      if (!media) throw failed("Player is closed");
      switch (command) {
        case "play": await media.play(); break;
        case "pause": media.pause(); break;
        case "seek": media.currentTime = Math.max(0, Number(value) / 1000); break;
        case "rate": media.playbackRate = Number(value); break;
        case "fullscreen":
          if (value === "1") {
            if (media.requestFullscreen) await media.requestFullscreen();
            else if (media.webkitEnterFullscreen) media.webkitEnterFullscreen();
            else throw unsupported("Video fullscreen");
          } else if (document.fullscreenElement === media) await document.exitFullscreen();
          else if (media.webkitDisplayingFullscreen) media.webkitExitFullscreen();
          break;
        case "volume": media.volume = Number(value); break;
        case "mute": media.muted = value === "1"; break;
        case "loop": media.loop = value === "1"; break;
        case "pip":
          if (value === "1") {
            if (document.pictureInPictureEnabled && media.requestPictureInPicture) await media.requestPictureInPicture();
            else if (media.webkitSupportsPresentationMode?.("picture-in-picture")) media.webkitSetPresentationMode("picture-in-picture");
            else throw unsupported("Picture in picture");
          } else if (document.pictureInPictureElement === media) await document.exitPictureInPicture();
          else if (media.webkitPresentationMode === "picture-in-picture") media.webkitSetPresentationMode("inline");
          break;
        case "media_session":
          mediaSession(id, value === "1" ? { title: parameters[0], artist: parameters[1], album: parameters[2] } : null);
          break;
        case "subtitle_language": {
          const tracks = [...media.textTracks];
          const selected = value ? tracks.find(track => track.language.toLowerCase() === value.toLowerCase())
            ?? tracks.find(track => track.language.split("-")[0].toLowerCase() === value.split("-")[0].toLowerCase()) : undefined;
          if (value && !selected) throw unsupported("The requested subtitle language");
          for (const track of tracks) track.mode = track === selected ? "showing" : "disabled";
          break;
        }
        case "web_vtt": {
          for (const previous of media.querySelectorAll("track[data-ff-web-vtt]")) previous.remove();
          if (!value) break;
          const track = document.createElement("track");
          track.kind = "subtitles"; track.srclang = parameters[0]; track.label = parameters[1];
          track.dataset.ffWebVtt = "";
          track.src = safeUrl(value);
          const loaded = awaitEvent(track, "load");
          media.append(track);
          track.track.mode = "showing";
          try { await loaded; } catch (error) { track.remove(); throw error; }
          break;
        }
        default: throw failed("Unknown player control");
      }
    },
    player_status: ([id]) => {
      const media = players.get(id)?.media;
      if (!media) throw failed("Player is closed");
      const milliseconds = seconds => Number.isFinite(seconds) ? Math.round(seconds * 1000) : "";
      const state = media.error ? "failed" : media.ended ? "ended" : media.readyState < 1 ? "loading" : media.paused ? "paused" : "playing";
      return [state, milliseconds(media.currentTime), milliseconds(media.duration),
        media.buffered.length ? milliseconds(media.buffered.end(media.buffered.length - 1)) : ""];
    },
    player_close: ([id]) => closePlayer(id),
    barcodes: async ([id, ...formats]) => {
      if (!globalThis.BarcodeDetector) throw unsupported("Barcode recognition");
      if (camera?.surface !== id) throw failed("This camera preview is inactive");
      const current = camera;
      if (current.video.readyState < 2) await awaitEvent(current.video, "loadeddata");
      const available = await BarcodeDetector.getSupportedFormats();
      const chosen = formats.length ? formats.filter(format => available.includes(format)) : available;
      if (!chosen.length) throw unsupported("Requested barcode formats");
      const detected = await new BarcodeDetector({ formats: chosen }).detect(current.video);
      if (camera !== current) throw cancelled("Camera was closed");
      return detected.slice(0, 16).flatMap(code => [code.format, code.rawValue.slice(0, 4096)]);
    },
    camera: async ([command, facing, surface]) => {
      if (command === "close") { closeCamera(); return; }
      if (command === "close_inline") { if (camera?.surface === surface || !camera) closeCamera(); return; }
      if (command === "inline") { await openCamera(facing, surface); return; }
      const transient = !camera;
      const current = camera ?? await openCamera(facing);
      if (command === "preview") return;
      if (command === "photo") {
        try {
          if (current.video.readyState < 2) await awaitEvent(current.video, "loadeddata");
          if (camera !== current) throw new CommandError("cancelled", "Camera was closed");
          const scale = Math.min(1, 4096 / current.video.videoWidth, 4096 / current.video.videoHeight);
          return output(await canvasFrame(current.video, Math.round(current.video.videoWidth * scale), Math.round(current.video.videoHeight * scale)));
        } finally { if (transient && camera === current) closeCamera(); }
      }
      if (command !== "video" || typeof MediaRecorder !== "function") throw unsupported("Video recording");
      if (current.recording) {
        const recording = current.recording;
        current.recording = undefined;
        return output(await stopRecorder(recording));
      }
      current.recording = makeRecorder(current.stream, false);
      return ["recording"];
    },
    record: async ([id, command]) => {
      if (command === "start") {
        if (recorders.has(id)) throw failed("Recorder is already active");
        if (!navigator.mediaDevices?.getUserMedia || typeof MediaRecorder !== "function") throw unsupported("Audio recording");
        const pending = {};
        recorders.set(id, pending);
        const stream = await navigator.mediaDevices.getUserMedia({ audio: true }).catch(error => {
          if (recorders.get(id) === pending) recorders.delete(id);
          throw error;
        });
        if (disposed || recorders.get(id) !== pending) {
          stream.getTracks().forEach(track => track.stop());
          throw new CommandError("cancelled", "Recorder was released");
        }
        try { recorders.set(id, makeRecorder(stream, true)); }
        catch (error) { recorders.delete(id); stream.getTracks().forEach(track => track.stop()); throw error; }
        return ["recording"];
      }
      const recording = recorders.get(id);
      recorders.delete(id);
      if (command === "cancel") { stopRecorder(recording); return; }
      if (!recording?.recorder || command !== "stop") throw failed("Recorder is inactive");
      return output(await stopRecorder(recording));
    },
    thumbnail,
    vibration: ([duration]) => {
      if (!navigator.vibrate) throw unsupported("Vibration");
      if (!navigator.vibrate(Number(duration))) throw failed("The browser rejected vibration");
    },
    random: ([size]) => {
      const bytes = Number(size);
      if (!Number.isInteger(bytes) || bytes < 0 || bytes > 32_768) throw failed("Invalid random byte count");
      return [hex(crypto.getRandomValues(new Uint8Array(bytes)))];
    },
    image_transform: imageTransform,
    browser_file: file,
  };

  return {
    command(callback, packet) {
      if (disposed) return;
      // Call the browser API in this stack frame so it can observe user activation.
      const execute = async () => {
        try {
          const [name, args] = decode(packet);
          if (!Object.hasOwn(operations, name)) throw unsupported(name);
          const fields = await operations[name](args, callback);
          const watchingRecords = name === "record_store" && args[2] === "watch";
          if (!disposed && name !== "network_watch" && !watchingRecords) deliver(callback, encode("ready", fields ?? []));
        } catch (error) {
          const status = error.status ?? (error.name === "NotAllowedError" || error.name === "SecurityError" ? "denied"
            : error.name === "AbortError" ? "cancelled" : error.name === "NotSupportedError" ? "unsupported" : "failed");
          if (!disposed) deliver(callback, encode(status, [String(error.message).slice(0, 800)]));
        }
      };
      void execute();
    },
    releaseFile,
    syncMedia,
    dispose() {
      disposed = true;
      stopLocation();
      stopNetwork();
      stopLifecycle();
      for (const id of players.keys()) closePlayer(id);
      for (const recording of recorders.values()) stopRecorder(recording);
      recorders.clear();
      closeCamera();
      for (const url of files.keys()) releaseFile(url);
      owners.clear();
      pendingSensors.clear();
      transfers.dispose();
      speech.dispose();
      liveTranscription.dispose();
      gl.dispose();
      sockets.dispose();
      peers?.dispose();
      streams.dispose();
      uploads.dispose();
      records.dispose();
      samples.clear();
      void wake().catch(() => {});
      document.removeEventListener("visibilitychange", resumeDisplay);
      window.removeEventListener("devicemotion", motion);
    },
  };
}
