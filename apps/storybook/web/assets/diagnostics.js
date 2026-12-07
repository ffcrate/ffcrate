export function mountDiagnostics({wasm, root, patchDom, readOutput, writeInput, inspect, setModal}) {
  const surface = document.querySelector("#ff-diagnostics");
  const scrim = document.querySelector("#ff-diagnostics-scrim");
  const css = document.querySelector("#ff-diagnostics-rules");
  const elements = new Map();
  let modal = false;
  let focusBefore;
  let worker;
  let session = 0;
  let lastBeat = 0;
  let runningDemo = false;

  function render() {
    const mode = wasm.ff_diagnostics_panel();
    if (!mode) return;
    const wasModal = modal;
    modal = mode === 3;
    if (mode !== 1) patchDom(readOutput(), surface, css, elements);
    surface.hidden = mode === 1;
    surface.toggleAttribute("data-expanded", modal);
    scrim.hidden = !modal;
    if (modal && !wasModal) focusBefore = document.activeElement;
    setModal(modal);
    if (modal) {
      surface.setAttribute("role", "dialog");
      surface.setAttribute("aria-modal", "true");
      surface.removeAttribute("aria-live");
      if (!wasModal || !surface.contains(document.activeElement)) {
        surface.querySelector("header button")?.focus();
      }
    } else {
      surface.removeAttribute("role");
      surface.removeAttribute("aria-modal");
      surface.setAttribute("aria-live", "polite");
      if (wasModal) {
        const opener = surface.querySelector('button[aria-label="Open diagnostic details"]');
        (opener ?? focusBefore)?.focus();
      }
    }
  }

  function report(kind, message, duration = 0, location = {}) {
    if (kind <= 2 && document.hidden) return;
    writeInput([String(message).slice(0, 1600), localPath(location.file)].join("\0"));
    wasm.ff_diagnostics_browser(kind, performance.now(), duration, location.line || 0, location.column || 0);
  }

  function close() {
    const button = surface.querySelector('button[aria-label="Close diagnostic details"]');
    if (button) inspect(1, button);
  }
  scrim.addEventListener("click", close);
  surface.addEventListener("click", event => {
    const button = event.target.closest("button[data-ff-action]");
    if (button) inspect(1, button);
  });
  document.addEventListener("keydown", event => {
    if (!modal) return;
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopImmediatePropagation();
      close();
    } else if (event.key === "Tab") {
      const buttons = [...surface.querySelectorAll("button:not(:disabled)")];
      const first = buttons[0];
      const last = buttons[buttons.length - 1];
      if (!surface.contains(document.activeElement) || document.activeElement === (event.shiftKey ? first : last)) {
        event.preventDefault();
        (event.shiftKey ? last : first)?.focus();
      }
    }
  }, true);

  function fitViewport() {
    const viewport = window.visualViewport;
    const inset = viewport && viewport.scale === 1 ? Math.max(0, innerHeight - viewport.height - viewport.offsetTop) : 0;
    surface.style.setProperty("--ff-diagnostic-ime", inset + "px");
  }
  window.visualViewport?.addEventListener("resize", fitViewport);
  window.visualViewport?.addEventListener("scroll", fitViewport);

  if (typeof Worker === "function") {
    try {
      worker = new Worker(new URL("./diagnostic-watchdog.js", import.meta.url));
      worker.onmessage = ({data}) => {
        if (data.session === session) report(2, "An independent worker missed the UI heartbeat.", data.elapsed);
      };
      worker.onerror = () => {
        worker?.terminate();
        worker = undefined;
      };
    } catch {
      // The main callback probe also works under a restrictive worker policy.
    }
  }
  function heartbeat(active) {
    worker?.postMessage({session, active});
  }
  function reset() {
    session++;
    lastBeat = 0;
    heartbeat(!document.hidden);
  }
  reset();

  let observer;
  const entryTypes = globalThis.PerformanceObserver?.supportedEntryTypes ?? [];
  const type = entryTypes.includes("long-animation-frame") ? "long-animation-frame"
    : entryTypes.includes("longtask") ? "longtask" : undefined;
  if (type) {
    observer = new PerformanceObserver(list => {
      for (const entry of list.getEntries().slice(-12)) {
        const script = entry.scripts?.reduce((best, script) => !best || script.duration > best.duration ? script : best, null);
        const detail = type === "longtask"
          ? "The browser recorded a long main-thread task."
          : script
            ? `A browser frame was delayed. Longest attributed script: ${script.sourceFunctionName || script.invoker || "callback"} (${script.duration.toFixed(1)} ms).`
            : "The browser recorded a long rendering or main-thread interval.";
        report(entry.duration >= 250 ? 2 : 1, detail, entry.duration, {file: script?.sourceURL});
      }
    });
    observer.observe({type});
  }

  window.addEventListener("error", event => {
    if (event instanceof ErrorEvent && event.message) {
      report(5, event.message, 0, {file: event.filename, line: event.lineno, column: event.colno});
      return;
    }
    const resource = failedResource(event.target, root);
    if (resource) report(7, resource.message, 0, {file: resource.file});
  }, true);
  window.addEventListener("unhandledrejection", event => {
    const reason = event.reason;
    report(6, errorMessage(reason, "The promise was rejected without a handler."), 0,
      sourceFromStack(reason instanceof Error ? reason.stack : undefined));
  });
  for (const [name, kind] of [["warn", 3], ["error", 4]]) {
    const original = console[name];
    console[name] = function (...args) {
      original.apply(console, args);
      const message = args.find(value => typeof value === "string" || value instanceof Error);
      if (message !== undefined) {
        const fromError = message instanceof Error;
        const location = sourceFromStack(fromError ? message.stack : new Error().stack, !fromError);
        queueMicrotask(() => report(kind, message instanceof Error ? message.message : message, 0, location));
      }
    };
  }

  root.addEventListener("click", event => {
    const button = event.target.closest("button[data-ff-action]");
    if (!button || runningDemo || !wasm.ff_diagnostics_demo) return;
    const demo = wasm.ff_diagnostics_demo(BigInt(button.dataset.ffAction));
    if (!demo) return;
    if (demo === 3) {
      queueMicrotask(() => { throw new Error("Unexpected result in the demo callback"); });
      return;
    }
    if (demo === 4) {
      Promise.reject(new Error("The demo promise rejected"));
      return;
    }
    runningDemo = true;
    let remaining = demo === 1 ? 8 : 1;
    const blockFrame = () => {
      if (document.hidden) {
        runningDemo = false;
        return;
      }
      const until = performance.now() + (demo === 1 ? 41 : 430);
      while (performance.now() < until) { /* deliberately block this developer demo */ }
      if (--remaining > 0) requestAnimationFrame(blockFrame);
      else runningDemo = false;
    };
    requestAnimationFrame(blockFrame);
  });
  window.addEventListener("pagehide", event => {
    if (event.persisted) {
      session++;
      heartbeat(false);
    } else {
      worker?.terminate();
      observer?.disconnect();
    }
  });
  window.addEventListener("pageshow", reset);
  return {
    reset,
    render,
    beat(now) {
      if (now - lastBeat >= 75) {
        lastBeat = now;
        heartbeat(true);
      }
    },
  };
}

