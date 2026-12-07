"use strict";

import { downloadPng } from "./download.js";
const { routeDocs } = await import(`./router.js${new URL(import.meta.url).search}`);
import { docsPrefix, locale, number, t } from "./i18n.js";
import { bindDetailsMotion, detailsOpen, setDetailsOpen } from "./disclosure.js";

function normalize(value) {
  const text = value.normalize("NFKC").toLocaleLowerCase(locale)
    .replace(/(\p{Script=Latin})/gu, letter => letter.normalize("NFD").replace(/\p{Mark}/gu, ""));
  if (locale !== "ar" && locale !== "he") return text;
  return text.replace(/[\p{Mark}\u061c\u0640\u200e\u200f\u2066-\u2069]/gu, "")
    .replace(/[٠-٩۰-۹]/g, digit => String(digit.charCodeAt(0) & 15));
}
const words = value => normalize(value).trim().split(/\s+/).filter(Boolean);

function applyFilters(catalogue, signal) {
  const input = catalogue.querySelector("[data-filter-query]");
  const categoryButtons = Array.from(catalogue.querySelectorAll("[data-category-pick]"));
  const sourceButtons = Array.from(catalogue.querySelectorAll("[data-source-pick]"));
  const statusField = catalogue.querySelector("[data-status-pick]");
  const resultCount = catalogue.querySelector("[data-result-count]");
  const groups = catalogue.querySelectorAll("[data-group]");
  const empty = catalogue.querySelector("[data-empty]");
  const items = Array.from(catalogue.querySelectorAll("[data-item]"), element => ({
    element, terms: normalize(element.dataset.search),
  }));
  const params = new URLSearchParams(location.search);
  const matched = (buttons, name, value) =>
    buttons.some(button => button.dataset[name] === value) ? value : "";
  let category = matched(categoryButtons, "categoryPick", params.get("group"));
  let source = matched(sourceButtons, "sourcePick", params.get("source"));

  input.value = params.get("q") ?? "";
  if (statusField) {
    const status = params.get("status") ?? "";
    if (Array.from(statusField.options).some(option => option.value === status)) statusField.value = status;
  }

  function update(save) {
    const query = words(input.value);
    const status = statusField?.value ?? "";
    let count = 0;
    for (const { element, terms } of items) {
      const visible = (!category || element.dataset.category === category) &&
        (!source || element.dataset.source === source) &&
        (!status || element.dataset.status === status) &&
        query.every(term => terms.includes(term));
      element.hidden = !visible;
      count += Number(visible);
    }
    for (const group of groups) group.hidden = !group.querySelector("[data-item]:not([hidden])");
    for (const button of categoryButtons) button.setAttribute("aria-pressed", button.dataset.categoryPick === category);
    for (const button of sourceButtons) button.setAttribute("aria-pressed", button.dataset.sourcePick === source);
    if (resultCount) resultCount.value = t("filterCount", { count: number.format(count), total: number.format(items.length) });
    if (empty) empty.hidden = count > 0;
    if (save) {
      const url = new URL(location.href);
      for (const [key, value] of Object.entries({ q: input.value.trim(), group: category, source, status })) {
        if (value) url.searchParams.set(key, value);
        else url.searchParams.delete(key);
      }
      url.hash = "";
      history.replaceState(history.state, "", url);
    }
  }

  for (const button of categoryButtons) button.addEventListener("click", () => {
    category = button.dataset.categoryPick;
    update(true);
  });
  for (const button of sourceButtons) button.addEventListener("click", () => {
    source = button.dataset.sourcePick;
    update(true);
  });
  input.addEventListener("input", () => update(true));
  statusField?.addEventListener("change", () => update(true));
  document.querySelector("[data-docs-menu]")?.addEventListener("click", event => {
    const link = event.target.closest(".sidebar a[href]");
    if (!link?.hash || link.origin !== location.origin || link.pathname !== location.pathname) return;
    const target = document.getElementById(link.hash.slice(1));
    if (!target?.closest("[hidden]")) return;
    input.value = "";
    if (statusField) statusField.value = "";
    category = "";
    source = "";
    update(true);
  }, { signal });
  update(false);
}

