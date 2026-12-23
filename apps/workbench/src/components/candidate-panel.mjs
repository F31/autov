import { element } from "../dom.mjs";
/**
 * Advanced candidate commands panel. Command text, preview and lifecycle state
 * are owned by the workbench; this component only renders and forwards intents.
 */
export function appendCandidatePanel(parent, {
  document,
  copy,
  markFocusable,
  statusMessage,
  commandsJson,
  preview,
  state,
  onCommandsChange,
  onPreview,
  onAdopt,
  onCancel
}) {
  const advanced = element(document, "details");
  advanced.className = "candidate-advanced expert-only";
  advanced.append(element(document, "summary", copy("candidates.advanced")));
  const candidateInput = element(document, "textarea");
  candidateInput.className = "field code-field";
  markFocusable(candidateInput, "candidate.input");
  candidateInput.setAttribute("aria-label", copy("candidates.commandsLabel"));
  candidateInput.placeholder = copy("candidates.commandsLabel");
  candidateInput.value = commandsJson;
  candidateInput.addEventListener("input", () => onCommandsChange(candidateInput.value));
  advanced.append(candidateInput);
  const previewButton = element(document, "button", copy("candidates.preview"));
  previewButton.type = "button";
  markFocusable(previewButton, "candidate.preview");
  previewButton.addEventListener("click", () => onPreview());
  advanced.append(previewButton);
  parent.append(advanced);
  if (preview) {
    parent.append(element(document, "p", copy("candidates.impact", {
      objects: preview.changed_objects?.length ?? 0,
      scenes: preview.affected_scene_ids?.length ?? 0,
      warnings: preview.warnings?.length ?? 0
    })));
    const adoptButton = element(document, "button", copy("candidates.adopt"));
    adoptButton.className = "primary";
    markFocusable(adoptButton, "candidate.adopt");
    adoptButton.type = "button";
    adoptButton.addEventListener("click", () => onAdopt());
    const cancelButton = element(document, "button", copy("candidates.cancel"));
    markFocusable(cancelButton, "candidate.cancel");
    cancelButton.type = "button";
    cancelButton.addEventListener("click", () => onCancel());
    parent.append(adoptButton, cancelButton);
  }
  for (const key of ["adopting", "adopted", "dismissed", "failed"]) {
    if (state === key) parent.append(statusMessage(document, copy(`candidates.${key}`)));
  }
}
