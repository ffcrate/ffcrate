import { browserNotifications, mountToastTimers } from "./notifications.js";
import { browserSystem } from "./system.js";
import { Worklets } from "./worklets.js";
import { mountViewport } from "./viewport.js";
import { mountEditors } from "./editors.js";
import { mountReveals } from "./reveal.js";
import { mountScrollEdges } from "./scroll-edges.js";
import { mountSortable } from "./sortable.js";
import { mountLayers } from "./layers.js";
import { mountContextMenus } from "./context-menu.js";
import { mountStickySidebars } from "./sticky-sidebar.js";
import { mountMotion } from "./motion.js";
import { mountHero } from "./hero.js";
import { ImageSource } from "./image-cache.mjs";
import { mountWorkbench } from "./workbench.js";

const root = document.querySelector("#ff-root");
const heroes = mountHero(root);
const page = document.documentElement;
const rules = document.querySelector("#ff-rules");
const renderStatus = document.querySelector("#ff-render");
const offlineStatus = document.querySelector("#ff-offline");
const { ffBase: base, ffVersion: version, ffRoute: initialRoute } = document.body.dataset;
const inlineStory = document.body.dataset.workbench === "inline";
const nodes = new Map();
const composing = new WeakSet();
const mountedLists = new Set();
const activeOptions = new WeakMap();
const encoder = new TextEncoder();
const decoder = new TextDecoder();
const imageSource = new ImageSource();
const imagePaths = new WeakMap();
const selectedFiles = new Map();
let wasm;
let worklets;
let updateLayers;
let updateToastTimers;
let enableNotifications;
const notificationsReady = new Promise(resolve => { enableNotifications = resolve; });
const notifications = browserNotifications(base, notificationResult, notificationsReady);
let system;
let updateReveals;
let updateScrollEdges;
let updateStickySidebars;
let updateEditors;
let motion;
let contextMenus;
let patching = false;
let draftTouched = false;
let route = initialRoute;

function writeInput(text) {
  const bytes = encoder.encode(text);
  const start = wasm.ff_input(bytes.length);
  if (!start) throw new Error("Input exceeds the Storybook limit.");
  new Uint8Array(wasm.memory.buffer, start, bytes.length).set(bytes);
}

function readText() {
  return decoder.decode(
    new Uint8Array(wasm.memory.buffer, wasm.ff_output(), wasm.ff_output_len()),
  );
}

function readOutput() {
  return JSON.parse(readText());
}

function syncAttributes(element, attributes) {
  for (const name of element.getAttributeNames()) {
    if (name !== "data-ff-id" && !Object.hasOwn(attributes, name)) element.removeAttribute(name);
  }
  for (const [name, value] of Object.entries(attributes)) {
    if (name === "src" && element.localName === "img") syncImage(element, value);
    else if (element.getAttribute(name) !== value) element.setAttribute(name, value);
  }
  if (element.localName === "img" && !Object.hasOwn(attributes, "src")) {
    imagePaths.delete(element);
  }
  const value = attributes["data-ff-value"];
  if (value !== undefined && !composing.has(element) && element.value !== value) {
    element.value = value;
  }
}

function syncImage(element, path) {
  if (imagePaths.get(element) === path) return;
  imagePaths.set(element, path);
  if (element.getAttribute("src") === path) return;
  if (path.startsWith("blob:")) {
    element.src = path;
    return;
  }
  imageSource.load(path).catch(() => null).then(async blob => {
    if (imagePaths.get(element) !== path) return;
    if (!blob) {
      element.src = path;
      return;
    }
    const url = URL.createObjectURL(blob);
    try {
      element.src = url;
      await element.decode();
    } catch {
      if (imagePaths.get(element) === path) element.src = path;
    } finally {
      URL.revokeObjectURL(url);
    }
  });
}

function syncText(element, value) {
  if (element.firstChild?.nodeType === Node.TEXT_NODE) {
    if (element.firstChild.data !== value) element.firstChild.data = value;
  } else if (value) {
    element.prepend(document.createTextNode(value));
  }
}

function build([id, tag, attrs, text, children], elements, animator, reusable) {
  let element = reusable?.get(id);
  if (element?.localName !== tag) element = animator?.revive(id, tag);
  if (element && !reusable) {
    reusable = new Map(Array.from(element.querySelectorAll("[data-ff-id]"), child => [child.dataset.ffId, child]));
  }
  if (!element) {
    element = ["svg", "path", "circle", "rect", "ellipse", "text", "image"].includes(tag)
      ? document.createElementNS("http://www.w3.org/2000/svg", tag)
      : document.createElement(tag);
  }
  element.dataset.ffId = id;
  elements.set(id, element);
  syncAttributes(element, attrs);
  if (Object.hasOwn(attrs, "data-ff-list")) mountedLists.add(element);
  syncText(element, text);
  const desired = children.map(child => build(child, elements, animator, reusable));
  for (let index = 0; index < desired.length; index++) {
    const current = element.children[index] ?? null;
    if (current !== desired[index]) element.insertBefore(desired[index], current);
  }
  while (element.children.length > desired.length) element.lastElementChild.remove();
  return element;
}

function hydrate(element, [id, tag, attrs, text, children], elements) {
  if (!element || element.localName !== tag || element.dataset.ffId !== id ||
      element.children.length !== children.length) return false;
  if (tag !== "input" && tag !== "textarea" &&
      (element.firstChild?.nodeType === Node.TEXT_NODE ? element.firstChild.data : "") !== text) {
    return false;
  }
  if (Object.entries(attrs).some(([name, value]) => element.getAttribute(name) !== value)) return false;
  elements.set(id, element);
  return children.every((child, index) => hydrate(element.children[index], child, elements));
}

function forget(element, elements) {
  for (const child of element.children) forget(child, elements);
  const key = element.dataset.ffId;
  if (elements.get(key) === element) elements.delete(key);
}

