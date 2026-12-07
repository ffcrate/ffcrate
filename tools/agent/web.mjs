// Local, explicitly selected Chromium page. Uses only Node's built-in APIs.
const [port, page, command, windowId, ...args] = process.argv.slice(2);
const loopback = new Set(["127.0.0.1", "localhost", "[::1]"]);
const pageUrl = new URL(page);
if (!/^\d{1,5}$/.test(port) || !loopback.has(pageUrl.hostname) || !/^https?:$/.test(pageUrl.protocol)) {
  throw new Error("Choose a local Chromium DevTools port and an HTTP Storybook URL");
}
const tabs = await (await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(3000) })).json();
const pages = tabs.filter(tab => tab.type === "page" && new URL(tab.url).origin === pageUrl.origin &&
  new URL(tab.url).pathname.startsWith(pageUrl.pathname.endsWith("/") ? pageUrl.pathname : pageUrl.pathname + "/"));
if (pages.length !== 1) throw new Error("Open exactly one matching local Storybook page");
const endpoint = new URL(pages[0].webSocketDebuggerUrl);
if (!loopback.has(endpoint.hostname) || endpoint.protocol !== "ws:") throw new Error("Unexpected DevTools endpoint");
const socket = new WebSocket(endpoint);
const pending = new Map();
let sequence = 0;
socket.addEventListener("message", event => {
  const message = JSON.parse(event.data);
  const reply = pending.get(message.id);
  if (!reply) return;
  pending.delete(message.id);
  if (message.error) reply.reject(new Error(message.error.message));
  else reply.resolve(message.result);
});
await new Promise((resolve, reject) => {
  socket.addEventListener("open", resolve, { once: true });
  socket.addEventListener("error", reject, { once: true });
});

function send(method, params = {}) {
  const id = ++sequence;
  const reply = Promise.withResolvers();
  pending.set(id, reply);
  socket.send(JSON.stringify({ id, method, params }));
  return reply.promise;
}

async function evaluate(fn, ...parameters) {
  const response = await send("Runtime.evaluate", {
    expression: `(${fn})(...${JSON.stringify(parameters)})`,
    returnByValue: true,
  });
  if (response.exceptionDetails) throw new Error(response.exceptionDetails.exception?.description || response.exceptionDetails.text);
  return response.result.value;
}

function inspect(includeTree) {
  const root = document.querySelector("#ff-root");
  if (!root || !document.body.dataset.ffBase) throw new Error("The selected page is not FFCrate Storybook");
  const presented = root.children.length > 0 && document.querySelector("#ff-render")?.textContent.includes("Rust/Wasm");
  const route = document.body.dataset.ffRoute || location.pathname;
  const sdkVersion = document.body.dataset.ffSdkVersion ?? document.body.dataset.ffAppVersion;
  if (!includeTree) return { platform: "web", sdkVersion, windows: [{ id: "1", route, presented }] };
  const viewport = window.visualViewport;
  const elements = [];
  const roles = {
    A: "Link", BUTTON: "Button", INPUT: "TextField", TEXTAREA: "TextArea", SELECT: "ComboBox",
    H1: "Heading", H2: "Heading", H3: "Heading", P: "Text", SPAN: "Text", IMG: "Image",
    TABLE: "Table", TR: "Row", TD: "Cell", TH: "ColumnHeader", LI: "ListItem",
  };
  const explicit = { button: "Button", textbox: "TextField", checkbox: "CheckBox",
    switch: "Switch", radio: "Radio", tab: "Tab", dialog: "Dialog", heading: "Heading",
    list: "List", listitem: "ListItem", progressbar: "Progress", combobox: "ComboBox" };
  for (const element of root.querySelectorAll("[data-ff-id]")) {
    const box = element.getBoundingClientRect();
    const style = getComputedStyle(element);
    if (box.width <= 0 || box.height <= 0 || style.visibility !== "visible" || element.closest('[aria-hidden="true"]')) continue;
    let left = Math.max(box.left, 0), right = Math.min(box.right, innerWidth);
    let top = Math.max(box.top, 0), bottom = Math.min(box.bottom, innerHeight);
    for (let parent = element.parentElement; parent && parent !== document.body; parent = parent.parentElement) {
      const { overflowX, overflowY } = getComputedStyle(parent);
      if (overflowX === "visible" && overflowY === "visible") continue;
      const bounds = parent.getBoundingClientRect();
      if (overflowX !== "visible") { left = Math.max(left, bounds.left); right = Math.min(right, bounds.right); }
      if (overflowY !== "visible") { top = Math.max(top, bounds.top); bottom = Math.min(bottom, bounds.bottom); }
    }
    let role = explicit[element.getAttribute("role")] || roles[element.tagName];
    if (element.tagName === "TEXTAREA") role = "TextArea";
    if (element instanceof HTMLInputElement && element.type === "password") role = "Password";
    if (!role && /auto|scroll/.test(style.overflow + style.overflowY)) role = "Scroll";
    if (!role && element.children.length === 0 && element.textContent.trim()) role = "Text";
    if (!role) continue;
    const editable = ["TextArea", "TextField", "Password"].includes(role) && !element.readOnly;
    const activatable = ["Button", "Link", "Tab", "CheckBox", "Switch", "Radio"].includes(role);
    const label = element.getAttribute("aria-label") || Array.from(element.labels || []).map(label => label.textContent.trim()).join(" ");
    const name = label || (editable ? element.placeholder : element.alt || element.textContent.trim()) || "";
    const enabled = !element.disabled && element.getAttribute("aria-disabled") !== "true" && !element.closest("[inert]");
    elements.push({ id: element.dataset.ffId, parent: element.parentElement.closest("[data-ff-id]")?.dataset.ffId || "0",
      role, name: name.slice(0, 512), value: editable && role !== "Password" ? element.value : "",
      frame: [box.x, box.y, box.width, box.height], focused: document.activeElement === element,
      enabled, editable, activatable, presented: right > left && bottom > top,
      focusable: element.tabIndex >= 0, selected: element.getAttribute("aria-selected") === "true" });
  }
  const devtools = globalThis.__ffcrateAgent?.(0) ?? null;
  if (devtools) {
    for (const item of devtools.components) {
      const node = root.querySelector(`[data-ff-id="${CSS.escape(item.domId ?? item.key)}"]`);
      if (!node) continue;
      const { x, y, width, height } = node.getBoundingClientRect();
      item.frame = [x, y, width, height];
    }
  }
  return { window: "1", platform: "web", sdkVersion, route, presented,
    viewport: { width: innerWidth, height: innerHeight, visibleWidth: viewport?.width ?? innerWidth,
      visibleHeight: viewport?.height ?? innerHeight, scale: devicePixelRatio, safeArea: [0, 0, 0, 0] },
    keyboardInset: 0, focused: document.activeElement?.dataset.ffId ?? null, elements, devtools };
}

