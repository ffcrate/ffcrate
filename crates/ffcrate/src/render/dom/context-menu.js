// Context menu and preview share one mounted source element and one selection dispatch.
export function mountContextMenus(root, select) {
  const selector = "[data-ff-context-menu]";
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  let state, leaving, hold, blockedClickUntil = 0;
  const clamp = (value, low, high) => Math.max(low, Math.min(value, high));
  const set = (element, css) => Object.assign(element.style, css);
  const box = (tag, css) => {
    const element = document.createElement(tag);
    set(element, css);
    return element;
  };
  const place = (parent, child, before = null) => {
    if (typeof parent.moveBefore === "function" && child.isConnected && parent.isConnected) {
      parent.moveBefore(child, before);
    } else {
      parent.insertBefore(child, before);
    }
  };

  function clearHold() {
    if (hold) clearTimeout(hold.timer);
    hold = undefined;
  }

  function close(restoreFocus = true, immediate = false) {
    if (!state) return;
    const current = state;
    state = undefined;
    clearTimeout(current.timer);
    const animate = !immediate && !reduced.matches;
    if (current.placeholder?.isConnected) {
      const { source, placeholder } = current;
      if (animate) {
        // Restore the keyed source before Scene applies patches. The exit view
        // keeps only a visual copy while its backdrop fades.
        const snapshot = source.cloneNode(true);
        for (const element of [snapshot, ...snapshot.querySelectorAll("[id],[data-ff-id]")]) {
          element.removeAttribute("id");
          element.removeAttribute("data-ff-id");
        }
        source.before(snapshot);
      }
      place(placeholder.parentNode, source, placeholder);
      if (current.style == null) source.removeAttribute("style");
      else source.setAttribute("style", current.style);
      source.inert = current.wasInert;
      placeholder.remove();
    }
    if (restoreFocus && current.opener?.isConnected) current.opener.focus({ preventScroll: true });
    if (!animate) {
      current.overlay.remove();
      return;
    }
    leaving?.remove();
    leaving = current.overlay;
    current.overlay.inert = true;
    current.overlay.setAttribute("aria-hidden", "true");
    current.overlay.style.pointerEvents = "none";
    const backdrop = getComputedStyle(current.backdrop);
    const transition = { duration: 140, easing: "ease-in-out", fill: "both" };
    const fade = current.backdrop.animate([
      { backdropFilter: backdrop.backdropFilter, background: backdrop.backgroundColor },
      { backdropFilter: "blur(0px)", background: "transparent" },
    ], transition);
    for (const panel of current.overlay.children) {
      if (panel === current.backdrop) continue;
      const visual = getComputedStyle(panel);
      panel.animate([{ opacity: visual.opacity, transform: visual.transform },
        { opacity: 0, transform: "translateY(4px)" }], transition);
    }
    current.enter.forEach(animation => animation.cancel());
    fade.finished.then(() => {
      current.overlay.remove();
      if (leaving === current.overlay) leaving = undefined;
    }, () => current.overlay.remove());
  }

  function activate(action, value = "") {
    if (action === "0" || !state) return;
    const { key } = state.config;
    close();
    select(key, action, value);
  }

  function paintPanel(entries, level, parentRow) {
    const current = state;
    const { config, panels, overlay } = current;
    clearTimeout(current.timer);
    for (const old of panels.splice(level)) old.remove();
    if (!entries.length) return;
    const panel = box("div", {
      position: "fixed", minWidth: `${Math.min(config.width, innerWidth - 16)}px`,
      maxWidth: "calc(100vw - 16px)", overflow: "auto", boxSizing: "border-box",
      maxHeight: `${level === 0 && current.preview ? Math.max(32, innerHeight - 8 - current.menuY) : innerHeight - 16}px`,
      overscrollBehavior: "contain", padding: "5px", border: `1px solid ${config.border}`,
      borderRadius: `${config.radius}px`, background: config.background,
      boxShadow: "0 10px 28px #0003", color: config.foreground,
      font: `${config.size}px ${config.font || "system-ui"}`,
    });
    panel.setAttribute("role", "menu");
    panel.setAttribute("aria-label", parentRow?.textContent ?? "Actions");
    for (const [label, action, enabled, separator, children] of entries) {
      if (separator) {
        const line = box("div", { margin: "4px 6px", borderTop: `1px solid ${config.border}` });
        line.setAttribute("role", "separator");
        panel.append(line);
        continue;
      }
      const row = box("button", {
        display: "flex", alignItems: "center", justifyContent: "space-between", gap: "12px", width: "100%",
        minHeight: `${config.row}px`, padding: "0 8px", textAlign: "start",
        border: "0", borderRadius: "5px", background: "transparent", font: "inherit",
        color: enabled ? config.foreground : config.disabled, whiteSpace: "nowrap",
      });
      row.type = "button";
      row.textContent = label;
      row.disabled = !enabled;
      row.setAttribute("role", "menuitem");
      if (children.length) {
        row.setAttribute("aria-haspopup", "menu");
        const arrow = box("span", { width: "7px", height: "7px",
          borderRight: "1px solid", borderTop: "1px solid", rotate: "45deg", flex: "none" });
        arrow.setAttribute("aria-hidden", "true");
        row.append(arrow);
      }
      const highlight = () => {
        for (const sibling of panel.querySelectorAll("button")) sibling.style.background = "transparent";
        row.style.background = config.highlight;
      };
      row.addEventListener("focus", highlight);
      row.addEventListener("pointerenter", event => {
        clearTimeout(current.timer);
        const child = panels[level + 1]?.getBoundingClientRect();
        const aim = current.aim;
        const delay = child && aim && headingTowards(aim, event.clientX, event.clientY, child) ? 650 : children.length ? 145 : 200;
        current.timer = setTimeout(() => {
          if (state !== current) return;
          highlight();
          current.aim = { x: event.clientX, y: event.clientY };
          paintPanel(children, level + 1, row);
        }, delay);
      });
      row.addEventListener("click", () => {
        if (children.length) {
          paintPanel(children, level + 1, row);
          panels[level + 1]?.querySelector("button:not(:disabled)")?.focus();
        } else activate(action);
      });
      panel.append(row);
    }
    panel.addEventListener("pointerenter", () => clearTimeout(current.timer));
    overlay.append(panel);
    panels.push(panel);
    const bounds = panel.getBoundingClientRect();
    const anchor = parentRow?.getBoundingClientRect();
    const x = anchor ? (anchor.right + bounds.width + 7 <= innerWidth ? anchor.right + 1 : anchor.left - bounds.width - 1) : current.menuX;
    const y = anchor ? anchor.top - 5 : current.preview || current.menuY + bounds.height <= innerHeight ? current.menuY : current.menuY - bounds.height;
    set(panel, {
      left: `${clamp(x, 8, innerWidth - bounds.width - 8)}px`,
      top: `${clamp(y, 8, innerHeight - bounds.height - 8)}px`,
    });
  }

  function headingTowards(aim, x, y, panel) {
    const edge = panel.right < aim.x ? panel.right : panel.left;
    const distance = edge - aim.x;
    if (Math.abs(distance) < 5) return false;
    const progress = (x - aim.x) / distance;
    if (progress < -0.05 || progress > 1.15) return false;
    return y >= aim.y + (panel.top - aim.y) * progress - 18 &&
      y <= aim.y + (panel.bottom - aim.y) * progress + 18;
  }

  function open(source, config, x, y) {
    close(false, true);
    leaving?.remove();
    leaving = undefined;
    if (config.open) {
      const bounds = root.getBoundingClientRect();
      select(config.key, config.open, "", { x: x - bounds.left, y: y - bounds.top });
      return;
    }
    const preview = config.hold != null;
    const overlay = box("div", {
      position: "fixed", inset: "0", zIndex: "2147483000", isolation: "isolate",
    });
    const radius = config.blur ?? 8;
    const tint = `color-mix(in srgb, ${config.background} ${preview ? 48 : 24}%, transparent)`;
    const backdrop = box("div", {
      position: "absolute", inset: "0", pointerEvents: "none",
      background: tint, backdropFilter: `blur(${radius}px)`,
    });
    backdrop.dataset.ffContextBackdrop = "";
    overlay.append(backdrop);
    overlay.setAttribute("role", preview ? "dialog" : "presentation");
    if (preview) overlay.setAttribute("aria-modal", "true");
    overlay.setAttribute("aria-label", "Context menu");
    overlay.tabIndex = -1;
    state = { source, config, overlay, backdrop, preview, panels: [], enter: [], opener: document.activeElement, menuX: x, menuY: y };
    document.body.append(overlay);
    if (preview) {
      const bounds = source.getBoundingClientRect();
      const originalStyle = getComputedStyle(source);
      const dir = originalStyle.direction;
      const placeholder = box(source.tagName === "SPAN" ? "span" : "div", {
        display: originalStyle.display === "inline" ? "inline-block" : originalStyle.display,
        width: `${bounds.width}px`, height: `${bounds.height}px`, flex: "none",
      });
      placeholder.setAttribute("aria-hidden", "true");
      source.before(placeholder);
      Object.assign(state, { placeholder, style: source.getAttribute("style"), wasInert: source.inert });
      const reactionSpace = config.reactions?.length ? 48 : 0;
      const menuSpace = config.items.length ? Math.min(innerHeight * 0.42, config.items.length * config.row + 14) : 0;
      const w = Math.min(bounds.width, innerWidth - 16);
      const h = Math.min(bounds.height, Math.max(16, innerHeight - 24 - reactionSpace - menuSpace));
      const left = clamp(bounds.left, 8, innerWidth - w - 8);
      const top = clamp(bounds.top, 8 + reactionSpace, innerHeight - menuSpace - h - 16);
      const scroll = box("div", {
        position: "fixed", boxSizing: "border-box", left: `${left}px`, top: `${top}px`,
        width: `${w}px`, height: `${h}px`, overflow: "auto", overscrollBehavior: "contain",
        borderRadius: `${config.radius}px`, background: config.background, direction: dir,
      });
      overlay.append(scroll);
      place(scroll, source);
      source.inert = true;
      set(source, { boxSizing: "border-box", width: `${bounds.width}px`, height: `${bounds.height}px`,
        maxWidth: "none", maxHeight: "none", margin: "0", flex: "none" });
      scroll.tabIndex = 0;
      scroll.setAttribute("aria-label", "Preview");
      if (reactionSpace) {
        const reactions = box("div", {
          position: "fixed", display: "flex", overflowX: "auto", maxWidth: "calc(100vw - 16px)",
          left: `${Math.min(left, Math.max(8, innerWidth - config.reactions.length * 38 - 16))}px`,
          top: `${top - 45}px`, borderRadius: "20px", background: config.background, padding: "2px",
        });
        for (const [emoji, label, action] of config.reactions) {
          const button = box("button", { minWidth: "38px", minHeight: "38px", border: "0", borderRadius: "19px",
            background: "transparent", fontSize: "21px", padding: "0" });
          button.type = "button";
          button.textContent = emoji;
          button.setAttribute("aria-label", label);
          button.title = label;
          button.addEventListener("click", () => activate(action, emoji));
          reactions.append(button);
        }
        overlay.append(reactions);
      }
      state.menuX = left;
      state.menuY = top + h + 6;
    }
    paintPanel(config.items, 0);
    if (!reduced.matches) {
      const transition = { duration: 180, easing: "ease-out" };
      state.enter.push(backdrop.animate([
        { backdropFilter: "blur(0px)", background: "transparent" },
        { backdropFilter: `blur(${radius}px)`, background: tint },
      ], transition));
      for (const panel of overlay.children) {
        if (panel !== backdrop) state.enter.push(panel.animate([
          { opacity: 0, transform: "translateY(5px)" },
          { opacity: 1, transform: "none" },
        ], transition));
      }
    }
    overlay.addEventListener("pointerdown", event => {
      if (event.target === overlay) { event.preventDefault(); close(); }
    });
    overlay.addEventListener("contextmenu", event => event.preventDefault());
    overlay.addEventListener("keydown", event => {
      if (event.key === "Escape") { event.preventDefault(); close(); return; }
      const panel = event.target.closest('[role="menu"]');
      const buttons = Array.from((event.key === "Tab" ? overlay : panel)?.querySelectorAll(
        event.key === "Tab" ? 'button:not(:disabled),div[tabindex="0"]' : 'button:not(:disabled)'
      ) ?? []);
      if ((event.key === "ArrowRight" || event.key === "Enter") && panel && event.target.getAttribute("aria-haspopup")) {
        event.preventDefault(); event.target.click(); return;
      }
      if (!["ArrowUp", "ArrowDown", "Tab"].includes(event.key) || !buttons.length) return;
      event.preventDefault();
      const active = buttons.indexOf(document.activeElement);
      const delta = event.key === "ArrowUp" || event.shiftKey ? -1 : 1;
      buttons[(active + delta + buttons.length) % buttons.length].focus();
    });
    (state.panels[0]?.querySelector("button:not(:disabled)") ?? overlay).focus({ preventScroll: true });
  }

  function sourceOf(event) {
    return event.target instanceof Element ? event.target.closest(selector) : null;
  }
  root.addEventListener("contextmenu", event => {
    const source = sourceOf(event);
    if (!source || !root.contains(source)) return;
    clearHold();
    event.preventDefault();
    if (state?.source === source) return;
    open(source, JSON.parse(source.dataset.ffContextMenu), event.clientX, event.clientY);
  });
  root.addEventListener("pointerdown", event => {
    if (hold || state) { clearHold(); return; }
    const source = sourceOf(event);
    if (!source || event.button !== 0) return;
    const config = JSON.parse(source.dataset.ffContextMenu);
    if (!config.hold) return;
    const { clientX: x, clientY: y, pointerId: id } = event;
    hold = { x, y, id, timer: setTimeout(() => {
      hold = undefined;
      if (!source.isConnected || state) return;
      blockedClickUntil = performance.now() + 800;
      open(source, config, x, y);
    }, config.hold) };
  });
  document.addEventListener("pointermove", event => {
    if (hold && (event.pointerId !== hold.id || Math.hypot(event.clientX - hold.x, event.clientY - hold.y) > 8)) clearHold();
  }, true);
  document.addEventListener("pointerup", clearHold, true);
  document.addEventListener("pointercancel", clearHold, true);
  document.addEventListener("scroll", clearHold, true);
  root.addEventListener("click", event => {
    if (performance.now() <= blockedClickUntil) { event.preventDefault(); event.stopImmediatePropagation(); }
  }, true);
  window.addEventListener("resize", () => close(false));
  return { close };
}