function patchDom(frame, target, css, elements, animator) {
  if (target === root && (frame.tree || frame.patches?.length)) heroes.prepare();
  if (target === root && (frame.tree || frame.patches?.length)) contextMenus?.close();
  animator?.prepare();
  let hydrated;
  if (frame.tree) {
    hydrated = hydrate(target.firstElementChild, frame.tree, elements);
    if (!hydrated) {
      elements.clear();
      target.replaceChildren(build(frame.tree, elements, animator));
    }
  }
  const patches = frame.patches ?? [];
  const children = [];
  const owner = target.ownerDocument;
  const active = owner.activeElement;
  const selection = active?.selectionStart == null ? null :
    [active.selectionStart, active.selectionEnd, active.selectionDirection];
  // Allocate first, move connected nodes next, and retire unused parents last.
  // The previous parent can disappear and the destination can be new in one frame.
  for (const [type, , payload] of patches) {
    if (type === "create") build(payload, elements, animator);
  }
  patching = true;
  for (const [type, id, payload] of patches) {
    const element = elements.get(id);
    if (!element) throw new Error("DOM patch targeted an absent node.");
    switch (type) {
      case "create":
        break;
      case "attrs": {
        const previousTop = element.dataset.ffScrollTop;
        syncAttributes(element, payload);
        if (element.hasAttribute("data-ff-anchored") && previousTop !== element.dataset.ffScrollTop) mountedLists.add(element);
        break;
      }
      case "text":
        syncText(element, payload);
        break;
      case "children":
        children.push([element, new Set(payload.map(childId => elements.get(childId)))]);
        for (let index = 0; index < payload.length; index++) {
          const child = elements.get(payload[index]);
          const next = element.children[index] ?? null;
          if (next !== child) {
            if (element.isConnected && child.isConnected && typeof element.moveBefore === "function") {
              element.moveBefore(child, next);
            } else {
              element.insertBefore(child, next);
            }
          }
        }
        break;
      default: throw new Error("Unknown DOM patch.");
    }
  }
  for (const [parent, desired] of children) {
    for (const child of Array.from(parent.children)) {
      if (desired.has(child)) continue;
      forget(child, elements);
      if (animator) animator.retire(child);
      else child.remove();
    }
  }
  if (active && target.contains(active) && owner.activeElement !== active &&
      owner.activeElement === owner.body && !active.closest("[inert]")) {
    active.focus({ preventScroll: true });
    if (selection && typeof active.setSelectionRange === "function") active.setSelectionRange(...selection);
  }
  patching = false;
  if (frame.css !== undefined && css.textContent !== frame.css) css.textContent = frame.css;
  return hydrated;
}

function apply(frame, started = performance.now()) {
  const previousFocus = document.activeElement;
  const hydrated = patchDom(frame, root, rules, nodes, motion);
  const theme = root.firstElementChild?.dataset.ffTheme;
  if (theme && page.dataset.ffTheme !== theme) {
    page.dataset.ffTheme = theme;
    const toolbar = document.querySelector('meta[name="theme-color"]');
    if (toolbar) toolbar.content = getComputedStyle(page).getPropertyValue("--ff-canvas").trim();
  }
  if (hydrated !== undefined) {
    renderStatus.textContent = hydrated ? "Server HTML · hydrated by Rust/Wasm" : "Client rendered · Rust/Wasm";
    root.dataset.ffHydration = hydrated ? "adopted" : "mounted";
  }
  for (const list of mountedLists) {
    list.scrollTop = Number(list.dataset.ffScrollTop ?? 0);
    if (list.hasAttribute("data-ff-anchored")) {
      requestAnimationFrame(() => { if (root.contains(list)) renderFrom(() => wasm.ff_scroll(BigInt(list.dataset.ffKey), list.scrollTop, list.clientHeight)); });
    }
  }
  mountedLists.clear();
  updateStickySidebars?.();
  updateReveals?.();
  updateLayers?.(previousFocus);
  updateScrollEdges?.();
  updateEditors?.();
  updateToastTimers?.();
  system?.syncMedia();
  revealActiveOptions();
  syncPinCaret();
  motion?.after();
  heroes.after();
  if (frame.draft) {
    draftTouched = true;
    storeDraft(frame.draft);
  }
  if (frame.controls) {
    window.dispatchEvent(new CustomEvent("ffcrate:story-controls", { detail: frame.controls }));
  }
  runCommands(frame.commands ?? []);
  wasm.ff_commit();
  runCommands(readOutput());
  if (wasm.ff_profile_commit) {
    const now = performance.now();
    wasm.ff_profile_commit(now, now - started, nodes.size);
  }
}

function revealActiveOptions() {
  for (const list of root.querySelectorAll("[data-ff-select-list]")) {
    const option = list.querySelector("[data-ff-select-active]");
    if (!option) {
      activeOptions.delete(list);
      continue;
    }
    const bounds = option.getBoundingClientRect();
    const top = Math.round(bounds.top - list.getBoundingClientRect().top + list.scrollTop);
    const previous = activeOptions.get(list);
    if (previous?.option === option && previous.top === top) continue;
    activeOptions.set(list, { option, top });
    const visibleHeight = Math.min(bounds.height, list.clientHeight);
    list.scrollTop = Math.max(top + visibleHeight - list.clientHeight, Math.min(list.scrollTop, top));
  }
}

function runCommands(commands) {
  for (const [command, argument, value, ...options] of commands) {
    if (command === "focus") {
      const target = root.querySelector("[data-ff-key=\"" + argument + "\"]");
      target?.focus();
      if (value && typeof target?.select === "function") target.select();
    } else if (command === "worklet") {
      worklets.command(argument, value, ...options);
    } else if (command === "copy") {
      navigator.clipboard?.writeText(argument).catch(() => {});
    } else if (command === "release-file") {
      system.releaseFile(argument);
      releaseFile(argument);
    } else if (command === "file-picker") {
      pickLocalFiles(value, options[0], files => {
        deliverFiles(files, () => wasm.ff_picker_result(BigInt(argument), false));
      }, error => {
        queueMicrotask(() => {
          writeInput(error);
          renderFrom(() => wasm.ff_picker_result(BigInt(argument), true));
        });
      });
    } else if (command === "file-picker-error") {
      queueMicrotask(() => {
        writeInput(value);
        renderFrom(() => wasm.ff_event(9, 0n, BigInt(argument)));
      });
    } else if (command === "notification") {
      notifications.command(argument, value);
    } else if (command === "system") {
      system.command(argument, value);
    } else if (command === "notification-error") {
      queueMicrotask(() => notificationResult(argument, value));
    } else if (command === "browser") {
      const url = new URL(argument);
      if (url.protocol === "https:" || (url.protocol === "http:" && ["127.0.0.1", "localhost", "[::1]"].includes(url.hostname))) {
        window.open(url, "_blank", "noopener,noreferrer");
      }
    }
  }
}

function renderFrom(request) {
  const started = performance.now();
  if (!request()) return false;
  apply(readOutput(), started);
  return true;
}

function dispatch(kind, element, value = "") {
  writeInput(value);
  renderFrom(() => wasm.ff_event(kind, BigInt(element.dataset.ffKey ?? 0), BigInt(element.dataset.ffAction)));
}

contextMenus = mountContextMenus(root, (target, action, value) => {
  if (!wasm) return;
  writeInput(value);
  renderFrom(() => wasm.ff_event(8, BigInt(target), BigInt(action)));
});

function notificationResult(callback, value) {
  writeInput(value);
  renderFrom(() => wasm.ff_notification_reply(BigInt(callback), performance.now()));
}

function maskInput(element, insert = "", operation = 0) {
  const { selectionStart, selectionEnd } = element;
  const pattern = element.dataset.ffMask;
  if (!pattern || selectionStart == null || !wasm.ff_mask_edit) return false;
  writeInput([pattern, element.value, insert].join("\0"));
  if (!wasm.ff_mask_edit(selectionStart, selectionEnd, operation)) return false;
  const result = readText();
  const split = result.indexOf("\n");
  const caret = Number(result.slice(0, split));
  element.value = result.slice(split + 1);
  element.setSelectionRange(caret, caret);
  return true;
}

const decimalDigit = /\p{Decimal_Number}/u;

