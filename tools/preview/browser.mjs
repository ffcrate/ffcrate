// First-party Canvas 2D bridge for ffcrate_preview::browser_preview!.
import { CanvasImages, ImageSource } from "./image-cache.mjs";

const OP = Object.freeze({
  mount: 0, configure: 1, dimension: 2, option: 3, frame: 4, pointer: 5, wheel: 6,
  key: 7, text: 8, blur: 9, context: 10, focus: 11, magnify: 12, unmount: 13, worklet: 14,
  labels: 15,
  action: 16,
});
const devices = { macos: 0, windows: 1, ios: 2, android: 3, canvas: 4 };
const keys = ["Tab", "Enter", "Escape", " ", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown",
  "Home", "End", "Backspace", "Delete", "a", "c", "v", "x", "z", "y", "PageUp", "PageDown"];
const encoder = new TextEncoder();
const decoder = new TextDecoder();
const zeroWidth = "\u200b";
const modules = new Map();
const defaultImages = new ImageSource();

async function compile(url) {
  if (url instanceof WebAssembly.Module) return url;
  if (!modules.has(url)) {
    modules.set(url, fetch(url).then(async response => {
      if (!response.ok) throw new Error(`Preview WebAssembly: ${response.status}`);
      if (response.headers.get("Content-Type")?.split(";")[0] === "application/wasm") {
        return WebAssembly.compileStreaming(response);
      }
      return WebAssembly.compile(await response.arrayBuffer());
    }).catch(error => { modules.delete(url); throw error; }));
  }
  return modules.get(url);
}

function cssColor(value) {
  return `#${(value >>> 0).toString(16).padStart(8, "0")}`;
}

function rect(ctx, x, y, w, h, radius = 0) {
  w = Math.max(0, w);
  h = Math.max(0, h);
  ctx.beginPath();
  ctx.roundRect(x, y, w, h, Math.max(0, Math.min(radius, w / 2, h / 2)));
}

function fill(ctx, x, y, w, h, color, radius = 0) {
  if (w <= 0 || h <= 0) return;
  ctx.fillStyle = color;
  if (!radius) { ctx.fillRect(x, y, w, h); return; }
  rect(ctx, x, y, w, h, radius);
  ctx.fill();
}

function chrome(ctx, config, [w, h, left, top, contentWidth]) {
  const dark = config.theme === "dark";
  const base = dark ? "#1b2736" : "#f2f6fa";
  const border = dark ? "#415368" : "#ced9e5";
  const ink = dark ? "#d5e2ef" : "#273b51";
  const desktop = config.device === "macos" || config.device === "windows";
  const ios = config.device === "ios";
  fill(ctx, 0, 0, w, h, base);
  ctx.font = "600 12px system-ui";
  ctx.textBaseline = "middle";
  ctx.direction = "ltr";
  ctx.fillStyle = ink;
  if (desktop) {
    fill(ctx, 0, top - 1, w, 1, border);
    const y = top / 2;
    if (config.device === "macos") {
      ["#ff6058", "#ffbd2e", "#28c840"].forEach((color, i) => fill(ctx, 12 + i * 19, y - 5, 10, 10, color, 5));
      ctx.fillStyle = ink;
      ctx.textAlign = "center";
      ctx.fillText(config.title, w / 2, y, w - 140);
    } else {
      ctx.fillText(config.title, 14, y, w - 150);
      ctx.lineWidth = 1.2;
      ctx.strokeStyle = ink;
      ctx.beginPath();
      ctx.moveTo(w - 111, y + 1); ctx.lineTo(w - 101, y + 1);
      ctx.rect(w - 72, y - 4, 9, 9);
      ctx.moveTo(w - 30, y - 4); ctx.lineTo(w - 21, y + 5);
      ctx.moveTo(w - 21, y - 4); ctx.lineTo(w - 30, y + 5);
      ctx.stroke();
    }
  } else if (config.device !== "canvas") {
    const portrait = config.orientation !== "landscape";
    if (top) {
      const statusY = ios ? 25 : top / 2;
      ctx.fillText("9:41", Math.max(left, 22), statusY);
      fill(ctx, left + contentWidth - 42, statusY - 4, 18, 8, ink, 2);
      fill(ctx, left + contentWidth - 23, statusY - 2, 2, 4, ink, 1);
      for (let i = 0; i < 4; i++) fill(ctx, left + contentWidth - 61 + 4 * i, statusY + 4 - (3 + 2 * i), 2, 3 + 2 * i, ink, 1);
    }
    if (ios) {
      if (portrait) fill(ctx, w / 2 - 52, 14, 104, 24, "#10141b", 12);
      else fill(ctx, 13, h / 2 - 48, 24, 96, "#10141b", 12);
    } else {
      fill(ctx, w / 2 - 5, 8, 10, 10, "#151e28", 5);
    }
    fill(ctx, w / 2 - (ios ? 57 : 35), h - 11, ios ? 114 : 70, 4, ink, 2);
  }
  ctx.textAlign = "left";
}