function setupSearch() {
  const dialog = document.querySelector("#site-search");
  const query = dialog.querySelector("[data-site-query]");
  const results = dialog.querySelector("[data-search-results]");
  let records;
  let indexRequest;
  let links = [];
  let selected = -1;
  let opener;

  function choose(index) {
    selected = index;
    links.forEach((link, position) => link.toggleAttribute("data-active", position === index));
    links[index]?.scrollIntoView({ block: "nearest" });
  }

  function message(text) {
    const detail = document.createElement("p");
    detail.textContent = text;
    results.replaceChildren(detail);
    links = [];
    selected = -1;
  }

  function renderMatches() {
    const terms = words(query.value);
    if (!terms.length) {
      message(t("searchPrompt"));
      return;
    }
    if (!records) return;
    const prefix = terms.join(" ");
    const matches = records
      .filter(item => terms.every(term => item.search.includes(term)))
      .sort((left, right) => score(right, prefix) - score(left, prefix))
      .slice(0, 18);

    function score(item, searchText) {
      const local = ["/components/", "/libraries/"].some(route => item.href.startsWith(docsPrefix + route));
      if (item.normalized === searchText) return local ? 5 : 4;
      if (item.normalized.startsWith(searchText)) return local ? 3 : 2;
      return item.normalized.includes(searchText) ? 1 : 0;
    }

    if (!matches.length) {
      message(t("searchEmpty"));
      return;
    }
    links = matches.map(item => {
      const link = document.createElement("a");
      link.href = item.href;
      const title = document.createElement("strong");
      title.textContent = item.title;
      const category = document.createElement("small");
      category.textContent = item.category;
      title.append(" ", category);
      const desc = document.createElement("span");
      desc.textContent = item.description;
      link.append(title, desc);
      link.addEventListener("click", () => dialog.close());
      return link;
    });
    results.replaceChildren(...links);
    choose(0);
  }

  async function open() {
    if (dialog.open) return;
    opener = document.activeElement;
    dialog.showModal();
    query.focus();
    if (records) {
      renderMatches();
      return;
    }
    try {
      indexRequest ??= fetch(document.documentElement.dataset.searchIndex).then(response => {
        if (!response.ok) throw new Error("Search index unavailable");
        return response.json();
      });
      const entries = await indexRequest;
      records = entries.map(([title, href, category, description, keywords]) => ({
        title, href, category, description, normalized: normalize(title),
        search: normalize([title, category, description, keywords].join(" ")),
      }));
      if (dialog.open) renderMatches();
    } catch {
      indexRequest = undefined;
      if (dialog.open) message(t("searchUnavailable"));
    }
  }

  document.querySelectorAll("[data-open-search]").forEach(trigger => trigger.addEventListener("click", open));
  query.addEventListener("input", renderMatches);
  query.addEventListener("keydown", event => {
    if (!links.length) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      choose((selected + step + links.length) % links.length);
    } else if (event.key === "Enter" && links[selected]) {
      event.preventDefault();
      links[selected].click();
    }
  });
  dialog.addEventListener("click", event => {
    if (event.target === dialog) dialog.close();
  });
  dialog.addEventListener("close", () => opener?.focus());
  document.addEventListener("keydown", event => {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
      event.preventDefault();
      open();
    }
  });
}

function setupTheme() {
  const toggle = document.querySelector("[data-toggle-theme]");
  const root = document.documentElement;
  toggle.setAttribute("aria-pressed", root.dataset.theme === "dark");
  toggle.addEventListener("click", () => {
    const theme = root.dataset.theme === "dark" ? "light" : "dark";
    root.dataset.theme = theme;
    toggle.setAttribute("aria-pressed", theme === "dark");
    try {
      localStorage.setItem("ffcrate-docs-theme", theme);
    } catch {
      // The selection is still applied to this page.
    }
  });
}