function phonePosition(previous, position, value) {
  if (position === 0) return 0;
  let remaining = [...previous.slice(position)].filter(ch => decimalDigit.test(ch)).length;
  if (remaining === 0) return value.length;
  for (let index = value.length - 1; index >= 0; index--) {
    if (decimalDigit.test(value[index]) && --remaining === 0) return index;
  }
  return 0;
}

function changeInput(element, applyMask = true) {
  if (applyMask) maskInput(element);
  const phone = element.type === "tel";
  const before = element.value;
  const caret = element.selectionStart;
  dispatch(2, element, element.value);
  if (element.hasAttribute("data-ff-controlled") && element.value !== element.dataset.ffValue) {
    element.value = element.dataset.ffValue;
  }
  if (phone && caret != null && before !== element.value) {
    const position = phonePosition(before, caret, element.value);
    element.setSelectionRange(position, position);
  }
}

function selectKey(event) {
  const target = event.target;
  const search = target.dataset?.ffSelectSearch;
  if ((!search && !target.hasAttribute?.("data-ff-select-trigger")) ||
      event.isComposing || event.ctrlKey || event.metaKey || event.altKey) return false;
  const open = target.getAttribute("aria-expanded") === "true";
  const key = !search && event.key === " " ? "Enter" : event.key;
  if (key === "Tab" && open) {
    if (search && !event.defaultPrevented) {
      root.querySelector(`[data-ff-key="${search}"]`)?.focus({ preventScroll: true });
    }
    dispatch(4, target, key);
    return true;
  }
  if (key !== "ArrowUp" && key !== "ArrowDown" &&
      !(open && (key === "Enter" || (!search && (key === "Home" || key === "End"))))) return false;
  event.preventDefault();
  dispatch(4, target, key);
  return true;
}

function temporalKey(event) {
  const target = event.target;
  if (event.isComposing || event.altKey || event.metaKey || event.ctrlKey) return false;
  if (target.hasAttribute?.("data-ff-temporal-input") && event.key === "Enter") {
    event.preventDefault();
    dispatch(3, target, target.value);
    return true;
  }
  if (!target.hasAttribute?.("data-ff-calendar-day") ||
      !["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown"].includes(event.key)) {
    return false;
  }
  let key = event.key;
  if (getComputedStyle(target).direction === "rtl") {
    if (key === "ArrowLeft") key = "ArrowRight";
    else if (key === "ArrowRight") key = "ArrowLeft";
  }
  event.preventDefault();
  dispatch(4, target, key);
  return true;
}

function activateChoice(button) {
  if (button.hasAttribute("data-ff-item")) {
    const { ffKey, ffAction, ffItem } = button.dataset;
    renderFrom(() => wasm.ff_item(BigInt(ffKey), BigInt(ffAction), BigInt(ffItem)));
  } else {
    dispatch(1, button);
  }
}

function groupKey(event) {
  const group = event.target.dataset?.ffChoiceGroup;
  if (!group || event.altKey || event.ctrlKey || event.metaKey || event.isComposing) return;
  const key = event.key;
  const tabs = event.target.getAttribute("role") === "tab";
  if (!["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"].includes(key) ||
      (tabs && (key === "ArrowUp" || key === "ArrowDown"))) return;
  const options = Array.from(root.querySelectorAll(`[data-ff-choice-group="${group}"]:not(:disabled)`))
    .filter(option => !option.closest("[inert]"));
  const index = options.indexOf(event.target);
  if (index < 0) return;
  event.preventDefault();
  const rtl = getComputedStyle(event.target).direction === "rtl";
  const step = (key === "ArrowUp" || key === (rtl ? "ArrowRight" : "ArrowLeft")) ? -1 : 1;
  const next = key === "Home" ? options[0] : key === "End" ? options.at(-1) :
    options[(index + options.length + step) % options.length];
  next.focus({ preventScroll: true });
  next.scrollIntoView({ block: "nearest", inline: "nearest" });
  activateChoice(next);
}

function syncPinCaret() {
  const input = document.activeElement;
  if (!input?.matches("[data-ff-pin-input]")) return;
  const cells = input.closest("[data-ff-pin]").querySelectorAll("[data-ff-pin-cell]");
  const first = input.selectionStart;
  const last = input.selectionEnd;
  const caret = input.selectionDirection === "backward" ? first : last;
  cells.forEach((cell, index) => {
    cell.toggleAttribute("data-ff-pin-caret", index === Math.min(caret, cells.length - 1));
    cell.toggleAttribute("data-ff-pin-selection", index >= first && index < last);
  });
}

function releaseFile(url) {
  if (selectedFiles.delete(url)) URL.revokeObjectURL(url);
}

function deliverFiles(files, request) {
  const sources = [];
  const payload = [...files].slice(0, 128).map(file => {
    const url = URL.createObjectURL(file);
    selectedFiles.set(url, file);
    sources.push(url);
    return [file.name.replaceAll("\0", ""), url, file.type, file.size].join("\0");
  }).join("\0");
  try {
    writeInput(payload);
    if (renderFrom(request)) return;
  } catch (error) {
    console.error("Could not read the selected files.", error);
  }
  sources.forEach(releaseFile);
}

function sendFiles(zone, files) {
  const { ffKey, ffAction } = zone.dataset;
  deliverFiles(files, () => wasm.ff_files(BigInt(ffKey), BigInt(ffAction)));
}

function pickLocalFiles(accept, multiple, receive, failed) {
  const input = document.createElement("input");
  input.type = "file";
  input.hidden = true;
  input.accept = accept;
  input.multiple = multiple;
  function finish(files) {
    input.remove();
    receive(files);
  }
  input.addEventListener("change", () => finish(input.files), { once: true });
  input.addEventListener("cancel", () => finish([]), { once: true });
  document.body.append(input);
  try {
    if (typeof input.showPicker === "function") input.showPicker();
    else if (navigator.userActivation?.isActive === false) throw new Error("No user activation");
    else input.click();
  } catch {
    input.remove();
    failed("The browser requires a user gesture to open the file picker.");
  }
}

function chooseLocalFiles(zone) {
  pickLocalFiles(zone.dataset.ffFileDrop, zone.hasAttribute("data-ff-file-multiple"), files => {
    if (root.contains(zone)) sendFiles(zone, files);
  }, error => {
    if (root.contains(zone)) queueMicrotask(() => dispatch(9, zone, error));
  });
}

function bindFileDrops() {
  let highlighted = null;
  function highlight(zone) {
    if (zone === highlighted) return;
    highlighted?.classList.remove("ff-file-over");
    highlighted = zone;
    highlighted?.classList.add("ff-file-over");
  }
  const find = target => target?.closest?.("[data-ff-file-drop]:not(:disabled)") ?? null;
  window.addEventListener("dragover", event => {
    if (!event.dataTransfer?.types.includes("Files")) return;
    event.preventDefault();
    const zone = find(event.target);
    event.dataTransfer.dropEffect = zone ? "copy" : "none";
    highlight(zone);
  });
  window.addEventListener("dragleave", event => {
    if (!event.relatedTarget || find(event.relatedTarget) !== highlighted) highlight(null);
  });
  window.addEventListener("drop", event => {
    if (!event.dataTransfer?.types.includes("Files")) return;
    event.preventDefault();
    const zone = find(event.target);
    highlight(null);
    if (zone && event.dataTransfer.files.length) sendFiles(zone, event.dataTransfer.files);
  });
}