/** Mount a Wasm Scene, which owns its state per preview. The editor is a real textarea for IME. */
export async function createDevicePreview({
  canvas, editor, wasm, onCommand = () => {}, onSystem, imageSource = defaultImages, imageLimits = {},
}) {
  if (!canvas || !editor) throw new TypeError("A canvas and a textarea are required");
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas 2D is unavailable");
  const scratch = document.createElement("canvas");
  const scratchCtx = scratch.getContext("2d");
  const controller = new AbortController();
  const signal = controller.signal;
  const motion = matchMedia("(prefers-reduced-motion: reduce)");
  const images = new CanvasImages({ source: imageSource, ...imageLimits, invalidate: () => { dirty = true; } });
  const captured = new Set();
  let api, geometry, scale = 1, frameId, dirty = true, holdingFocus = false, composing = false;
  let active = true;
  let config = { device: "ios", orientation: "portrait", theme: "light", title: "FFCrate", width: 620, height: 320 };

  function read(ptr, len) {
    return decoder.decode(new Uint8Array(api.memory.buffer, ptr, len));
  }
  function invoke(op, a = 0, b = 0, c = 0, d = 0, e = 0, f = 0) {
    return api.ffp_invoke(op, a, b, c, d, e, f);
  }
  function send(op, value) {
    const bytes = encoder.encode(value);
    const ptr = api.ffp_input(bytes.length);
    if (!ptr) return;
    new Uint8Array(api.memory.buffer, ptr, bytes.length).set(bytes);
    invoke(op);
  }
  function font(ptr, len, size, flags) {
    const named = read(ptr, len);
    const family = named && named !== "system" ? `"${named.replace(/["\\]/g, "")}", ` : "";
    ctx.font = `${flags & 2 ? "italic " : ""}${flags & 1 ? 700 : 400} ${Math.max(size, 1)}px ${family}${flags & 4 ? "ui-monospace, monospace" : "system-ui, sans-serif"}`;
  }
  const imports = {
    text_direction(rtl) { ctx.direction = rtl ? "rtl" : "ltr"; },
    begin() {
      const [w, h, x, y, cw, ch] = geometry;
      ctx.setTransform(scale, 0, 0, scale, 0, 0);
      ctx.clearRect(0, 0, w, h);
      ctx.save();
      const radius = config.device === "ios" ? 34 : config.device === "android" ? 25 : config.device === "canvas" ? 0 : 11;
      rect(ctx, 0, 0, w, h, radius);
      ctx.clip();
      chrome(ctx, config, geometry);
      rect(ctx, x, y, cw, ch);
      ctx.clip();
      ctx.translate(x, y);
    },
    finish() { ctx.restore(); },
    fill(x, y, w, h, rgba, radius) { fill(ctx, x, y, w, h, cssColor(rgba), radius); },
    ellipse(x, y, w, h, rgba) {
      if (w <= 0 || h <= 0) return;
      ctx.beginPath();
      ctx.ellipse(x + w / 2, y + h / 2, w / 2, h / 2, 0, 0, 2 * Math.PI);
      ctx.fillStyle = cssColor(rgba);
      ctx.fill();
    },
    clip(x, y, w, h, radius) { ctx.save(); rect(ctx, x, y, w, h, radius); ctx.clip(); },
    transform_canvas(a, b, c, d, tx, ty) { ctx.save(); ctx.transform(a, b, c, d, tx, ty); },
    unclip() { ctx.restore(); },
    scale_canvas(anchorX, anchorY, x, y) {
      ctx.save();
      ctx.transform(x, 0, 0, y, anchorX * (1 - x), anchorY * (1 - y));
    },
    blur(x, y, w, h, radius, corners, tint) {
      if (w <= 0 || h <= 0) return;
      if (radius > 0) {
        ctx.save();
        rect(ctx, x, y, w, h, corners);
        ctx.clip();
        const [width, height, left, top] = geometry;
        const filtered = "filter" in ctx;
        const down = filtered ? 1 : Math.max(2, Math.round(radius / 2));
        const sw = Math.ceil(canvas.width / down), sh = Math.ceil(canvas.height / down);
        if (scratch.width !== sw || scratch.height !== sh) { scratch.width = sw; scratch.height = sh; }
        else scratchCtx.clearRect(0, 0, sw, sh);
        scratchCtx.drawImage(canvas, 0, 0, sw, sh);
        if (filtered) {
          ctx.filter = `blur(${Math.min(64, radius) * scale}px)`;
        }
        ctx.drawImage(scratch, -left, -top, width, height);
        ctx.restore();
      }
      fill(ctx, x, y, w, h, cssColor(tint), corners);
    },
    text(x, y, ptr, len, name, nameLen, size, flags, rgba) {
      if (!len) return;
      font(name, nameLen, size, flags);
      const value = read(ptr, len);
      const lineCenter = y + Math.ceil(size * 1.32) / 2;
      ctx.textBaseline = "alphabetic";
      const { fontBoundingBoxAscent: ascent, fontBoundingBoxDescent: descent } = ctx.measureText(value);
      ctx.fillStyle = cssColor(rgba);
      // Rust supplies the top of its line box. Keep the baseline stable as the text changes.
      if (Number.isFinite(ascent) && Number.isFinite(descent)) {
        ctx.fillText(value, x, lineCenter + (ascent - descent) / 2);
      } else {
        ctx.textBaseline = "middle";
        ctx.fillText(value, x, lineCenter);
      }
    },
    measure(ptr, len, name, nameLen, size, flags) {
      font(name, nameLen, size, flags);
      return ctx.measureText(read(ptr, len)).width;
    },
    glyph(x, y, w, h, code, name, nameLen, size, rgba) {
      font(name, nameLen, size, 0);
      ctx.textBaseline = "alphabetic";
      ctx.fillStyle = cssColor(rgba);
      const value = String.fromCodePoint(code);
      const ink = ctx.measureText(value);
      ctx.fillText(value, x + (w + ink.actualBoundingBoxLeft - ink.actualBoundingBoxRight) / 2,
        y + (h + ink.actualBoundingBoxAscent - ink.actualBoundingBoxDescent) / 2);
    },
    image(x, y, w, h, ptr, len, fit, cx, cy, cw, ch, opacity) {
      const resource = images.get(read(ptr, len));
      if (!resource || w <= 0 || h <= 0 || opacity <= 0) return;
      const sw = cw * resource.naturalWidth, sh = ch * resource.naturalHeight;
      if (!sw || !sh) return;
      const contain = Math.min(w / sw, h / sh);
      const ratio = fit === 1 ? Math.max(w / sw, h / sh)
        : fit === 3 ? 1 : fit === 4 ? Math.min(1, contain) : contain;
      const dw = fit === 2 ? w : sw * ratio, dh = fit === 2 ? h : sh * ratio;
      ctx.save();
      rect(ctx, x, y, w, h);
      ctx.clip();
      ctx.globalAlpha = opacity;
      ctx.drawImage(resource, cx * resource.naturalWidth, cy * resource.naturalHeight, sw, sh,
        x + (w - dw) / 2, y + (h - dh) / 2, dw, dh);
      ctx.restore();
    },
    clipboard(ptr, len) {
      const value = read(ptr, len);
      if (navigator.clipboard) {
        void navigator.clipboard.writeText(value).catch(() => onCommand("copy", value));
      } else {
        queueMicrotask(() => onCommand("copy", value));
      }
    },
    host_command(kind, ptr, len) {
      const value = read(ptr, len);
      if (kind !== 3) {
        queueMicrotask(() => { if (!signal.aborted) onCommand(kind === 2 ? "worklet" : kind ? "system" : "open", value); });
        return;
      }
      const split = value.indexOf("\0");
      const action = value.slice(0, split);
      if (!onSystem || signal.aborted || split < 1 || !/^\d+$/.test(action)) return;
      // Start during the original input event. Deliver replies after Wasm returns.
      onSystem(value.slice(split + 1), reply => {
        queueMicrotask(() => {
          if (!signal.aborted) send(OP.action, `system\0${action}\0${reply}`);
        });
      });
    },
  };
  api = (await WebAssembly.instantiate(await compile(wasm), { ffcrate_canvas: imports })).exports;
  if (api.ffp_version() !== 1) throw new Error("Incompatible FFCrate preview module");

  function setGeometry() {
    invoke(OP.configure, devices[config.device] ?? devices.canvas,
      Number(config.orientation === "landscape"), Number(config.theme === "dark"), Number(motion.matches),
      config.width, config.height);
    geometry = Array.from({ length: 6 }, (_, i) => invoke(OP.dimension, i));
    const [w, h] = geometry;
    scale = Math.min(devicePixelRatio || 1, 3);
    const rasterWidth = Math.ceil(w * scale), rasterHeight = Math.ceil(h * scale);
    if (canvas.width !== rasterWidth || canvas.height !== rasterHeight) {
      canvas.width = rasterWidth; canvas.height = rasterHeight;
    }
    canvas.style.setProperty("--preview-width", `${w}px`);
    canvas.style.setProperty("--preview-aspect", `${w} / ${h}`);
    canvas.style.setProperty("--preview-height-fit", `${75 * w / h}vh`);
    canvas.style.setProperty("--preview-height-limit", `${760 * w / h}px`);
    canvas.dataset.device = config.device;
    dirty = true;
  }

  function setupEditor() {
    editor.value = zeroWidth;
    editor.setSelectionRange(1, 1);
  }

  function syncFocus() {
    if (!holdingFocus || composing) return;
    const editing = invoke(OP.focus) === 1;
    if (editing && document.activeElement !== editor) {
      setupEditor();
      editor.focus({ preventScroll: true });
    } else if (!editing && document.activeElement === editor) {
      canvas.focus({ preventScroll: true });
    }
  }

  function step(now) {
    if (!geometry) return;
    const dpr = Math.min(devicePixelRatio || 1, 3);
    if (scale !== dpr) setGeometry();
    const changed = invoke(OP.frame, now, Number(dirty));
    dirty = false;
    if (changed) syncFocus();
  }

  function tick(now) {
    step(now);
    frameId = requestAnimationFrame(tick);
  }

  function local(event) {
    const box = canvas.getBoundingClientRect();
    const [w, h, left, top] = geometry;
    return [(event.clientX - box.left) * w / box.width - left, (event.clientY - box.top) * h / box.height - top];
  }

  function samplePointer(event, phase) {
    const [x, y] = local(event);
    const now = performance.now();
    const time = event.timeStamp >= 0 && event.timeStamp <= now ? event.timeStamp : now;
    invoke(OP.pointer, event.pointerId, phase, x, y, time);
  }

  function pointer(event, phase) {
    if (!geometry || (phase === 0 && event.button !== 0)) return;
    if (phase === 0) {
      event.preventDefault();
      holdingFocus = true;
      canvas.setPointerCapture(event.pointerId);
      captured.add(event.pointerId);
      if (document.activeElement !== editor) canvas.focus({ preventScroll: true });
    }
    if (phase === 1 && captured.has(event.pointerId) && (config.device === "ios" || config.device === "android")) {
      const samples = event.getCoalescedEvents?.() ?? [];
      for (const sample of samples) samplePointer(sample, phase);
      const last = samples.at(-1);
      if (!last || last.timeStamp !== event.timeStamp || last.clientX !== event.clientX || last.clientY !== event.clientY) {
        samplePointer(event, phase);
      }
    } else {
      samplePointer(event, phase);
    }
    if (phase >= 2) captured.delete(event.pointerId);
    if (phase !== 1) { step(performance.now()); syncFocus(); }
  }
  for (const [i, type] of ["pointerdown", "pointermove", "pointerup", "pointercancel"].entries()) {
    canvas.addEventListener(type, event => pointer(event, i), { signal });
  }
  canvas.addEventListener("lostpointercapture", event => {
    if (captured.has(event.pointerId)) pointer(event, 3);
  }, { signal });
  canvas.addEventListener("pointerleave", event => {
    if (geometry && !captured.size) invoke(OP.pointer, event.pointerId, 1, -1, -1, performance.now());
  }, { signal });
  canvas.addEventListener("contextmenu", event => {
    if (!geometry) return;
    event.preventDefault();
    invoke(OP.context, ...local(event));
  }, { signal });
  canvas.addEventListener("wheel", event => {
    if (!geometry) return;
    const [x, y] = local(event);
    if (event.ctrlKey) {
      event.preventDefault();
      invoke(OP.magnify, x, y, Math.exp(-event.deltaY * 0.01));
      return;
    }
    const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? geometry[5] : geometry[0] / canvas.getBoundingClientRect().width;
    if (invoke(OP.wheel, x, y, event.deltaX * unit, event.deltaY * unit)) event.preventDefault();
  }, { passive: false, signal });

  for (const element of [canvas, editor]) {
    element.addEventListener("focus", () => { holdingFocus = true; }, { signal });
    element.addEventListener("blur", event => {
      if (event.relatedTarget === canvas || event.relatedTarget === editor) return;
      holdingFocus = composing = false;
      captured.clear();
      invoke(OP.blur);
    }, { signal });
    element.addEventListener("keydown", event => {
      if (event.isComposing || composing) return;
      if (event.key === "F6") {
        event.preventDefault();
        canvas.dispatchEvent(new CustomEvent("ffcrate-preview-exit"));
        return;
      }
      const shortcut = event.metaKey || event.ctrlKey;
      const name = event.key.length === 1 ? event.key.toLowerCase() : event.key;
      const index = keys.indexOf(name);
      if (index < 0 || (!shortcut && index >= 12)) return;
      if (shortcut && name === "v" && document.activeElement === editor) return;
      if (name === " " && document.activeElement === editor && !shortcut) return;
      if (shortcut && index < 12 && index !== 6 && index !== 7) return;
      event.preventDefault();
      invoke(OP.key, index, Number(event.shiftKey), Number(shortcut));
      step(performance.now());
      syncFocus();
    }, { signal });
  }
  editor.addEventListener("compositionstart", () => { composing = true; }, { signal });
  editor.addEventListener("compositionend", event => {
    composing = false;
    if (event.data) send(OP.text, event.data);
    setupEditor();
  }, { signal });
  editor.addEventListener("paste", event => {
    const text = event.clipboardData?.getData("text/plain");
    if (text) { event.preventDefault(); send(OP.text, text); setupEditor(); }
  }, { signal });
  editor.addEventListener("beforeinput", event => {
    if (composing || event.isComposing || !event.cancelable) return;
    const type = event.inputType;
    if (type === "insertText" || type === "insertReplacementText") {
      event.preventDefault();
      send(OP.text, event.data ?? "");
    } else if (["deleteContentBackward", "deleteContentForward", "insertLineBreak", "insertParagraph"].includes(type)) {
      event.preventDefault();
      const key = type === "deleteContentBackward" ? 10 : type === "deleteContentForward" ? 11 : 1;
      invoke(OP.key, key);
    }
  }, { signal });
  editor.addEventListener("input", event => {
    if (composing || event.isComposing) return;
    const value = editor.value.replace(/^\u200b/, "");
    if (value) send(OP.text, value);
    setupEditor();
  }, { signal });
  motion.addEventListener("change", () => { if (geometry) setGeometry(); }, { signal });
  frameId = requestAnimationFrame(tick);

  return {
    mount(scene, next = {}) {
      config = { ...config, ...next };
      holdingFocus = false;
      send(OP.mount, scene);
      if (onSystem) send(OP.option, "host-system\0yes");
      if (next.labels) send(OP.labels, next.labels);
      setGeometry();
      step(performance.now());
    },
    configure(next) {
      config = { ...config, ...next };
      if (geometry) { setGeometry(); step(performance.now()); }
    },
    setActive(next) {
      if (active === next) return;
      active = next;
      if (active) frameId = requestAnimationFrame(tick);
      else cancelAnimationFrame(frameId);
    },
    option(name, value) { send(OP.option, `${name}\0${value}`); },
    action(id, value) { send(OP.action, `${value === undefined ? "press" : "change"}\0${id}\0${value ?? ""}`); },
    worklet(kind, lane, value = "") { send(OP.worklet, `${kind}\0${lane}\0${value}`); },
    dimensions() { return [...(geometry || [])]; },
    async registerFont(family, source) {
      const face = new FontFace(family, `url(${JSON.stringify(source)})`);
      document.fonts.add(await face.load());
      dirty = true;
    },
    async snapshot() {
      step(performance.now());
      return new Promise((resolve, reject) => canvas.toBlob(blob => {
        if (blob) resolve(blob); else reject(new Error("PNG encoding failed"));
      }, "image/png"));
    },
    dispose() {
      images.dispose();
      controller.abort();
      cancelAnimationFrame(frameId);
      invoke(OP.unmount);
    },
  };
}
