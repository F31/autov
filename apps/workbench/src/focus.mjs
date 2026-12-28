/** Stable focus restoration across full DOM re-renders. */
export function markFocusable(element, key) {
  if (element && typeof element.setAttribute === "function") {
    element.setAttribute("data-focus-key", key);
  }
  return element;
}

export function getFocusKey(element) {
  return element && typeof element.getAttribute === "function"
    ? element.getAttribute("data-focus-key")
    : null;
}

export function restoreFocus(root, key) {
  if (!root || !key || typeof root.querySelectorAll !== "function")
    return false;
  for (const element of root.querySelectorAll("[data-focus-key]")) {
    if (getFocusKey(element) === key && typeof element.focus === "function") {
      element.focus();
      return true;
    }
  }
  return false;
}

const FOCUSABLE_SELECTOR =
  "a[href],button,input,select,textarea,summary,[tabindex]";

function styleAllowsFocus(element) {
  if (!element || element.disabled) return false;
  if (element.getAttribute?.("tabindex") === "-1") return false;
  const closedDetails = element.closest?.("details:not([open])");
  if (closedDetails && !element.closest?.("summary")) return false;
  if (typeof getComputedStyle === "function") {
    const style = getComputedStyle(element);
    if (style.display === "none" || style.visibility === "hidden") return false;
  }
  if (
    typeof element.getClientRects === "function" &&
    element.getClientRects().length === 0
  )
    return false;
  return true;
}

/**
 * Interactive descendants of an overlay in DOM order. Real DOMs use the
 * native focusable-element query; lightweight document fakes fall back to a
 * depth-first walk over marked `data-focus-key` controls.
 */
export function focusableIn(container) {
  if (!container) return [];
  const found = [];
  if (typeof container.querySelectorAll === "function") {
    let nodes = [];
    try {
      nodes = container.querySelectorAll(FOCUSABLE_SELECTOR);
    } catch {
      nodes = [];
    }
    for (const node of nodes) {
      if (styleAllowsFocus(node)) found.push(node);
    }
  }
  if (found.length > 0) return found;
  const walk = (node) => {
    if (getFocusKey(node) && !node.disabled) found.push(node);
    for (const child of node.children ?? []) walk(child);
  };
  walk(container);
  return found;
}

export function isWithin(container, node) {
  if (!container || !node) return false;
  for (
    let current = node;
    current;
    current = current.parent ?? current.parentElement ?? null
  ) {
    if (current === container) return true;
  }
  return false;
}

/** First focusable inside the container, preferring the overlay's close control. */
export function focusOverlayInitial(container, preferredKey = null) {
  if (!container) return false;
  if (preferredKey && restoreFocus(container, preferredKey)) return true;
  const items = focusableIn(container);
  const target = items[0] ?? null;
  if (target && typeof target.focus === "function") {
    target.focus();
    return true;
  }
  return false;
}

/**
 * Moves focus to the next/previous focusable inside a container, wrapping at
 * the edges. Returns true when focus was handled (caller should preventDefault).
 */
export function cycleFocus(
  container,
  { backwards = false, active = null } = {},
) {
  const items = focusableIn(container);
  if (items.length === 0) return false;
  const index = active ? items.indexOf(active) : -1;
  const nextIndex =
    index < 0
      ? backwards
        ? items.length - 1
        : 0
      : (index + (backwards ? -1 : 1) + items.length) % items.length;
  const target = items[nextIndex];
  if (target && typeof target.focus === "function") {
    target.focus();
    return true;
  }
  return false;
}