const scrollPositions = new Map();
let serial = 0;
let entry = 0;

function routeFor(path) {
  if (!path.startsWith(base)) return null;
  let suffix = path.slice(base.length);
  if (inlineStory) suffix = suffix.replace(/^(?:embed|_preview)\//, "");
  const route = "/" + (suffix && !suffix.endsWith("/") ? suffix + "/" : suffix);
  writeInput(route);
  return wasm.ff_is_route() ? route : null;
}

function navigate(next) {
  if (next === route) return;
  writeInput(next);
  const started = performance.now();
  if (wasm.ff_route()) {
    route = next;
    document.body.dataset.ffRoute = next;
    apply(readOutput(), started);
    window.dispatchEvent(new Event("ffcrate:story"));
  }
}

function bindInput() {
  history.scrollRestoration = "manual";
  history.replaceState({ ...history.state, ffcrateEntry: entry }, "");
  window.addEventListener("popstate", () => {
    scrollPositions.set(entry, scrollY);
    const next = routeFor(location.pathname);
    if (!next) { location.reload(); return; }
    entry = history.state?.ffcrateEntry ?? ++serial;
    navigate(next);
    scrollTo(0, scrollPositions.get(entry) ?? 0);
  });
  document.addEventListener("click", event => {
    const link = event.target.closest("a[data-ff-route]");
    if (!link || event.button !== 0 || event.metaKey || event.ctrlKey || event.altKey ||
        event.shiftKey || event.defaultPrevented) return;
    const url = new URL(link.href, location.href);
    const next = url.origin === location.origin ? routeFor(url.pathname) : null;
    if (next === null) return;
    event.preventDefault();
    if (inlineStory) url.pathname = `${base}embed${next}`;
    if (url.pathname === location.pathname) return;
    const currentPreview = new URL(location.href).searchParams;
    for (const name of ["profile", "orientation"]) {
      if (currentPreview.has(name)) url.searchParams.set(name, currentPreview.get(name));
    }
    scrollPositions.set(entry, scrollY);
    entry = ++serial;
    history.pushState({ ffcrateEntry: entry }, "", url);
    navigate(next);
    scrollTo(0, 0);
  });
  root.addEventListener("click", event => {
    const actionLink = event.target.closest("a[data-ff-link-action]");
    if (actionLink && event.button === 0 && !event.metaKey && !event.ctrlKey &&
        !event.altKey && !event.shiftKey && !event.defaultPrevented) {
      event.preventDefault();
      writeInput(actionLink.getAttribute("href"));
      renderFrom(() => wasm.ff_event(1, BigInt(actionLink.dataset.ffKey ?? 0), BigInt(actionLink.dataset.ffLinkAction)));
      return;
    }
    const pin = event.target.closest("[data-ff-pin-input]");
    if (pin && event.detail === 1 && !event.shiftKey) {
      const bounds = pin.getBoundingClientRect();
      const length = Number(pin.parentElement.style.getPropertyValue("--ff-pin-count"));
      const index = Math.min(pin.value.length, Math.max(0, Math.round((event.clientX - bounds.left) / bounds.width * length)));
      pin.setSelectionRange(index, index);
      syncPinCaret();
    }
    const button = event.target.closest("button[data-ff-action]");
    if (!button || button.type === "submit" ||
        (button.hasAttribute("data-ff-gestures") && event.detail !== 0)) return;
    if (button.hasAttribute("data-ff-file-drop")) {
      chooseLocalFiles(button);
    } else {
      activateChoice(button);
    }
  });
  root.addEventListener("compositionstart", event => composing.add(event.target));
  root.addEventListener("compositionend", event => {
    composing.delete(event.target);
    if (!patching && event.target.matches("[data-ff-action][data-ff-value]")) {
      changeInput(event.target);
    }
  });
  root.addEventListener("beforeinput", event => {
    const target = event.target;
    if (event.isComposing || composing.has(target) || !target.dataset?.ffAction) return;
    const erase = { deleteContentBackward: 1, deleteContentForward: 2 }[event.inputType];
    const insert = event.data ?? event.dataTransfer?.getData("text/plain");
    if ((erase || (event.inputType.startsWith("insert") && insert != null)) &&
        maskInput(target, insert ?? "", erase ?? 0)) {
      event.preventDefault();
      changeInput(target, false);
      return;
    }
    if (erase && target.type === "tel" && target.selectionStart === target.selectionEnd) {
      const at = target.selectionStart;
      const adjacent = erase === 1 ? target.value[at - 1] : target.value[at];
      if (adjacent == null || adjacent === "+" || decimalDigit.test(adjacent)) return;
      let first = at;
      let last = at;
      if (erase === 1) {
        while (first > 0 && !decimalDigit.test(target.value[first - 1])) first--;
        first = Math.max(0, first - 1);
      } else {
        while (last < target.value.length && !decimalDigit.test(target.value[last])) last++;
        last = Math.min(target.value.length, last + 1);
      }
      event.preventDefault();
      target.setRangeText("", first, last, "end");
      changeInput(target, false);
    }
  });
  root.addEventListener("input", event => {
    if (!patching && !event.isComposing && !composing.has(event.target) &&
        event.target.matches("[data-ff-value][data-ff-action]")) {
      changeInput(event.target);
    }
  });
  root.addEventListener("submit", event => {
    if (event.target.matches("form[data-ff-action]")) {
      event.preventDefault();
      dispatch(3, event.target);
    }
  });
  root.addEventListener("pointerdown", event => {
    if (event.pointerType === "mouse" && event.button === 0 &&
        event.target.closest('[data-ff-select-list] :is([role="option"],[role="presentation"])')) {
      event.preventDefault();
    }
  });
  root.addEventListener("keydown", event => {
    if (selectKey(event) || temporalKey(event)) return;
    if (event.target.matches?.("[data-ff-pin-input]") && event.key === "Enter" && !event.isComposing) {
      event.preventDefault();
      dispatch(3, event.target, event.target.value);
      return;
    }
    if (event.target.matches?.("[data-ff-drawing][data-ff-action]") && !event.isComposing &&
        !event.metaKey && !event.ctrlKey && !event.altKey &&
        ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "Enter", " ", "Escape"].includes(event.key)) {
      event.preventDefault();
      dispatch(4, event.target, event.key);
      return;
    }
    groupKey(event);
  });
  document.addEventListener("selectionchange", syncPinCaret);
  root.addEventListener("focusin", syncPinCaret);
  bindFileDrops();
  bindGestures();
  mountSortable(root,
    (group, source, target) => renderFrom(() => wasm.ff_reorder(group, source, target)),
    (source, item, destination, before) => renderFrom(() => wasm.ff_transfer(source, item, destination, before)),
  );
  const pending = new Set();
  root.addEventListener("scroll", event => {
    const list = event.target;
    if (!list.matches?.("[data-ff-list]") || pending.has(list)) return;
    pending.add(list);
    requestAnimationFrame(() => {
      pending.delete(list);
      if (root.contains(list)) renderFrom(() => wasm.ff_scroll(BigInt(list.dataset.ffKey), list.scrollTop, list.clientHeight));
    });
  }, true);
}

