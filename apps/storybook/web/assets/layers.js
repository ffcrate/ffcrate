const focusable = [
  "button:not([disabled]):not([tabindex='-1'])",
  "input:not([disabled]):not([tabindex='-1'])",
  "textarea:not([disabled]):not([tabindex='-1'])",
  "a[href]:not([tabindex='-1'])",
  "[tabindex='0']",
].join(",");

export function mountLayers(root, position, dismiss) {
  let tooltips = new Map();
  let modalStack = [];
  let hovered;
  let pointer;
  let pending = false;
  let suppressClick = false;
  const coordinates = new ArrayBuffer(8);
  const bits = new DataView(coordinates);
  const anchorFor = layer => layer.dataset.ffAnchor &&
    root.querySelector(`[data-ff-key="${layer.dataset.ffAnchor}"]`);
  const ordered = () => Array.from(root.querySelectorAll("[data-ff-layer]"));
  const panelFor = layer => layer.firstElementChild;
  const isDialog = layer => layer.dataset.ffLayer === "dialog";
  const isTooltip = layer => layer.dataset.ffLayer === "tooltip";
  const isToast = layer => layer.dataset.ffLayer === "toast";
  const isHoverCard = layer => layer.hasAttribute("data-ff-tooltip-interactive");
  function overHoverCard(layer, anchor) {
    if (!pointer) return false;
    const [x, y] = pointer;
    const a = anchor.getBoundingClientRect();
    const p = panelFor(layer).getBoundingClientRect();
    const spansX = x >= a.left && x < a.right;
    const spansY = y >= a.top && y < a.bottom;
    return (x >= p.left && x < p.right && y >= p.top && y < p.bottom) ||
      (spansY && ((x >= a.right && x < p.left) || (x >= p.right && x < a.left))) ||
      (spansX && ((y >= a.bottom && y < p.top) || (y >= p.bottom && y < a.top)));
  }
  const targets = layers => layers.flatMap(layer =>
    [panelFor(layer), ...panelFor(layer).querySelectorAll(focusable)]
      .filter(element => element.matches(focusable) && element.getClientRects().length &&
        !element.closest("[inert]")));
  const top = () => ordered().reverse().find(layer => !isTooltip(layer) && !isToast(layer) && !layer.inert);

  function reconcileModals(layers, previousFocus) {
    const modals = layers.filter(isDialog);
    let shared = 0;
    while (shared < modalStack.length && modalStack[shared].layer === modals[shared]) shared++;
    const closing = modalStack[shared];
    const active = document.activeElement;
    modalStack = modalStack.slice(0, shared);
    for (const layer of modals.slice(shared)) modalStack.push({ layer, opener: previousFocus ?? active });
    const lastModal = modals.at(-1);
    const floor = layers.indexOf(lastModal);
    layers.forEach((layer, index) => { layer.inert = index < floor; });
    if (shared < modals.length) {
      const activeLayers = layers.slice(floor);
      if (!activeLayers.some(layer => panelFor(layer).contains(active))) {
        (targets(activeLayers)[0] ?? panelFor(lastModal)).focus({ preventScroll: true });
      }
    } else if (closing?.opener?.isConnected && !closing.opener.closest("[inert]")) {
      closing.opener.focus({ preventScroll: true });
    }
  }

  function update(previousFocus) {
    pending = false;
    const layers = ordered();
    const blocked = "[inert], [data-ff-hover-blocked]";
    if (hovered?.closest(blocked)) hovered = undefined;
    const liveTooltips = new Map();
    for (const layer of layers) {
      const anchor = anchorFor(layer);
      if (isTooltip(layer)) {
        const current = tooltips.get(layer);
        const active = anchor && !anchor.closest(blocked) &&
          (anchor === hovered || !layer.hasAttribute("data-ff-tooltip-hover-only") &&
            anchor === document.activeElement ||
            isHoverCard(layer) && current?.open && !current.muted && overHoverCard(layer, anchor));
        if (active) {
          const delay = Math.min(Number(layer.dataset.ffTooltipDelayMs ?? 350), 2147483647);
          const entry = current ?? { started: performance.now(), muted: false };
          if (entry.delay !== delay) {
            clearTimeout(entry.timer);
            entry.delay = delay;
            const remaining = delay - (performance.now() - entry.started);
            entry.open = remaining <= 0;
            if (!entry.open) entry.timer = setTimeout(() => {
              entry.open = true;
              schedule();
            }, remaining);
          }
          liveTooltips.set(layer, entry);
          layer.toggleAttribute("data-ff-tip-open", entry.open && !entry.muted);
        } else {
          layer.removeAttribute("data-ff-tip-open");
        }
      }
      if (layer.hasAttribute("data-ff-anchor") && !anchor?.getClientRects().length) {
        layer.removeAttribute("data-ff-positioned");
        continue;
      }
      if (layer.hasAttribute("data-ff-layer-dock")) {
        const viewport = window.visualViewport;
        const height = viewport?.height ?? innerHeight;
        const bottom = Math.max(0, innerHeight - height - (viewport?.offsetTop ?? 0));
        layer.style.setProperty("--ff-layer-height", `${height}px`);
        layer.style.setProperty("--ff-layer-bottom", `${bottom}px`);
        layer.setAttribute("data-ff-positioned", "");
        continue;
      }
      const { x, y, width, height } = anchor?.getBoundingClientRect() ??
        { x: 0, y: 0, width: 0, height: 0 };
      const panel = panelFor(layer).getBoundingClientRect();
      bits.setBigUint64(0, BigInt.asUintN(64, position(
        Number(layer.dataset.ffPlacement), innerWidth, innerHeight, x, y, width, height,
        panel.width, panel.height,
      )), true);
      layer.style.setProperty("--ff-layer-x", `${bits.getFloat32(0, true)}px`);
      layer.style.setProperty("--ff-layer-y", `${bits.getFloat32(4, true)}px`);
      layer.setAttribute("data-ff-positioned", "");
    }
    for (const [layer, entry] of tooltips) if (!liveTooltips.has(layer)) clearTimeout(entry.timer);
    tooltips = liveTooltips;
    reconcileModals(layers, previousFocus);
  }

  function schedule() {
    if (!pending) {
      pending = true;
      requestAnimationFrame(() => update());
    }
  }

  function close(layer, reason = "") {
    const { ffLayerKey, ffDismiss } = layer.dataset;
    if (ffDismiss) dismiss(ffLayerKey, ffDismiss, reason);
  }

  document.addEventListener("keydown", event => {
    const layer = top();
    if (event.key === "Escape" && !event.isComposing) {
      const tip = Array.from(tooltips.values()).findLast(entry => entry.open && !entry.muted);
      if (tip) {
        tip.muted = true;
        schedule();
      } else if (layer?.dataset.ffDismiss) {
        close(layer);
      } else {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
    } else if (event.key === "Tab" && modalStack.length) {
      const modal = modalStack.at(-1).layer;
      const layers = ordered();
      const stops = targets(layers.slice(layers.indexOf(modal)));
      const active = document.activeElement;
      const trigger = active?.dataset.ffSelectSearch;
      const origin = trigger ? root.querySelector(`[data-ff-key="${trigger}"]`) : active;
      const index = stops.indexOf(origin);
      const next = event.shiftKey ? index - 1 : index + 1;
      if (index < 0 || next < 0 || next >= stops.length) {
        (stops[event.shiftKey ? stops.length - 1 : 0] ?? panelFor(modal)).focus();
        event.preventDefault();
      }
    }
  }, true);
  document.addEventListener("pointerdown", event => {
    suppressClick = false;
    if (event.button !== 0) return;
    for (const tip of ordered().filter(layer => layer.hasAttribute("data-ff-tooltip-hover-only"))) {
      if (anchorFor(tip)?.contains(event.target)) {
        const entry = tooltips.get(tip) ?? { started: performance.now() };
        entry.muted = true;
        tooltips.set(tip, entry);
        schedule();
      }
    }
    const layer = top();
    if (layer?.hasAttribute("data-ff-outside") && layer.dataset.ffDismiss &&
        !panelFor(layer).contains(event.target) && !anchorFor(layer)?.contains(event.target)) {
      const continues = layer.hasAttribute("data-ff-outside-passthrough");
      if (!continues) {
        suppressClick = true;
        event.preventDefault();
        event.stopPropagation();
      }
      close(layer, continues || layer.hasAttribute("data-ff-layer-dock") ? "outside" : "");
    }
  }, true);
  document.addEventListener("click", event => {
    if (!suppressClick || event.detail === 0) return;
    suppressClick = false;
    event.preventDefault();
    event.stopPropagation();
  }, true);
  document.addEventListener("pointerover", event => {
    if (event.pointerType === "touch") return;
    pointer = [event.clientX, event.clientY];
    hovered = event.target.closest?.("[data-ff-key]");
    schedule();
  });
  document.addEventListener("pointerout", event => {
    if (event.pointerType === "touch") return;
    pointer = event.relatedTarget ? [event.clientX, event.clientY] : undefined;
    hovered = event.relatedTarget?.closest?.("[data-ff-key]");
    schedule();
  });
  document.addEventListener("pointermove", event => {
    if (event.pointerType === "touch") return;
    pointer = [event.clientX, event.clientY];
    if (Array.from(tooltips).some(([layer, entry]) => entry.open && isHoverCard(layer))) schedule();
  });
  document.addEventListener("focusin", schedule);
  document.addEventListener("focusout", schedule);
  document.addEventListener("scroll", schedule, true);
  document.addEventListener("transitionend", schedule, true);
  window.addEventListener("resize", schedule);
  window.visualViewport?.addEventListener("resize", schedule);
  window.visualViewport?.addEventListener("scroll", schedule);
  return update;
}
