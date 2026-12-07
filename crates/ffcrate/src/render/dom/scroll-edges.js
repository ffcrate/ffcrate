const selector = "[data-ff-scroll-edge]";
const overlaySelector = "[data-ff-scroll-edge-overlay]";

function measure(box, overlay) {
  const style = getComputedStyle(box);
  const horizontal = box.dataset.ffScrollEdge === "horizontal";
  const width = box.clientWidth, height = box.clientHeight;
  const extent = horizontal ? width : height;
  const maximum = horizontal ? box.scrollWidth - width : box.scrollHeight - height;
  const reversed = horizontal
    ? (style.direction === "rtl") !== (style.flexDirection === "row-reverse")
    : style.flexDirection === "column-reverse";
  const rawX = box.scrollLeft, rawY = box.scrollTop;
  const offset = Math.min(maximum, Math.abs(horizontal ? rawX : rawY));
  const available = length => Math.min(extent / 2, parseFloat(style.getPropertyValue(length)) || 0);
  const strength = (distance, size) => distance > .5 && size > 0 ? Math.min(1, distance / size) : 0;
  const start = available("--ff-edge-start"), end = available("--ff-edge-end");
  const startOpacity = strength(offset, start), endOpacity = strength(maximum - offset, end);
  const [nearSize, farSize, nearOpacity, farOpacity] = reversed
    ? [end, start, endOpacity, startOpacity]
    : [start, end, startOpacity, endOpacity];
  const x = rawX + box.clientLeft - (parseFloat(style.borderLeftWidth) || 0);
  const y = rawY + box.clientTop - (parseFloat(style.borderTopWidth) || 0);
  return [overlay, `width:${width}px;height:${height}px;transform:translate(${x}px,${y}px);` +
    `--ff-edge-near-size:${nearSize}px;--ff-edge-far-size:${farSize}px;` +
    `--ff-edge-near-opacity:${nearOpacity};--ff-edge-far-opacity:${farOpacity};`];
}

// Call the returned function after adopting or applying a DOM frame.
export function mountScrollEdges(root) {
  let observed = new Set();
  const overlays = new Map(), pending = new Set();
  let frame = 0;

  function schedule(box) {
    if (!overlays.has(box)) return;
    pending.add(box);
    if (!frame) frame = requestAnimationFrame(() => {
      frame = 0;
      const styles = [];
      for (const box of pending) {
        const overlay = overlays.get(box);
        if (overlay && box.isConnected) styles.push(measure(box, overlay));
      }
      pending.clear();
      for (const [overlay, style] of styles) {
        if (overlay.getAttribute("style") !== style) overlay.setAttribute("style", style);
      }
    });
  }

  const resize = new ResizeObserver(entries => {
    for (const { target } of entries) {
      schedule(target.closest(selector));
      if (overlays.has(target)) schedule(target.parentElement?.closest(selector));
    }
  });
  root.addEventListener("scroll", event => schedule(event.target), { capture: true, passive: true });

  return function refresh() {
    overlays.clear();
    const next = new Set();
    for (const box of root.querySelectorAll(selector)) {
      const overlay = box.querySelector(`:scope > ${overlaySelector}`);
      if (!overlay) continue;
      overlays.set(box, overlay);
      next.add(box);
      for (const child of box.children) if (child !== overlay) next.add(child);
      schedule(box);
    }
    for (const element of observed) if (!next.has(element)) resize.unobserve(element);
    for (const element of next) if (!observed.has(element)) resize.observe(element);
    observed = next;
  };
}