function bindGestures() {
  const contacts = new Map();
  const position = (target, event) => {
    const origin = new DOMPoint(event.clientX, event.clientY);
    const matrix = target.hasAttribute("data-ff-drawing") ? target.getScreenCTM() : null;
    return matrix ? origin.matrixTransform(matrix.inverse()) : origin;
  };
  const phases = { pointerdown: 1, pointermove: 2, pointerup: 3, pointercancel: 4, lostpointercapture: 4 };
  for (const [type, phase] of Object.entries(phases)) {
    root.addEventListener(type, event => {
      let target = contacts.get(event.pointerId);
      if (phase === 1) {
        if (event.button !== 0) return;
        target = event.target.closest("[data-ff-gestures]");
        if (!target) return;
        const control = event.target.closest('button,a[href],input,textarea,select,[contenteditable="true"]');
        // Capturing a descendant's pointer on its ancestor retargets the
        // browser click, so ordinary controls must retain their own press.
        if (control && control !== target && target.contains(control)) return;
        contacts.set(event.pointerId, target);
        target.setPointerCapture?.(event.pointerId);
        if (target.hasAttribute("data-ff-drawing")) target.focus({preventScroll:true});
      }
      if (!target) return;
      if (phase >= 3) contacts.delete(event.pointerId);
      const bounds = target.getBoundingClientRect();
      const inside = event.clientX >= bounds.left && event.clientX <= bounds.right && event.clientY >= bounds.top && event.clientY <= bounds.bottom;
      const {x, y} = position(target, event);
      renderFrom(() => wasm.ff_pointer(BigInt(target.dataset.ffKey), event.pointerId, phase, x, y, performance.now(), inside));
    });
  }
  for (const [type, phase] of [["pointerover", 1], ["pointermove", 2], ["pointerout", 3]]) {
    root.addEventListener(type, event => {
      if (event.pointerType === "touch") return;
      const target = event.target.closest("[data-ff-hover]");
      if (!target || (phase !== 2 && target.contains(event.relatedTarget))) return;
      if (phase !== 3 && target.closest("[data-ff-hover-blocked]")) return;
      const {x, y} = position(target, event);
      renderFrom(() => wasm.ff_hover(BigInt(target.dataset.ffKey), phase, x, y));
    });
  }
}