document.addEventListener("click", async event => {
  const button = event.target.closest?.("[data-copy]");
  if (!button) return;
  const code = button.closest(".code-block, .quick-command, .terminal-box")?.querySelector("code");
  if (!code) return;
  const feedback = document.querySelector("#notification");
  const copied = await copyText(code);
  feedback.textContent = copied ? t("copied") : t("selected");
  if (!copied) return;
  button.disabled = true;
  button.dataset.copied = "";
  setTimeout(() => { delete button.dataset.copied; button.disabled = false; }, 1050);
});

async function copyText(code) {
  try {
    await navigator.clipboard.writeText(code.textContent);
    return true;
  } catch {
    const buffer = document.createElement("textarea");
    buffer.className = "sr-only";
    buffer.value = code.textContent;
    buffer.readOnly = true;
    buffer.tabIndex = -1;
    const opener = document.activeElement;
    document.body.append(buffer);
    buffer.select();
    const copied = document.execCommand?.("copy");
    buffer.remove();
    opener?.focus({ preventScroll: true });
    if (copied) return true;
    const range = document.createRange();
    range.selectNodeContents(code);
    const selection = window.getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
    return false;
  }
}

function setupSidebar(sidebar) {
  const controller = new AbortController();
  const { signal } = controller;
  const rail = sidebar.querySelector("[data-sidebar-scroll]") ?? sidebar;
  const active = sidebar.querySelector("[aria-current='page']");
  const groups = Array.from(sidebar.querySelectorAll("[data-side-group]"));
  const key = `ffcrate-docs:sidebar:${locale}:${sidebar.dataset.sidebar}`;

  function restore() {
    try {
      const saved = JSON.parse(sessionStorage.getItem(key));
      if (!saved) return;
      const open = new Set(saved.open);
      for (const group of groups) setDetailsOpen(group, group.contains(active) || open.has(group.dataset.sideGroup));
      rail.scrollTop = saved.scroll ?? 0;
    } catch {
      // Keep the server-rendered menu when storage cannot be read.
    }
  }

  function save() {
    try {
      const open = groups.filter(detailsOpen).map(group => group.dataset.sideGroup);
      sessionStorage.setItem(key, JSON.stringify({ open, scroll: rail.scrollTop }));
    } catch {
      // Menu groups still work in this page.
    }
  }

  restore();
  bindDetailsMotion(sidebar, signal);
  const picker = sidebar.querySelector("[data-migration-picker]");
  if (picker) {
    const summary = picker.querySelector("summary");
    sidebar.addEventListener("click", event => {
      if (event.target.closest(".migration-picker-links a")) picker.open = false;
    }, { signal });
    document.addEventListener("pointerdown", event => {
      if (picker.open && !picker.contains(event.target)) picker.open = false;
    }, { signal });
    picker.addEventListener("keydown", event => {
      if (picker.open && event.key === "Escape") {
        event.stopPropagation();
        picker.open = false;
        summary.focus({ preventScroll: true });
      }
    }, { signal });
  }
  addEventListener("pagehide", save, { signal });
  return () => {
    save();
    controller.abort();
  };
}

function setupReferenceToc(toc, signal) {
  const compact = matchMedia("(max-width: 1100px)");
  const panel = toc.querySelector(".toc-panel");
  const header = document.querySelector(".site-header");
  const entries = Array.from(toc.querySelectorAll("[data-toc-link]"), link => ({
    link, section: document.getElementById(link.hash.slice(1)),
  })).filter(entry => entry.section);
  if (!entries.length) return;
  let current, frame, hashEntry;

  function highlight(entry, expand = false) {
    const branch = entry.link.closest("[data-toc-group]");
    if (expand && branch) branch.open = true;
    const link = branch && !branch.open ? branch.parentElement.querySelector(":scope > a") : entry.link;
    if (link === current) return;
    current?.removeAttribute("aria-current");
    current = link;
    current.setAttribute("aria-current", "location");
  }

  function followScroll() {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = undefined;
      const headerBottom = header.getBoundingClientRect().bottom;
      const viewport = document.scrollingElement;
      const atBottom = viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight <= 2;
      if (atBottom && hashEntry) {
        const targetTop = hashEntry.section.getBoundingClientRect().top;
        if (targetTop >= headerBottom && targetTop < viewport.clientHeight) {
          highlight(hashEntry);
          return;
        }
      }
      const top = headerBottom + 45;
      let active = entries[0];
      for (const entry of entries) {
        if (entry.section.getBoundingClientRect().top > top) break;
        active = entry;
      }
      highlight(active);
    });
  }

  function followHash() {
    hashEntry = entries.find(item => item.link.hash === location.hash);
    if (hashEntry) highlight(hashEntry, true);
    else followScroll();
  }

  function fitMenu() { panel.open = !compact.matches; }

  fitMenu();
  followHash();
  compact.addEventListener("change", fitMenu, { signal });
  addEventListener("scroll", followScroll, { passive: true, signal });
  addEventListener("hashchange", followHash, { signal });
  toc.querySelectorAll("[data-toc-group]").forEach(group => group.addEventListener("toggle", followScroll, { signal }));
  signal.addEventListener("abort", () => cancelAnimationFrame(frame), { once: true });
}

