import { element } from "../dom.mjs";
/** Controlled text rewrite editor, preview diff and selection replace entry. */
export function appendTextInspector(
  parent,
  {
    document,
    copy,
    markFocusable,
    selectedTextLayer,
    candidateText,
    replacement,
    candidatePreview,
    candidatePreviewKind,
    onTextInput,
    onTextSelectionChange = () => {},
    onReplacementInput,
    onReplaceSelection,
    onPreviewText,
  },
) {
  parent.append(element(document, "h3", copy("inspector.textTitle")));
  parent.append(element(document, "p", copy("inspector.textHint")));
  const textInput = element(document, "textarea");
  textInput.className = "field inspector-text";
  markFocusable(textInput, "inspector.text");
  textInput.setAttribute("aria-label", copy("inspector.textLabel"));
  textInput.value = candidateText;
  textInput.addEventListener("input", () => onTextInput(textInput.value));
  const reportSelection = () =>
    onTextSelectionChange(textInput.selectionStart, textInput.selectionEnd);
  textInput.addEventListener("select", reportSelection);
  textInput.addEventListener("keyup", reportSelection);
  textInput.addEventListener("mouseup", reportSelection);
  parent.append(textInput);
  const replacementInput = element(document, "textarea");
  replacementInput.className = "field inspector-text";
  replacementInput.setAttribute(
    "aria-label",
    copy("inspector.replacementLabel"),
  );
  replacementInput.placeholder = copy("inspector.replacementPlaceholder");
  replacementInput.value = replacement;
  replacementInput.addEventListener("input", () =>
    onReplacementInput(replacementInput.value),
  );
  parent.append(replacementInput);
  const replaceSelectionButton = element(
    document,
    "button",
    copy("inspector.replaceSelection"),
  );
  replaceSelectionButton.type = "button";
  replaceSelectionButton.addEventListener("click", () =>
    onReplaceSelection(textInput),
  );
  parent.append(replaceSelectionButton);
  parent.append(element(document, "p", copy("inspector.selectionHint")));
  const textPreview = element(
    document,
    "button",
    copy("inspector.previewText"),
  );
  textPreview.className = "primary";
  textPreview.type = "button";
  markFocusable(textPreview, "inspector.previewText");
  textPreview.addEventListener("click", () => onPreviewText());
  parent.append(textPreview);
  if (candidatePreview && candidatePreviewKind === "text") {
    const diff = element(document, "div");
    diff.className = "diff-panel";
    diff.append(element(document, "h4", copy("inspector.diffTitle")));
    const original = element(
      document,
      "del",
      selectedTextLayer.content?.text ?? "",
    );
    const proposed = element(document, "ins", candidateText);
    diff.append(element(document, "p", copy("inspector.original")), original);
    diff.append(element(document, "p", copy("inspector.proposed")), proposed);
    parent.append(diff);
  }
}
