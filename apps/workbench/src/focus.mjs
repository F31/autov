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
  if (!root || !key || typeof root.querySelectorAll !== "function") return false;
  for (const element of root.querySelectorAll("[data-focus-key]")) {
    if (getFocusKey(element) === key && typeof element.focus === "function") {
      element.focus();
      return true;
    }
  }
  return false;
}
