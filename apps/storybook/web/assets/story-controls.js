function element(tag, text) {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  return node;
}

function valid(field, value) {
  if (typeof value !== "string") return false;
  switch (field.kind) {
    case "toggle": return value === "on" || value === "off";
    case "choice": return field.choices.some(([id]) => id === value);
    case "number": return /^\d+$/.test(value) && Number(value) >= field.min && Number(value) <= field.max;
    case "color": return !value || /^#[0-9a-f]{6}([0-9a-f]{2})?$/i.test(value);
    default: return new TextEncoder().encode(value).length <= 256 && !value.includes("\0");
  }
}

export function mountStoryControls(root, { applyArgument, resetArguments, syncCanvas, copyUrl, onChange, base }) {
  const panel = document.querySelector("#wb-controls");
  const toggle = document.querySelector("[data-wb-controls-toggle]");
  const items = panel.querySelector("[data-wb-fields]");
  const presets = panel.querySelector("[data-wb-presets]");
  const status = panel.querySelector("[data-wb-control-status]");
  const events = panel.querySelector("[data-wb-events]");
  const source = panel.querySelector("[data-wb-source]");
  const variants = new Map();
  const inputs = new Map();
  const saved = new Map();
  let fields = [];
  let activeRoute;
  let active = new Map();
  let pane = "canvas";
  let open = true;

  function updateVisibility() {
    toggle.hidden = !fields.length || pane !== "canvas";
    panel.hidden = !fields.length || !open;
    toggle.setAttribute("aria-expanded", String(!panel.hidden));
  }

  function setValue(field, value) {
    if (value === field.default) active.delete(field.id);
    else active.set(field.id, value);
    applyArgument(field.id, value);
    syncCanvas(field.id, value);
  }

  function updateVariants() {
    for (const [button, values] of variants) {
      button.setAttribute("aria-pressed", String(fields.every(field =>
        (active.get(field.id) ?? field.default) === (values[field.id] ?? field.default))));
    }
  }

  function replace(values) {
    resetArguments();
    syncCanvas();
    active.clear();
    events.replaceChildren();
    for (const field of fields) {
      const value = values[field.id];
      if (valid(field, value)) setValue(field, value);
    }
    updateInputs();
    onChange();
  }

  function updateInputs() {
    for (const field of fields) {
      const input = inputs.get(field.id);
      const value = active.get(field.id) ?? field.default;
      if (field.kind === "toggle") input.checked = value === "on";
      else input.value = value;
      input.removeAttribute("aria-invalid");
    }
    status.textContent = "";
    updateVariants();
  }

  function addField(field) {
    const choice = field.kind === "choice";
    const wrap = element("label");
    wrap.className = `wb-arg wb-arg-${field.kind}`;
    const label = element("span", field.label);
    const input = element(choice ? "select" : "input");
    if (choice) {
      for (const [id, label] of field.choices) {
        const option = element("option", label);
        option.value = id;
        input.append(option);
      }
    } else if (field.kind === "toggle") {
      input.type = "checkbox";
    } else if (field.kind === "number") {
      input.type = "number";
      input.min = field.min;
      input.max = field.max;
      input.step = 1;
    } else {
      input.type = "text";
      input.maxLength = field.kind === "color" ? 9 : 256;
      if (field.kind === "color") input.placeholder = "#RRGGBB";
    }
    input.addEventListener(choice || field.kind === "toggle" ? "change" : "input", () => {
      const value = field.kind === "toggle" ? (input.checked ? "on" : "off") : input.value;
      const accepted = valid(field, value);
      input.setAttribute("aria-invalid", String(!accepted));
      status.textContent = accepted ? "" : `${field.label}: enter a valid value.`;
      if (!accepted) return;
      setValue(field, value);
      updateVariants();
      onChange();
    });
    inputs.set(field.id, input);
    wrap.append(label, input);
    items.append(wrap);
  }

  function paramsFromUrl() {
    const raw = new URL(location.href).searchParams.get("args");
    if (!raw || raw.length > 2400) return null;
    try {
      const args = JSON.parse(raw);
      return args && typeof args === "object" && !Array.isArray(args) ? args : null;
    } catch { return null; }
  }

  function appendEvent(event) {
    if (!fields.length || event.defaultPrevented) return;
    const node = event.target.closest("button, input, textarea, select, [data-ff-action]");
    if (!node && event.type !== "submit") return;
    const kind = { click: "Press", change: "Change", submit: "Submit" }[event.type];
    const name = node?.getAttribute("aria-label") ?? (node?.tagName === "BUTTON" ? node.textContent.trim() : "");
    events.prepend(element("li", name ? `${kind} · ${name.slice(0, 70)}` : kind));
    if (events.childElementCount > 10) events.lastElementChild.remove();
  }
  for (const type of ["click", "change", "submit"]) root.addEventListener(type, appendEvent);
  items.addEventListener("submit", event => event.preventDefault());
  toggle.addEventListener("click", () => {
    open = !open;
    updateVisibility();
    if (open && matchMedia("(max-width: 760px)").matches) panel.scrollIntoView({ block: "nearest" });
  });
  panel.querySelector("[data-wb-reset]").addEventListener("click", () => replace({}));
  panel.querySelector("[data-wb-copy-link]").addEventListener("click", async () => {
    const url = withArguments(copyUrl());
    try {
      await navigator.clipboard.writeText(url.href);
      status.textContent = "Link copied.";
    } catch { status.textContent = url.href; }
  });

  function withArguments(url) {
    if (active.size) url.searchParams.set("args", JSON.stringify(Object.fromEntries(active)));
    else url.searchParams.delete("args");
    return url;
  }

  return {
    pane(next) { pane = next; updateVisibility(); },
    args() { return Object.fromEntries(active); },
    withArguments,
    syncPreview() { for (const [id, value] of active) syncCanvas(id, value); },
    fromCanvas(route, values) {
      if (route !== activeRoute) return;
      let changed = false;
      for (const field of fields) {
        const value = values[field.id];
        if (!valid(field, value) || (active.get(field.id) ?? field.default) === value) continue;
        const input = inputs.get(field.id);
        if (input === document.activeElement && input.getAttribute("aria-invalid") === "true") continue;
        if (value === field.default) active.delete(field.id);
        else active.set(field.id, value);
        if (field.kind === "toggle") input.checked = value === "on";
        else input.value = value;
        changed = true;
      }
      if (changed) { updateVariants(); onChange(); }
    },
    story(route, story) {
      if (!story && activeRoute === undefined) return;
      if (route === activeRoute) return;
      activeRoute = route;
      fields = story?.controls?.fields ?? [];
      open = true;
      items.replaceChildren();
      presets.replaceChildren();
      events.replaceChildren();
      inputs.clear();
      variants.clear();
      source.hidden = !story?.componentDoc || base !== "/playground/";
      if (!source.hidden) source.href = story.componentDoc;
      active = saved.get(route) ?? new Map();
      saved.set(route, active);
      for (const field of fields) addField(field);
      for (const variant of story?.controls?.presets ?? []) {
        const button = element("button", variant.name);
        button.type = "button";
        button.addEventListener("click", () => replace(variant.args));
        variants.set(button, variant.args);
        presets.append(button);
      }
      updateInputs();
      updateVisibility();
      const query = fields.length ? paramsFromUrl() : null;
      if (query) replace(query);
    },
  };
}
