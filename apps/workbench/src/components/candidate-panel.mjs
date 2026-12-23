import { element } from "../dom.mjs";
import { buildPreviewChanges } from "../preview-summary.mjs";

function targetText(target, copy) {
  if (target?.kind === "project_root") return copy("candidates.targetProject");
  if (target?.kind === "scene") return copy("candidates.targetScene", { id: target.scene_id ?? "—" });
  if (target?.kind === "instance") return copy("candidates.targetInstance", { id: target.instance_id ?? "—" });
  if (target?.kind === "script_segment") return copy("candidates.targetSegment", { id: target.segment_id ?? "—" });
  return copy("candidates.targetUnknown", { kind: target?.kind ?? "unknown" });
}

function appendList(parent, document, className, heading, items) {
  if (!Array.isArray(items) || items.length === 0) return;
  const section = element(document, "div");
  section.className = className;
  section.append(element(document, "h4", heading));
  const list = element(document, "ul");
  for (const item of items) list.append(element(document, "li", String(item)));
  section.append(list);
  parent.append(section);
}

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
  previewCommands = [],
  composition = null,
  state,
  onCommandsChange,
  onPreview,
  onAdopt,
  onCancel,
  onLater = null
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
  if (preview) {
    const card = element(document, "section");
    card.className = "candidate-preview-card";
    card.setAttribute("aria-label", copy("candidates.previewTitle"));
    const cardHead = element(document, "div");
    cardHead.className = "candidate-preview-head";
    const title = element(document, "h3", copy("candidates.previewTitle"));
    title.setAttribute("aria-level", "3");
    const pending = element(document, "span", copy("candidates.unadopted"));
    pending.className = "candidate-preview-state";
    cardHead.append(title, pending);
    card.append(cardHead);
    if (preview.base_revision_id) {
      card.append(element(document, "p", copy("candidates.baseRevision", {
        revision: preview.base_revision_id
      })));
    }
    for (const target of preview.targets ?? []) {
      card.append(element(document, "p", copy("candidates.target", {
        target: targetText(target, copy)
      })));
    }
    const changes = buildPreviewChanges(previewCommands, composition);
    if (changes.length > 0) {
      const changeSection = element(document, "div");
      changeSection.className = "candidate-change-section";
      changeSection.append(element(document, "h4", copy("candidates.changesTitle")));
      for (const change of changes) {
        const row = element(document, "div");
        row.className = "candidate-change";
        row.setAttribute("data-command", change.commandName);
        const label = element(document, "strong", copy(change.labelKey, { command: change.commandName }));
        row.append(label);
        row.append(element(document, "p", copy("candidates.changeTarget", { target: change.target })));
        const values = element(document, "div");
        values.className = "candidate-change-values";
        const before = element(document, "span", copy("candidates.before"));
        before.className = "candidate-change-before";
        const arrow = element(document, "span", "→");
        arrow.setAttribute("aria-hidden", "true");
        const after = element(document, "span", copy("candidates.after"));
        after.className = "candidate-change-after";
        const beforeValue = element(document, "code", change.before);
        const afterValue = element(document, "code", change.after);
        values.append(before, beforeValue, arrow, after, afterValue);
        row.append(values);
        changeSection.append(row);
      }
      card.append(changeSection);
    } else {
      card.append(element(document, "p", copy("candidates.noFieldDetails")));
    }
    card.append(element(document, "p", copy("candidates.impact", {
      objects: preview.changed_objects?.length ?? 0,
      scenes: preview.affected_scene_ids?.length ?? 0,
      warnings: preview.warnings?.length ?? 0
    })));
    appendList(card, document, "candidate-warning-list", copy("candidates.warningsTitle"), preview.warnings);
    appendList(card, document, "candidate-missing-list", copy("candidates.missingTitle"), preview.missing_requirements);
    card.append(element(document, "p", copy("candidates.pendingNote")));
    parent.append(card);
    const actions = element(document, "div");
    actions.className = "candidate-preview-actions";
    const adoptButton = element(document, "button", copy("candidates.adopt"));
    adoptButton.className = "primary";
    markFocusable(adoptButton, "candidate.adopt");
    adoptButton.type = "button";
    adoptButton.addEventListener("click", () => onAdopt());
    const cancelButton = element(document, "button", copy("candidates.cancel"));
    markFocusable(cancelButton, "candidate.cancel");
    cancelButton.type = "button";
    cancelButton.addEventListener("click", () => onCancel());
    actions.append(adoptButton, cancelButton);
    if (typeof onLater === "function") {
      const laterButton = element(document, "button", copy("candidates.later"));
      laterButton.type = "button";
      laterButton.className = "quiet";
      markFocusable(laterButton, "candidate.later");
      laterButton.addEventListener("click", () => onLater());
      actions.append(laterButton);
    }
    parent.append(actions);
  }
  parent.append(advanced);
  for (const key of ["adopting", "adopted", "dismissed", "failed"]) {
    if (state === key) parent.append(statusMessage(document, copy(`candidates.${key}`)));
  }
}