function bindDevTools(mountDiagnostics) {
  const button = document.querySelector("#ff-devtools");
  const inspectorButton = document.querySelector("[data-wb-inspect]");
  const panel = document.querySelector("#ff-inspector");
  const css = document.querySelector("#ff-dev-rules");
  const overlay = document.querySelector("#ff-performance");
  const overlayCss = document.querySelector("#ff-perf-rules");
  const hud = document.querySelector("#ff-inspect-highlight");
  const developer = document.querySelector("#ff-developer");
  const developerCss = document.querySelector("#ff-developer-rules");
  const scrim = document.querySelector("#ff-developer-scrim");
  if (!button || !panel || !hud || !wasm.ff_devtools) return false;
  const elements = new Map();
  const overlayElements = new Map();
  const developerElements = new Map();
  const dock = panel.parentNode;
  let popup;
  let notice;
  let developerMode = 0;
  let diagnosticModal = false;
  let diagnostics;
  function syncModal() {
    const menu = developerMode === 1;
    root.inert = menu || diagnosticModal;
    panel.inert = menu || diagnosticModal;
    overlay.inert = diagnosticModal;
    developer.inert = diagnosticModal;
    button.inert = diagnosticModal;
    if (inspectorButton) inspectorButton.inert = menu || diagnosticModal;
  }
  const rowFor = node => node?.nodeType === Node.ELEMENT_NODE
    ? node.closest('[aria-label="Component tree"] button[data-ff-action]') : null;
  let hoveredRow;
  let highlighted;
  let highlightName;
  function drawHighlight() {
    if (!highlighted?.isConnected || (panel.hidden && developerMode < 2)) {
      hud.hidden = true;
      return;
    }
    const { width, height, left, top, right, bottom } = highlighted.getBoundingClientRect();
    let x = Math.max(0, left), y = Math.max(0, top);
    let xEnd = Math.min(innerWidth, right), yEnd = Math.min(innerHeight, bottom);
    for (let parent = highlighted.parentElement; parent && parent !== document.body; parent = parent.parentElement) {
      const { overflowX, overflowY } = getComputedStyle(parent);
      if (overflowX === "visible" && overflowY === "visible") continue;
      const box = parent.getBoundingClientRect();
      if (overflowX !== "visible") {
        x = Math.max(x, box.left + parent.clientLeft);
        xEnd = Math.min(xEnd, box.left + parent.clientLeft + parent.clientWidth);
      }
      if (overflowY !== "visible") {
        y = Math.max(y, box.top + parent.clientTop);
        yEnd = Math.min(yEnd, box.top + parent.clientTop + parent.clientHeight);
      }
    }
    hud.hidden = xEnd <= x || yEnd <= y;
    if (hud.hidden) return;
    hud.dataset.ffTheme = highlighted.closest("[data-ff-theme]").dataset.ffTheme;
    Object.assign(hud.style, { left: x + "px", top: y + "px", width: xEnd - x + "px", height: yEnd - y + "px" });
    if (developerMode === 2) {
      const style = getComputedStyle(highlighted);
      const edges = [
        [top + parseFloat(style.paddingTop) - y, yEnd - y],
        [xEnd - (right - parseFloat(style.paddingRight)), xEnd - x],
        [yEnd - (bottom - parseFloat(style.paddingBottom)), yEnd - y],
        [left + parseFloat(style.paddingLeft) - x, xEnd - x],
      ];
      hud.style.setProperty("--ff-inspect-padding", edges.map(([value, max]) => `${Math.max(0, Math.min(max, value)) || 0}px`).join(" "));
    } else {
      hud.style.removeProperty("--ff-inspect-padding");
    }
    const label = hud.firstElementChild;
    label.textContent = `${highlightName} · ${Math.round(width)} × ${Math.round(height)}`;
    label.style.left = Math.max(0, Math.min(x, innerWidth - label.offsetWidth)) + "px";
    label.style.top = Math.max(0, Math.min(y - label.offsetHeight - 2, innerHeight - label.offsetHeight)) + "px";
  }
  function updateHighlight(row) {
    hoveredRow = row;
    highlighted = undefined;
    if (row?.isConnected && !panel.hidden && wasm.ff_devtools_target(BigInt(row.dataset.ffAction))) {
      const [id, name] = readOutput();
      highlighted = nodes.get(id);
      highlightName = name;
    }
    drawHighlight();
  }
  panel.addEventListener("pointerover", event => {
    const row = rowFor(event.target);
    if (row && row !== hoveredRow) updateHighlight(row);
  });
  panel.addEventListener("pointerout", event => {
    if (hoveredRow && rowFor(event.relatedTarget) !== hoveredRow) updateHighlight(null);
  });
  window.addEventListener("resize", drawHighlight);
  document.addEventListener("scroll", drawHighlight, { capture: true, passive: true });
  function configureHandle(target) {
    const handle = target.querySelector("header");
    if (handle) {
      handle.tabIndex = 0;
      if (target === panel && popup) handle.removeAttribute("title");
      else handle.title = "Drag this panel or use the arrow keys to move it";
    }
  }
  function renderInspector() {
    if (panel.hidden || !wasm.ff_devtools(Boolean(popup))) return;
    if (popup) panel.ownerDocument.documentElement.dataset.ffTheme = page.dataset.ffTheme;
    patchDom(readOutput(), panel, css, elements);
    configureHandle(panel);
    if (hoveredRow) updateHighlight(rowFor(hoveredRow));
  }
  function renderPerformance() {
    if (!overlay || !wasm.ff_performance_overlay) return;
    overlay.hidden = !wasm.ff_performance_overlay();
    if (!overlay.hidden) {
      patchDom(readOutput(), overlay, overlayCss, overlayElements);
      overlay.toggleAttribute("data-expanded", !!overlay.querySelector("header [aria-expanded=true]"));
      configureHandle(overlay);
    }
  }
  function showInspector(visible) {
    const hadFocus = panel.contains(panel.ownerDocument.activeElement);
    panel.hidden = !visible;
    inspectorButton?.setAttribute("aria-expanded", String(visible));
    if (!visible) {
      updateHighlight(null);
      if (inspectorButton && !inspectorButton.hidden && hadFocus) inspectorButton.focus();
    }
  }
  function showNotice(message) {
    notice?.remove();
    const status = document.createElement("div");
    status.className = "ff-inspector-notice";
    status.setAttribute("role", "status");
    status.textContent = message;
    dock.append(status);
    notice = status;
    setTimeout(() => status.remove(), 5000);
  }
  function attachInspector(visible) {
    const previous = popup;
    popup = undefined;
    panel.removeAttribute("data-detached");
    dock.append(css, panel);
    showInspector(visible);
    previous?.close();
    renderInspector();
  }
  function toggleInspectorWindow() {
    if (popup) {
      attachInspector(true);
      panel.querySelector("header")?.focus();
      return;
    }
    const opened = window.open("about:blank", "_blank", "popup,width=780,height=700");
    if (!opened || opened.closed) {
      showNotice("Allow pop-ups to open DevTools in a separate window.");
      return;
    }
    popup = opened;
    const doc = opened.document;
    doc.title = "FFCrate DevTools";
    doc.documentElement.lang = document.documentElement.lang;
    const base = doc.createElement("base");
    base.href = location.href;
    doc.head.append(base);
    for (const style of document.head.querySelectorAll('style, link[rel="stylesheet"]')) {
      doc.head.append(style.cloneNode(true));
    }
    panel.dataset.detached = "";
    doc.head.append(css);
    doc.body.append(panel);
    opened.addEventListener("pagehide", () => {
      if (popup === opened) attachInspector(true);
    }, { once: true });
    renderInspector();
    panel.querySelector("header")?.focus();
  }
  window.addEventListener("pagehide", () => {
    if (popup) attachInspector(false);
  });
  function renderDeveloper() {
    const mode = wasm.ff_developer_panel();
    const changed = mode !== developerMode;
    const menu = mode === 1;
    developerMode = mode;
    if (changed) {
      developer.hidden = mode === 0;
      scrim.hidden = !menu;
      syncModal();
      root.toggleAttribute("data-ff-picking", mode >= 2);
      button.setAttribute("aria-expanded", String(mode !== 0));
      if (mode !== 2) root.removeAttribute("data-ff-touch-targets");
      if (!mode && panel.hidden && developer.contains(document.activeElement)) button.focus();
    }
    if (!mode) {
      if (changed) updateHighlight(null);
      return;
    }
    const [atTop, targets, picked, patch] = readOutput();
    developer.dataset.mode = mode === 3 ? "selecting" : menu ? "menu" : "picker";
    developer.setAttribute("role", menu ? "dialog" : "region");
    developer.toggleAttribute("data-at-top", !menu && atTop);
    if (menu) developer.setAttribute("aria-modal", "true");
    else developer.removeAttribute("aria-modal");
    patchDom(patch, developer, developerCss, developerElements);
    if (changed && menu) developer.querySelector("button")?.focus();
    root.toggleAttribute("data-ff-touch-targets", !menu && targets);
    if (mode === 2) {
      highlighted = picked ? nodes.get(picked[0]) : undefined;
      highlightName = picked?.[1];
      drawHighlight();
    } else if (changed) updateHighlight(null);
  }
  async function copyReport(report, filename, owner) {
    try {
      const clipboard = owner.defaultView.navigator.clipboard;
      if (!clipboard) throw new Error("Clipboard unavailable");
      await clipboard.writeText(report);
    } catch {
      const url = URL.createObjectURL(new Blob([report], { type: "application/json" }));
      const link = owner.createElement("a");
      link.href = url;
      link.download = filename;
      link.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    }
  }
  const inspect = (kind, target, value = "") => {
    writeInput(value);
    const now = performance.now();
    const result = wasm.ff_devtools_event(kind, BigInt(target.dataset.ffAction), now);
    if (result === 1) apply(readOutput(), now);
    if (result === 2) {
      showInspector(true);
      popup?.focus();
    }
    if (result === 3 || result === 6 || result === 8) {
      const file = result === 3 ? "ffcrate-trace.json"
        : result === 8 ? "ffcrate-element.json" : "ffcrate-component-context.json";
      return void copyReport(readOutput(), file, target.ownerDocument);
    }
    if (result === 4) {
      if (popup) attachInspector(false);
      else showInspector(false);
    }
    if (result === 5) {
      if (!popup) showInspector(false);
      else window.focus();
    }
    if (result === 7) toggleInspectorWindow();
    const wasSelecting = developerMode === 3;
    renderDeveloper();
    if (wasSelecting && !developerMode && result !== 4) {
      showInspector(true);
      popup?.focus();
    }
    renderInspector();
    renderPerformance();
    diagnostics?.render();
    if (result === 2) panel.querySelector("header")?.focus();
  };
  diagnostics = mountDiagnostics?.({
    wasm, root, patchDom, readOutput, writeInput, inspect,
    setModal(value) { diagnosticModal = value; syncModal(); },
  });
  button.addEventListener("click", () => inspect(1, button));
  inspectorButton?.addEventListener("click", () => inspect(1, inspectorButton));
  for (const surface of [panel, overlay].filter(Boolean)) {
    surface.addEventListener("click", event => {
      const target = event.target.closest("button[data-ff-action]");
      if (target) inspect(1, target);
    });
    bindInspectorDrag(surface);
  }
  developer.addEventListener("click", event => {
    const target = event.target.closest("button[data-ff-action]");
    if (target) inspect(1, target);
  });
  const closeDeveloper = () => {
    const done = developer.querySelector("button");
    if (done) inspect(1, done);
    if (panel.hidden) button.focus();
  };
  scrim.addEventListener("click", closeDeveloper);
  document.addEventListener("keydown", event => {
    if (!developerMode) return;
    if (event.key === "Escape") {
      event.preventDefault();
      closeDeveloper();
    }
    if (event.key === "Tab" && developerMode === 1) {
      const buttons = developer.querySelectorAll("button:not(:disabled)");
      const from = event.shiftKey ? buttons[0] : buttons[buttons.length - 1];
      const to = event.shiftKey ? buttons[buttons.length - 1] : buttons[0];
      if (document.activeElement === from || !developer.contains(document.activeElement)) {
        event.preventDefault();
        to?.focus();
      }
    }
  }, true);
  for (const type of ["pointerdown", "pointermove", "pointerup", "pointercancel"]) {
    document.addEventListener(type, event => {
      if (developerMode < 2 || !root.contains(event.target)) return;
      event.stopPropagation();
      if (developerMode === 3 && type === "pointermove") {
        const element = event.target.closest("button, a[href], input, textarea, select, [data-ff-gestures]")
          ?? event.target.closest("[data-ff-id]");
        if (element && root.contains(element) && element !== highlighted) {
          highlighted = element;
          highlightName = element.getAttribute("aria-label") || element.localName;
          drawHighlight();
        }
      }
    }, true);
  }
  document.addEventListener("click", event => {
    if (developerMode < 2 || !root.contains(event.target)) return;
    event.preventDefault();
    event.stopPropagation();
    for (let element = event.target.closest("[data-ff-id]"); element && root.contains(element);
         element = element.parentElement?.closest("[data-ff-id]")) {
      writeInput(element.dataset.ffId);
      if (wasm.ff_devtools_pick()) {
        const reveal = developerMode === 3;
        renderDeveloper();
        if (reveal) {
          showInspector(true);
          renderInspector();
          panel.querySelector('[aria-label="Component tree"] button[aria-pressed="true"]')
            ?.scrollIntoView({ block: "nearest", inline: "nearest" });
          popup?.focus();
        }
        break;
      }
    }
  }, true);
  panel.addEventListener("input", event => {
    if (!event.isComposing && event.target.matches("[data-ff-value][data-ff-action]")) {
      inspect(2, event.target, event.target.value);
    }
  });
  panel.addEventListener("compositionend", event => {
    if (event.target.matches("[data-ff-value][data-ff-action]")) {
      inspect(2, event.target, event.target.value);
    }
  });
  panel.addEventListener("keydown", event => {
    if (event.key === "Escape" && developerMode === 3) {
      event.preventDefault();
      closeDeveloper();
    }
    if (event.key === "Enter" && !event.isComposing && event.target.matches("input[data-ff-action]")) {
      event.preventDefault();
      inspect(3, event.target, event.target.value);
    }
  });
  let from = 0;
  document.addEventListener("visibilitychange", () => {
    wasm.ff_profile_reset(performance.now());
    diagnostics?.reset();
    from = 0;
  });
  const sample = now => {
    if (!document.hidden || popup && !popup.document.hidden) {
      wasm.ff_profile_tick(now);
      diagnostics?.beat(now);
      if (now - from >= 250) {
        wasm.ff_profile_sample(now, wasm.memory.buffer.byteLength);
        from = now;
        renderInspector();
        renderPerformance();
        renderDeveloper();
        diagnostics?.render();
      }
    }
    requestAnimationFrame(sample);
  };
  requestAnimationFrame(sample);
  return true;
}

