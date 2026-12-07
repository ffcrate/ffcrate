import { createLibraryWorklets } from "./library-worklets.js";
import { downloadPng } from "./download.js";
import { locale, number, t } from "./i18n.js";

const revision = new URL(import.meta.url).search;
const { createDevicePreview } = await import(`./preview/browser.mjs${revision}`);
const gallery = new URL(`./preview/app.wasm${revision}`, import.meta.url).href;
const fonts = [
  ["FFCrate Display", "./preview/ffcrate-display.ttf"],
  ["FFCrate Controls", "./preview/ffcrate-controls.ttf"],
  ["FFCrate Navigation", "./preview/ffcrate-nav.ttf"],
];
const settings = new Set(["device", "orientation", "theme", "scene", "zoom"]);
const notify = text => { document.querySelector("#notification").textContent = text; };
let fontsReady;
let labelsRequest;

function loadLabels() {
  labelsRequest ??= fetch(new URL(`./preview-copy-${locale.toLowerCase()}.json`, import.meta.url))
    .then(response => response.ok ? response.json() : {})
    .then(entries => [locale, ...Object.entries(entries).flat()].join("\0"))
    .catch(() => locale);
  return labelsRequest;
}

async function setup(root, signal) {
  const stage = root.querySelector("[data-preview-stage]");
  const canvas = stage.querySelector("[data-preview-canvas]");
  const editor = stage.querySelector("[data-preview-editor]");
  const loading = stage.querySelector("[data-preview-load]");
  const form = root.querySelector("[data-preview-options]");
  const snapshot = root.querySelector("[data-preview-snapshot]");
  const dimensions = root.querySelector("[data-preview-geometry]");
  const file = root.querySelector("[data-preview-file]");
  const stock = root.querySelector("[data-preview-stock]");
  const devicePage = root.classList.contains("device-preview");
  const library = root.classList.contains("library-sandbox");
  const component = root.dataset.preview.split(":")[1];
  const courseHost = root.dataset.preview.startsWith("night-signal:")
    ? (await import(`./course-audio.js${revision}`)).courseAudio()
    : root.dataset.preview.startsWith("field-notes:")
      ? (await import(`./course-files.js${revision}`)).courseFiles()
      : null;
  if (signal.aborted) return;
  let preview, scene, width, height, source = gallery, busy = false;
  let custom = false;
  let labels = locale;
  let windowMode = "normal", statusOpen = false;
  const worklets = library && component === "worklets"
    ? createLibraryWorklets((kind, lane, value) => preview.worklet(kind, lane, value)) : null;

  function value(name) { return form.elements.namedItem(name)?.value; }

  function config() {
    const device = value("device") || "canvas";
    const theme = value("theme") || "site";
    stage.dataset.profile = device;
    return {
      device,
      orientation: value("orientation") || "portrait",
      theme: theme === "site" ? document.documentElement.dataset.theme : theme,
      title: custom ? "FFCrate" : devicePage ? `${t(value("scene"))} · FFCrate` : canvas.getAttribute("aria-label"),
      width: Math.max(240, Math.round(stage.clientWidth)),
      height: devicePage ? 300 : stage.clientHeight,
      labels,
    };
  }

  function setOption(input) {
    if (!input.name || settings.has(input.name)) return;
    const value = input.type === "checkbox" ? (input.checked ? "on" : "off") : input.value;
    preview.option(input.name, value);
    const output = input.closest(".preview-option")?.querySelector("output");
    if (output) output.value = input.value;
  }

  function update(remount = false) {
    if (!preview || signal.aborted) return;
    const options = config();
    const next = value("scene") || root.dataset.preview;
    width = options.width;
    height = options.height;
    if (remount || scene !== next) {
      worklets?.dispose();
      courseHost?.reset();
      scene = next;
      windowMode = "normal";
      statusOpen = false;
      preview.mount(scene, options);
      for (const input of form.elements) setOption(input);
    } else {
      preview.configure(options);
    }
    stage.dataset.zoom = value("zoom") || "fit";
    const orientation = form.elements.namedItem("orientation");
    if (orientation) orientation.disabled = options.device === "macos" || options.device === "windows";
    if (dimensions) {
      const [w, h, , , contentW, contentH] = preview.dimensions();
      dimensions.value = t("geometry", { width: number.format(w), height: number.format(h),
        contentWidth: number.format(contentW), contentHeight: number.format(contentH) });
    }
  }

  function onCommand(kind, value) {
    if (signal.aborted || !preview) return;
    if (kind === "worklet" && worklets) {
      worklets.command(value);
      return;
    }
    if (kind === "system" && (component === "title-bar" || component === "window-button")) {
      const next = {
        Close: "closed", Minimize: "minimized",
        ToggleMaximized: windowMode === "maximized" ? "normal" : "maximized",
      }[value];
      if (next) {
        windowMode = next;
        preview.option("window-mode", next);
        notify(t(next));
        return;
      }
    }
    if (kind === "system" && component === "menu-bar-extra" && value === "ToggleMenuBarExtra") {
      statusOpen = !statusOpen;
      preview.option("status-open", statusOpen ? "on" : "off");
      notify(t(statusOpen ? "statusOpen" : "statusClosed"));
      return;
    }
    if (kind === "copy") { notify(t("clipboard")); return; }
    if (kind === "open") {
      try {
        const url = new URL(value, location.href);
        if (url.protocol === "https:" || (url.protocol === "http:" && url.origin === location.origin)) {
          window.open(url.href, "_blank", "noopener,noreferrer");
          return;
        }
      } catch {
        // The preview treats invalid platform links as unavailable.
      }
    }
    notify(t("platform"));
  }

  async function load(next, isCustom = false) {
    if (busy || signal.aborted) return;
    busy = true;
    if (snapshot) snapshot.disabled = true;
    try {
      const copy = isCustom ? Promise.resolve("") : loadLabels();
      const nextPreview = await createDevicePreview({ canvas, editor, wasm: next, onCommand,
        onSystem: courseHost?.command });
      if (!signal.aborted) {
        fontsReady ??= Promise.allSettled(fonts.map(([name, path]) => nextPreview.registerFont(name, new URL(path, import.meta.url).href)));
        await fontsReady;
      }
      if (signal.aborted) {
        nextPreview.dispose();
        return;
      }
      preview?.dispose();
      preview = nextPreview;
      source = next;
      custom = isCustom;
      labels = await copy;
      if (signal.aborted) return;
      const activeScene = form.elements.namedItem("scene");
      if (activeScene) activeScene.disabled = custom;
      if (stock) stock.hidden = !custom;
      update(true);
      stage.dataset.ready = "";
      loading.hidden = true;
    } catch (error) {
      if (signal.aborted) return;
      if (preview) notify(t("wasmFailed"));
      else loading.textContent = t("demoFailed");
      console.error(error);
    } finally {
      if (snapshot) snapshot.disabled = !preview;
      busy = false;
    }
  }

  form.addEventListener("submit", event => event.preventDefault());
  form.addEventListener("input", event => {
    if (!preview) return;
    const input = event.target;
    if (settings.has(input.name)) update();
    else setOption(input);
  });
  root.querySelector("[data-preview-reset]").addEventListener("click", () => {
    const picker = form.elements.namedItem("device");
    const profile = picker?.value;
    form.reset();
    if (picker instanceof RadioNodeList) picker.value = profile;
    update(true);
  });
  for (const preset of root.querySelectorAll("[data-preview-preset]")) {
    preset.addEventListener("click", () => {
      if (!preview) return;
      const kept = ["theme", "area", "device"].map(name => form.elements.namedItem(name))
        .filter(Boolean).map(input => [input, input.value]);
      form.reset();
      for (const [input, value] of kept) input.value = value;
      for (const [name, value] of Object.entries(JSON.parse(preset.dataset.previewPreset))) {
        const input = form.elements.namedItem(name);
        if (input.type === "checkbox") input.checked = value === "on";
        else input.value = value;
      }
      for (const input of form.elements) setOption(input);
    });
  }
  canvas.addEventListener("ffcrate-preview-exit", () => {
    (form.querySelector('input[type="radio"]:checked') || form.querySelector("input, select"))
      ?.focus({ preventScroll: true });
  });

  if (devicePage) {
    snapshot.addEventListener("click", async () => {
      snapshot.disabled = true;
      try {
        downloadPng(await preview.snapshot(), `ffcrate-${value("device")}-${custom ? "app" : scene}.png`);
        notify(t("previewSaved"));
      } catch {
        notify(t("previewSaveFailed"));
      } finally {
        snapshot.disabled = false;
      }
    });
    file.addEventListener("change", async () => {
      const chosen = file.files?.[0];
      if (!chosen) return;
      try { await load(await WebAssembly.compile(await chosen.arrayBuffer()), true); }
      catch { notify(t("fileFailed")); }
      file.value = "";
    });
    stock.addEventListener("click", () => { if (source !== gallery) void load(gallery); });
  } else {
    const resizer = new ResizeObserver(() => {
      if ((value("device") || "canvas") !== "canvas") return;
      const size = config();
      if (size.width !== width || size.height !== height) update();
    });
    resizer.observe(stage);
    signal.addEventListener("abort", () => resizer.disconnect(), { once: true });
  }
  const themes = new MutationObserver(() => { if ((value("theme") || "site") === "site") update(); });
  themes.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  signal.addEventListener("abort", () => {
    themes.disconnect();
    worklets?.dispose();
    courseHost?.dispose();
    preview?.dispose();
  }, { once: true });
  await load(gallery);
}

export function mountPreviews(page, signal) {
  const nearby = new IntersectionObserver(entries => {
    for (const entry of entries) {
      if (!entry.isIntersecting || signal.aborted) continue;
      nearby.unobserve(entry.target);
      void setup(entry.target, signal);
    }
  }, { rootMargin: "180px" });
  signal.addEventListener("abort", () => nearby.disconnect(), { once: true });
  for (const root of page.querySelectorAll("[data-preview]")) {
    if (root.hasAttribute("data-preview-defer")) nearby.observe(root);
    else void setup(root, signal);
  }
}
