// The browser scrolls the sheet directly. Updating its geometry never dispatches
// a Scene event, so scrolling does not rebuild the application view.
export function mountReveals(root, travelFor, rebase) {
  const views = new Map();
  const held = new Map();
  const owners = new Map();
  const observer = new ResizeObserver(entries => {
    const changed = new Set(entries.map(entry => owners.get(entry.target)));
    for (const view of changed) if (view) measure(view, views.get(view));
  });

  function variable(view, name, value) {
    if (view.style.getPropertyValue(name) !== value) view.style.setProperty(name, value);
  }

  function paint(view, record) {
    record.offset = view.scrollTop;
    const progress = record.travel > 0 ? Math.min(1, Math.max(0, record.offset / record.travel)) : 1;
    variable(view, "--ff-reveal-progress", String(progress));
    const covered = record.travel - record.offset <= 0.5;
    if (record.background && record.background.inert !== covered) record.background.inert = covered;
  }

  function measure(view, record) {
    if (!record || !view.isConnected) return;
    const header = Math.min(view.clientHeight, Number(view.dataset.ffReveal));
    const travel = travelFor(view.clientWidth, view.clientHeight, header, Number(view.dataset.ffCover));
    if (record.travel !== undefined && record.travel !== travel && !record.dragging) {
      record.target = rebase(record.target ?? record.offset, record.travel, travel);
    }
    record.travel = travel;
    variable(view, "--ff-reveal-header", `${header}px`);
    variable(view, "--ff-reveal-travel", `${travel}px`);
    // Clamp only after the new CSS layout is available. A delayed sheet resize
    // can make the target reachable on a later ResizeObserver notification.
    if (record.target != null && view.scrollHeight - view.clientHeight >= record.target - 1) {
      view.scrollTop = record.target;
      if (Math.abs(view.scrollTop - record.target) <= 1) record.target = null;
    }
    paint(view, record);
  }

  root.addEventListener("scroll", event => {
    const record = views.get(event.target);
    if (record) paint(event.target, record);
  }, { capture: true, passive: true });
  root.addEventListener("pointerdown", event => {
    const record = views.get(event.target.closest?.("[data-ff-reveal]"));
    if (!record) return;
    held.set(event.pointerId, record);
    record.dragging = true;
    record.target = null;
  }, { capture: true, passive: true });
  for (const type of ["pointerup", "pointercancel"]) {
    document.addEventListener(type, event => {
      const record = held.get(event.pointerId);
      held.delete(event.pointerId);
      if (record) record.dragging = Array.from(held.values()).includes(record);
    }, true);
  }

  return () => {
    const current = new Set(root.querySelectorAll("[data-ff-reveal]"));
    for (const [view, record] of views) {
      if (current.has(view)) continue;
      observer.unobserve(view);
      observer.unobserve(record.sheet);
      owners.delete(view);
      owners.delete(record.sheet);
      views.delete(view);
    }
    for (const view of current) {
      let record = views.get(view);
      if (!record) {
        const sheet = view.querySelector(":scope > [data-ff-reveal-sheet]");
        if (!sheet) continue;
        record = { offset: view.scrollTop, sheet, background: view.previousElementSibling };
        views.set(view, record);
        for (const element of [view, sheet]) {
          owners.set(element, view);
          observer.observe(element);
        }
      }
      measure(view, record);
    }
  };
}