function failedResource(target, root) {
  if (!(target instanceof Element)) return;
  const tag = target.localName;
  let kind;
  let url;
  if (root.contains(target) && ["img", "video", "audio", "source"].includes(tag)) {
    kind = tag === "img" ? "Image" : "Media";
    url = target.currentSrc || target.src;
  } else if (tag === "script") {
    kind = "Script";
    url = target.src;
  } else if (tag === "link" && target.rel === "stylesheet") {
    kind = "Stylesheet";
    url = target.href;
  }
  if (!kind || !url) return;
  const file = localPath(url);
  return {file, message: file ? `${kind} failed to load: ${file.split("/").pop()}` : `${kind} failed to load.`};
}

function errorMessage(value, fallback) {
  if (value instanceof Error) return value.message || value.name;
  return typeof value === "string" && value ? value : fallback;
}

// Keep the entry point inspectable even if the Wasm instance cannot mount.
export function showStartupFailure(error) {
  const surface = document.querySelector("#ff-diagnostics");
  const scrim = document.querySelector("#ff-diagnostics-scrim");
  if (!surface || !scrim) return;
  const root = document.querySelector("#ff-root");
  const message = errorMessage(error, "The Storybook runtime could not start.").slice(0, 400);
  const source = sourceFromStack(error instanceof Error ? error.stack : undefined);
  const notice = document.createElement("button");
  notice.className = "ff-diagnostic-startup-notice";
  notice.textContent = "ERROR · Storybook couldn't start";
  const panel = document.createElement("section");
  panel.className = "ff-diagnostic-startup-details";
  const heading = document.createElement("h2");
  heading.textContent = "Storybook couldn't start";
  const description = document.createElement("p");
  description.textContent = message;
  const close = document.createElement("button");
  close.textContent = "Close";
  panel.append(heading, description);
  if (source.file) {
    const location = document.createElement("code");
    location.textContent = `${localPath(source.file)}:${source.line}:${source.column}`;
    panel.append(location);
  }
  panel.append(close);
  const show = expanded => {
    surface.replaceChildren(expanded ? panel : notice);
    surface.toggleAttribute("data-expanded", expanded);
    surface.hidden = false;
    scrim.hidden = !expanded;
    root.inert = expanded;
    if (expanded) {
      surface.setAttribute("role", "dialog");
      surface.setAttribute("aria-modal", "true");
      close.focus();
    } else {
      surface.removeAttribute("role");
      surface.removeAttribute("aria-modal");
    }
  };
  const dismiss = () => { show(false); notice.focus(); };
  notice.addEventListener("click", () => show(true));
  close.addEventListener("click", dismiss);
  scrim.addEventListener("click", dismiss);
  surface.addEventListener("keydown", event => {
    if (!surface.hasAttribute("data-expanded")) return;
    if (event.key === "Escape") dismiss();
    if (event.key === "Tab") {
      event.preventDefault();
      close.focus();
    }
  });
  show(false);
}

function localPath(value) {
  if (!value) return "";
  try {
    const source = new URL(value, document.baseURI);
    return source.origin === location.origin ? source.pathname : "";
  } catch {
    return "";
  }
}

function sourceFromStack(stack, skipReporter = false) {
  for (const frame of String(stack ?? "").split("\n")) {
    const match = frame.match(/(https?:\/\/[^\s()]+):(\d+):(\d+)\)?$/);
    if (match && (!skipReporter || !match[1].endsWith("/diagnostics.js")) && localPath(match[1])) {
      return {file: match[1], line: Number(match[2]), column: Number(match[3])};
    }
  }
  return {};
}