function setupReferencePreview(example) {
  const controls = example.querySelector("[data-example-controls]");
  if (!controls) return;
  const buttons = Array.from(controls.querySelectorAll("[data-example-width]"));
  controls.hidden = false;
  for (const button of buttons) {
    button.addEventListener("click", () => {
      example.style.setProperty("--example-width", button.dataset.exampleWidth);
      for (const option of buttons) option.setAttribute("aria-pressed", option === button);
    });
  }
}

function setupExampleStyles(example, signal) {
  const tablist = example.querySelector('[role="tablist"]');
  const tabs = Array.from(tablist.querySelectorAll('[role="tab"]'));
  const panels = Array.from(example.querySelectorAll("[data-code-panel]"));
  panels.forEach((panel, index) => {
    panel.setAttribute("role", "tabpanel");
    panel.setAttribute("aria-labelledby", tabs[index].id);
  });

  function select(index) {
    tabs.forEach((tab, i) => {
      tab.setAttribute("aria-selected", String(i === index));
      tab.tabIndex = i === index ? 0 : -1;
      panels[i].hidden = i !== index;
    });
  }

  tabs.forEach((tab, index) => {
    tab.addEventListener("click", () => select(index), { signal });
    tab.addEventListener("keydown", event => {
      const target = { ArrowLeft: (index + tabs.length - 1) % tabs.length,
        ArrowRight: (index + 1) % tabs.length, Home: 0, End: tabs.length - 1 }[event.key];
      if (typeof target !== "number") return;
      event.preventDefault();
      select(target);
      tabs[target].focus();
    }, { signal });
  });
  select(0);
  example.dataset.ready = "";
  tablist.hidden = false;
}

function mountContent(root, signal) {
  if (root.querySelector("[data-cache-demo]")) {
    import("./cache-demo.js").then(({ mountCacheDemo }) => {
      if (!signal.aborted) mountCacheDemo(root, signal);
    });
  }
  const catalogue = root.matches("[data-catalogue]") ? root : root.querySelector("[data-catalogue]");
  if (catalogue) applyFilters(catalogue, signal);
  root.querySelectorAll("[data-reference-toc]").forEach(toc => setupReferenceToc(toc, signal));
  root.querySelectorAll("[data-reference-preview]").forEach(setupReferencePreview);
  root.querySelectorAll("[data-code-tabs]").forEach(example => setupExampleStyles(example, signal));
  if (root.querySelector("[data-preview]")) {
    const revision = document.documentElement.dataset.previewRevision;
    const url = new URL("./device.js", import.meta.url);
    if (revision) url.searchParams.set("v", revision);
    import(url.href).then(({ mountPreviews }) => {
      if (!signal.aborted) mountPreviews(root, signal);
    });
  }
}

routeDocs({ mount: mountContent, mountSidebar: setupSidebar });

window.addEventListener("message", event => {
  if (event.origin !== location.origin || event.data?.type !== "ffcrate-story-height" ||
      !Number.isSafeInteger(event.data.height)) return;
  for (const frame of document.querySelectorAll("iframe[data-story-embed]")) {
    if (frame.contentWindow !== event.source) continue;
    frame.style.height = `${Math.max(300, Math.min(940, event.data.height))}px`;
    break;
  }
});
setupTheme();
setupSearch();

