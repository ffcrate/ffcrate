(() => {
  const version = document.currentScript.dataset.version;
  const existing = document.getElementById("ff-dev-status");
  const status = existing ?? document.createElement("output");
  if (!existing) {
    status.setAttribute("role", "status");
    Object.assign(status.style, {
      position: "fixed",
      insetInlineStart: "1rem",
      insetBlockEnd: "1rem",
      maxWidth: "calc(100% - 2rem)",
      padding: "0.5rem 0.75rem",
      background: "Canvas",
      color: "CanvasText",
      border: "1px solid CanvasText",
      borderRadius: "0.5rem",
      zIndex: "2147483647",
    });
    status.hidden = true;
    document.body.append(status);
  }

  async function poll() {
    let message;
    try {
      const response = await fetch("/__ffcrate_dev/state", {
        cache: "no-store",
        signal: AbortSignal.timeout(3000),
      });
      if (!response.ok) throw new Error("Development server unavailable");
      const [next, state] = (await response.text()).split("\n");
      if (next && next !== version) {
        location.reload();
        return;
      }
      message = state;
    } catch {
      message = "Development server disconnected.";
    }
    if (status.textContent !== message) status.textContent = message;
    status.hidden = !message;
    setTimeout(poll, 800);
  }
  poll();
})();
