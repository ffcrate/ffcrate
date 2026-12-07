const GROUP = "[data-ff-sort-group]";
const ITEM = "[data-ff-sort-item]";
const HANDLE = "[data-ff-sort-handle]";
const DRAG_DISTANCE = 6;
const IDENTITY = [1, 1, 0, 0, 1, 0, 0, 0, 0, .5, .5];
const NO_MOTION = { pickup: [0, [IDENTITY, IDENTITY]], drop: [0, 0, [0, 1]], reflow: [0, "linear"] };
let nextRoot = 0;

const clamp = value => Math.max(0, Math.min(value, 1));
const mix = (a, b, amount) => a + (b - a) * amount;
const box = el => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return { x, y, width, height };
};
const center = ({ x, y, width, height }) => [x + width / 2, y + height / 2];
const contains = (r, x, y) => x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
const phase = (now, start, duration) => duration ? clamp((now - start) / duration) : 1;

function sample(frames, progress, blend) {
  const at = progress * (frames.length - 1);
  const from = Math.min(frames.length - 2, Math.floor(at));
  return blend(frames[from], frames[from + 1], at - from);
}

function blendPose(from, to, amount) {
  return from.map((value, index) => mix(value, to[index], amount));
}

function paint(element, r, pose = IDENTITY) {
  const [alpha, a, b, c, d, x, y, rx, ry, ox, oy] = pose;
  const { width, height } = r;
  const px = width * ox, py = height * oy;
  const tx = r.x + x + rx * width + px - a * px - c * py;
  const ty = r.y + y + ry * height + py - b * px - d * py;
  element.style.width = `${width}px`;
  element.style.height = `${height}px`;
  element.style.opacity = clamp(alpha);
  element.style.transform = `matrix(${a},${b},${c},${d},${tx},${ty})`;
}

function logicalBox(item, moves) {
  const r = box(item);
  const run = moves.get(item);
  if (!run || run.animation.playState === "finished") return r;
  const left = 1 - (run.animation.effect.getComputedTiming().progress ?? 0);
  return {
    x: r.x - run.dx * left, y: r.y - run.dy * left,
    width: r.width / mix(1, run.sx, left), height: r.height / mix(1, run.sy, left),
  };
}

function edgeVelocity(at, start, end) {
  const edge = Math.min(44, (end - start) / 2);
  if (edge <= 0 || at < start || at > end) return 0;
  const leading = Math.max(0, (start + edge - at) / edge);
  const trailing = Math.max(0, (at - end + edge) / edge);
  return 620 * (trailing ** 2 - leading ** 2);
}

