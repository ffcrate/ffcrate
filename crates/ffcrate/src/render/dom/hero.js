const SELECTOR = "[data-ff-hero][data-ff-id]";
const clamp = t => Math.min(1, Math.max(0, t));
const mix = (a, b, t) => a + (b - a) * t;
const between = (a, b, amount) => ({
  x: mix(a.x, b.x, amount), y: mix(a.y, b.y, amount),
  width: Math.max(0, mix(a.width, b.width, amount)),
  height: Math.max(0, mix(a.height, b.height, amount)),
});
const insets = (box, clip) => [
  Math.max(0, clip.y - box.y),
  Math.max(0, box.x + box.width - clip.x - clip.width),
  Math.max(0, box.y + box.height - clip.y - clip.height),
  Math.max(0, clip.x - box.x),
];
const insetPath = edges => `inset(${edges.map(value => `${value}px`).join(" ")})`;

function geometry(el, win) {
  const bounds = el.getBoundingClientRect();
  const { x, y, width, height } = bounds;
  let l = 0, t = 0, r = win.innerWidth, b = win.innerHeight;
  for (let parent = el.parentElement; parent; parent = parent.parentElement) {
    const style = win.getComputedStyle(parent);
    const bounds = parent.getBoundingClientRect();
    if (/auto|scroll|hidden|clip/.test(style.overflowX)) {
      l = Math.max(l, bounds.left + parent.clientLeft);
      r = Math.min(r, bounds.left + parent.clientLeft + parent.clientWidth);
    }
    if (/auto|scroll|hidden|clip/.test(style.overflowY)) {
      t = Math.max(t, bounds.top + parent.clientTop);
      b = Math.min(b, bounds.top + parent.clientTop + parent.clientHeight);
    }
  }
  const clip = insets(bounds, { x: l, y: t, width: r - l, height: b - t });
  const style = win.getComputedStyle(el);
  const radius = parseFloat(style.borderTopLeftRadius) || 0;
  const picture = el.localName === "img" && el.getAttribute("src") ? pictureGeometry(el, style, bounds) : null;
  return { x, y, width, height, clip, radius, picture, visible: width > clip[1] + clip[3] && height > clip[0] + clip[2] };
}

function pictureGeometry(element, style, box) {
  const inset = side => (parseFloat(style[`padding${side}`]) || 0) + (parseFloat(style[`border${side}Width`]) || 0);
  const left = inset("Left"), top = inset("Top");
  return {
    src: element.currentSrc || element.src,
    size: element.naturalWidth && element.naturalHeight ? { width: element.naturalWidth, height: element.naturalHeight } : null,
    fit: style.objectFit,
    opacity: Number(style.opacity),
    content: {
      x: box.x + left, y: box.y + top,
      width: Math.max(0, box.width - left - inset("Right")),
      height: Math.max(0, box.height - top - inset("Bottom")),
    },
  };
}

function picturePose({ content, fit, opacity }, size) {
  const sx = content.width / size.width, sy = content.height / size.height;
  const scale = fit === "cover" ? Math.max(sx, sy) : Math.min(sx, sy);
  const width = fit === "fill" ? content.width : size.width * scale;
  const height = fit === "fill" ? content.height : size.height * scale;
  return {
    content, opacity,
    bounds: {
      x: content.x + (content.width - width) / 2, y: content.y + (content.height - height) / 2,
      width, height,
    },
  };
}

function paintPicture(image, pose, frame) {
  const { bounds, content, opacity } = pose;
  Object.assign(image.style, {
    left: `${bounds.x - frame.x}px`, top: `${bounds.y - frame.y}px`,
    width: `${bounds.width}px`, height: `${bounds.height}px`,
    opacity, clipPath: insetPath(insets(bounds, content)),
  });
}

function snapshot(el) {
  const copy = el.cloneNode(true);
  for (const node of [copy, ...copy.querySelectorAll("[id],[data-ff-id]")]) {
    for (const name of ["id", "data-ff-id", "data-ff-key", "data-ff-hero-hidden"]) node.removeAttribute(name);
  }
  Object.assign(copy.style, {
    position: "absolute", inset: "0", width: "100%", height: "100%",
    minWidth: "0", minHeight: "0", maxWidth: "none", maxHeight: "none",
    margin: "0", transform: "none", translate: "none", animation: "none", transition: "none",
  });
  return copy;
}

function sampled(run, now) {
  const phase = clamp((now - run.start) / run.duration);
  const at = phase * (run.curve.length - 1);
  const i = Math.min(run.curve.length - 2, Math.floor(at));
  const amount = mix(run.curve[i], run.curve[i + 1], at - i);
  const { from, to } = run;
  const rect = {
    ...between(from, to, amount),
    radius: Math.max(0, mix(from.radius, to.radius, amount)),
    clip: from.clip.map((value, index) => Math.max(0, mix(value, to.clip[index], amount))),
    visible: true,
  };
  const picture = run.picture && {
    bounds: between(run.picture.from.bounds, run.picture.to.bounds, amount),
    content: between(run.picture.from.content, run.picture.to.content, amount),
    opacity: clamp(mix(run.picture.from.opacity, run.picture.to.opacity, amount)),
  };
  return { phase, rect, picture };
}

