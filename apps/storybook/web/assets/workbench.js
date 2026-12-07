import { mountStoryControls } from "./story-controls.js";

const DEVICE_NAMES = { web: "Web", ios: "iOS", android: "Android", macos: "macOS", windows: "Windows" };
const rotatable = name => name === "ios" || name === "android";

export function mountWorkbench(root, { base, version, toggleTheme, storyAction }) {
  const get = selector => document.querySelector(selector);
  const catalogue = get("#wb-catalogue");
  const groups = [...document.querySelectorAll("[data-wb-group]")];
  const links = [...document.querySelectorAll("[data-wb-story]")];
  const search = get("[data-wb-search]");
  const tabs = [...document.querySelectorAll("[data-wb-pane]")];
  const device = get("[data-wb-device]");
  const rotate = get("[data-wb-rotate]");
  const theme = get("[data-wb-theme]");
  const inspect = get("[data-wb-inspect]");
  const profile = get("[data-wb-profile]");
  const deviceStatus = get("[data-wb-device-status]");
  const status = get("[data-wb-check-output]");
  const context = get("[data-wb-context]");
  const opener = get("[data-wb-open]");
  const inline = document.body.dataset.workbench === "inline";
  const assets = `${base}assets/${version}/`;
  let stories = [];
  let route = document.body.dataset.ffRoute;
  let pane = "canvas";
  let orientation = "portrait";
  let preview, opening, mounted;
  let revision = 0;
  let searchGroups;
  const { wbSetArg, wbResetArgs } = document.body.dataset;
  const storyControls = mountStoryControls(root, {
    base,
    applyArgument: (id, value) => storyAction(2, wbSetArg, `${id}\n${value}`),
    resetArguments: () => storyAction(1, wbResetArgs),
    syncCanvas(id, value) {
      if (mounted !== route || !preview) return;
      if (id === undefined) preview.action(wbResetArgs);
      else preview.action(wbSetArg, `${id}\n${value}`);
    },
    copyUrl: () => new URL(location.href),
    onChange: () => refreshContext(),
  });

  function readPreviewUrl() {
    const params = new URL(location.href).searchParams;
    const selected = params.get("profile");
    device.value = Object.hasOwn(DEVICE_NAMES, selected) ? selected : "web";
    orientation = rotatable(device.value) && params.get("orientation") === "landscape" ? "landscape" : "portrait";
  }

  function writePreviewUrl(url) {
    if (device.value === "web") url.searchParams.delete("profile");
    else url.searchParams.set("profile", device.value);
    if (rotatable(device.value) && orientation === "landscape") url.searchParams.set("orientation", orientation);
    else url.searchParams.delete("orientation");
    return url;
  }

  readPreviewUrl();

  function filter() {
    const terms = search.value.toLocaleLowerCase().trim().split(/\s+/).filter(Boolean);
    if (terms.length && !searchGroups) searchGroups = groups.map(group => group.open);
    groups.forEach((group, index) => {
      let any = false;
      const heading = group.querySelector("summary").textContent;
      for (const link of group.querySelectorAll("[data-wb-story]")) {
        const termsHere = `${heading} ${link.textContent} ${link.dataset.wbStory} ${link.dataset.wbSummary}`.toLocaleLowerCase();
        link.hidden = !terms.every(term => termsHere.includes(term));
        any ||= !link.hidden;
      }
      for (const title of group.querySelectorAll(".wb-story-group")) {
        let link = title.nextElementSibling;
        let visible = false;
        while (link?.matches("[data-wb-story]")) {
          visible ||= !link.hidden;
          link = link.nextElementSibling;
        }
        title.hidden = !visible;
      }
      group.hidden = !any;
      if (terms.length && any) group.open = true;
      if (!terms.length && searchGroups) group.open = searchGroups[index];
    });
    if (!terms.length && searchGroups) {
      searchGroups = undefined;
      const active = catalogue.querySelector('[aria-current="page"]')?.closest("details");
      if (active) active.open = true;
    }
    get("[data-wb-empty]").hidden = links.some(link => !link.hidden);
  }

  function currentStory() {
    return stories.find(story => story.route === route || story.examples?.includes(route));
  }

  function refreshContext() {
    const story = currentStory();
    storyControls.story(route, story);
    const current = links.findLast(link => link.dataset.wbStory === route ||
      (link.dataset.wbStory !== "/" && route.startsWith(link.dataset.wbStory)));
    const title = root.querySelector("h1")?.textContent ?? story?.title ?? "Story";
    const category = story?.categoryLabel ?? current?.closest("details")?.querySelector("summary").textContent ?? "Storybook";
    for (const link of links) {
      if (link === current) link.setAttribute("aria-current", "page");
      else link.removeAttribute("aria-current");
    }
    if (current && !current.hidden) current.closest("details").open = true;
    get("[data-wb-title]").textContent = title;
    get("[data-wb-summary-text]").textContent = story?.summary ?? current?.dataset.wbSummary ?? "";
    get("[data-wb-route-text]").textContent = route;
    get("[data-wb-category]").textContent = category;
    get("[data-wb-targets]").textContent = story?.platforms.join(", ") ?? "Web";
    get("[data-wb-doc-link]").hidden = base !== "/playground/";
    const libraries = get("[data-wb-doc-libraries]");
    libraries.replaceChildren();
    if (story?.libraries?.length) {
      const heading = document.createElement("h3");
      heading.textContent = "Libraries used";
      const list = document.createElement("ul");
      for (const name of story.libraries) {
        const row = document.createElement("li");
        const label = document.createElement(base === "/playground/" ? "a" : "code");
        label.textContent = name;
        if (label.localName === "a") label.href = `/api/rust/${name.replaceAll("-", "_")}/index.html`;
        row.append(label);
        list.append(row);
      }
      libraries.append(heading, list);
    }
    const target = new URL(inline ? `${base}${route.slice(1)}` : `${base}embed${route}`, location.origin);
    opener.href = storyControls.withArguments(writePreviewUrl(target)).href;
    context.textContent = JSON.stringify({
      sdkVersion: document.body.dataset.ffSdkVersion, story: title, route,
      category: story?.category ?? category, profile: DEVICE_NAMES[device.value], orientation,
      theme: document.documentElement.dataset.ffTheme,
      args: storyControls.args(), libraries: story?.libraries ?? [],
    }, null, 2);
  }

  async function loadPreview() {
    const { createDevicePreview } = await import("./device-preview.mjs");
    return createDevicePreview({
      canvas: profile.querySelector("canvas"), editor: profile.querySelector("textarea"),
      wasm: `${assets}device-preview.wasm`,
    });
  }

  async function showProfile() {
    const request = ++revision;
    const name = device.value;
    const native = name !== "web";
    root.hidden = native;
    profile.hidden = !native;
    rotate.hidden = !rotatable(name);
    if (inspect) inspect.hidden = native || pane !== "canvas";
    preview?.setActive(native && pane === "canvas");
    if (!native || pane !== "canvas") return;
    const story = currentStory();
    if (story && !story.platforms.includes(name)) {
      profile.querySelector("canvas").hidden = true;
      preview?.setActive(false);
      deviceStatus.textContent = `This story is not available for ${DEVICE_NAMES[name]}.`;
      return;
    }
    try {
      if (!preview) {
        deviceStatus.textContent = `Loading ${DEVICE_NAMES[name]} preview…`;
        opening ??= loadPreview().finally(() => { opening = undefined; });
        preview = await opening;
        preview.setActive(root.hidden && pane === "canvas");
      }
      if (request !== revision) return;
      profile.querySelector("canvas").hidden = false;
      const options = { device: name, orientation, theme: document.documentElement.dataset.ffTheme,
        title: root.querySelector("h1")?.textContent ?? "FFCrate" };
      if (mounted === route) preview.configure(options);
      else {
        preview.mount(`story:${base}\n${assets}\n${route}`, options);
        mounted = route;
        storyControls.syncPreview();
      }
      preview.setActive(true);
      const [width, height] = preview.dimensions();
      deviceStatus.textContent = `${DEVICE_NAMES[name]} · ${width} × ${height} · Canvas profile`;
    } catch (error) {
      if (request === revision) {
        profile.querySelector("canvas").hidden = true;
        deviceStatus.textContent = `Could not load the device preview. Select Web or try again.`;
        console.error(error);
      }
    }
  }

  function selectPane(next) {
    pane = next;
    storyControls.pane(next);
    for (const tab of tabs) {
      const selectedPane = tab.dataset.wbPane === next;
      tab.setAttribute("aria-selected", selectedPane);
      tab.tabIndex = selectedPane ? 0 : -1;
      document.getElementById(tab.getAttribute("aria-controls")).hidden = !selectedPane;
    }
    void showProfile();
  }

  function runChecks() {
    const elements = [...root.querySelectorAll("button, a[href], input:not([type=hidden]), textarea, select, [role=button]")];
    const unnamed = elements.filter(el => !el.closest("[hidden]:not(#ff-root),[aria-hidden=true]") &&
      ![el.textContent, el.getAttribute("aria-label"), el.getAttribute("aria-labelledby"), el.getAttribute("title"),
        el.labels?.[0]?.textContent, el.querySelector("img[alt]")?.alt].some(value => value?.trim()));
    const findings = [!root.querySelector("h1") && "Preview heading was not rendered.",
      unnamed.length && `${unnamed.length} interactive elements need an accessible name.`].filter(Boolean);
    status.textContent = findings.length ? findings.join(" ") : `Web preview rendered. ${elements.length} controls checked.`;
  }

  for (const tab of tabs) {
    tab.addEventListener("click", () => selectPane(tab.dataset.wbPane));
    tab.addEventListener("keydown", event => {
      const index = tabs.indexOf(tab);
      const moves = { ArrowRight: (index + 1) % tabs.length, ArrowLeft: (index + tabs.length - 1) % tabs.length,
        Home: 0, End: tabs.length - 1 };
      if (!Object.hasOwn(moves, event.key)) return;
      event.preventDefault();
      const next = tabs[moves[event.key]];
      selectPane(next.dataset.wbPane);
      next.focus();
    });
  }
  search?.addEventListener("input", filter);
  const menu = get("[data-wb-menu]");
  function toggleCatalogue(open) {
    catalogue.toggleAttribute("data-open", open);
    menu.setAttribute("aria-expanded", String(open));
  }
  if (menu) {
    const header = get(".wb-bar");
    new ResizeObserver(() => catalogue.style.setProperty("--wb-catalogue-top", `${Math.ceil(header.getBoundingClientRect().height)}px`)).observe(header);
    menu.addEventListener("click", () => {
      const open = !catalogue.hasAttribute("data-open");
      toggleCatalogue(open);
      if (open) search.focus();
    });
    document.addEventListener("keydown", event => {
      if (event.defaultPrevented) return;
      if (event.key === "Escape" && catalogue.hasAttribute("data-open") && menu.getClientRects().length) {
        event.preventDefault();
        toggleCatalogue(false);
        menu.focus();
      } else if (event.key === "/" && !event.ctrlKey && !event.metaKey && !event.altKey &&
          !event.target.closest?.("input,textarea,select,[contenteditable=true]")) {
        event.preventDefault();
        if (menu.getClientRects().length) toggleCatalogue(true);
        search.focus();
      }
    });
  }
  device.addEventListener("change", () => {
    if (!rotatable(device.value)) orientation = "portrait";
    history.replaceState(history.state, "", writePreviewUrl(new URL(location.href)));
    refreshContext();
    void showProfile();
  });
  rotate.addEventListener("click", () => {
    orientation = orientation === "portrait" ? "landscape" : "portrait";
    history.replaceState(history.state, "", writePreviewUrl(new URL(location.href)));
    refreshContext();
    void showProfile();
  });
  theme.addEventListener("click", () => {
    toggleTheme(BigInt(theme.dataset.wbTheme));
    theme.textContent = document.documentElement.dataset.ffTheme === "dark" ? "Light theme" : "Dark theme";
    refreshContext();
    void showProfile();
  });
  window.addEventListener("ffcrate:story-controls", event => {
    if (device.value === "web") storyControls.fromCanvas(document.body.dataset.ffRoute, event.detail);
  });
  get("[data-wb-check]").addEventListener("click", runChecks);
  get("[data-wb-copy]").addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(context.textContent);
      get("[data-wb-copy-result]").textContent = "Copied.";
    } catch {
      get("[data-wb-copy-result]").textContent = "Select the context above to copy it.";
    }
  });
  window.addEventListener("ffcrate:story", () => {
    route = document.body.dataset.ffRoute;
    status.textContent = "";
    if (menu) toggleCatalogue(false);
    readPreviewUrl();
    refreshContext();
    void showProfile();
  });
  fetch(`${base}story-catalogue.json`).then(response => response.ok ? response.json() : null)
    .then(data => {
      stories = data?.stories ?? [];
      refreshContext();
      void showProfile();
    }).catch(() => {});
  if (inline && parent !== window && document.referrer) {
    const target = new URL(document.referrer).origin;
    let previous = 0;
    new ResizeObserver(([entry]) => {
      const height = Math.ceil(entry.target.getBoundingClientRect().height);
      if (height === previous) return;
      previous = height;
      parent.postMessage({ type: "ffcrate-story-height", height }, target);
    }).observe(get(".wb-workspace"));
  }
  refreshContext();
  void showProfile();
}
