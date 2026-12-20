/** Shared DOM element factory for workbench views/components. */
export function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}