// Scene holds the committed order. The adapter only changes presentation during a drag.
export function mountSortable(root, commit, transfer) {
  const doc = root.ownerDocument;
  const win = doc.defaultView;
  const events = new AbortController();
  const options = { capture: true, signal: events.signal };
  const reduced = win.matchMedia("(prefers-reduced-motion: reduce)");
  const scope = String(++nextRoot);
  root.setAttribute("data-ff-dnd-root", scope);
  const style = doc.createElement("style");
  const status = doc.createElement("span");
  status.setAttribute("role", "status");
  status.setAttribute("aria-atomic", "true");
  Object.assign(status.style, {
    position: "absolute", width: "1px", height: "1px", overflow: "hidden", clipPath: "inset(50%)",
  });
  root.after(style, status);
  let active = null;
  let landing = null;
  let request = 0;

  const selector = el => `[data-ff-dnd-root="${scope}"] [data-ff-id="${win.CSS.escape(el.dataset.ffId)}"]`;

  function belongs(run, item) {
    return item && item.closest(GROUP) === run.group && item.dataset.ffSortOwner === run.id &&
      !item.closest("[inert]");
  }

  function valid(run) {
    return root.contains(run.group) && run.source.closest(GROUP) === run.group &&
      run.handle.closest(ITEM) === run.source && !run.handle.disabled &&
      !run.group.closest("[inert]") && !run.source.hasAttribute("data-ff-sort-disabled") &&
      run.mode === run.group.dataset.ffSortMode && run.layout === run.group.dataset.ffSortLayout;
  }

  function rules(run, hidden) {
    let css = "";
    for (const [element, position] of run.order) {
      if (element.isConnected) css += `${selector(element)}{order:${position}!important}`;
    }
    if (hidden || run.destination) {
      const target = selector(run.source);
      css += `${target}{opacity:0!important}${target},${target} *{pointer-events:none!important}`;
      if (run.destination) css += `${target}{position:absolute!important}`;
    } else if (active === run && !run.pointer) {
      css += `${selector(run.source)}{outline:2px solid var(--ff-sort-ink);outline-offset:-2px}`;
    }
    style.textContent = css;
  }

  function pickup(handle, pointer) {
    if (!handle || handle.disabled || handle.closest("[inert]")) return false;
    const source = handle.closest(ITEM);
    const group = source?.closest(GROUP);
    if (!group || !root.contains(group) || source.dataset.ffSortItem !== handle.dataset.ffSortHandle ||
        source.dataset.ffSortOwner !== group.dataset.ffSortGroup ||
        handle.dataset.ffSortOwner !== group.dataset.ffSortGroup ||
        source.hasAttribute("data-ff-sort-disabled")) return false;
    clearLanding(true);
    active = {
      handle, source, group, bounds: box(source), pointer,
      mode: group.dataset.ffSortMode, layout: group.dataset.ffSortLayout,
      motion: JSON.parse(group.dataset.ffSortMotion ?? "null") || NO_MOTION,
      id: group.dataset.ffSortGroup, label: handle.getAttribute("aria-label") || "Item",
      board: transfer ? group.dataset.ffSortBoard : null, destination: null, anchor: null, reserve: null,
      over: source, preview: null, gap: null, pickedUp: 0, previousFrame: null,
      slots: new Map(), order: new Map(), moves: new Map(),
    };
    if (!pointer) {
      rules(active, false);
      status.textContent = `${active.label} picked up. Use arrow keys to move, Space to drop, or Escape to cancel.`;
    }
    return true;
  }

  function stopMoves(run) {
    for (const move of run.moves.values()) move.animation.cancel();
    run.moves.clear();
  }

  function reflow(run, target) {
    const parent = run.source.parentElement;
    if (!root.contains(parent)) return;
    const children = Array.from(parent.children).filter(el => el.dataset.ffId);
    const items = children.filter(el => belongs(run, el));
    const before = new Map(items.map(item => [item, box(item)]));
    stopMoves(run);
    run.order.clear();
    run.slots.clear();
    const sourceIndex = items.indexOf(run.source);
    const targetIndex = items.indexOf(target);
    if (sourceIndex >= 0 && targetIndex >= 0 && sourceIndex !== targetIndex) {
      const projected = items.slice();
      if (run.mode === "swap") {
        [projected[sourceIndex], projected[targetIndex]] = [projected[targetIndex], projected[sourceIndex]];
      } else {
        projected.splice(targetIndex, 0, projected.splice(sourceIndex, 1)[0]);
      }
      let slot = 0;
      children.forEach((el, index) => {
        if (el === items[slot]) {
          const item = projected[slot++];
          if (item !== el) run.slots.set(item, el);
          run.order.set(item, index);
        } else {
          run.order.set(el, index);
        }
      });
    }
    rules(run, Boolean(run.preview));
    animateFrom(run, before);
  }

  function animateFrom(run, before) {
    const [duration, easing] = run.motion.reflow;
    if (reduced.matches || !duration) return;
    for (const [item, old] of before) {
      const next = box(item);
      if (!next.width || !next.height || !old.width || !old.height) continue;
      const dx = old.x - next.x, dy = old.y - next.y;
      const sx = old.width / next.width, sy = old.height / next.height;
      if (Math.abs(dx) + Math.abs(dy) < .1 && Math.abs(sx - 1) + Math.abs(sy - 1) < .002) continue;
      const animation = item.animate([
        { translate: `${dx}px ${dy}px`, scale: `${sx} ${sy}`, transformOrigin: "top left" },
        { translate: "0px 0px", scale: "1", transformOrigin: "top left" },
      ], { duration, easing });
      run.moves.set(item, { animation, dx, dy, sx, sy });
    }
  }

  function boardColumns(run) {
    return Array.from(root.querySelectorAll(GROUP)).filter(group =>
      group.dataset.ffSortBoard === run.board && !group.closest("[inert]"));
  }

  function columnItems(column) {
    return Array.from(column.querySelectorAll(ITEM)).filter(item =>
      item.closest(GROUP) === column && !item.closest("[inert]"));
  }

  function projectTransfer(run, column, anchor) {
    if (run.destination === column && run.anchor === anchor && run.reserve?.isConnected) return;
    const before = new Map(boardColumns(run).flatMap(columnItems).map(item => [item, box(item)]));
    if (run.reserve?.isConnected) before.set(run.reserve, box(run.reserve));
    stopMoves(run);
    run.order.clear();
    run.slots.clear();
    run.over = run.source;
    run.destination = column;
    run.anchor = anchor;
    if (column) {
      if (!run.reserve) {
        run.reserve = doc.createElement("div");
        run.reserve.setAttribute("aria-hidden", "true");
        run.reserve.dataset.ffSortReserve = "";
        Object.assign(run.reserve.style, {
          height: `${run.bounds.height}px`, flexShrink: "0", pointerEvents: "none",
        });
        if (!run.pointer) run.reserve.style.border = "1px dashed var(--ff-sort-ink)";
      }
      if (!before.has(run.reserve)) before.set(run.reserve, before.get(run.source));
      const owner = anchor?.parentElement ?? column;
      owner.insertBefore(run.reserve, anchor);
      before.delete(run.source);
    } else {
      run.reserve?.remove();
      before.delete(run.reserve);
    }
    rules(run, Boolean(run.preview));
    animateFrom(run, before);
  }

  function aimColumn(run, column, position) {
    const horizontal = column.dataset.ffSortLayout === "horizontal";
    const axis = horizontal ? 0 : 1;
    const candidates = columnItems(column).filter(item => item !== run.source &&
      !item.hasAttribute("data-ff-sort-disabled"));
    const anchor = candidates.find(item => center(logicalBox(item, run.moves))[axis] > position[axis]);
    projectTransfer(run, column, anchor ?? null);
  }

  function mark(run, target) {
    if (target === run.over) return;
    run.over = target;
    reflow(run, target);
    if (!run.pointer && target !== run.source) {
      const handle = Array.from(target.querySelectorAll(HANDLE)).find(node => node.closest(ITEM) === target);
      const label = handle?.getAttribute("aria-label") || target.dataset.ffSortItem;
      status.textContent = `${run.mode === "swap" ? "Swap with" : "Move to"} ${label}.`;
    }
  }

  function overColumn(run) {
    const { x, y } = run.pointer;
    const hit = doc.elementFromPoint(x, y);
    if (!run.board) return run.group.contains(hit) ? run.group : null;
    const group = hit?.closest(GROUP);
    return group && root.contains(group) && group.dataset.ffSortBoard === run.board &&
      !group.closest("[inert]") ? group : null;
  }

  function aim(run, dx, dy) {
    if (!dx && !dy) return;
    const column = overColumn(run);
    if (!column) return;
    const { x, y } = run.pointer;
    if (column !== run.group) {
      aimColumn(run, column, [x, y]);
      return;
    }
    if (run.destination) projectTransfer(run, null, null);
    const items = Array.from(run.group.querySelectorAll(ITEM)).filter(item => belongs(run, item));
    const hit = items.reverse().find(item => contains(logicalBox(item, run.moves), x, y));
    if (!hit) return;
    const target = run.slots.get(hit) ?? hit;
    if (target === run.over || target.hasAttribute("data-ff-sort-disabled")) return;
    if (run.slots.has(run.source)) {
      const [gx, gy] = center(logicalBox(run.source, run.moves));
      const [x, y] = center(logicalBox(hit, run.moves));
      if (dx * (x - gx) + dy * (y - gy) < 0) return;
    }
    mark(run, target);
  }

  function visual(run, placement, markup) {
    const layer = doc.createElement("div");
    layer.inert = true;
    layer.setAttribute("aria-hidden", "true");
    layer.dataset.ffSortVisual = placement;
    Object.assign(layer.style, {
      position: "fixed", inset: "0 auto auto 0", margin: "0", boxSizing: "border-box",
      transformOrigin: "0 0", pointerEvents: "none", zIndex: placement === "preview" ? "1400" : "1399",
    });
    let content;
    if (markup) {
      // Rust's escaped semantic projection supplies this dormant view.
      const template = doc.createElement("template");
      template.innerHTML = markup;
      content = template.content.firstElementChild;
    } else if (placement === "preview") {
      content = run.source.cloneNode(true);
    }
    if (content) {
      for (const el of [content, ...content.querySelectorAll("[id],[data-ff-key],[data-ff-id]")]) {
        el.removeAttribute("id");
        el.removeAttribute("data-ff-key");
        if (!markup) el.removeAttribute("data-ff-id");
      }
      Object.assign(content.style, {
        margin: "0", boxSizing: "border-box", width: "100%", height: "100%",
        minWidth: "0", minHeight: "0", maxWidth: "none", maxHeight: "none", transition: "none",
      });
      layer.append(content);
    } else {
      const requested = win.getComputedStyle(run.source).borderRadius;
      const ink = win.getComputedStyle(run.group).getPropertyValue("--ff-sort-ink").trim() || "currentColor";
      layer.style.border = `1px dashed ${ink}`;
      layer.style.borderRadius = requested === "0px" ? "5px" : requested;
      layer.style.background = `color-mix(in srgb, ${ink} 8%, transparent)`;
    }
    doc.body.append(layer);
    return layer;
  }

  function openVisuals(run) {
    run.pickedUp = win.performance.now();
    run.gap = visual(run, "placeholder", run.source.dataset.ffSortPlaceholder);
    run.preview = visual(run, "preview", run.source.dataset.ffSortPreview);
    rules(run, true);
  }

  function previewBox(run) {
    const { pointer, bounds } = run;
    return { ...bounds, x: bounds.x + pointer.x - pointer.startX, y: bounds.y + pointer.y - pointer.startY };
  }

  function pickupPose(run, now) {
    if (reduced.matches) return IDENTITY;
    const [duration, frames] = run.motion.pickup;
    return sample(frames, phase(now, run.pickedUp, duration), blendPose);
  }

  function drawGap(run) {
    const item = run.reserve?.isConnected ? run.reserve :
      run.preview && run.over !== run.source && !run.slots.has(run.source) && !landing ? run.over : run.source;
    const r = box(item);
    const [width, height] = [r.width, r.height];
    let [left, top, right, bottom] = [0, 0, win.innerWidth, win.innerHeight];
    for (let parent = item.parentElement; parent; parent = parent.parentElement) {
      const css = win.getComputedStyle(parent);
      const bounds = parent.getBoundingClientRect();
      if (/auto|scroll|hidden|clip/.test(css.overflowX)) {
        left = Math.max(left, bounds.left + parent.clientLeft);
        right = Math.min(right, bounds.left + parent.clientLeft + parent.clientWidth);
      }
      if (/auto|scroll|hidden|clip/.test(css.overflowY)) {
        top = Math.max(top, bounds.top + parent.clientTop);
        bottom = Math.min(bottom, bounds.top + parent.clientTop + parent.clientHeight);
      }
    }
    run.gap.hidden = right <= r.x || bottom <= r.y || left >= r.x + width || top >= r.y + height;
    if (run.gap.hidden) return;
    run.gap.style.clipPath = `inset(${Math.max(0, top - r.y)}px ${Math.max(0, r.x + width - right)}px ${Math.max(0, r.y + height - bottom)}px ${Math.max(0, left - r.x)}px)`;
    paint(run.gap, r);
  }

  function clearLanding(interrupted = false) {
    if (!landing) return;
    landing.run.preview.remove();
    landing.run.gap.remove();
    if (interrupted) stopMoves(landing.run);
    landing = null;
    style.textContent = "";
  }

  function finish(drop, animate = true) {
    if (!active) return;
    const run = active;
    const target = drop && valid(run) && belongs(run, run.over) &&
      !run.over.hasAttribute("data-ff-sort-disabled") && run.over !== run.source ? run.over : null;
    const cross = drop && valid(run) && run.destination && boardColumns(run).includes(run.destination);
    const now = win.performance.now();
    active = null;
    if (run.pointer && run.handle.hasPointerCapture?.(run.pointer.id)) run.handle.releasePointerCapture(run.pointer.id);
    let accepted = false;
    try {
      if (cross) {
        accepted = transfer(BigInt(run.id), BigInt(run.source.dataset.ffSortItem),
          BigInt(run.destination.dataset.ffSortGroup), BigInt(run.anchor?.dataset.ffSortItem ?? 0)) !== false;
      } else if (target) {
        accepted = commit(BigInt(run.id), BigInt(run.source.dataset.ffSortItem), BigInt(target.dataset.ffSortItem)) !== false;
      }
    } finally {
      status.textContent = accepted ? `${run.label} ${!cross && run.mode === "swap" ? "swapped" : "moved"}.` :
        `${run.label} stayed in place.`;
      if (run.destination && !accepted) projectTransfer(run, null, null);
      else if (!accepted && run.over !== run.source) reflow(run, run.source);
      run.reserve?.remove();
      run.destination = null;
      run.over = run.source;
      run.order.clear();
      run.slots.clear();
      const canLand = animate && run.preview && run.source.isConnected && !reduced.matches && run.motion.drop[0] > 0;
      rules(run, canLand);
      if (accepted && run.handle.isConnected) run.handle.focus({ preventScroll: true });
      if (canLand) {
        landing = { run, start: now, from: previewBox(run), pose: pickupPose(run, now) };
        queueFrame();
      } else {
        run.preview?.remove();
        run.gap?.remove();
        // Let the FLIP effects finish when leaving a keyboard drag or skipping the flight.
      }
    }
  }

  function scrollAtPointer(run, seconds) {
    const { x, y } = run.pointer;
    for (let node = run.destination ?? run.group; node; node = node.parentElement) {
      const page = node === doc.scrollingElement;
      const style = win.getComputedStyle(node);
      const scrollX = node.scrollWidth > node.clientWidth && (page || /auto|scroll/.test(style.overflowX));
      const scrollY = node.scrollHeight > node.clientHeight && (page || /auto|scroll/.test(style.overflowY));
      if (!scrollX && !scrollY) continue;
      const bounds = page ? { left: 0, top: 0, right: win.innerWidth, bottom: win.innerHeight } : node.getBoundingClientRect();
      if (x < bounds.left || x > bounds.right || y < bounds.top || y > bounds.bottom) continue;
      const left = scrollX ? edgeVelocity(x, bounds.left, bounds.right) * seconds : 0;
      const top = scrollY ? edgeVelocity(y, bounds.top, bounds.bottom) * seconds : 0;
      if (left || top) {
        const [oldX, oldY] = [node.scrollLeft, node.scrollTop];
        node.scrollBy({ left, top, behavior: "instant" });
        const dx = node.scrollLeft - oldX, dy = node.scrollTop - oldY;
        if (dx || dy) return [dx, dy];
      }
    }
    return [0, 0];
  }

  function queueFrame() {
    if (!request) request = win.requestAnimationFrame(frame);
  }

  function frame(now) {
    request = 0;
    if (landing) {
      const { run, start, from, pose } = landing;
      const [duration, arc, curve] = run.motion.drop;
      const t = phase(now, start, duration);
      if (!root.contains(run.source) || reduced.matches || t >= 1) {
        clearLanding();
        return;
      }
      const to = box(run.source);
      const eased = sample(curve, t, mix);
      drawGap(run);
      paint(run.preview, {
        x: mix(from.x, to.x, eased), y: mix(from.y, to.y, eased) - arc * 4 * t * (1 - t),
        width: Math.max(0, mix(from.width, to.width, eased)),
        height: Math.max(0, mix(from.height, to.height, eased)),
      }, blendPose(pose, IDENTITY, clamp(eased)));
      queueFrame();
      return;
    }
    if (!active) return;
    if (!valid(active)) { finish(false, false); return; }
    if (!active.preview) return;
    if (active.destination && !active.reserve?.isConnected) {
      if (root.contains(active.destination)) {
        projectTransfer(active, active.destination, active.anchor?.isConnected ? active.anchor : null);
      } else {
        projectTransfer(active, null, null);
      }
    }
    if (!belongs(active, active.over) || active.over.hasAttribute("data-ff-sort-disabled")) {
      mark(active, active.source);
    }
    const elapsed = active.previousFrame === null ? 16 : Math.min(32, now - active.previousFrame);
    active.previousFrame = now;
    aim(active, ...scrollAtPointer(active, elapsed / 1000));
    drawGap(active);
    paint(active.preview, previewBox(active), pickupPose(active, now));
    queueFrame();
  }

  function arrow(key) {
    const run = active;
    const horizontal = key === "ArrowLeft" || key === "ArrowRight";
    if (horizontal && run.board && run.layout !== "horizontal") {
      const current = run.destination ?? run.group;
      const at = center(box(current))[0];
      const direction = key === "ArrowLeft" ? -1 : 1;
      const [next] = boardColumns(run).map(column => [column, (center(box(column))[0] - at) * direction])
        .filter(([, distance]) => distance > 1).sort((a, b) => a[1] - b[1]);
      if (!next) return;
      const [column] = next;
      if (column === run.group) projectTransfer(run, null, null);
      else aimColumn(run, column, center(box(run.reserve?.isConnected ? run.reserve : run.source)));
      column.scrollIntoView({ block: "nearest", inline: "nearest" });
      return;
    }
    if (run.destination) {
      const items = columnItems(run.destination).filter(item => !item.hasAttribute("data-ff-sort-disabled"));
      const index = run.anchor ? items.indexOf(run.anchor) : items.length;
      const step = key === "ArrowUp" ? -1 : 1;
      projectTransfer(run, run.destination, items[Math.max(0, index + step)] ?? null);
      run.reserve.scrollIntoView({ block: "nearest", inline: "nearest" });
      return;
    }
    if ((horizontal && run.layout === "vertical") || (!horizontal && run.layout === "horizontal")) return;
    const sign = key === "ArrowLeft" || key === "ArrowUp" ? -1 : 1;
    const from = run.slots.has(run.source) ? run.source : run.over;
    const [x, y] = center(logicalBox(from, run.moves));
    let nearest = null;
    let score = Infinity;
    for (const item of run.group.querySelectorAll(ITEM)) {
      const slot = run.slots.get(item) ?? item;
      if (item === from || !belongs(run, item) || slot.hasAttribute("data-ff-sort-disabled")) continue;
      const bounds = logicalBox(item, run.moves);
      if (!bounds.width || !bounds.height) continue;
      const [cx, cy] = center(bounds);
      const [along, cross] = horizontal ? [cx - x, cy - y] : [cy - y, cx - x];
      const distance = along ** 2 + 4 * cross ** 2;
      if (along * sign > 1 && distance < score) {
        nearest = item;
        score = distance;
      }
    }
    if (nearest) {
      mark(run, run.slots.get(nearest) ?? nearest);
      const focused = run.slots.has(run.source) ? run.source : run.over;
      focused.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
  }

  root.addEventListener("pointerdown", event => {
    if (active?.pointer || event.button !== 0 || !event.isPrimary) return;
    if (active) finish(false);
    const handle = event.target.closest?.(HANDLE);
    const { clientX: x, clientY: y } = event;
    if (!pickup(handle, { id: event.pointerId, x, y, startX: x, startY: y })) return;
    event.preventDefault();
    event.stopPropagation();
    handle.focus({ preventScroll: true });
    handle.setPointerCapture?.(event.pointerId);
  }, options);

  function pointerMoved(event) {
    const { pointer } = active;
    const dx = event.clientX - pointer.x, dy = event.clientY - pointer.y;
    pointer.x = event.clientX;
    pointer.y = event.clientY;
    if (!active.preview && Math.hypot(pointer.x - pointer.startX, pointer.y - pointer.startY) >= DRAG_DISTANCE) {
      openVisuals(active);
    }
    if (active.preview) {
      const now = win.performance.now();
      aim(active, dx, dy);
      drawGap(active);
      paint(active.preview, previewBox(active), pickupPose(active, now));
      queueFrame();
    }
  }

  win.addEventListener("pointermove", event => {
    if (active?.pointer?.id !== event.pointerId) return;
    if (!valid(active)) { finish(false, false); return; }
    event.stopPropagation();
    pointerMoved(event);
  }, options);

  // Keep the drag alive over the page chrome even if a nested handle loses capture.
  for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) {
    win.addEventListener(type, event => {
      if (active?.pointer?.id !== event.pointerId) return;
      event.stopPropagation();
      const canDrop = type === "pointerup" && active.preview && valid(active);
      if (canDrop) pointerMoved(event);
      finish(canDrop && Boolean(overColumn(active)));
    }, options);
  }

  root.addEventListener("keydown", event => {
    if (event.metaKey || event.ctrlKey || event.altKey || event.isComposing) return;
    if (active && !valid(active)) finish(false, false);
    if (event.key === "Tab" && active) { finish(false); return; }
    if (event.key === "Escape" && active) {
      finish(false);
    } else if (event.key === " " || event.key === "Enter") {
      if (active?.pointer) return;
      if (active) {
        if (!event.repeat) finish(true);
      } else if (!pickup(event.target.closest?.(HANDLE), null)) {
        return;
      }
    } else if (active && !active.pointer && ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(event.key)) {
      arrow(event.key);
    } else {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
  }, options);

  root.addEventListener("focusout", event => {
    if (active && !active.pointer && event.target === active.handle) finish(false);
  }, options);
  win.addEventListener("blur", () => { finish(false, false); clearLanding(true); }, { signal: events.signal });
  return () => {
    finish(false, false);
    clearLanding(true);
    win.cancelAnimationFrame(request);
    events.abort();
    root.removeAttribute("data-ff-dnd-root");
    status.remove();
    style.remove();
  };
}
