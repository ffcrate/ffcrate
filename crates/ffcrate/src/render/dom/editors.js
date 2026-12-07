const growing = "textarea[data-ff-autogrow]";
const editable = "textarea:not([readonly]), input:not([readonly])";
const sticky = "[data-ff-keyboard-sticky]";
const dock = "[data-ff-keyboard-dock]";
const managed = `${sticky},${dock}`;
const chat = "[data-ff-chat-scroll]";
const gap = 8;
const endDistance = 24;

// `field-sizing` handles modern browsers and the first, server-rendered frame.
// The fallback keeps the live value, selection and scroll position in the DOM.
function sizeTextArea(editor) {
  const style = getComputedStyle(editor);
  const borders = parseFloat(style.borderTopWidth) + parseFloat(style.borderBottomWidth);
  const previousScroll = editor.scrollTop;
  const atEnd = editor === document.activeElement &&
    editor.selectionStart === editor.value.length && editor.selectionEnd === editor.value.length;
  editor.style.height = "0px";
  editor.style.height = `${editor.scrollHeight + borders}px`;
  editor.scrollTop = atEnd ? editor.scrollHeight - editor.clientHeight : previousScroll;
}

function keyboardBottom(viewport) {
  if (!viewport || viewport.scale > 1.01 || innerHeight - viewport.height < 32) return null;
  return viewport.offsetTop + viewport.height;
}

function revealEditor(root, viewport, keyboard) {
  const field = document.activeElement;
  if (keyboard === null || !root.contains(field) || !field.matches(editable) || field.closest(managed)) return;
  const bottom = keyboard - gap;
  const endOfField = () => {
    const bounds = field.getBoundingClientRect();
    return Math.min(bounds.bottom, bounds.top + viewport.height - 2 * gap);
  };
  for (let parent = field.parentElement; parent && parent !== document.body; parent = parent.parentElement) {
    if (!/^(auto|scroll)$/.test(getComputedStyle(parent).overflowY) ||
        parent.scrollHeight <= parent.clientHeight) continue;
    const edge = Math.min(bottom, parent.getBoundingClientRect().bottom - gap);
    const delta = endOfField() - edge;
    if (delta > 0.5) parent.scrollTop += delta;
  }
  const delta = endOfField() - bottom;
  if (delta > 0.5) window.scrollBy(0, delta);
}

function syncKeyboardViews(root, bottom) {
  for (const view of root.querySelectorAll(managed)) {
    const translated = view.hasAttribute("data-ff-keyboard-sticky");
    const space = Number(view.dataset.ffKeyboardSticky ?? view.dataset.ffKeyboardDock);
    const previous = parseFloat(view.style.getPropertyValue("--ff-keyboard-lift")) || 0;
    let lift = 0;
    if (bottom !== null) {
      const bounds = view.getBoundingClientRect();
      lift = Math.max(0, bounds.bottom + (translated ? previous : 0) + space - bottom);
      if (!translated) lift = Math.min(lift, bounds.height);
    }
    if (lift !== previous) view.style.setProperty("--ff-keyboard-lift", `${lift}px`);
  }
}

function scrollBounds(list) {
  return { extent: list.clientHeight, max: Math.max(0, list.scrollHeight - list.clientHeight) };
}

function anchorChat(list, positions, bottom) {
  if (!list.closest(dock)) {
    if (bottom === null) list.style.removeProperty("--ff-chat-max-height");
    else list.style.setProperty("--ff-chat-max-height", `${Math.max(0, bottom - list.getBoundingClientRect().top)}px`);
  }
  const previous = positions.get(list);
  const bounds = scrollBounds(list);
  if (!previous || bounds.max !== previous.max || bounds.extent !== previous.extent) {
    const distance = previous ? Math.max(0, previous.max - previous.offset) : 0;
    if (distance <= endDistance) {
      list.scrollTop = bounds.max - distance;
    } else if (list.dataset.ffChatScroll === "always") {
      list.scrollTop = previous.offset + previous.extent - bounds.extent;
    } else {
      list.scrollTop = previous.offset;
    }
  }
  positions.set(list, { ...bounds, offset: list.scrollTop });
}

export function mountEditors(root) {
  const viewport = window.visualViewport;
  const fallback = !CSS.supports("field-sizing", "content");
  const positions = new WeakMap();
  let frame = 0;
  function update() {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      const bottom = keyboardBottom(viewport);
      if (fallback) root.querySelectorAll(growing).forEach(sizeTextArea);
      syncKeyboardViews(root, bottom);
      root.querySelectorAll(chat).forEach(list => anchorChat(list, positions, bottom));
      revealEditor(root, viewport, bottom);
    });
  }
  root.addEventListener("scroll", event => {
    const list = event.target;
    const previous = positions.get(list);
    if (previous && list.clientHeight === previous.extent && scrollBounds(list).max === previous.max) {
      previous.offset = list.scrollTop;
    }
  }, { capture: true, passive: true });
  root.addEventListener("mousedown", event => {
    const field = document.activeElement;
    const scope = field?.matches(editable) && field.closest(managed);
    if (scope && event.button === 0 && scope.contains(event.target.closest("button"))) event.preventDefault();
  });
  root.addEventListener("input", update);
  root.addEventListener("focusin", update);
  window.addEventListener("resize", update, { passive: true });
  viewport?.addEventListener("resize", update, { passive: true });
  viewport?.addEventListener("scroll", update, { passive: true });
  if (fallback) document.fonts?.ready.then(update);
  update();
  return update;
}
