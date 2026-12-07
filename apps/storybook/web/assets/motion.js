const ANIMATED = "[data-ff-animated],[data-ff-number],[data-ff-ring],[data-ff-ring-spin]";
const GROUP = "[data-ff-presence]";
const IDENTITY = [1, 1, 0, 0, 1, 0, 0, 0, 0, .5, .5];
const mix = (a, b, p) => a * (1 - p) + b * p;
const unit = v => Math.max(0, Math.min(1, v));

function sample(frames, time) {
  let low = 0, high = frames.length - 1;
  while (high - low > 1) {
    const mid = (low + high) >> 1;
    if (time < frames[mid][0]) high = mid;
    else low = mid;
  }
  const [from, to] = [frames[low], frames[high]];
  const t = unit((time - from[0]) / (to[0] - from[0]));
  const last = from.length - 1;
  const pose = from[last].map((value, i) => mix(value, to[last][i], t));
  if (last === 1) return pose;
  return { pose, axes: from.slice(1, last).map((value, i) => mix(value, to[i + 1], t)) };
}

function matrix(pose, width, height) {
  const [, a, b, c, d, x, y, rx, ry, ox, oy] = pose;
  const px = width * ox, py = height * oy;
  const tx = px - a * px - c * py + x + width * rx;
  const ty = py - b * px - d * py + y + height * ry;
  return `matrix(${a},${b},${c},${d},${tx},${ty})`;
}

function stylePose(element, name, pose, box) {
  element.style.setProperty(`--ff-${name}`, matrix(pose, box.width, box.height));
  element.style.setProperty(`--ff-${name}-alpha`, unit(pose[0]));
}

function rect(element) {
  const { x, y, width, height } = element.getBoundingClientRect();
  return { x, y, width, height };
}

function sameRect(a, b) {
  return ["x", "y", "width", "height"].every(key => Math.abs(a[key] - b[key]) < 0.02);
}

function clipRect(element) {
  let [left, top, right, bottom] = [0, 0, innerWidth, innerHeight];
  for (let parent = element.parentElement; parent; parent = parent.parentElement) {
    const style = getComputedStyle(parent);
    const { x, y, width, height } = rect(parent);
    if (/^(auto|scroll|hidden|clip)$/.test(style.overflowX)) {
      left = Math.max(left, x);
      right = Math.min(right, x + width);
    }
    if (/^(auto|scroll|hidden|clip)$/.test(style.overflowY)) {
      top = Math.max(top, y);
      bottom = Math.min(bottom, y + height);
    }
  }
  return { left, top, right, bottom };
}

function layoutFrame(run, time) {
  const { axes: [x, y, w, h, lift], pose } = sample(run.frames, time);
  const from = run.from, to = run.to;
  pose[0] = unit(pose[0] + (run.alpha - 1) * (1 - time));
  return {
    pose,
    box: {
      x: mix(from.x, to.x, x), y: mix(from.y, to.y, y) + lift,
      width: Math.max(0, mix(from.width, to.width, w)),
      height: Math.max(0, mix(from.height, to.height, h)),
    },
  };
}

function formatNumber(value, [, , , decimals, group, separator, prefix, suffix]) {
  const absolute = Math.abs(value);
  const raw = absolute < 1e21 ? absolute.toFixed(decimals) :
    new Intl.NumberFormat("en-US", { useGrouping: false, minimumFractionDigits: decimals,
      maximumFractionDigits: decimals }).format(absolute);
  let [integer, rest] = raw.split(".");
  if (group) integer = integer.replace(/\B(?=(\d{3})+(?!\d))/g, () => group);
  const sign = value < 0 && /[1-9]/.test(raw) ? "-" : "";
  return prefix + sign + integer + (rest ? separator + rest : "") + suffix;
}

function mountSelectionIndicators(root) {
  const stripSelector = "[data-ff-selection-strip]";
  const choiceSelector = "[data-ff-choice-group]";
  const selected = '[aria-selected="true"],[aria-checked="true"]';
  const markers = new WeakMap();
  let observed = new Set();

  function position(strip) {
    const marker = strip.firstElementChild;
    const choice = Array.from(strip.children).find(child => child.matches(choiceSelector) && child.matches(selected));
    if (!choice || !choice.offsetWidth || !choice.offsetHeight) {
      marker.removeAttribute("data-ff-selection-ready");
      marker.removeAttribute("data-ff-selection-moving");
      markers.delete(marker);
      return;
    }
    const box = { x: choice.offsetLeft, y: choice.offsetTop, width: choice.offsetWidth, height: choice.offsetHeight };
    const previous = markers.get(marker);
    if (previous?.choice === choice && sameRect(previous.box, box)) return;
    marker.toggleAttribute("data-ff-selection-moving", Boolean(previous && previous.choice !== choice));
    marker.style.transform = `translate(${box.x}px,${box.y}px)`;
    marker.style.width = `${box.width}px`;
    marker.style.height = `${box.height}px`;
    marker.setAttribute("data-ff-selection-ready", "");
    markers.set(marker, { choice, box });
  }

  const resize = new ResizeObserver(entries => {
    const strips = new Set(entries.map(entry => entry.target.closest(stripSelector)));
    for (const strip of strips) if (strip && root.contains(strip)) position(strip);
  });
  return () => {
    const live = new Set();
    for (const strip of root.querySelectorAll(stripSelector)) {
      live.add(strip);
      for (const child of strip.children) if (child.matches(choiceSelector)) live.add(child);
      position(strip);
    }
    for (const element of observed) if (!live.has(element)) resize.unobserve(element);
    for (const element of live) if (!observed.has(element)) resize.observe(element);
    observed = live;
  };
}

