function element(document, tag, text = "") {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

/** Export preflight panel: prepare/continue actions remain Host callbacks. */
export function appendExportPanel(parent, {
  document,
  copy,
  markFocusable,
  statusMessage,
  prepared,
  bound,
  onPrepare,
  onReviewDrafts,
  onContinue
}) {
  const exportButton = element(document, "button", copy("export.prepare"));
  exportButton.className = "primary";
  markFocusable(exportButton, "export.prepare");
  exportButton.type = "button";
  exportButton.addEventListener("click", () => onPrepare());
  parent.append(element(document, "h3", copy("export.label")), exportButton);
  if (prepared) {
    if (prepared.draft_count > 0) {
      parent.append(statusMessage(document, copy("export.draftWarning", { count: prepared.draft_count })));
      const reviewDrafts = element(document, "button", copy("export.reviewDrafts"));
      reviewDrafts.type = "button";
      reviewDrafts.addEventListener("click", () => onReviewDrafts());
      parent.append(reviewDrafts);
    }
    const continueButton = element(document, "button", copy("export.continueAdopted"));
    continueButton.className = "primary";
    markFocusable(continueButton, "export.continue");
    continueButton.type = "button";
    continueButton.addEventListener("click", () => onContinue());
    parent.append(continueButton);
  }
  if (bound) {
    parent.append(statusMessage(document, copy("export.bound", { number: bound.revision_number })));
  }
}