function codeSnapshot(block) {
  const code = block.querySelector("code");
  const rows = Array.from(code.querySelectorAll(".code-line"));
  const style = getComputedStyle(block);
  const token = prop => style.getPropertyValue(`--code-${prop}`).trim();
  const file = block.dataset.filename;
  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d");
  const mono = `15px ${token("mono")}`;
  const characters = value => value.replaceAll("\t", "    ");
  ctx.font = mono;
  const widest = Math.max(...rows.map(row => ctx.measureText(characters(row.textContent)).width));
  const width = Math.ceil(Math.max(block.classList.contains("code-wide") ? 952 : 330, widest + 121));
  const height = 123 + rows.length * 23;
  canvas.width = width * 2;
  canvas.height = height * 2;
  ctx.scale(2, 2);
  ctx.textBaseline = "top";

  function panel(x, y, w, h, radius) {
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, radius);
  }

  const radians = 144 * Math.PI / 180;
  const dx = Math.sin(radians), dy = -Math.cos(radians);
  const gradientLength = Math.abs(dx * width) + Math.abs(dy * height);
  const gradient = ctx.createLinearGradient((width - dx * gradientLength) / 2, (height - dy * gradientLength) / 2,
    (width + dx * gradientLength) / 2, (height + dy * gradientLength) / 2);
  gradient.addColorStop(0, token("gradient-top"));
  gradient.addColorStop(1, token("gradient-bottom"));
  panel(0, 0, width, height, 22);
  ctx.fillStyle = gradient;
  ctx.fill();
  ctx.save();
  ctx.shadowColor = "#0005";
  ctx.shadowBlur = 16;
  ctx.shadowOffsetY = 5;
  panel(24, 24, width - 48, height - 48, 13);
  ctx.fillStyle = token("bg");
  ctx.fill();
  ctx.restore();
  ctx.strokeStyle = token("border");
  ctx.stroke();
  ctx.fillStyle = token("rule");
  ctx.fillRect(25, 62, width - 50, 1);
  ["red", "yellow", "green"].forEach((name, i) => {
    ctx.beginPath();
    ctx.arc(45 + i * 15, 43, 4, 0, Math.PI * 2);
    ctx.fillStyle = token(name);
    ctx.fill();
  });

  ctx.font = "650 13px system-ui";
  ctx.fillStyle = token("title");
  ctx.textAlign = "center";
  ctx.fillText(file, width / 2, 36);
  ctx.textAlign = "right";
  ctx.font = "500 12px system-ui";
  ctx.fillStyle = token("muted");
  ctx.fillText(block.dataset.language, width - 40, 37);

  rows.forEach((row, index) => {
    const y = 77 + index * 23;
    ctx.font = `12px ${token("mono")}`;
    ctx.textAlign = "right";
    ctx.fillStyle = token("line-number");
    ctx.fillText(String(index + 1), 61, y + 2);
    let x = 78;
    ctx.textAlign = "left";
    ctx.font = mono;
    for (const part of row.childNodes) {
      const value = characters(part.textContent);
      ctx.fillStyle = part.nodeType === Node.ELEMENT_NODE ? getComputedStyle(part).color : token("ink");
      ctx.fillText(value, x, y);
      x += ctx.measureText(value).width;
    }
  });
  return new Promise((resolve, reject) => canvas.toBlob(blob => {
    if (blob) resolve(blob); else reject(new Error("PNG encoding failed"));
  }, "image/png"));
}

document.addEventListener("click", async event => {
  const button = event.target.closest?.("[data-code-snapshot]");
  if (!button) return;
  const block = button.closest(".code-block");
  const feedback = document.querySelector("#notification");
  button.disabled = true;
  try {
    downloadPng(await codeSnapshot(block), `${block.dataset.filename}.png`);
    feedback.textContent = t("codeSaved");
  } catch {
    feedback.textContent = t("codeSaveFailed");
  } finally {
    button.disabled = false;
  }
});
