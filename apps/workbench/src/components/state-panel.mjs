import { element } from "../dom.mjs";

/**
 * Shared page-level loading / empty / error / prerequisite panel.
 * It only presents injected truth; retry work stays on the caller callback.
 */
export function renderStatePanel({
  document,
  copy,
  markFocusable = null,
  tone = "info",
  titleKey,
  hintKey = null,
  actionLabelKey = null,
  onAction = null,
  actionFocusKey = null,
  busy = false,
}) {
  const panel = element(document, "section");
  panel.className = `state-panel state-panel-${tone}`;
  panel.setAttribute("data-state-panel", tone);
  panel.setAttribute("role", tone === "error" ? "alert" : "status");
  if (busy) panel.setAttribute("aria-busy", "true");
  const marker = element(document, "span", "");
  marker.className = "state-panel-marker";
  marker.setAttribute("aria-hidden", "true");
  const heading = element(document, "h2", copy(titleKey));
  panel.append(marker, heading);
  if (hintKey) panel.append(element(document, "p", copy(hintKey)));
  if (actionLabelKey && typeof onAction === "function") {
    const action = element(document, "button", copy(actionLabelKey));
    action.type = "button";
    action.className = "state-panel-action";
    if (typeof markFocusable === "function" && actionFocusKey)
      markFocusable(action, actionFocusKey);
    action.addEventListener("click", () => onAction());
    panel.append(action);
  }
  return panel;
}
