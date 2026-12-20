function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

/**
 * Honest assistant boundary drawer. Model integration is not claimed; the
 * manual action returns to the existing text Inspector entry.
 */
export function renderAssistantDrawer({
  document,
  copy,
  selectionLabel,
  onManual,
  onClose
}) {
  const drawer = element(document, "aside");
  drawer.className = "assistant-drawer";
  drawer.append(element(document, "h2", copy("assistant.title")));
  drawer.append(element(document, "p", copy("assistant.unavailable")));
  drawer.append(element(document, "p", copy("assistant.selection", {
    selection: copy(selectionLabel.key, { id: selectionLabel.id })
  })));
  const manual = element(document, "button", copy("assistant.manual"));
  manual.className = "primary";
  manual.type = "button";
  manual.addEventListener("click", () => onManual());
  const closeAssistant = element(document, "button", copy("assistant.close"));
  closeAssistant.type = "button";
  closeAssistant.addEventListener("click", () => onClose());
  drawer.append(manual, closeAssistant);
  return drawer;
}
