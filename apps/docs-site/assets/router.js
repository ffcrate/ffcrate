import { setDetailsOpen } from "./disclosure.js";

const prefix = document.documentElement.dataset.docsPrefix || "";
const docsPath = /^(\/|\/(?:components|libraries|preview|ecosystem|agents)(?:\/[a-z\d-]+)?\/|\/(?:guides|migrate)(?:\/[a-z\d-]+){0,2}\/|\/api\/)$/i;

function isPage(url) {
  return url.origin === location.origin && url.pathname.startsWith(prefix + "/") &&
    docsPath.test(url.pathname.slice(prefix.length));
}

function showCurrent(sidebar, url) {
  const rail = sidebar.querySelector("[data-sidebar-scroll]") ?? sidebar;
  let pageLink;
  let anchorLink;
  for (const link of rail.querySelectorAll("a[href]")) {
    if (link.origin === url.origin && link.pathname === url.pathname) {
      if (!link.hash) pageLink = link;
      if (url.hash && link.hash === url.hash) anchorLink = link;
    }
    link.removeAttribute("aria-current");
  }
  const active = anchorLink ?? pageLink;
  if (!active) return;
  active.setAttribute("aria-current", anchorLink ? "location" : "page");
  for (let group = active.closest("[data-side-group]"); group; group = group.parentElement.closest("[data-side-group]")) {
    setDetailsOpen(group, true);
  }
  if (rail.clientHeight === 0) return;
  const view = rail.getBoundingClientRect();
  const item = active.getBoundingClientRect();
  if (item.top < view.top) rail.scrollTop += item.top - view.top - 8;
  else if (item.bottom > view.bottom) rail.scrollTop += item.bottom - view.bottom + 8;
}

function showArea(menu, nextMenu) {
  for (const link of menu.querySelectorAll("[data-doc-area]")) {
    const next = nextMenu.querySelector(`[data-doc-area="${link.dataset.docArea}"]`);
    const current = next.getAttribute("aria-current");
    if (current) link.setAttribute("aria-current", current);
    else link.removeAttribute("aria-current");
  }
  menu.querySelector("[data-docs-menu-current]").textContent = nextMenu.querySelector("[data-docs-menu-current]").textContent;
  const header = document.querySelector("[data-header-migration]");
  const migration = menu.querySelector('[data-doc-area="migrate"]').getAttribute("aria-current");
  if (migration) header.setAttribute("aria-current", migration);
  else header.removeAttribute("aria-current");
}

