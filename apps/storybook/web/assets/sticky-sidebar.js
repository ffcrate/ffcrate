function viewportFor(track, observed) {
  let top = 0;
  let bottom = document.documentElement.clientHeight;
  for (let parent = track.parentElement; parent && parent !== document.body;
    parent = parent.parentElement) {
    if (getComputedStyle(parent).overflowY === "visible") continue;
    const edge = parent.getBoundingClientRect().top + parent.clientTop;
    top = Math.max(top, edge);
    bottom = Math.min(bottom, edge + parent.clientHeight);
    observed.add(parent);
  }
  return { top, height: Math.max(0, bottom - top) };
}

export function mountStickySidebars(root, calculate) {
  let sidebars = new Map();
  let observed = new Set();
  let frame = 0;
  const resize = new ResizeObserver(schedule);

  function update() {
    const nextObserved = new Set();
    const translations = [];
    for (const [track, state] of sidebars) {
      const { panel } = state;
      const rect = track.getBoundingClientRect();
      const height = panel.getBoundingClientRect().height;
      const style = getComputedStyle(track);
      const paddingTop = parseFloat(style.paddingTop);
      const paddingBottom = parseFloat(style.paddingBottom);
      const viewport = viewportFor(track, nextObserved);
      nextObserved.add(track).add(panel);
      if (!height || !viewport.height) continue;

      state.offset = calculate(
        state.offset, rect.top + track.clientTop + paddingTop,
        track.clientHeight - paddingTop - paddingBottom,
        viewport.top, viewport.height, height,
        Number(track.dataset.ffStickyTop), Number(track.dataset.ffStickyBottom),
      );
      translations.push([panel, state.offset === 0 ? "" : `0px ${state.offset}px`]);
    }
    for (const element of observed) if (!nextObserved.has(element)) resize.unobserve(element);
    for (const element of nextObserved) if (!observed.has(element)) resize.observe(element);
    observed = nextObserved;
    // Translate the existing subtree; the track keeps its original layout bounds.
    for (const [panel, translate] of translations) {
      if (panel.style.translate !== translate) panel.style.translate = translate;
    }
  }

  function schedule() {
    if (!frame && sidebars.size) {
      frame = requestAnimationFrame(() => {
        frame = 0;
        update();
      });
    }
  }

  document.addEventListener("scroll", schedule, { capture: true, passive: true });
  window.addEventListener("resize", schedule);

  return () => {
    const next = new Map();
    for (const track of root.querySelectorAll("[data-ff-sticky-top]")) {
      const panel = track.firstElementChild;
      if (panel) next.set(track, { panel, offset: sidebars.get(track)?.offset ?? 0 });
    }
    sidebars = next;
    if (frame) cancelAnimationFrame(frame);
    frame = 0;
    update();
  };
}