function bindInspectorDrag(panel) {
  let drag;
  let suppressClick = false;
  const move = (x, y, { width, height }) => {
    panel.style.right = "auto";
    panel.style.bottom = "auto";
    panel.style.left = Math.max(0, Math.min(x, innerWidth - width)) + "px";
    panel.style.top = Math.max(0, Math.min(y, innerHeight - height)) + "px";
  };
  panel.addEventListener("pointerdown", event => {
    if (panel.hasAttribute("data-detached")) return;
    if (event.button !== 0 || !event.isPrimary) return;
    suppressClick = false;
    if (!event.target.closest("header")) return;
    if (panel.id === "ff-inspector" && event.target.closest("button")) return;
    const bounds = panel.getBoundingClientRect();
    drag = { id: event.pointerId, fromX: event.clientX, fromY: event.clientY,
      x: event.clientX - bounds.left, y: event.clientY - bounds.top, moving: false };
  });
  document.addEventListener("pointermove", event => {
    if (drag?.id !== event.pointerId) return;
    if (!drag.moving) {
      if (Math.hypot(event.clientX - drag.fromX, event.clientY - drag.fromY) <= 6) return;
      drag.moving = suppressClick = true;
      panel.setPointerCapture(drag.id);
      panel.dataset.dragging = "";
    }
    move(event.clientX - drag.x, event.clientY - drag.y, panel.getBoundingClientRect());
  });
  const finish = event => {
    if (drag?.id !== event.pointerId) return;
    drag = undefined;
    delete panel.dataset.dragging;
  };
  document.addEventListener("pointerup", finish);
  document.addEventListener("pointercancel", finish);
  panel.addEventListener("lostpointercapture", event => {
    if (event.target === panel) finish(event);
  });
  panel.addEventListener("click", event => {
    if (suppressClick && event.detail) {
      suppressClick = false;
      event.stopImmediatePropagation();
      event.preventDefault();
    }
  }, true);
  const offsets = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
  panel.addEventListener("keydown", event => {
    if (panel.hasAttribute("data-detached")) return;
    const direction = offsets[event.key];
    if (!direction || !event.target.closest("header")) return;
    event.preventDefault();
    const bounds = panel.getBoundingClientRect();
    move(bounds.left + direction[0] * 20, bounds.top + direction[1] * 20, bounds);
  });
  const keepVisible = () => {
    if (panel.hidden || panel.hasAttribute("data-detached") || !panel.style.left) return;
    const bounds = panel.getBoundingClientRect();
    move(bounds.left, bounds.top, bounds);
  };
  window.addEventListener("resize", keepVisible);
  new ResizeObserver(keepVisible).observe(panel);
}