async function pointer(phase, x, y) {
  if (!["down", "move", "up", "cancel"].includes(phase) || !Number.isFinite(x) || !Number.isFinite(y)) {
    throw new Error("Invalid pointer event");
  }
  await send("Input.dispatchMouseEvent", { type: phase === "down" ? "mousePressed" : phase === "move" ? "mouseMoved" : "mouseReleased",
    x, y, button: "left", buttons: phase === "down" || phase === "move" ? 1 : 0, clickCount: 1 });
}

async function operate() {
  if (command === "windows") return evaluate(inspect, false);
  if (windowId !== "1" && windowId !== "0") throw new Error("The selected browser target has window 1");
  if (command === "inspect") return evaluate(inspect, true);
  if (command === "open") {
    const path = args[0];
    if (!/^\/(?!\/)[a-zA-Z0-9/_-]+\/$/.test(path) && path !== "/") throw new Error("Expected a local Storybook route");
    const base = await evaluate(() => document.body.dataset.ffBase);
    if (!base) throw new Error("The selected page is not FFCrate Storybook");
    const url = new URL(base + path.slice(1), pageUrl);
    if (url.origin !== pageUrl.origin || !url.pathname.startsWith(pageUrl.pathname)) throw new Error("The route is outside the selected Storybook");
    await send("Page.navigate", { url: url.href });
    return true;
  }
  if (command === "screenshot") return (await send("Page.captureScreenshot", { format: "png" })).data;
  if (command === "pointer") { await pointer(args[0], Number(args[1]), Number(args[2])); return true; }
  if (command === "type") {
    if (!await evaluate(() => {
      const target = document.activeElement;
      return !!target && (target.isContentEditable || target.matches("textarea:not([readonly]), input:not([readonly])"));
    })) throw new Error("Focus an editable field first");
    await send("Input.insertText", { text: args[0] });
    return true;
  }
  if (command === "key") {
    const keys = { tab: ["Tab", 9], enter: ["Enter", 13], escape: ["Escape", 27], space: [" ", 32],
      left: ["ArrowLeft", 37], right: ["ArrowRight", 39], up: ["ArrowUp", 38], down: ["ArrowDown", 40],
      home: ["Home", 36], end: ["End", 35], backspace: ["Backspace", 8], delete: ["Delete", 46] };
    if (!keys[args[0]]) throw new Error("Unknown key");
    const [key, windowsVirtualKeyCode] = keys[args[0]];
    const code = key === " " ? "Space" : key;
    for (const type of ["keyDown", "keyUp"]) await send("Input.dispatchKeyEvent", { type, key, code, windowsVirtualKeyCode });
    return true;
  }
  if (command === "trace" || command === "edit-hook") {
    return evaluate((operation, fields) => {
      if (!globalThis.__ffcrateAgent) throw new Error("Build web-dev with FFCRATE_WEB_AGENT=1");
      return globalThis.__ffcrateAgent(operation, fields);
    }, command === "edit-hook" ? 3 : args[0] === "start" ? 1 : 2, args);
  }
  if (command === "reload") {
    await send("Page.reload");
    return { moduleReplaced: false, pageReloaded: true };
  }
  const [id] = args;
  if (!["tap", "focus", "activate", "scroll-forward", "scroll-backward"].includes(command)) {
    throw new Error("The requested operation is unavailable on the web target");
  }
  const value = await evaluate((id, kind) => {
    const target = document.querySelector(`#ff-root [data-ff-id="${CSS.escape(id)}"]`);
    if (!target || target.disabled || target.getAttribute("aria-disabled") === "true" || target.closest("[inert]")) throw new Error("The target is unavailable");
    if (kind === "focus") { target.focus(); return document.activeElement === target; }
    if (kind === "activate") { target.click(); return true; }
    if (kind.startsWith("scroll-")) {
      target.scrollBy(0, target.clientHeight * 0.75 * (kind === "scroll-forward" ? 1 : -1));
      return true;
    }
    target.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "instant" });
    const box = target.getBoundingClientRect();
    const x = box.x + box.width / 2, y = box.y + box.height / 2;
    if (!target.contains(document.elementFromPoint(x, y))) throw new Error("The target is covered or outside its scrollable area");
    return [x, y];
  }, id, command);
  if (command === "tap") {
    await pointer("down", ...value);
    await pointer("up", ...value);
    return true;
  }
  return value;
}

try {
  process.stdout.write(JSON.stringify({ ok: true, value: await operate() }) + "\n");
} catch (error) {
  process.stdout.write(JSON.stringify({ ok: false, error: error.message }) + "\n");
} finally {
  socket.close();
}
