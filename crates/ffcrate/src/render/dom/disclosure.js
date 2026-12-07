// Enhance native <details> without replacing its keyboard interaction or no-script fallback.
const motions = new WeakMap();

export function setDetailsOpen(details, open, animate = false) {
  const trigger = details.querySelector(":scope > [data-ff-disclosure-trigger]");
  const panel = details.querySelector(":scope > [data-ff-disclosure-panel]");
  if (!trigger || !panel) {
    details.open = open;
    return;
  }
  const token = {};
  motions.set(details, token);
  details.setAttribute("data-ff-disclosure-ready", "");
  const mounted = details.open;
  if (open && !mounted) details.open = true;
  if (animate && open && !mounted) {
    // Let the browser resolve the collapsed track before changing its target.
    panel.getBoundingClientRect();
  }
  if (!open && panel.contains(details.ownerDocument.activeElement)) {
    trigger.focus({ preventScroll: true });
  }
  trigger.setAttribute("aria-expanded", String(open));
  panel.toggleAttribute("inert", !open);
  if (open) panel.removeAttribute("aria-hidden");
  else panel.setAttribute("aria-hidden", "true");
  panel.toggleAttribute("data-ff-disclosure-collapsed", !open);
  if (open || !mounted) return;
  if (!animate || typeof panel.getAnimations !== "function") {
    details.open = false;
    return;
  }
  panel.getBoundingClientRect();
  const running = panel.getAnimations();
  if (!running.length) {
    details.open = false;
    return;
  }
  void Promise.allSettled(running.map(animation => animation.finished)).then(() => {
    if (motions.get(details) === token) details.open = false;
  });
}

export function detailsOpen(details) {
  return details.open && !details.querySelector(":scope > [data-ff-disclosure-collapsed]");
}

export function bindDetailsMotion(container, signal) {
  for (const details of container.querySelectorAll("details[data-ff-disclosure]")) {
    setDetailsOpen(details, detailsOpen(details));
  }
  container.addEventListener("click", event => {
    const trigger = event.target.closest("summary[data-ff-disclosure-trigger]");
    const details = trigger?.parentElement;
    if (!details?.hasAttribute("data-ff-disclosure") || event.defaultPrevented) return;
    event.preventDefault();
    setDetailsOpen(details, !detailsOpen(details), true);
  }, { signal });
}
