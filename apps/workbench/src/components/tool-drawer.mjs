import { element } from "../dom.mjs";

/** Temporary right-side tool drawer. Exactly one tool (checks/export/candidate) is mounted at a time. */
export function createToolDrawer({
  document,
  copy,
  titleKey,
  onClose,
  markFocusable = () => {},
}) {
  const drawer = element(document, "div");
  drawer.className = "tool-drawer";
  drawer.setAttribute("role", "dialog");
  drawer.setAttribute("aria-label", copy(titleKey));
  const head = element(document, "div");
  head.className = "tool-drawer-head";
  const close = element(document, "button", copy("tool.close"));
  close.type = "button";
  close.addEventListener("click", () => onClose());
  markFocusable(close, "tool.close");
  head.append(element(document, "h2", copy(titleKey)), close);
  const body = element(document, "div");
  body.className = "tool-drawer-body";
  drawer.append(head, body);
  return { drawer, body };
}
