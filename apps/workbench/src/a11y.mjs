export function isBusy(saveState, candidateState) {
  return saveState === "saving" || candidateState === "adopting";
}

export function setBusy(node, busy) {
  if (node && typeof node.setAttribute === "function") {
    node.setAttribute("aria-busy", String(Boolean(busy)));
  }
  return node;
}

export function statusMessage(document, text) {
  const node = document.createElement("p");
  node.setAttribute("role", "status");
  node.setAttribute("aria-live", "polite");
  node.textContent = text;
  return node;
}