// A small per-deployment IndexedDB store. Every change can be saved while offline.
let database;
function draftDatabase() {
  if (database) return database;
  database = new Promise((resolve, reject) => {
    const request = indexedDB.open("ffcrate-storybook:" + base, 1);
    request.onupgradeneeded = () => request.result.createObjectStore("drafts");
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
  return database;
}

let writes = Promise.resolve();
let lastDraft;
function storeDraft(draft) {
  if (lastDraft?.every((value, index) => value === draft[index])) return;
  lastDraft = draft;
  writes = writes.then(async () => {
    const db = await draftDatabase();
    await new Promise((resolve, reject) => {
      const transaction = db.transaction("drafts", "readwrite");
      transaction.objectStore("drafts").put(draft, "handoff");
      transaction.oncomplete = resolve;
      transaction.onerror = () => reject(transaction.error);
      transaction.onabort = () => reject(transaction.error);
    });
  }).catch(() => {
    if (lastDraft === draft) lastDraft = undefined;
    offlineStatus.textContent = "Draft storage unavailable";
  });
}

async function restoreDraft() {
  const db = await draftDatabase();
  const saved = await new Promise((resolve, reject) => {
    const request = db.transaction("drafts").objectStore("drafts").get("handoff");
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
  if (draftTouched || !Array.isArray(saved) || saved.length !== 2 ||
      saved.some(value => typeof value !== "string")) return;
  lastDraft = saved;
  writeInput(saved.map(value => value.replaceAll("\0", "")).join("\0"));
  if (wasm.ff_restore_draft()) apply(readOutput());
}

async function connectivity() {
  try {
    const response = await fetch(base + "health.json", { cache: "no-store", signal: AbortSignal.timeout(2000) });
    if (!response.ok) throw new Error("Unavailable");
    offlineStatus.textContent = navigator.serviceWorker?.controller ? "Offline ready" : "";
    document.body.dataset.ffNetwork = "online";
  } catch {
    const controlled = Boolean(navigator.serviceWorker?.controller);
    offlineStatus.textContent = controlled ? "Offline · running from cache" : "Offline";
    document.body.dataset.ffNetwork = "offline";
  }
}

async function registerOffline() {
  if (document.getElementById("ff-dev-reload")) return;
  if (!("serviceWorker" in navigator)) return;
  const registration = await navigator.serviceWorker.register(base + "sw.js", { scope: base });
  const update = document.querySelector("#ff-update");
  const check = () => { update.hidden = !registration.waiting; };
  update.addEventListener("click", () => {
    writes.then(() => registration.waiting?.postMessage("activate"));
  });
  registration.addEventListener("updatefound", () => {
    registration.installing?.addEventListener("statechange", check);
  });
  let controller = navigator.serviceWorker.controller;
  navigator.serviceWorker.addEventListener("controllerchange", () => {
    if (controller && controller !== navigator.serviceWorker.controller) location.reload();
    controller = navigator.serviceWorker.controller;
    connectivity();
  });
  check();
  window.addEventListener("online", connectivity);
  window.addEventListener("offline", connectivity);
  await navigator.serviceWorker.ready;
  await connectivity();
}

const install = document.querySelector("#ff-install");
window.addEventListener("beforeinstallprompt", event => {
  event.preventDefault();
  install.hidden = false;
  install.addEventListener("click", () => {
    install.hidden = true;
    event.prompt();
  }, { once: true });
});
window.addEventListener("pagehide", event => {
  if (!event.persisted) {
    worklets?.close();
    system?.dispose();
    for (const url of selectedFiles.keys()) releaseFile(url);
    wasm?.ff_unmount();
  }
});

async function start() {
  const response = await fetch(new URL("./app.wasm", import.meta.url));
  if (!response.ok) throw new Error("Cannot load the Rust module.");
  const { instance, module } = await WebAssembly.instantiateStreaming(response, {});
  wasm = instance.exports;
  if (wasm.ff_protocol() !== 15) throw new Error("Incompatible Storybook build.");
  motion = mountMotion(root, (target, action, result) => {
    writeInput(result);
    renderFrom(() => wasm.ff_event(5, BigInt(target), BigInt(action)));
  });
  updateStickySidebars = mountStickySidebars(root, wasm.ff_sticky_offset);
  updateReveals = mountReveals(root, wasm.ff_reveal_travel, wasm.ff_rebase_scroll);
  updateScrollEdges = mountScrollEdges(root);
  updateLayers = mountLayers(root, wasm.ff_layer_position, (key, action, reason) => {
    writeInput(reason);
    renderFrom(() => wasm.ff_event(1, BigInt(key), BigInt(action)));
  });
  const loadPeers = document.body.dataset.ffWebrtc === "true" ? () => import("./peer-connection.js") : undefined;
  system = browserSystem((callback, value) => {
    writeInput(value);
    renderFrom(() => wasm.ff_system_reply(BigInt(callback)));
  }, url => selectedFiles.get(url), loadPeers);
  updateToastTimers = mountToastTimers(root, (target, callback, revision) => {
    writeInput(revision);
    renderFrom(() => wasm.ff_event(6, BigInt(target), BigInt(callback)));
  });
  const profile = wasm.ff_profile_worker_open && {
    open(id, name) {
      writeInput(name);
      wasm.ff_profile_worker_open(id, performance.now());
    },
    tick: wasm.ff_profile_worker_tick,
    end(id) { wasm.ff_profile_worker_end(id, performance.now()); },
  };
  worklets = new Worklets(module, (kind, lane, value) => {
    writeInput(value);
    renderFrom(() => wasm.ff_worklet(kind, BigInt(lane)));
  }, profile);
  const edits = Array.from(root.querySelectorAll("[data-ff-value][data-ff-action]"))
    .filter(field => field.value !== field.dataset.ffValue)
    .map(field => [field.dataset.ffId, field.value]);
  writeInput([base, version, route].join("\0"));
  if (!wasm.ff_mount(Boolean(root.firstElementChild))) throw new Error("Cannot mount the requested screen.");
  updateEditors = mountEditors(root);
  apply(readOutput());
  mountViewport(wasm.ff_device_pose, measures => {
    const length = measures.length * 4;
    const address = wasm.ff_input(length);
    const buffer = new DataView(wasm.memory.buffer, address, length);
    measures.forEach((value, index) => buffer.setFloat32(index * 4, value, true));
    renderFrom(wasm.ff_viewport);
  });
  bindInput();
  mountWorkbench(root, {
    base, version,
    toggleTheme: action => renderFrom(() => wasm.ff_event(1, action, action)),
    storyAction(kind, id, value = "") {
      writeInput(value);
      renderFrom(() => wasm.ff_event(kind, 0n, BigInt(id)));
    },
  });
  if (wasm.ff_agent_request) {
    Object.defineProperty(globalThis, "__ffcrateAgent", {
      value(kind, fields = []) {
        if (fields.length) writeInput(fields.join("\0"));
        const code = wasm.ff_agent_request(kind, performance.now());
        if (code === 2) { apply(readOutput()); return true; }
        if (code === 3) throw new Error(readOutput());
        if (code === 1) return readOutput();
        throw new Error("The requested development operation is unavailable");
      },
    });
  }
  enableNotifications();
  notifications.restore().catch(console.error);
  const diagnostics = wasm.ff_diagnostics_panel ? await import("./diagnostics.js") : undefined;
  bindDevTools(diagnostics?.mountDiagnostics);
  setInterval(() => renderFrom(() => wasm.ff_tick(performance.now())), 32);
  for (const [id, value] of edits) {
    const element = nodes.get(id);
    if (element) dispatch(2, element, value);
  }
  restoreDraft().catch(() => {});
  registerOffline().catch(() => {
    offlineStatus.textContent = "Offline setup unavailable";
  });
}

export const started = start();
started.catch(error => {
  renderStatus.textContent = error.message;
  console.error(error);
});