export function routeDocs({ mount, mountSidebar }) {
  const outlet = document.querySelector("#docs-outlet");
  const menu = document.querySelector("[data-docs-menu]");
  if (!outlet || !menu) return;
  const compact = matchMedia("(max-width: 860px)");
  const scroll = new Map();
  const routeKey = url => url.pathname + url.search;
  let displayed = new URL(location.href);
  let sidebar = menu.querySelector("[data-sidebar]");
  let disposeSidebar = mountSidebar(sidebar);
  let page = new AbortController();
  let pending;
  const languages = document.querySelector("[data-language-menu]");

  function syncLanguageAnchors() {
    for (const link of languages?.querySelectorAll("a[hreflang]") ?? []) {
      link.hash = location.hash;
    }
  }

  mount(outlet, page.signal);
  const syncMenu = () => { menu.open = !compact.matches; };
  syncMenu();
  compact.addEventListener("change", syncMenu);
  menu.addEventListener("toggle", () => { if (menu.open) showCurrent(sidebar, new URL(location.href)); });
  menu.addEventListener("keydown", event => {
    if (compact.matches && event.key === "Escape" && menu.open) {
      menu.open = false;
      menu.querySelector("summary").focus();
    }
  });
  window.addEventListener("hashchange", () => {
    showCurrent(sidebar, new URL(location.href));
    syncLanguageAnchors();
  });
  showCurrent(sidebar, displayed);
  syncLanguageAnchors();
  languages?.addEventListener("keydown", event => {
    if (event.key === "Escape" && languages.open) {
      languages.open = false;
      languages.querySelector("summary").focus();
    }
  });
  if ("scrollRestoration" in history) history.scrollRestoration = "manual";
  window.addEventListener("scroll", () => {
    if (location.pathname === displayed.pathname) {
      scroll.set(routeKey(new URL(location.href)), window.scrollY);
    }
  }, { passive: true });

  async function navigate(url, pop = false) {
    pending?.abort();
    const request = new AbortController();
    pending = request;
    if (!pop) scroll.set(routeKey(new URL(location.href)), window.scrollY);
    try {
      const response = await fetch(url, { signal: request.signal });
      if (!response.ok || !isPage(new URL(response.url))) throw new Error("Unavailable route");
      const next = new DOMParser().parseFromString(await response.text(), "text/html");
      if (request.signal.aborted) return;
      const content = next.querySelector("#docs-outlet");
      const main = content?.querySelector("#main");
      const nextMenu = next.querySelector("[data-docs-menu]");
      const nextSidebar = nextMenu?.querySelector("[data-sidebar]");
      if (!main || !nextSidebar) throw new Error("Missing route content");

      page.abort();
      if (!pop) history.pushState(null, "", url);
      displayed = url;
      if (sidebar.dataset.sidebar !== nextSidebar.dataset.sidebar) {
        disposeSidebar();
        sidebar.replaceWith(nextSidebar);
        sidebar = nextSidebar;
        disposeSidebar = mountSidebar(sidebar);
      }
      if (compact.matches) menu.open = false;
      outlet.replaceChildren(...content.childNodes);
      showArea(menu, nextMenu);
      showCurrent(sidebar, url);
      document.title = next.title;
      document.querySelector('meta[name="description"]').content = next.querySelector('meta[name="description"]').content;
      const nextLanguages = next.querySelector("[data-language-menu]");
      if (languages && nextLanguages) {
        languages.replaceChildren(...nextLanguages.childNodes);
        languages.open = false;
        syncLanguageAnchors();
      }
      const alternates = 'link[rel="alternate"][hreflang]';
      for (const link of document.head.querySelectorAll(alternates)) link.remove();
      document.head.append(...next.head.querySelectorAll(alternates));
      const markdownSelector = 'link[rel="alternate"][type="text/markdown"]';
      document.head.querySelector(markdownSelector)?.remove();
      const markdown = next.head.querySelector(markdownSelector);
      if (markdown) document.head.append(markdown);
      page = new AbortController();
      mount(main, page.signal);

      if (compact.matches || !menu.contains(document.activeElement)) {
        main.tabIndex = -1;
        main.focus({ preventScroll: true });
      }
      const anchor = url.hash && document.getElementById(decodeURIComponent(url.hash.slice(1)));
      if (anchor) anchor.scrollIntoView();
      else window.scrollTo(0, pop ? (scroll.get(routeKey(url)) ?? 0) : 0);
    } catch {
      if (!request.signal.aborted) location.assign(url);
    } finally {
      if (pending === request) pending = undefined;
    }
  }

  document.addEventListener("click", event => {
    if (languages?.open && !languages.contains(event.target)) languages.open = false;
    const link = event.target.closest?.("a[href]");
    if (!link || event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey ||
        event.altKey || event.shiftKey || (link.target && link.target !== "_self") || link.hasAttribute("download")) return;
    const url = new URL(link.href);
    if (!isPage(url)) return;
    if (routeKey(url) === routeKey(new URL(location.href))) {
      pending?.abort();
      if (compact.matches && menu.open && menu.contains(link)) {
        menu.open = false;
        const target = url.hash && document.getElementById(decodeURIComponent(url.hash.slice(1)));
        const focus = target || outlet.querySelector("#main");
        focus.tabIndex = -1;
        focus.focus({ preventScroll: true });
      }
      return;
    }
    event.preventDefault();
    void navigate(url);
  });
  window.addEventListener("popstate", () => {
    const url = new URL(location.href);
    if (routeKey(url) === routeKey(displayed)) pending?.abort();
    else if (isPage(url)) void navigate(url, true);
    else location.reload();
  });
}
