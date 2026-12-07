// Observe the layout viewport as a group. Visual viewport changes can be caused
// by a keyboard or zoom and never change the layout window or display pose.
export function mountViewport(classify, publish) {
  const probe = document.createElement("div");
  probe.setAttribute("aria-hidden", "true");
  probe.style.cssText = "position:fixed;left:0;top:0;width:0;height:0;box-sizing:content-box;visibility:hidden;pointer-events:none;" +
    "padding:env(safe-area-inset-top,0px) env(safe-area-inset-right,0px) env(safe-area-inset-bottom,0px) env(safe-area-inset-left,0px)";
  document.body.append(probe);

  let device = 0;
  let scheduled = 0;
  let reads = 0;
  let previous;

  function measure() {
    scheduled = 0;
    const viewport = window.visualViewport;
    const display = window.screen;
    const type = display?.orientation?.type;
    const angle = display?.orientation?.angle;
    const orientation = type?.startsWith("portrait") ? 1 : type?.startsWith("landscape") ? 2 : 0;
    const styles = getComputedStyle(probe);
    const insets = [styles.paddingTop, styles.paddingRight, styles.paddingBottom, styles.paddingLeft];
    const sample = [
      document.documentElement.clientWidth, innerHeight,
      viewport?.width ?? innerWidth, viewport?.height ?? innerHeight,
      display?.width ?? 0, display?.height ?? 0, devicePixelRatio,
      ...insets.map(value => parseFloat(value) || 0), device, orientation, angle ?? -1,
      Number(Boolean(document.fullscreenElement)),
    ];
    if (previous?.every((value, index) => value === sample[index])) return;
    // Let Screen Orientation, resize and style updates settle before publishing
    // a layout sample. A sensor reading can still change while the screen is locked.
    if (reads-- > 1) {
      scheduled = requestAnimationFrame(measure);
      return;
    }
    previous = sample;
    publish(sample);
  }

  function schedule(settle = 2) {
    reads = Math.max(reads, settle);
    if (!scheduled) scheduled = requestAnimationFrame(measure);
  }

  window.addEventListener("resize", () => schedule(), { passive: true });
  window.visualViewport?.addEventListener("resize", () => schedule(), { passive: true });
  window.screen?.orientation?.addEventListener("change", () => schedule());
  document.addEventListener("fullscreenchange", () => schedule());
  if (typeof ResizeObserver === "function") {
    new ResizeObserver(() => schedule()).observe(probe, { box: "border-box" });
  }
  // Hosts that require an explicit permission may request it on a user gesture.
  // Until the browser sends a reading, the physical orientation is unknown.
  window.addEventListener("deviceorientation", ({beta, gamma}) => {
    if (!Number.isFinite(beta) || !Number.isFinite(gamma)) return;
    const pitch = beta * Math.PI / 180;
    const roll = gamma * Math.PI / 180;
    const next = classify(-Math.cos(pitch) * Math.sin(roll), Math.sin(pitch),
      Math.cos(pitch) * Math.cos(roll), device);
    if (next !== device) {
      device = next;
      schedule(1);
    }
  }, { passive: true });
  schedule(1);
}
