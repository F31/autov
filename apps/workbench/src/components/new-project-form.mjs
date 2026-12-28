import { element } from "../dom.mjs";
/**
 * New project form. State and Host creation belong to the workbench; this
 * component only renders controlled values and forwards user intents.
 */
export function renderNewProjectForm({
  document,
  copy,
  markFocusable,
  statusMessage,
  name,
  state,
  titleKey = "projects.new",
  hintKey = null,
  labelKey = "projects.newLabel",
  placeholderKey = "projects.newPlaceholder",
  actionKey = "projects.create",
  onNameChange,
  onCreate,
}) {
  const section = element(document, "div");
  section.className = "new-project-panel";
  section.append(element(document, "h2", copy(titleKey)));
  if (hintKey) {
    const hint = element(document, "p", copy(hintKey));
    hint.className = "new-project-hint";
    section.append(hint);
  }
  const input = element(document, "input");
  input.type = "text";
  input.className = "project-search";
  input.placeholder = copy(placeholderKey);
  input.setAttribute("aria-label", copy(labelKey));
  markFocusable(input, "projects.newName");
  input.value = name;
  input.addEventListener("input", () => onNameChange(input.value));
  const create = element(document, "button", copy(actionKey));
  create.className = "primary";
  create.type = "button";
  create.disabled = state === "creating";
  create.addEventListener("click", () => onCreate());
  section.append(input, create);
  for (const key of ["creating", "created", "failed", "empty"]) {
    if (state !== key) continue;
    const messageKey =
      key === "empty"
        ? "projects.nameRequired"
        : key === "creating"
          ? "projects.creating"
          : key === "created"
            ? "projects.created"
            : "projects.createFailed";
    section.append(statusMessage(document, copy(messageKey)));
  }
  return section;
}