export function mountMotion(root, dispatch) {
  const preference = matchMedia("(prefers-reduced-motion: reduce)");
  const updateSelectionIndicators = mountSelectionIndicators(root);
  const states = new Map();
  const exits = new Map();
  let groups = new Set();
  let before = new Map();
  let frame = 0;
  let hasMotion = false;

  function paused(options) {
    return options[0] === 0 || options[2] === "always" ||
      (options[2] === "system" && preference.matches);
  }

  function phase(run, now) {
    return paused(run.options) ? 1 : unit((now - run.start - run.options[1]) / run.options[0]);
  }

  function report(element, run, stage, finished) {
    const action = run?.options[3];
    if (action && action !== "0") {
      const target = element.dataset.ffKey ?? "0";
      queueMicrotask(() => dispatch(target, action, stage + (finished ? ":finished" : ":cancelled")));
    }
  }

  function read(clip, start, interruption) {
    const [options, frames] = JSON.parse(clip);
    return { options, frames, start, interruption };
  }

  function poseAt(run, time) {
    const pose = sample(run.frames, time);
    if (!run.interruption || time >= 1) return pose;
    const from = run.frames[0][1];
    const weight = 1 - time * time * (3 - 2 * time);
    return pose.map((value, index) => value + (run.interruption[index] - from[index]) * weight);
  }

  function measure(elements, withClips = false) {
    root.setAttribute("data-ff-measuring", "");
    const parents = new Map();
    const sizes = new Map(elements.filter(el => el.isConnected).map(el => {
      const absolute = rect(el);
      const box = { ...absolute, absolute };
      if (el.hasAttribute("data-ff-layout-motion")) {
        const parent = el.parentElement?.closest("[data-ff-layout-input]");
        box.parent = parent?.dataset.ffId;
        box.input = parent?.dataset.ffLayoutInput ?? el.dataset.ffLayoutSelf;
        if (parent && !el.hasAttribute("data-ff-layout-viewport")) {
          if (!parents.has(parent)) parents.set(parent, rect(parent));
          const origin = parents.get(parent);
          box.x -= origin.x;
          box.y -= origin.y;
        }
      }
      if (withClips && el.hasAttribute("data-ff-exiting")) box.clip = clipRect(el);
      return [el, box];
    }));
    root.removeAttribute("data-ff-measuring");
    return sizes;
  }

  function prepare() {
    if (hasMotion) before = measure(Array.from(states.keys()), true);
  }

  function retire(removed) {
    if (!hasMotion) { removed.remove(); return; }
    const candidates = [
      ...(removed.hasAttribute("data-ff-exiting") ? [removed] : []),
      ...removed.querySelectorAll("[data-ff-exiting]"),
    ];
    const outermost = candidates.filter(el => !candidates.some(parent => parent !== el && parent.contains(el)));
    const now = performance.now();
    for (const element of outermost) {
      const state = states.get(element);
      const measured = before.get(element);
      if (!state || !measured) continue;
      let box = measured.absolute;
      const current = state.enter ? poseAt(state.enter, phase(state.enter, now)) : state.hold;
      const run = read(element.dataset.ffExiting, now, current === IDENTITY ? null : current);
      const clip = measured.clip;
      if (state.layout) {
        const current = layoutFrame(state.layout, phase(state.layout, now)).box;
        box = { ...current, x: current.x + box.x - state.layout.to.x, y: current.y + box.y - state.layout.to.y };
      }
      if (paused(run.options) || box.width <= 0 || box.height <= 0 || box.x >= clip.right ||
          box.y >= clip.bottom || box.x + box.width <= clip.left || box.y + box.height <= clip.top) {
        report(element, run, "exit", true);
        continue;
      }
      const ghost = document.createElement("div");
      ghost.setAttribute("data-ff-exit-ghost", "");
      ghost.setAttribute("aria-hidden", "true");
      ghost.inert = true;
      ghost.style.cssText = "position:fixed;inset:0;z-index:80;pointer-events:none";
      ghost.style.clipPath = `inset(${clip.top}px ${innerWidth - clip.right}px ${innerHeight - clip.bottom}px ${clip.left}px)`;
      element.style.position = "absolute";
      element.style.inset = `${box.y}px auto auto ${box.x}px`;
      element.style.width = box.width + "px";
      element.style.height = box.height + "px";
      element.style.margin = "0";
      element.style.animation = "none";
      element.style.transition = "none";
      element.style.setProperty("--ff-motion-x", "0px");
      element.style.setProperty("--ff-motion-y", "0px");
      element.style.removeProperty("--ff-layout");
      element.style.removeProperty("--ff-layout-alpha");
      stylePose(element, "enter", poseAt(run, 0), box);
      ghost.append(element);
      document.body.append(ghost);
      exits.set(element.dataset.ffId, { element, ghost, box, run, group: state.group, state });
    }
    // An exiting node has already moved into its fixed visual layer.
    if (!exits.has(removed.dataset.ffId) || exits.get(removed.dataset.ffId).element !== removed) removed.remove();
  }

  function revive(id, tag) {
    const exit = exits.get(id);
    if (!exit || exit.element.localName !== tag) return;
    exits.delete(id);
    const state = exit.state;
    const current = poseAt(exit.run, phase(exit.run, performance.now()));
    report(exit.element, exit.run, "exit", false);
    Object.assign(state, { hold: current, enter: null, waiting: true });
    states.set(exit.element, state);
    const element = exit.element;
    exit.ghost.remove();
    return element;
  }

  function initLayout(element, state, previous, to, now) {
    const config = element.dataset.ffLayoutMotion;
    if (!config || !previous) return;
    const reparented = previous.parent !== to.parent;
    const localChanged = !sameRect(previous, to);
    const changed = reparented ? !sameRect(previous.absolute, to.absolute) : localChanged;
    if ((!reparented && previous.input === to.input) || !changed) {
      if (localChanged && state.layout) {
        const before = state.layout.to;
        const { from } = state.layout;
        from.x += to.x - before.x;
        from.y += to.y - before.y;
        from.width = Math.max(0, from.width + to.width - before.width);
        from.height = Math.max(0, from.height + to.height - before.height);
        state.layout.to = to;
      }
      return;
    }
    const [options, frames] = JSON.parse(config);
    let from = { ...previous }, alpha = 1;
    if (state.layout) {
      const time = phase(state.layout, now);
      const current = layoutFrame(state.layout, time);
      from = { ...current.box, x: current.box.x + previous.x - state.layout.to.x,
        y: current.box.y + previous.y - state.layout.to.y };
      alpha = current.pose[0];
      report(element, state.layout, "layout", time >= 1);
    }
    if (reparented) {
      from.x += previous.absolute.x - previous.x - (to.absolute.x - to.x);
      from.y += previous.absolute.y - previous.y - (to.absolute.y - to.y);
    }
    state.layout = { options, frames, start: now, from, to, alpha };
  }

  function render(now, refresh = false) {
    let active = false;
    const waitingGroups = new Set();
    for (const [id, exit] of exits) {
      const time = phase(exit.run, now);
      if (time >= 1) {
        report(exit.element, exit.run, "exit", true);
        exit.ghost.remove();
        exits.delete(id);
      } else {
        if (exit.group) waitingGroups.add(exit.group);
        stylePose(exit.element, "enter", poseAt(exit.run, time), exit.box);
        active = true;
      }
    }
    for (const [element, state] of states) {
      if (state.waiting) {
        if (state.mode === "wait" && waitingGroups.has(state.group)) {
          element.setAttribute("data-ff-presence-waiting", "");
          continue;
        }
        element.removeAttribute("data-ff-presence-waiting");
        state.waiting = false;
        const clip = element.dataset.ffEntering;
        if (clip) state.enter = read(clip, now, state.hold === IDENTITY ? null : state.hold);
        state.hold = IDENTITY;
      }
      const changed = Boolean(state.enter);
      if (state.enter) {
        const time = phase(state.enter, now);
        state.hold = poseAt(state.enter, time);
        if (time >= 1) {
          report(element, state.enter, "enter", true);
          state.enter = null;
          if (state.hold.every((value, index) => value === IDENTITY[index])) state.hold = IDENTITY;
        } else { active = true; }
      }
      if (refresh || changed) {
        if (state.hold !== IDENTITY) stylePose(element, "enter", state.hold, state.box);
        else {
          element.style.removeProperty("--ff-enter");
          element.style.removeProperty("--ff-enter-alpha");
        }
      }
      if (state.layout) {
        const time = phase(state.layout, now);
        if (time >= 1) {
          report(element, state.layout, "layout", true);
          state.layout = null;
          element.style.removeProperty("--ff-layout");
          element.style.removeProperty("--ff-layout-alpha");
        } else {
          const { box, pose } = layoutFrame(state.layout, time);
          const { to } = state.layout;
          const sx = to.width ? Math.max(.0001, box.width / to.width) : 1;
          const sy = to.height ? Math.max(.0001, box.height / to.height) : 1;
          element.style.setProperty("--ff-layout",
            `matrix(${sx},0,0,${sy},${box.x - to.x},${box.y - to.y}) ${matrix(pose, to.width, to.height)}`);
          element.style.setProperty("--ff-layout-alpha", pose[0]);
          active = true;
        }
      }
      if (state.scalar && (refresh || state.scalar.running)) {
        active = renderScalar(element, state.scalar, now) || active;
      }
    }
    if (active && !frame) frame = requestAnimationFrame(time => { frame = 0; render(time); });
  }

  function scalarAt(track, now) {
    const time = phase(track, now);
    if (time >= 1) return [track.target, false];
    const index = time * (track.curve.length - 1);
    const floor = Math.floor(index);
    const progress = mix(track.curve[floor], track.curve[floor + 1], index - floor);
    const value = mix(track.from, track.target, progress);
    return [Number.isFinite(value) ? value : track.target, track.from !== track.target];
  }

  function renderScalar(element, track, now) {
    const [value, active] = scalarAt(track, now);
    track.running = active;
    if (!active) track.from = track.target;
    if (track.ring) {
      const path = element.querySelector("[data-ff-ring-arc]");
      if (path) {
        path.style.strokeDasharray = unit(value) + " 1";
        path.style.opacity = value <= 0 ? "0" : "1";
      }
    } else {
      // Display localized intermediate values while the static projection supplies the final text.
      const text = value === track.target ? track.data[8] : formatNumber(value, track.data);
      if (element.firstChild?.nodeType === Node.TEXT_NODE) {
        if (element.firstChild.data !== text) element.firstChild.data = text;
      } else element.prepend(document.createTextNode(text));
    }
    return active;
  }

  function updateScalar(element, state, now) {
    const ring = element.dataset.ffRing;
    const number = element.dataset.ffNumber;
    const source = ring ?? number;
    if (source === state.scalar?.source) return;
    if (!source) {
      state.scalar = null;
      const arc = element.querySelector("[data-ff-ring-arc]");
      arc?.style.removeProperty("stroke-dasharray");
      arc?.style.removeProperty("opacity");
      return;
    }
    const data = JSON.parse(source);
    const [[options, curve], target, initial] = data;
    const old = state.scalar;
    if (old?.target === target) {
      Object.assign(old, { data, source });
      return;
    }
    state.scalar = { options, curve, target, source, data, ring: Boolean(ring), running: true,
      start: now, from: old ? scalarAt(old, now)[0] : initial ?? target };
  }

  function after() {
    updateSelectionIndicators();
    const elements = Array.from(root.querySelectorAll(ANIMATED));
    const now = performance.now();
    const sizes = measure(elements);
    const live = new Set(elements);
    for (const [element, state] of states) {
      if (live.has(element)) continue;
      if (state.enter) report(element, state.enter, "enter", phase(state.enter, now) >= 1);
      if (state.layout) report(element, state.layout, "layout", phase(state.layout, now) >= 1);
      state.enter = null;
      state.layout = null;
      states.delete(element);
    }
    for (const element of elements) {
      const group = element.closest(GROUP);
      let state = states.get(element);
      const fresh = !state;
      if (!state) {
        const skip = group?.hasAttribute("data-ff-skip-initial") && !groups.has(group);
        state = { hold: IDENTITY, waiting: !skip && Boolean(element.dataset.ffEntering) };
        states.set(element, state);
      }
      state.box = sizes.get(element);
      state.group = group?.dataset.ffId;
      state.mode = group?.dataset.ffPresence;
      if (!fresh) initLayout(element, state, before.get(element), state.box, now);
      updateScalar(element, state, now);
    }
    groups = new Set(root.querySelectorAll(GROUP));
    before.clear();
    hasMotion = states.size > 0 || exits.size > 0;
    render(now, true);
  }

  preference.addEventListener("change", () => render(performance.now()));
  window.addEventListener("resize", () => {
    const now = performance.now();
    for (const [element, size] of measure(Array.from(states.keys()).filter(el => root.contains(el)))) {
      const state = states.get(element);
      initLayout(element, state, state.box, size, now);
      state.box = size;
    }
    render(now);
  });
  return { prepare, retire, revive, after };
}