// Call prepare immediately before a DOM patch and after once layer layout is applied.
export function mountHero(root) {
  const doc = root.ownerDocument;
  const win = doc.defaultView;
  const reduced = win.matchMedia("(prefers-reduced-motion: reduce)");
  const rules = doc.createElement("style");
  rules.textContent = "[data-ff-hero-hidden]{visibility:hidden!important}";
  root.after(rules);
  const runs = new Map();
  let prior;
  let request = 0;

  function remove(key) {
    const run = runs.get(key);
    if (run) {
      run.frame.remove();
      run.element.removeAttribute("data-ff-hero-hidden");
      runs.delete(key);
    }
  }

  function queue() {
    if (runs.size && !request) request = win.requestAnimationFrame(paint);
  }

  function paint(now) {
    request = 0;
    for (const [key, run] of runs) {
      const { phase, rect, picture } = sampled(run, now);
      if (phase >= 1 || !root.contains(run.element) || reduced.matches) {
        remove(key);
        continue;
      }
      if (picture) {
        paintPicture(run.picture.element, picture, rect);
      } else {
        const alpha = clamp((phase - .15) / .7);
        run.old.style.opacity = 1 - alpha;
        run.next.style.opacity = alpha;
      }
      Object.assign(run.frame.style, {
        width: `${rect.width}px`, height: `${rect.height}px`,
        transform: `translate3d(${rect.x}px,${rect.y}px,0)`,
        borderRadius: `${rect.radius}px`, clipPath: insetPath(rect.clip),
      });
    }
    queue();
  }

  return {
    prepare() {
      prior = new Map();
      if (reduced.matches) return;
      const now = win.performance.now();
      for (const element of root.querySelectorAll(SELECTOR)) {
        const [id, destination] = JSON.parse(element.dataset.ffHero);
        const run = runs.get(id);
        const current = run ? sampled(run, now) : null;
        const endpoint = geometry(element, win);
        prior.set(id, {
          destination,
          geometry: current?.rect ?? endpoint,
          picture: endpoint.picture,
          picturePose: current?.picture,
          copy: run?.old && current.phase < .5 ? snapshot(run.old) : snapshot(element),
        });
      }
    },
    after() {
      if (!prior) return;
      const now = win.performance.now();
      const seen = new Set();
      for (const element of root.querySelectorAll(SELECTOR)) {
        const [key, destination, duration, curve] = JSON.parse(element.dataset.ffHero);
        const from = prior.get(key);
        const run = runs.get(key);
        seen.add(key);
        if (from && from.destination !== destination && duration && !reduced.matches) {
          remove(key);
          const to = geometry(element, win);
          if (!from.geometry.visible || !to.visible) continue;
          const frame = doc.createElement("div");
          frame.inert = true;
          frame.setAttribute("aria-hidden", "true");
          frame.dataset.ffHeroFlight = "";
          Object.assign(frame.style, {
            position: "fixed", left: "0", top: "0", zIndex: "1000", overflow: "hidden", pointerEvents: "none",
          });
          const run = { from: from.geometry, to, element, frame, start: now, duration, curve };
          if (from.picture && from.picture.src === to.picture?.src) {
            const size = from.picture.size ?? to.picture.size;
            if (!size) continue;
            const image = doc.createElement("img");
            image.src = to.picture.src;
            image.alt = "";
            Object.assign(image.style, {
              position: "absolute", maxWidth: "none", maxHeight: "none", objectFit: "fill",
            });
            run.picture = {
              element: image, size,
              from: from.picturePose ?? picturePose(from.picture, size),
              to: picturePose(to.picture, size),
            };
            frame.append(image);
          } else {
            run.old = from.copy;
            run.next = snapshot(element);
            frame.append(run.old, run.next);
          }
          doc.body.append(frame);
          element.setAttribute("data-ff-hero-hidden", "");
          runs.set(key, run);
        } else if (run) {
          const to = geometry(element, win);
          if (run.picture && to.picture?.src !== run.picture.element.src) {
            remove(key);
            continue;
          }
          if (run.element !== element) run.element.removeAttribute("data-ff-hero-hidden");
          run.element = element;
          run.to = to;
          if (run.picture) run.picture.to = picturePose(to.picture, run.picture.size);
          element.setAttribute("data-ff-hero-hidden", "");
        }
      }
      for (const key of runs.keys()) if (!seen.has(key)) remove(key);
      prior = undefined;
      if (request) win.cancelAnimationFrame(request);
      paint(now);
    },
    dispose() {
      if (request) win.cancelAnimationFrame(request);
      for (const key of runs.keys()) remove(key);
      rules.remove();
    },
  };
}
